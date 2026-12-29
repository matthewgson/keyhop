#!/usr/bin/env bash
# Try the real app against the real macOS without touching the pointer, the screen or anybody's typing:
# it only writes down what it would do. See examples/press.rs for the steps.
#   scripts/sandbox.sh +f13 30 -f13 100 +f16 200 -f16      prints what happened, in order
#   scripts/sandbox.sh check                               the cases that must work, checked
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -q --release --bins --examples
dir=$(mktemp -d)
export KEYHOP_DRY=1 KEYHOP_DIR=$dir KEYHOP_CONFIG=$PWD/config/sandbox.toml
bin=target/release/keyhop
trap 'kill $pid 2>/dev/null; rm -rf "$dir"' EXIT
$bin daemon 2>> "$dir/log" & pid=$!
for _ in $(seq 50); do $bin status >/dev/null 2>&1 && break; sleep 0.05; done

# Somebody typing makes a tap no tap, and with the keyboard guarded Keyhop gets their keys. So wait for a pause.
run() { [ -z "${going:-}" ] && target/release/examples/press quiet >/dev/null; : > "$dir/log"; target/release/examples/press "$@" >/dev/null; sleep 0.15; cat "$dir/log"; }
clicks() { grep -cE '^Press' "$dir/log" || true; }
releases() { grep -cE '^Release' "$dir/log" || true; }
moves() { grep -cE '^(Move|Drag)' "$dir/log" || true; }
bad=0
two="+f17 20 -f17 20 +f17 20 -f17 20" # The first two keys of the grid.
expect() { if [ "$2" "$3" "$4" ]; then echo "ok    $1"; else echo "FAIL  $1: $2 $3 $4"; sed 's/^/        /' "$dir/log" | head -20; bad=1; fi; }
is() { $bin status | grep -q "$1" && echo 1 || echo 0; }

if [ "${1:-}" != check ]; then run "$@"; $bin status; exit; fi
run quiet

for g in "" guard; do
  where=${g:+ in a password field}
  run $g +f13 30 -f13 60 +f16 200 -f16 40 +f17 40 -f17 60 +f18 20 -f18 >/dev/null
  expect "free mode moves$where" "$(moves)" -ge 11
  expect "free mode clicks once$where" "$(clicks)$(releases)" = 11
  expect "free mode ends$where" "$(is 'free mode off')" = 1
  run $g +f13 20 -f13 40 +f16 250 =f16 =f16 =f16 -f16 100 50 +f18 -f18 >/dev/null
  n=$(moves); expect "repeats do not matter$where" "$n" -ge 17
  run $g +right-cmd 60 -right-cmd 300 $two +f17 30 -f17 >/dev/null
  expect "a tap opens the grid, and the third key clicks$where" "$(clicks)$(releases)" = 11
  sleep 0.45
  # F16 and F17 make the labels. Three places: one of them has a label of one key.
  run $g +f19 20 -f19 120 >/dev/null; h1=$(is 'hints on')
  going=1 run $g +f16 30 -f16 30 +f17 30 -f17 30 +f16 30 -f16 60 >/dev/null; [ "$(is 'hints on')" = 1 ] && going=1 run $g +f17 30 -f17 60 >/dev/null
  expect "hints come up, and a label clicks$where" "$h1$(clicks)$(releases)$(is 'hints off')" = 1111
  sleep 0.45
  run $g +f19 20 -f19 120 +f18 20 -f18 60 >/dev/null
  expect "hints go away$where" "$(clicks)$(is 'hints off')" = 01
  run $g +right-cmd 40 -right-cmd 80 +right-cmd 40 -right-cmd 80 >/dev/null; h1=$(is 'grid off, hints on')
  going=1 run $g +f18 20 -f18 60 >/dev/null
  expect "a double tap shows hints$where" "$h1$(clicks)$(is 'hints off')" = 101
  sleep 0.35
  run $g +right-cmd 40 -right-cmd 400 +right-cmd 40 -right-cmd 60 >/dev/null
  expect "two slow taps do not$where" "$(is 'grid off, hints off')" = 1
  sleep 0.35
  run $g +right-cmd 40 +f19 30 -f19 20 -right-cmd 300 +f18 20 -f18 30 >/dev/null
  expect "a shortcut is no tap$where" "$(is 'grid off')" = 1
  run $g +right-cmd 40 -right-cmd 40 +f17 30 -f17 300 >/dev/null
  expect "nor is one let go of a little too early$where" "$(is 'grid off')" = 1
  run $g +right-cmd 400 -right-cmd 300 >/dev/null
  expect "a long press is no tap$where" "$(is 'grid off')" = 1
done
for g in "" guard; do
  where=${g:+ in a password field}
  run $g +right-ctrl 40 -right-ctrl 30 >/dev/null
  expect "a modifier alone is a key$where" "$(grep -c '^Key { code: 79' "$dir/log")" = 1
  run $g +right-ctrl 20 +f19 20 -f19 20 -right-ctrl 60 +f18 20 -f18 30 >/dev/null
  expect "with another key it is not$where" "$(grep -c '^Key {' "$dir/log")" = 0
  run $g +right-cmd 40 -right-cmd 300 $two +fn 20 +f16 30 -f16 20 -fn 60 >/dev/null
  expect "Fn makes one key another$where" "$(clicks)$(releases)" = 11
  sleep 0.45
