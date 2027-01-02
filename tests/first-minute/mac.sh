#!/bin/bash
# The first minute on a real Mac, by real keys: TINE_BIN is the program, PICTURES a folder for what the screen showed. The file on
# the disk is the proof. It needs a shell that may send keys (Settings, Privacy, Accessibility). The exit code: how much was wrong.
program="${TINE_BIN:?the program}"; here="$(cd "$(dirname "$0")" && pwd)"; wrong=0; shots=0
# a long way: no socket fits under this home
work="$(mktemp -d)"; pictures="${PICTURES:-$work}"; mkdir -p "$pictures" "$work/home" "$work/graph/journals" "$work/graph/pages"
# one day alone, so that a press of the mouse low in the window is below the last block
today="$work/graph/journals/$(date +%Y_%m_%d).md"
printf -- '- first\n' > "$today"

tell() { osascript -e "tell application \"System Events\" to tell (first process whose unix id is $pid) to $1" 2>&1; }
keys() { osascript -e "tell application \"System Events\" to $1" 2>&1; sleep 0.4; }
picture() { shots=$((shots + 1)); screencapture -x "$pictures/$(printf %02d $shots)-$1.png"; }
right() { echo "right: $1"; }
bad() { echo "WRONG: $1"; echo "the file:"; cat "$today"; wrong=$((wrong + 1)); }
# WHAT NAME LINE: this line has to stand in the file within 15 s
stands() {
  local found=
  for _ in $(seq 30); do if grep -qxF -- "$3" "$today"; then found=1; break; fi; sleep 0.5; done
  picture "$2"
  if [ -n "$found" ]; then right "$1"; else bad "$1. Wanted: $3"; fi
}
begins() {
  HOME="$work/home" "$program" -g "$work/graph" >> "$work/said.txt" 2>&1 &
  pid=$!
  for _ in $(seq 60); do [ "$(tell 'count windows')" = 1 ] && break; sleep 1; done
  if [ "$(tell 'count windows')" != 1 ]; then
    picture no-window; echo "WRONG: no window after a minute: $(tell 'count windows'). The program said:"; cat "$work/said.txt"; exit 99
  fi
  sleep 5
  tell 'set frontmost to true' > /dev/null; tell 'set position of window 1 to {40, 60}' > /dev/null; tell 'set size of window 1 to {960, 640}' > /dev/null
  sleep 1; osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1
}
has_ended() {
  for _ in $(seq 40); do kill -0 "$pid" 2>/dev/null || break; sleep 0.5; done
  if kill -0 "$pid" 2>/dev/null; then picture "$2"; bad "$1: it still runs after 20 s"; kill "$pid"; else right "$1: it has ended"; fi
}

begins; picture start
keys 'keystroke "One -- \"two\" three3"'
stands "letters, straight quotes and two hyphens stay as typed" typed '- One -- "two" three3'
keys 'key code 123 using {option down, shift down}'
keys 'keystroke "b" using command down'
stands "Cmd+B makes the selected word bold" bold '- One -- "two" **three3**'
keys 'keystroke "z" using command down'
stands "Cmd+Z takes it back" undone '- One -- "two" three3'
keys 'key code 124 using command down'; keys 'key code 36'
printf 'Pasted \xc3\xbc' | LC_ALL=en_US.UTF-8 pbcopy
keys 'keystroke "v" using command down'
stands "Cmd+V pastes" pasted '- Pasted ü'
# by the menu instead, which says whether it is the key or the paste that doesn't come
if ! grep -qxF -- '- Pasted ü' "$today"; then
  tell 'click menu item "Paste" of menu 1 of menu bar item "Edit" of menu bar 1' > /dev/null
  stands "Paste in the menu pastes" pasted-by-menu '- Pasted ü'
