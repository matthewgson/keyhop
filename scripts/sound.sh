#!/usr/bin/env bash
# Measure how Keyhop makes sound quieter, on an output that is its own input (Microsoft Teams Audio, BlackHole and the like), so
# that nobody hears it. The terminal needs the microphone permission, and Keyhop the one for system audio.
#   scripts/sound.sh DEVICE [levels|starts|idle|killed|gone|clean|cost|try]
set -euo pipefail
cd "$(dirname "$0")/.."
device=$1 what=${2:-levels}
cargo build --release --example hush 2>/dev/null
dir=$(mktemp -d); trap 'rm -r "$dir"' EXIT
hush=target/release/examples/hush app=$dir/Keyhop.app
mkdir -p "$app/Contents/MacOS"
cp "$hush" "$app/Contents/MacOS/keyhop"; cp config/Info.plist "$app/Contents/Info.plist"
codesign --force --identifier app.keyhop.Keyhop --sign "${KEYHOP_SIGN_IDENTITY:-Glint Code Signing}" "$app" 2>/dev/null
soften() { open -n -g --stdout "$dir/soften" --stderr "$dir/soften" "$app" --args soften "$device" "$@"; }
hear() { "$hush" hear "$device" "$1" > "$dir/hear" & }
show() { for f in "$@"; do echo "--- $f"; sed 's/^/  /' "$dir/$f"; done; }
case $what in
  levels) # 0.5 is played. Volume 0.5 leaves an eighth, 0.7 leaves 0.343, 0 nothing, and at the end all of it is back.
    soften 6 0.5 0.7 0 - ; sleep 0.5; hear 6.5; "$hush" play "$device" 6.2 0.5 > "$dir/play"; wait; show soften play hear ;;
  starts) # Somebody begins to play, again and again. Nothing may ever arrive at full volume.
    soften 9 0.5; sleep 1; hear 8.5; for _ in 1 2 3 4 5; do sleep 0.7; "$hush" play "$device" 0.8 0.5; done > "$dir/play"; wait; show soften play hear ;;
  idle) # After five seconds without anybody playing, it stops, and starts by itself with the next one.
    soften 13 0.5; sleep 0.7; "$hush" play "$device" 1.5 0.5 > "$dir/play"; sleep 7.5
    pmset -g assertions | grep -i audio > "$dir/awake" || echo "nothing keeps the Mac awake" > "$dir/awake"
    "$hush" play "$device" 1.5 0.5 >> "$dir/play" & sleep 0.3; hear 1; wait; sleep 2; show soften play awake hear ;;
  killed) # Killed while it plays: the sound has to be back.
    soften 20 0.5; sleep 0.7; hear 4; "$hush" play "$device" 3.8 0.5 > "$dir/play" & sleep 2.5
    pkill -9 -f "$app/Contents/MacOS/keyhop"; wait; show play hear ;;
  gone) # An output comes, goes and comes back. It is one that cannot be made quieter, so all of it has to arrive.
    open -n -g --stdout "$dir/follow" --stderr "$dir/follow" "$app" --args follow keyhop-flaky 15 0.5
    sleep 0.5; "$hush" flaky "$device" 13.5 > "$dir/flaky" & sleep 1.5; hear 11.5
    for _ in 1 2; do "$hush" play keyhop-flaky 1.5 0.5 2>&1 || true; sleep 7; done > "$dir/play" & wait; sleep 1; show flaky follow play hear ;;
  try) # For ears, on a real output: play something first.
    soften 32 0.6 0.3 0 -
    for say in "60%: quieter" "30%: much quieter" "muted: silence" "100%: as it was"; do echo "$say"; sleep 8; done ;;
  clean) # One long tone. Whatever is not part of it is a click: two or three samples at its start, more at its end if it is cut off.
    soften 12 "${3:-0.9}"; sleep 0.8; "$hush" play "$device" 11 0.5 > "$dir/play" & sleep 1.5; "$hush" hear "$device" 8 | tail -4 ;;
  cost) # Beeps, at first made quieter, then left alone: how late they arrive, and how much of a processor it takes.
    soften 14 0.5 -; sleep 0.8; hear 13.5; "$hush" play "$device" 13 0.5 beeps > "$dir/play" & sleep 1
    pid=$(pgrep -f "$app/Contents/MacOS/keyhop"); used() { ps -o cputime= -p "$pid" | awk -F: '{print $1 * 60 + $2}'; }
    a=$(used); sleep 5; b=$(used); wait
    awk -v a="$a" -v b="$b" 'BEGIN { printf "%.1f%% of a processor while it plays\n", (b - a) / 5 * 100 }'
    awk '$2 > 0.4 { alone[++n] = $1 % 500 } $2 > 0.05 && $2 < 0.07 { quieter[++m] = $1 % 500 }
      function mean(v, n, s, i) { for (i = 1; i <= n; i++) s += v[i]; return n ? s / n : -1 }
      END { printf "beeps arrive after %.0f ms made quieter (%d), %.0f ms left alone (%d)\n", mean(quieter, m), m, mean(alone, n), n }' "$dir/hear" ;;
esac
