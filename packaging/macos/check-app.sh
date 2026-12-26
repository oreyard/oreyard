#!/bin/bash
# Check that a .dmg made by app.sh really works on this Mac.
#
#   packaging/macos/check-app.sh dist/Oreyard-0.1.0-macOS.dmg [screenshot.png]
#
# - opens the .dmg: Oreyard.app and a link to Applications, signed, with both halves;
# - uses the app as the `oreyard` command: lists a (pretend) server, backs up its world,
#   changes the world, puts the backup back, and deletes the server; also through Rosetta
#   (the Intel half) when this Mac has it;
# - opens the app, which has to show its window and keep it open, takes a screenshot, and
#   quits it the way a shutdown would;
# - opens it once more the way Finder does, through Launch Services.
#
# Every Oreyard here gets a folder of its own (OREYARD_HOME) and shares no numbers: a test
# isn't a person.
set -euo pipefail
dmg=$(realpath "$1")
shot=${2:-}
[ -z "$shot" ] || { mkdir -p "$(dirname "$shot")"; shot="$(realpath "$(dirname "$shot")")/$(basename "$shot")"; }
cd "$(dirname "$0")/../.."

work=$(mktemp -d)
# Its own name, to find the Oreyard started from it among the running programs.
from=$(basename "$work")/Oreyard.app/Contents/MacOS/Oreyard
mnt=$work/mnt
log=$work/app.log
pid=
cleanup() {
    [ -z "$pid" ] || kill -9 "$pid" 2>/dev/null || true
    [ ! -d "$mnt" ] || hdiutil detach -force "$mnt" >/dev/null 2>&1 || true
}
trap cleanup EXIT
fail() {
    echo "$1"
    [ ! -s "$log" ] || { echo "What it wrote:"; cat "$log"; }
    exit 1
}
alive() { kill -0 "$pid" 2>/dev/null; }

echo "Opening the .dmg"
hdiutil attach -nobrowse -readonly -mountpoint "$mnt" "$dmg" >/dev/null
[ "$(readlink "$mnt/Applications")" = /Applications ] || fail "No link to Applications in the .dmg"
ditto "$mnt/Oreyard.app" "$work/Oreyard.app"
hdiutil detach "$mnt" >/dev/null || hdiutil detach -force "$mnt" >/dev/null
app=$work/Oreyard.app
program=$app/Contents/MacOS/Oreyard
codesign --verify --strict --verbose=2 "$app"
plutil -lint "$app/Contents/Info.plist"
for file in Resources/Oreyard.icns Resources/LICENSE Resources/THIRD-PARTY-LICENSES.txt; do
    [ -s "$app/Contents/$file" ] || fail "Oreyard.app has no $file"
done
archs=$(lipo -archs "$program")
for arch in arm64 x86_64; do
    [[ " $archs " == *" $arch "* ]] || fail "The program has no $arch half (it has: $archs)"
done

echo "Using it as the oreyard command"
export OREYARD_HOME=$work/command
server=$OREYARD_HOME/servers/test
mkdir -p "$server/world"
printf 'type = "paper"\nversion = "26.3"\nmemory_mb = 2048\njava = 25\n' > "$server/oreyard.toml"
echo before > "$server/world/level.dat"
"$program" --version | grep "^oreyard "
"$program" --help | grep new >/dev/null || fail "--help doesn't list the commands"
"$program" list | grep test >/dev/null || fail "list doesn't show the server"
"$program" backup test
echo after > "$server/world/level.dat"
file=$(basename "$(find "$OREYARD_HOME/backups/test" -mindepth 1 -maxdepth 1 | head -1)")
"$program" restore test "$file" --yes
[ "$(cat "$server/world/level.dat")" = before ] || fail "restore didn't put the world back"
"$program" delete test --with-backups --yes
[ ! -e "$server" ] || fail "delete left the server"
code=0
"$program" backup nothing-here 2>/dev/null || code=$?
[ "$code" = 1 ] || fail "A failed command ended with $code, not 1"
# The command opens no window and leaves nothing running.
! pgrep -f "$from" >/dev/null || fail "The command left Oreyard running"
if arch -x86_64 /usr/bin/true 2>/dev/null; then
    arch -x86_64 "$program" --version | grep "^oreyard "
else
    echo "No Rosetta on this Mac: the Intel half wasn't run"
fi

echo "Opening Oreyard"
swiftc -O -o "$work/has-window" packaging/macos/has-window.swift
export OREYARD_HOME=$work/app
mkdir -p "$OREYARD_HOME"
printf 'stats = false\n' > "$OREYARD_HOME/profile.toml"
"$program" >"$log" 2>&1 &
pid=$!
shown=
for _ in $(seq 60); do
    sleep 1
    alive || fail "It closed by itself"
    if "$work/has-window" "$pid"; then shown=1; break; fi
done
[ -n "$shown" ] || fail "No window after 60 seconds"
sleep 20
alive || fail "It closed soon after opening"
if [ -n "$shot" ]; then
    # Only a picture to look at: without Screen Recording permission it may be just the desktop.
    # Given at most 15 seconds, in case macOS waits for someone to allow it.
    screencapture -x "$shot" &
    capture=$!
    for _ in $(seq 15); do
        kill -0 "$capture" 2>/dev/null || break
        sleep 1
    done
    kill "$capture" 2>/dev/null || true
    wait "$capture" && [ -s "$shot" ] || echo "Couldn't take a screenshot"
fi
alive || fail "It closed while the screenshot was taken"
# A shutdown or `kill` asks it to quit: it stops its worlds first, then closes.
kill -TERM "$pid"
for _ in $(seq 30); do
    alive || break
    sleep 1
done
alive && fail "It was asked to quit and was still open 30 seconds later"
code=0
wait "$pid" || code=$?
pid=
echo "It quit (exit code $code)"

echo "Opening it the way Finder does"
: > "$log"
open -n -g --env "OREYARD_HOME=$OREYARD_HOME" --stdout "$log" --stderr "$log" "$app" \
    || fail "open couldn't start it"
shown=
for _ in $(seq 60); do
    sleep 1
    pid=$(pgrep -f "$from" | head -1 || true)
    if [ -n "$pid" ] && "$work/has-window" "$pid"; then shown=1; break; fi
done
[ -n "$shown" ] || fail "Opened through Launch Services, it showed no window in 60 seconds"
kill -TERM "$pid"
for _ in $(seq 30); do
    alive || break
    sleep 1
done
alive && fail "Opened through Launch Services, it didn't quit when asked"
pid=
echo "ok"
