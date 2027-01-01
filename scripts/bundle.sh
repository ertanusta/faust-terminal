#!/bin/sh
# Builds dist/Faust.app (Apple Silicon + Intel) and the installer dist/Faust-<version>.dmg.
set -eu
cd "$(dirname "$0")/.."
# Notch information came with macOS 12; it does not open on older versions.
export MACOSX_DEPLOYMENT_TARGET=12.0
# Keep the paths of the computer it is built on out of the app.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build --remap-path-prefix=$(pwd -P)=/faust"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin --target x86_64-apple-darwin
app=dist/Faust.app
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# A running Faust is moved aside instead of deleted; a later build cleans it up once it has quit.
in_use() { lsof -t "$1/Contents/MacOS/faust" >/dev/null 2>&1; }
[ ! -e "$app" ] || mv "$app" "dist/Faust-old-$(date +%Y%m%d%H%M%S).app"
for old in dist/Faust-old-*.app; do
  [ ! -e "$old" ] || in_use "$old" || rm -rf "$old"
done
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp assets/Faust.icns "$app/Contents/Resources/"
lipo -create -output "$app/Contents/MacOS/faust" target/aarch64-apple-darwin/release/faust target/x86_64-apple-darwin/release/faust
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Faust</string>
  <key>CFBundleIdentifier</key><string>local.faust</string>
  <key>CFBundleExecutable</key><string>faust</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>Faust</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Used by Faust to hear "Hey Asistan" when voice is on, and by programs running in it.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>Turns what you say after "Hey Asistan" into text, on this Mac.</string>
  <key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
PLIST
codesign --force --sign - "$app"
# To install, drag Faust onto the Applications folder.
dmg="dist/Faust-$version.dmg"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/Faust.app"
ln -s /Applications "$stage/Applications"
hdiutil create -quiet -ov -volname "Faust $version" -srcfolder "$stage" -format UDZO "$dmg"
echo "Ready: $app and $dmg"
