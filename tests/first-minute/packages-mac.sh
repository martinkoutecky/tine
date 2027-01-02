#!/bin/bash
# What somebody does who downloads Tine Next for the Mac: packs the program TINE_BIN, puts the app into Applications, starts it as its
# picture in the Dock does, opens a folder, types a line, quits; puts it there once more, starts, and takes it away again. Says at the end
# what has stayed behind. PICTURES: a folder for what the screen showed. The exit code: how much was wrong.
# It uses the home and /Applications of whoever runs it: for a computer that is nobody's own. Not seen here: what Gatekeeper says, as the
# app is not signed yet and doesn't come from the net, and the .dmg, which is made after signing.
program="${TINE_BIN:?the program}"; here="$(cd "$(dirname "$0")" && pwd)"; wrong=0; shots=0
work="$(mktemp -d)"; pictures="${PICTURES:-$work}"; graph="$work/Poznámky"; mkdir -p "$pictures" "$graph/journals" "$graph/pages"
printf -- '- a pine\n' > "$graph/pages/Pine.md"
app="/Applications/Tine Next.app"
[ ! -e "$app" ] || { echo "there is already a $app"; exit 99; }

keys() { osascript -e "tell application \"System Events\" to $1" 2>&1; sleep 0.4; }
picture() { shots=$((shots + 1)); screencapture -x "$pictures/package-$(printf %02d $shots)-$1.png"; }
right() { echo "right: $1"; }
bad() { echo "WRONG: $1"; wrong=$((wrong + 1)); }
running() { pgrep -f "^$app/Contents/MacOS/"; }
press() { osascript -l JavaScript "$here/on-screen-mac.js" "$(running | head -1)" "$1" press 2>&1; }
has() { grep -qrF -- "$1" "$graph/journals"; }
# what lies where a program of his could leave something
places() {
  ls -d /Applications/* "$HOME"/.[!.]* "$HOME"/* "$HOME"/.config/* "$HOME"/Library/LaunchAgents/* 2>/dev/null
  ls -d "$HOME"/Library/{"Application Support",Caches,Preferences,WebKit,HTTPStorages,Logs,Containers,"Saved Application State"}/* 2>/dev/null
}
new_places() { echo "$1, new since the beginning:"; places | sort | comm -13 "$work/before" - | sed 's/^/  /'; }
puts_there() { ditto "$packages/Tine Next.app" "$app" && right "$1: the app is in Applications"; }
starts() {
  local windows=
  open -a "$app" || bad "$1: macOS doesn't start it"
  for _ in $(seq 60); do
    windows="$(osascript -e "tell application \"System Events\" to count windows of (first process whose unix id is $(running | head -1))" 2>/dev/null)"
    [ "${windows:-0}" -ge 1 ] && break; sleep 1
  done
  sleep 6; picture "$2"
  if [ "${windows:-0}" -ge 1 ]; then right "$1: its window is there"; else bad "$1: no window after a minute"; fi
}
# WORDS NAME: into the day's page, below its last block
types() {
  osascript -e "tell application \"System Events\" to tell (first process whose unix id is $(running | head -1))" -e 'set frontmost to true' \
    -e 'set position of window 1 to {40, 60}' -e 'set size of window 1 to {960, 640}' -e 'end tell' > /dev/null 2>&1
  sleep 1; osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1
  keys "keystroke \"$1\""
  for _ in $(seq 30); do has "$1" && break; sleep 0.5; done; picture "$2"
  if has "$1"; then right "$2: what was typed is in the file"; else bad "$2: what was typed is not in the file"; fi
}
quits() {
  keys 'keystroke "q" using command down'
  for _ in $(seq 40); do running > /dev/null || break; sleep 0.5; done
  if running > /dev/null; then picture still-runs; bad "$1: still runs 20 s after Cmd+Q"; kill $(running); sleep 2; else right "$1: Cmd+Q, and it has ended"; fi
}

node "$here/../../tools/package/package.ts" "$program" "$(rustc -vV | sed -n 's/^host: //p')" || { bad "packing"; exit "$wrong"; }
packages="$(dirname "$program")/packages"
du -sh "$packages/Tine Next.app"; cat "$packages"/*-programs.txt; plutil -p "$packages/Tine Next.app/Contents/Info.plist"; plutil -lint "$packages"/*-entitlements.plist
places | sort > "$work/before"

puts_there "the first time"
open /Applications; sleep 3; picture in-applications
osascript -e 'tell application "Finder" to close every window' > /dev/null 2>&1
starts "started by its picture" first-start
press "Open an existing graph" || bad "the first window has no button that opens a graph"
if press "Folder path"; then
  printf %s "$graph" | LC_ALL=en_US.UTF-8 pbcopy; keys 'keystroke "a" using command down'; keys 'keystroke "v" using command down'; sleep 1; picture folder
  press "Open graph" || bad "no button that says yes"
else bad "no field for the folder"; fi
sleep 6; picture graph-open
types "First1 line" typed
quits "the first time"

starts "started once more" again
types "Second2 line" typed-again
quits "the second time"

puts_there "once more over it"
starts "after that" after-the-second
if has "First1 line" && has "Second2 line"; then right "both lines are still there"; else bad "a line is gone"; fi
quits "the third time"
new_places "installed"

osascript -e "tell application \"Finder\" to delete POSIX file \"$app\"" > /dev/null # into the trash, as by hand
sleep 2; if [ -e "$app" ]; then bad "the app is still there"; else right "the app is gone"; fi
if has "First1 line"; then right "the notes are still there"; else bad "notes are gone"; fi
new_places "taken away"; picture taken-away
exit "$wrong"