done
# Right after typing a password. macOS counts its keys late, so the last one can seem to come during the tap.
taps=(); for i in $(seq 20); do taps+=(+f16 20 -f16 60 +right-ctrl 60 -right-ctrl $((100 + i * 7))); done
run guard "${taps[@]}" >/dev/null
expect "twenty taps right after a key, in a password field" "$(grep -c '^Key { code: 79' "$dir/log")" = 20
# Letters. Hot keys do not get them in a password field, and neither do taps.
run guard +f13 20 -f13 60 has +l 250 =l =l =l -l 100 50 +f18 -f18 >/dev/null
expect "letters move the pointer in a password field" "$(moves)" -ge 15
run guard +f13 20 -f13 60 has +f17 12 +l 60 -l 20 -f17 60 +f18 -f18 >/dev/null
expect "a letter right after a click stays out of the password" "$(grep -c '^key 37 down Keep' "$dir/log")" -ge 1
run guard +right-cmd 40 -right-cmd 300 $two has +c 30 -c 60 >/dev/null
expect "letters click from the grid in a password field" "$(clicks)$(releases)" = 11
sleep 0.45
run guard +right-cmd 40 -right-cmd 300 $two has +space 30 -space 60 >/dev/null
expect "Space clicks from the grid in a password field" "$(clicks)$(releases)$(is 'grid off')" = 111
sleep 0.45
run guard +right-cmd 40 -right-cmd 300 +f17 20 -f17 20 has +space 30 -space 60 >/dev/null
expect "Space clicks after one key in a password field" "$(clicks)$(releases)$(is 'grid off')" = 111
sleep 0.45
# The click itself puts the keyboard into a password field: its release gets lost.
run +f13 20 -f13 40 +f17 10 guard 60 =f17 30 =f17 30 -f17 100 >/dev/null
expect "clicking into a password field lets go, and clicks once" "$(clicks)$(releases)" = 11
expect "free mode survives it" "$(is 'free mode on')" = 1
going=1 run +f16 100 guard 60 >/dev/null; n=$(moves); sleep 0.3
expect "moving into a password field stops" "$(moves)" = "$n"
going=1 run guard -f16 20 +f16 100 -f16 60 +f17 20 open 40 =f17 -f17 60 +f16 100 -f16 >/dev/null
expect "leaving a password field lets go too" "$(clicks)$(releases)" = 11
expect "and moving goes on afterwards" "$(moves)" -ge 6
run +f13 20 -f13 60 lock 80 +f16 60 -f16 20 +right-cmd 40 -right-cmd 300 >/dev/null
expect "locking the screen ends everything" "$(moves)$(is 'free mode off')$(is 'grid off')" = 011
run unlock 60 +f13 20 -f13 60 >/dev/null
expect "unlocking it brings Keyhop back" "$(is 'free mode on')" = 1
sleep 1.3
expect "free mode ends by itself" "$(is 'free mode off')" = 1
expect "asleep, only modifiers are heard" "$(is 'listening to modifiers only and the keys for volume and brightness, 4 hot keys')" = 1
# Volume and brightness. Nothing is really set. Only press keys here that config/sandbox.toml gives to Keyhop: any other goes on
# to macOS, and to other programs that send commands to monitors.
sets() { grep -cE "$1" "$dir/log" || true; }
for g in "" guard; do
  where=${g:+ in a password field}
  run $g +brightness-down 40 -brightness-down 150 +brightness-up 40 -brightness-up 150 >/dev/null
  expect "brightness goes down and up$where" "$(sets '^Brightness Steps { n: -1, fine: false }')$(sets '^Brightness Steps { n: 1, fine: false }')$(sets '^shows Brightness Ok')" = 112
  run $g +brightness-down 30 =brightness-down 30 =brightness-down 30 =brightness-down 30 -brightness-down 200 >/dev/null
  expect "a held key goes on$where" "$(sets '^Brightness Steps')" = 4
  run $g +mute 30 =mute 30 =mute 30 -mute 150 >/dev/null
  expect "but not for mute$where" "$(sets '^Volume Mute')" = 1
  run $g +fine-brightness-up 30 -fine-brightness-up 150 +unused 30 -unused 100 >/dev/null
  expect "small steps, and nothing for a key that is not in the settings$where" "$(sets '^Brightness Steps { n: 1, fine: true }')$(sets '^(Brightness|Volume)')" = 11
  run $g +cmd-f17 1200 -cmd-f17 100 >/dev/null; n=$(sets '^Brightness Steps { n: 1')
  expect "a shortcut repeats while it is held$where" "$n" -ge 4
  sleep 0.4; expect "and no longer$where" "$(sets '^Brightness Steps { n: 1')" = "$n"
done
run +f13 20 -f13 60 +f16 60 +brightness-down 30 -brightness-down 60 -f16 40 +f18 -f18 >/dev/null
expect "it works in free mode, too" "$(sets '^Brightness Steps')$(is 'free mode off')" = 11
run lock 80 +cmd-f17 30 -cmd-f17 60 unlock 60 >/dev/null
expect "not on the lock screen" "$(sets '^Brightness Steps')" = 0
b=$($bin brightness); $bin brightness 40 >/dev/null; expect "the command line sets brightness" "$($bin brightness)" = 40
$bin brightness up >/dev/null; expect "a step goes to the next place" "$($bin brightness)" = 44
expect "and refuses nonsense" "$($bin brightness loud 2>&1 || true)" = "'loud' is not up, down or a number from 0 to 100"
cpu() { ps -o cputime= -p $pid | awk -F'[:.]' '{print ($1*60+$2)*100+$3}'; }
before=$(cpu); sleep 3
expect "asleep, it uses no processor time (hundredths of a second in 3 s)" $(($(cpu) - before)) -le 1
exit $bad
