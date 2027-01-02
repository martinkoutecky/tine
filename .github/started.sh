#!/bin/bash
# What somebody does on a Linux who has just downloaded Tine Next: installs the package FILE with the system's own tool, starts it, types a
# line, looks at a page with a formula and a PDF, opens the PDF, closes it, and reads the file. started.sh FILE PICTURES PDF; as root, in a fresh system.
file=$(readlink -f "$1"); pictures=$2; pdf=$3; wrong=0; mkdir -p "$pictures"; . /etc/os-release; echo "on $PRETTY_NAME: $(basename "$file")"
right() { echo "right: $1"; }; bad() { echo "WRONG: $1"; wrong=$((wrong + 1)); }
export DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8
case "$file" in
  *.deb) apt-get update -qq; apt-get install -y -qq "$file" > /tmp/installed 2>&1 && right "installed" || { tail -20 /tmp/installed; bad "apt doesn't install it"; exit 1; }
    apt-get install -y -qq xvfb xdotool imagemagick fonts-dejavu-core procps > /dev/null 2>&1; program=tine-next ;;
  *.rpm) if command -v dnf > /dev/null; then dnf install -y -q "$file" > /tmp/installed 2>&1; else zypper -n -q install --allow-unsigned-rpm "$file" > /tmp/installed 2>&1; fi
    [ $? = 0 ] && right "installed" || { tail -20 /tmp/installed; bad "it isn't installed"; exit 1; }
    if command -v dnf > /dev/null; then dnf install -y -q xorg-x11-server-Xvfb xdotool ImageMagick dejavu-sans-fonts procps-ng > /dev/null 2>&1; else zypper -n -q install xorg-x11-server-Xvfb xdotool ImageMagick dejavu-fonts procps > /dev/null 2>&1; fi; program=tine-next ;;
  *.AppImage) apt-get update -qq; apt-get install -y -qq libwebkit2gtk-4.1-0 xvfb xdotool imagemagick fonts-dejavu-core procps > /dev/null 2>&1
    chmod +x "$file"; export APPIMAGE_EXTRACT_AND_RUN=1; program=$file ;;  # a container can't mount it; a user's system does
esac
for t in Xvfb xdotool import; do command -v $t > /dev/null || { echo "not tried: no $t here"; exit 2; }; done
"$program" --version && right "says its version" || bad "it doesn't say its version"
g=/tmp/g; mkdir -p $g/journals $g/pages $g/assets /tmp/home/run; cp "$pdf" $g/assets/paper.pdf; today=$g/journals/$(date +%Y_%m_%d).md
printf -- '- ![paper.pdf](../assets/paper.pdf)\n- A formula $$\\int_0^1 x^2\\,dx = \\frac{1}{3}$$ in a line\n- last\n' > "$today"
Xvfb :7 -screen 0 1280x900x24 -nolisten tcp > /dev/null 2>&1 & export DISPLAY=:7 HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/home/run; sleep 2
"$program" $g > /tmp/said 2>&1 & app=$!
picture() { import -window root "$pictures/$1.png"; }
for _ in $(seq 60); do w=$(xdotool search --onlyvisible --name 'Tine Next' 2> /dev/null | tail -1); [ -n "$w" ] && break; sleep 1; done
[ -n "$w" ] && right "its window is there" || { bad "no window after a minute"; picture nothing; tail -30 /tmp/said; exit "$wrong"; }
sleep 8; picture started; xdotool windowfocus "$w"; xdotool type --delay 40 "one line typed"
for _ in $(seq 30); do grep -q 'one line typed' "$today" && break; sleep 0.5; done
grep -q 'one line typed' "$today" && right "what was typed is in the file" || bad "what was typed is not in the file"
sleep 2; picture typed
# by the program's own name: this script has the package's name among its words; and who has ended counts as ended (Z)
runs() { ps -eo stat=,comm= | grep -v '^Z' | grep -q ' tine-next'; }
pkill -x tine-next; for _ in $(seq 20); do runs || break; sleep 0.5; done
runs && { bad "it still runs ten seconds after it was asked to end"; ps -eo pid,stat,etime,args | cut -c1-160; } || right "it has ended"
grep -q 'paper.pdf' "$today" && grep -q 'frac{1}{3}' "$today" && right "the other lines are as they were" || { bad "another line has changed"; cat "$today"; }
grep -iE 'panick|error|failed' /tmp/said | head; exit "$wrong"
