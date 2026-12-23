#!/bin/bash
# Builds target/Clickreel.app and target/Clickreel-mac.dmg for Intel and Apple silicon. Run on a Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=11.0
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
for t in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target add "$t"
    cargo build --release --target "$t"
done
app=target/Clickreel.app
rm -rf "$app" target/dmg target/icon.iconset
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/icon.iconset target/dmg
lipo -create -output "$app/Contents/MacOS/clickreel" target/{aarch64,x86_64}-apple-darwin/release/clickreel
sed "s/VERSION/$version/" macos/Info.plist > "$app/Contents/Info.plist"
for s in 16 32 128 256 512; do
    sips -z $s $s assets/icon-1024.png --out "target/icon.iconset/icon_${s}x${s}.png" >/dev/null
    sips -z $((s * 2)) $((s * 2)) assets/icon-1024.png --out "target/icon.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns target/icon.iconset -o "$app/Contents/Resources/icon.icns"
# "-" signs it for running, without saying who made it. That needs a paid Apple account.
codesign --force --sign - "$app"
cp -R "$app" target/dmg/
ln -s /Applications target/dmg/Applications
hdiutil create -volname Clickreel -srcfolder target/dmg -ov -format UDZO target/Clickreel-mac.dmg