fi
# WHAT WORDS: they are on the clipboard now
on_clipboard() { if [ "$(LC_ALL=en_US.UTF-8 pbpaste)" = "$2" ]; then right "$1"; else bad "$1. The clipboard: $(pbpaste)"; fi; }
keys 'key code 36'; keys 'keystroke "Taken1"'
keys 'keystroke "a" using command down'; keys 'keystroke "c" using command down'
on_clipboard "Cmd+A selects the block's text, and Cmd+C copies it" 'Taken1'
printf nothing | pbcopy
keys 'keystroke "x" using command down'
for _ in $(seq 20); do grep -q Taken1 "$today" || break; sleep 0.5; done; picture cut
if grep -q Taken1 "$today"; then bad "Cmd+X cuts it: it still stands there"; else on_clipboard "Cmd+X cuts it" 'Taken1'; fi
keys 'keystroke "v" using command down'
stands "and Cmd+V brings it back" cut-and-pasted '- Taken1'
keys 'key code 36'; keys 'key code 14 using option down'; keys 'keystroke "e"'; keys 'keystroke "1"'
stands "Option+E, E makes one letter" accent '- é1'
tell 'click menu item "Undo" of menu 1 of menu bar item "Edit" of menu bar 1' > /dev/null
sleep 2; picture menu-undo; echo "the file after Undo in the menu:"; cat "$today"

# the same in a field, where the page leaves it all to the system
keys 'keystroke "k" using command down'; sleep 1; keys 'keystroke "Sought1"'
keys 'keystroke "a" using command down'; keys 'keystroke "c" using command down'; picture field
on_clipboard "Cmd+A and Cmd+C in a field" 'Sought1'
printf nothing | pbcopy; keys 'keystroke "x" using command down'; sleep 0.5
on_clipboard "Cmd+X in a field" 'Sought1'
keys 'keystroke "v" using command down'; keys 'keystroke "v" using command down'; picture field-pasted
keys 'keystroke "a" using command down'; keys 'keystroke "c" using command down'
on_clipboard "Cmd+V in a field" 'Sought1Sought1'
keys 'key code 53'; keys 'key code 53'; osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1

osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1
printf 'Plain2 words' | pbcopy
keys 'keystroke "v" using {command down, shift down}'
stands "Cmd+Shift+V pastes: here the program asks for it, as from a menu" pasted-plain '- Plain2 words'
keys 'key code 36'; keys 'keystroke "Cut3 me"'
stands "a block to cut" to-cut '- Cut3 me'
keys 'key code 53'; keys 'keystroke "x" using command down'
for _ in $(seq 30); do grep -q 'Cut3 me' "$today" || break; sleep 0.5; done
picture cut
if grep -q 'Cut3 me' "$today"; then bad "Cmd+X has taken nothing away"; else right "Cmd+X takes the block away"; fi
if pbpaste | grep -q 'Cut3 me'; then right "and the clipboard has it"; else bad "the clipboard has: $(pbpaste)"; fi
keys 'keystroke "z" using command down'
stands "Cmd+Z brings it back" cut-undone '- Cut3 me'

is_away() { tell 'get value of attribute "AXMinimized" of window 1'; }
keys 'keystroke "m" using command down'; sleep 2
if [ "$(is_away)" = true ]; then right "Cmd+M puts the window away"; else bad "Cmd+M doesn't put the window away: $(is_away)"; fi
tell 'set value of attribute "AXMinimized" of window 1 to false' > /dev/null; sleep 2

keys 'keystroke "t" using command down'; sleep 1; picture two-tabs
keys 'keystroke "w" using command down'; sleep 1; picture one-tab
if [ "$(tell 'count windows')" = 1 ]; then right "Cmd+W closes a tab, and the window stays"; else bad "Cmd+W has closed the window"; fi

osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1
osascript -e 'tell application "System Events" to keystroke "Last1 words"'
osascript -l JavaScript -e "ObjC.import('AppKit'); \$.NSRunningApplication.runningApplicationWithProcessIdentifier($pid).terminate" > /dev/null
has_ended "Quit as the Dock does it" dock-quit
if grep -q 'Last1 words$' "$today"; then right "what was typed just before is in the file"; else bad "what was typed just before is lost"; fi

