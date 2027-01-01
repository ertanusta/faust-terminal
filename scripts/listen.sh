#!/bin/sh
# Builds dist/Faust Listen.app, which tries the speech recognition on its own.
# With "try" it also opens it and shows what the microphone hears for two minutes; Ctrl+C ends it sooner.
set -eu
cd "$(dirname "$0")/.."
cargo build --example listen
app="dist/Faust Listen.app"
mkdir -p "$app/Contents/MacOS"
cp target/debug/examples/listen "$app/Contents/MacOS/listen"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Faust Listen</string>
  <key>CFBundleIdentifier</key><string>local.faust.listen</string>
  <key>CFBundleExecutable</key><string>listen</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSUIElement</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Faust listens for "Hey Asistan".</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>Turns what you say after "Hey Asistan" into text, on this Mac.</string>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "Ready: $app"
[ "${1:-}" = try ] || exit 0
log=$(mktemp)
open -n "$PWD/$app" --args "$log"
trap 'pkill -f "listen $log"; rm -f "$log"' EXIT
trap 'exit 130' INT TERM
tail -f "$log" | while read -r line; do
  [ "$line" != DONE ] || { pkill -f "tail -f $log"; break; }
  echo "$line"
done
