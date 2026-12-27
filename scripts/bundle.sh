#!/usr/bin/env bash
# Build Keyhop.app into target/Keyhop.app.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
cargo build --release --locked --bins

app=target/Keyhop.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/keyhop "$app/Contents/MacOS/keyhop"
sed "s|<string>0\.1\.0</string>|<string>$version</string>|" config/Info.plist > "$app/Contents/Info.plist"

# macOS ties the Accessibility permission to the signature. With a certificate it survives rebuilds;
# ad hoc, every rebuild has to be allowed again. A self-signed one is enough. KEYHOP_SIGN_IDENTITY picks
# another ("-" = ad hoc).
sign=-
for id in "${KEYHOP_SIGN_IDENTITY:-}" "Keyhop Code Signing" "Glint Code Signing"; do
  [ "$id" = - ] && break
  if [ -n "$id" ] && security find-identity -p codesigning 2>/dev/null | grep -qF "\"$id\""; then sign=$id; break; fi
done
[ "$sign" = - ] || echo "Signing with \"$sign\". If macOS asks to use the key, choose Always Allow."
codesign --force --identifier app.keyhop.Keyhop --sign "$sign" "$app" 2>/dev/null
echo "Built $app ($(du -sh "$app" | cut -f1 | tr -d ' '), signed: $([ "$sign" = - ] && echo 'ad hoc' || echo "$sign"))"