begins
osascript -e 'tell application "System Events"' -e 'keystroke "Last2 words"' -e 'keystroke "q" using command down' -e 'end tell'
has_ended "Cmd+Q" quit
if grep -q 'Last2 words$' "$today"; then right "what was typed just before is in the file"; else bad "what was typed just before is lost"; fi

# ---- The second minute: what one does on the first evening. Nothing is open yet: he chooses a folder by the system's box
press() { osascript -l JavaScript "$here/on-screen-mac.js" "$pid" "$@" 2>&1; }
# NAME WHAT [cmd]: pressed where it stands
presses() { if said="$(press "$1" "${3:-press}")"; then sleep 1; else echo "WRONG: $2: $said"; wrong=$((wrong + 1)); picture "not-there"; fi; }
# in a box of the system: to this file or folder, by its path
goes_to() {
  sleep 2; keys 'keystroke "g" using {command down, shift down}'; sleep 1
  keys "keystroke \"$1\""; sleep 1; keys 'key code 36'; sleep 1; picture "$2"; keys 'key code 36'; sleep 2
}
second="$work/evening"; mkdir -p "$second/journals" "$second/pages" "$second/assets" "$work/home2"
fixtures="$here/../../fixtures/graphs"
cp "$fixtures/research/assets/Attention.pdf" "$second/assets/"; cp "$fixtures/notebook/assets/garden-plan.png" "$work/garden1.png"
today="$second/journals/$(date +%Y_%m_%d).md"
printf -- '- to [[Other1]]\n- ![Paper1](../assets/Attention.pdf)\n' > "$today"; printf -- '- there\n' > "$second/pages/Other1.md"

HOME="$work/home2" "$program" >> "$work/said.txt" 2>&1 &
pid=$!
for _ in $(seq 60); do [ "$(tell 'count windows')" = 1 ] && break; sleep 1; done
tell 'set frontmost to true' > /dev/null; picture choice
presses "Open an existing graph" "the button that opens a graph"
presses "Choose folder" "the button for the system's box"
goes_to "$second" system-box
presses "Open graph" "the button that says yes"
sleep 5; tell 'set position of window 1 to {40, 60}' > /dev/null; tell 'set size of window 1 to {960, 640}' > /dev/null; sleep 1
if press "Other1" > /dev/null; then right "the folder that was chosen in the system's box is open"; else bad "the chosen folder isn't open"; fi
picture evening
for _ in $(seq 20); do press "OK" > /dev/null && break; sleep 1; done # the word about the first copy lies over what comes next

presses "Other1" "Cmd and a press on a link" cmd; picture link-in-a-tab
presses "Paper1" "a press on a PDF"; sleep 4; picture pdf
# the window stands at 60, its title bar and the tabs end at 140
said="$(press "Width")"; if [[ "$said" =~ ^Width:\ [0-9.]+\ ([0-9]+) ]] && [ "${BASH_REMATCH[1]}" -gt 140 ]; then right "the PDF lies below its tab"; else bad "the PDF lies over its tab: $said"; fi
keys 'keystroke "w" using command down'; sleep 1; picture after-pdf
presses "Journals" "the way back to the journal"

osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1
keys 'keystroke "p" using {command down, shift down}'; keys 'keystroke "Insert a picture"'; sleep 1; picture palette; keys 'key code 36'
goes_to "$work/garden1.png" file-box
for _ in $(seq 20); do grep -q 'assets/garden1' "$today" && break; sleep 0.5; done; picture a-picture
if grep -q 'assets/garden1' "$today" && ls "$second/assets" | grep -q garden1; then right "a chosen picture is in the graph and in the block"; else bad "the chosen picture didn't come"; fi

osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1
keys 'keystroke "Row1"'; keys 'key code 36'; keys 'keystroke "Row2"'; keys 'key code 53'; keys 'key code 126 using shift down'
keys 'keystroke "c" using command down'; sleep 1; picture two-blocks
case "$(pbpaste)" in *Row1*Row2*) right "two blocks are copied" ;; *) bad "two blocks aren't copied. The clipboard: $(pbpaste)" ;; esac
keys 'key code 124'; keys 'key code 119'; osascript -l JavaScript "$here/click-mac.js" 540 660; sleep 1
keys 'keystroke "v" using command down'; for _ in $(seq 20); do [ "$(grep -c Row1 "$today")" = 2 ] && break; sleep 0.5; done; picture two-blocks-pasted
if [ "$(grep -c Row1 "$today")" = 2 ]; then right "and pasted"; else bad "two blocks aren't pasted"; fi
osascript -e "set the clipboard to (read (POSIX file \"$work/garden1.png\") as «class PNGf»)"
osascript -l JavaScript "$here/click-mac.js" 540 660; sleep 1; before="$(ls "$second/assets" | wc -l)"
keys 'keystroke "v" using command down'; for _ in $(seq 20); do [ "$(ls "$second/assets" | wc -l)" -gt "$before" ] && break; sleep 0.5; done; picture picture-pasted
if [ "$(ls "$second/assets" | wc -l)" -gt "$before" ]; then right "a picture on the clipboard is pasted"; else bad "a picture on the clipboard isn't pasted"; fi

# paper: as a file, by the system's box for saving; and by its box for printing, which has to stay until he has answered
keys 'keystroke "p" using command down'; sleep 1; presses "Save as PDF" "the button for a PDF"
goes_to "$work/home2" pdf-box
for _ in $(seq 30); do paper="$(ls "$work/home2/"*.pdf 2>/dev/null)"; [ -n "$paper" ] && break; sleep 1; done; picture pdf-saved
if [ -n "$paper" ] && [ "$(head -c 5 "$paper")" = "%PDF-" ]; then right "a page is saved as a PDF"; else bad "no PDF is written: $paper"; fi
sheets() { tell 'count sheets of window 1'; }
keys 'keystroke "p" using command down'; sleep 1; presses "Print" "the button for a printer"; sleep 5; picture print-box
if [ "$(sheets)" = 1 ]; then right "the system's box for printing stands on the window"; else bad "no box for printing: $(sheets)"; fi
keys 'key code 53'; sleep 2; picture print-box-left
if [ "$(sheets)" = 0 ] && ! press "Save as PDF" > /dev/null; then right "Escape closes it, and nothing is left of it"; else bad "Escape doesn't close it: $(sheets)"; fi
osascript -l JavaScript "$here/click-mac.js" 540 660; sleep 1; keys 'key code 36'; keys 'keystroke "Printed1"'
for _ in $(seq 20); do grep -q Printed1 "$today" && break; sleep 0.5; done
if grep -q Printed1 "$today"; then right "and he writes on"; else bad "after it nothing is written"; fi

# the PDF has the keyboard, is closed by it, and the page gets it back without a click
presses "Paper1" "a PDF once more"; sleep 4; presses "Attention is" "a press into the PDF"; picture pdf-has-keyboard
keys 'keystroke "w" using command down'; sleep 2; keys 'keystroke "After1"'
for _ in $(seq 20); do grep -q After1 "$today" && break; sleep 0.5; done; picture after-the-pdf
if grep -q After1 "$today"; then right "after a PDF the keyboard is the page's again"; else bad "after a PDF nothing is written without a click"; fi

# the processes of the pages die, as the system does it to them when memory is short
pkill -9 -f com.apple.WebKit.WebContent; sleep 6; picture page-died
osascript -l JavaScript "$here/click-mac.js" 540 660; sleep 1; keys 'key code 36'; keys 'keystroke "Alive1"'
for _ in $(seq 20); do grep -q Alive1 "$today" && break; sleep 0.5; done; picture page-again
if grep -q Alive1 "$today"; then right "a page whose process has died comes back"; else bad "a page whose process has died doesn't come back"; fi

