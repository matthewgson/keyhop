#!/usr/bin/env bash
# Release Keyhop X.Y.Z: GitHub release, Homebrew formula and a signed Apple-silicon bottle.
#   scripts/release.sh 0.1.1      again with the same version: go on with Homebrew where it stopped
set -euo pipefail
cd "$(dirname "$0")/.."

V=${1:-}
die() { echo "release: $*" >&2; exit 1; }
[[ $V =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: scripts/release.sh X.Y.Z"
[ -z "$(git status --porcelain)" ] || die "commit or stash your changes first"
for tool in gh jq; do command -v $tool >/dev/null || die "needs $tool"; done
# Before anything is published: without the same certificate, every user would lose the permissions.
id=${KEYHOP_SIGN_IDENTITY:-Glint Code Signing}
security find-identity -p codesigning | grep -qF "\"$id\"" || die "no certificate \"$id\"; set KEYHOP_SIGN_IDENTITY"
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1 HOMEBREW_NO_INSTALL_CLEANUP=1
REPO=matthewgson/keyhop TAP_REPO=matthewgson/homebrew-tap FORMULA=matthewgson/tap/keyhop

if git rev-parse -q --verify "refs/tags/v$V" >/dev/null; then echo "==> 1/4 v$V is on GitHub already"; else
echo "==> 1/4 Version $V: test, commit, tag, GitHub release"
perl -pi -e "s/^version = \".*\"/version = \"$V\"/ && \$n++ unless \$n" Cargo.toml
grep -q "^version = \"$V\"" Cargo.toml || die "could not set the version in Cargo.toml"
cargo test -q
[ -z "$(git status --porcelain)" ] || git commit -qam "Release v$V"
git tag -a "v$V" -m "Keyhop $V"
git push -q origin HEAD "v$V"
gh release create "v$V" -R "$REPO" --title "Keyhop $V" --generate-notes >/dev/null
fi

# Homebrew cannot build two things at once, and another release cleans up the build tools at its end.
others() { ps -axo pid=,ppid=,command= | awk -v me=$$ '$1 != me && $2 != me && ($3 ~ /ruby/ && /brew\.rb/ || $3 ~ /bash$/ && $4 ~ /scripts\/release\.sh$/) { print $1 }'; }
while [ -n "$(others)" ]; do echo "waiting for another Homebrew or release:" $(others); sleep 5; done

echo "==> 2/4 Homebrew tap: point the formula at v$V"
brew tap "${FORMULA%/*}" >/dev/null 2>&1 || true
TAP=$(brew --repository "${FORMULA%/*}")
git -C "$TAP" pull -q --ff-only
url="https://github.com/$REPO/archive/refs/tags/v$V.tar.gz"
sha=$(curl -fsSL "$url" | shasum -a 256 | cut -d' ' -f1)
# The old bottle belongs to the old version.
URL=$url SHA=$sha perl -0pi -e 's/^  url ".*?"$/  url "$ENV{URL}"/m; s/^  sha256 ".*?"$/  sha256 "$ENV{SHA}"/m; s/\n  bottle do\n.*?\n  end\n//s' "$TAP/Formula/keyhop.rb"

echo "==> 3/4 Bottle (builds from source once; build tools are removed afterward)"
before=$(brew list --formula -1 | sort)
brew uninstall -q keyhop 2>/dev/null || true
brew install -q --build-bottle "$FORMULA"
work=$(mktemp -d); pushd "$work" >/dev/null
brew bottle -q --json --root-url="https://github.com/$TAP_REPO/releases/download/keyhop-$V" "$FORMULA" >/dev/null
json=$(ls ./*.bottle.json)
# Homebrew names the bottle after the macOS that built it, and any older one would then build from source, without
# our signature. The app itself runs on older ones.
jq '.[].bottle.tags |= with_entries(.key as $built | .key = "arm64_tahoe" | .value.filename |= sub($built; "arm64_tahoe"))' "$json" > tahoe.json
mv tahoe.json "$json"
file=$(jq -r '.[].bottle.tags[].local_filename' "$json"); name=$(jq -r '.[].bottle.tags[].filename' "$json")
# Homebrew builds without a keychain. Signed here, macOS keeps the permissions across versions.
mkdir x; tar -xzf "$file" -C x
codesign --force --identifier app.keyhop.Keyhop --sign "$id" x/keyhop/*/Keyhop.app
codesign --verify --strict x/keyhop/*/Keyhop.app
tar -czf "$name" -C x keyhop
sha=$(shasum -a 256 "$name" | cut -d' ' -f1)
jq --arg sha "$sha" '.[].bottle.tags[].sha256 = $sha' "$json" > signed.json
gh release create "keyhop-$V" -R "$TAP_REPO" --title "keyhop $V bottles" \
  --notes "Prebuilt Homebrew bottle for Keyhop $V (Apple silicon)." "$name" >/dev/null
mv signed.json "$json"; mv "$name" "$file"
brew bottle -q --merge --write --no-commit "$json" >/dev/null
popd >/dev/null; rm -rf "$work"
git -C "$TAP" add Formula/keyhop.rb
git -C "$TAP" commit -qm "keyhop $V" -- Formula/keyhop.rb
git -C "$TAP" push -q
# Remove what only the build needed (rust, llvm, ...), but nothing that was there before needs by now: the build may have upgraded that.
new=$(comm -13 <(echo "$before") <(brew list --formula -1 | sort) | grep -vx keyhop || true)
needed=$(brew deps --union $before | sort) || needed=$new
new=$(comm -23 <(echo "$new") <(echo "$needed"))
[ -z "$new" ] || brew uninstall -q --ignore-dependencies $new

echo "==> 4/4 Verify: install the bottle"
brew uninstall -q "$FORMULA"
brew install -q "$FORMULA"
jq -e .poured_from_bottle "$(brew --prefix "$FORMULA")/INSTALL_RECEIPT.json" >/dev/null || die "not installed from the bottle"
[ "$("$(brew --prefix)/bin/keyhop" --version)" = "keyhop $V" ] || die "the installed version is not $V"
echo "Released Keyhop $V: https://github.com/$REPO/releases/tag/v$V"
echo "If you use it yourself: brew services restart keyhop"
