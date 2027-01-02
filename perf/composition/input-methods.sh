#!/bin/bash
# input-methods.sh COMMAND...: runs COMMAND with real input methods (ibus with anthy, fcitx5 with anthy) on an X screen of its own.
# The packages are Debian's, unpacked under scratch/ime/ (nothing is installed); a private mount namespace puts their data where they look for it.
set -e
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MAIN="$(dirname "$(git -C "$HERE" rev-parse --path-format=absolute --git-common-dir)")"
D="$MAIN/scratch/ime"; R="$D/root"
o=(-o Dir::Etc::sourcelist="$D/apt/sources.list" -o Dir::Etc::sourceparts=- -o Dir::State::lists="$D/apt/state/lists" -o Dir::Cache="$D/apt/cache" -o Debug::NoLocking=1)
unpack() { # FOLDER PACKAGE...: with what they need and is not on this computer
  local to="$D/$1"; shift
  mkdir -p "$D"/apt/{state/lists/partial,cache/archives/partial} "$to" "$R"
  echo "deb [signed-by=/usr/share/keyrings/debian-archive-keyring.gpg] https://deb.debian.org/debian bookworm main" > "$D/apt/sources.list"
  apt-get "${o[@]}" update >&2 || true
  (cd "$to"; apt-get "${o[@]}" install -s --no-install-recommends "$@" | awk '/^Inst/{print $2}' | xargs apt-get "${o[@]}" download >&2)
  for d in "$to"/*.deb; do dpkg-deb -x "$d" "$R"; done
}
[ -e "$R/usr/bin/ibus-daemon" ] || unpack debs ibus ibus-gtk3 ibus-anthy fcitx5 fcitx5-frontend-gtk3 fcitx5-anthy
[ -e "$R/usr/bin/strace" ] || unpack debs-strace strace # for tests/app/thread/test_apart.py
if [ -z "$IN_NS" ]; then exec env IN_NS=1 setsid -w unshare -Urm "${BASH_SOURCE[0]}" "$@"; fi
L=/usr/lib/x86_64-linux-gnu
export LD_LIBRARY_PATH="$R$L:$LD_LIBRARY_PATH" GI_TYPELIB_PATH="$R$L/girepository-1.0:$R/usr/lib/girepository-1.0" PYTHONPATH="$R/usr/lib/python3/dist-packages"
# /usr/share and /etc: a new folder of links to the old entries and the packages' own
layer() { mkdir -p "/mnt/$2"; mount --rbind "$1" "/mnt/$2"; mkdir -p "/mnt/new-$2"; ln -s "/mnt/$2"/* "/mnt/new-$2/"; for p in "$R$1"/*; do n="/mnt/new-$2/$(basename "$p")"; [ -e "$n" ] || ln -s "$p" "$n"; done; mount --bind "/mnt/new-$2" "$1"; }
mount -t tmpfs t /mnt
layer /usr/share share; layer /etc etc
mount --bind "$R/usr/libexec" /usr/libexec
mkdir -p "$D/runs"; W="$(mktemp -d -p "$D/runs" XXXX)"; mkdir -p "$W"/{run,home,comp}; chmod 700 "$W/run"
export HOME="$W/home" XDG_RUNTIME_DIR="$W/run" XDG_CONFIG_HOME="$W/home/.config" XDG_CACHE_HOME="$W/home/.cache" XDG_DATA_HOME="$W/home/.local" LANG=C.UTF-8 LC_ALL=C.UTF-8 NO_AT_BRIDGE=1 PATH="$R/usr/bin:/usr/bin:/bin:$PATH"
"$L/libgtk-3-0/gtk-query-immodules-3.0" "$R$L"/gtk-3.0/3.0.0/immodules/*.so "$L"/gtk-3.0/3.0.0/immodules/*.so > "$W/immodules"
export GTK_IM_MODULE_FILE="$W/immodules" FCITX_ADDON_DIRS="$R$L/fcitx5" WORK="$W" IME_ROOT="$R" GSETTINGS_BACKEND=memory GSETTINGS_SCHEMA_DIR="$W/schemas"
mkdir -p "$W/schemas" "$HOME/.anthy" "$XDG_CONFIG_HOME/anthy"; cp "$R"/usr/share/glib-2.0/schemas/*.xml "$W/schemas/"; python3 -Ic 'import re,sys; p=sys.argv[1]; s=open(p).read(); open(p,"w").write(re.sub(r"(<key name=\"input-mode\" type=\"i\">\s*<default>)3", r"\g<1>0", s))' "$W/schemas/org.freedesktop.ibus.engine.anthy.gschema.xml" # start with hiragana, not latin
glib-compile-schemas "$W/schemas"
/usr/bin/dbus-daemon --session --nofork --print-address=3 3> "$W/bus" & while [ ! -s "$W/bus" ]; do sleep .05; done; export DBUS_SESSION_BUS_ADDRESS="$(cat "$W/bus")"
# root here is only pretended (unshare above); without these two rights a read-only folder is read-only again, as for a user
set +e; setpriv --bounding-set -dac_override,-dac_read_search "$@"; s=$?
for p in $(pgrep -s $$); do [ $p = $$ ] || kill -9 $p 2>/dev/null; done # this session is ours alone (setsid above)
exit $s # the folder of the run stays under scratch/ime/runs