is_full() { tell 'get value of attribute "AXFullScreen" of window 1'; }
keys 'keystroke "f" using {command down, control down}'; sleep 3; picture full-screen
if [ "$(is_full)" = true ]; then right "Ctrl+Cmd+F fills the screen"; else bad "it doesn't fill the screen: $(is_full)"; fi
keys 'keystroke "f" using {command down, control down}'; sleep 3; picture no-full-screen
if [ "$(is_full)" = false ]; then right "and gives it back"; else bad "it still fills the screen: $(is_full)"; fi

dark() { osascript -e "tell application \"System Events\" to tell appearance preferences to set dark mode to $1" 2>&1; sleep 3; }
dark true; picture dark; dark false; picture light

# the screen alone: a machine of somebody else's would not wake from real sleep
pmset displaysleepnow; sleep 5; caffeinate -u -t 3; sleep 2
osascript -l JavaScript "$here/click-mac.js" 540 620; sleep 1; keys 'keystroke "Awake1"'
for _ in $(seq 20); do grep -q 'Awake1' "$today" && break; sleep 0.5; done; picture awake
if grep -q 'Awake1' "$today"; then right "after the screen has slept one can write on"; else bad "after the screen has slept nothing is written"; fi
keys 'keystroke "q" using command down'; has_ended "Cmd+Q on the first evening" quit-evening

# the key for a capture, while another program is in front
echo '{"CaptureKey": "Ctrl+Alt+N"}' >> "$work/home2/Library/Application Support/net.tine.next/settings.jsonl"
HOME="$work/home2" "$program" >> "$work/said.txt" 2>&1 &
pid=$!
for _ in $(seq 60); do [ "$(tell 'count windows')" = 1 ] && break; sleep 1; done
sleep 5; osascript -e 'tell application "Finder" to activate' > /dev/null; sleep 1
keys 'key code 45 using {control down, option down}'; sleep 5; picture capture
if [ "$(tell 'count windows')" = 2 ]; then right "the key for a capture opens its box from any program"; else bad "no box for a capture: $(tell 'name of every window')"; fi
keys 'keystroke "Captured1"'; keys 'key code 53'; sleep 1
# a Tine of another home wants the same key
first=$pid; ours="Library/Application Support/net.tine.next"; mkdir -p "$work/home4/$ours" "$work/t"; echo '{"CaptureKey": "Ctrl+Alt+N"}' > "$work/home4/$ours/settings.jsonl"
TMPDIR="$work/t" HOME="$work/home4" "$program" -g "$work/graph" >> "$work/said.txt" 2>&1 &
pid=$!
for _ in $(seq 60); do [ "$(tell 'count windows')" = 1 ] && break; sleep 1; done
sleep 5; tell 'set frontmost to true' > /dev/null; keys 'keystroke "," using command down'; sleep 2; keys 'keystroke "capture"'; sleep 2; picture key-is-taken
if press "has this key already" > /dev/null; then right "a key that another program holds is told"; else bad "nothing is said of a key that another program holds"; fi
kill "$pid"; pid=$first
tell 'set frontmost to true' > /dev/null; keys 'keystroke "q" using command down'; has_ended "Cmd+Q after a capture" quit-capture

# a user whose system speaks Chinese
mkdir -p "$work/home3"; defaults write "$(basename "$program")" AppleLanguages -array zh-Hans-CN
HOME="$work/home3" "$program" >> "$work/said.txt" 2>&1 &
pid=$!
if press "打开已有图谱" > /dev/null; then right "the program speaks the system's language"; else bad "the program doesn't speak Chinese"; fi
picture chinese; defaults delete "$(basename "$program")" AppleLanguages
tell 'set frontmost to true' > /dev/null; keys 'keystroke "q" using command down'; has_ended "Cmd+Q in Chinese" quit-chinese

echo "what the program said:"; cat "$work/said.txt"
exit "$wrong"
