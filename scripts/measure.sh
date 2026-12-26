#!/bin/zsh
# Measures memory and CPU with the panel open and after it closes (macOS "footprint").
# Runs with its own temporary config directory and port; it does not touch a running Faust or show on screen.
# Usage: scripts/measure.sh [faust binary] [port]
cd "$(dirname "$0")/.."
bin=${1:-./dist/Faust.app/Contents/MacOS/faust} port=${2:-7801}
home=$(mktemp -d)
mkdir -p $home/.config/faust
print "port = $port\nhotkey = \"Ctrl+Alt+Shift+F${port: -1}\"" > $home/.config/faust/config.toml
# 300 lines of colored output: an empty screen does not reflect real use.
print 'for i in {1..${LINES_OUT:-300}}; do print -P "%F{$((i%8))}$i lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod%f"; done' > $home/.zshrc
LINES_OUT=${LINES_OUT:-300} HOME=$home CFFIXED_USER_HOME=$home FAUST_SHOW=cycle $bin >/dev/null 2>$home/err &
app=$!
trap 'kill $app 2>/dev/null; rm -rf $home' EXIT
sleep 7
# WebKit processes appear under the app's name, such as "faust Web Content".
pids=($app $(lsappinfo list | grep -A5 "\"$(basename $bin) " | grep -oE 'pid = [0-9]+' | awk '{print $3}'))
report() {
  echo "$1:"
  footprint $pids 2>/dev/null | grep -E '^[^ ].*\[[0-9]+\].*Footprint:' |
    awk '{ for (i=1;i<=NF;i++) if ($i=="Footprint:") { v=$(i+1); if ($(i+2)=="KB") v/=1024; t+=v; printf "  %-34s %6.0f MB\n", $1, v } } END { printf "  %-34s %6.0f MB\n", "TOTAL", t }'
  footprint $pids 2>/dev/null | grep -E '\(graphics\)|WebKit Malloc' | grep MB | sort -u | sed 's/^/    /'
  local t0=$(ps -o time= -p ${(j:,:)pids} | awk -F: '{t+=$1*60+$2} END{print t}'); sleep 4
  ps -o time= -p ${(j:,:)pids} | awk -F: -v a=$t0 '{t+=$1*60+$2} END{printf "  CPU %.1f%%\n", (t-a)/4*100}'
}
report "open"
sleep 6; report "closed"
cat $home/err
