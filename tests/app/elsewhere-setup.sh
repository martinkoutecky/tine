# Sourced on the second computer (tests/app/elsewhere, bin/beside): its container has neither pytest nor openbox.
if ! python3 -c "import pytest, fitz" 2>/dev/null; then  # the container has neither these nor pip; all go into its own home
  curl -fsSL https://bootstrap.pypa.io/get-pip.py -o "$HOME/get-pip.py"
  python3 "$HOME/get-pip.py" -q --user --break-system-packages
  python3 -m pip install -q --user --break-system-packages -r tests/app/requirements.txt
fi
if ! command -v openbox >/dev/null || ! command -v strace >/dev/null; then  # Debian packages, unpacked into the same home, nothing installed
  ob="$HOME/openbox"; export PATH="$ob/bin:$PATH"
  if [ ! -x "$ob/root/usr/bin/openbox" ] || [ ! -x "$ob/root/usr/bin/strace" ]; then
    mkdir -p "$ob"/{root,debs,lists/partial,cache/archives/partial}; cd "$ob/debs"
    o=(-o Dir::State::lists="$ob/lists" -o Dir::Cache="$ob/cache" -o Debug::NoLocking=1 -o APT::Sandbox::User=root)
    apt-get "${o[@]}" -qq update
    apt-get "${o[@]}" install -s --no-install-recommends openbox strace | sed -n "s/^Inst \([^ ]*\).*/\1/p" | xargs apt-get "${o[@]}" -qq download
    for d in ./*.deb; do dpkg-deb -x "$d" "$ob/root"; done
    cd - >/dev/null
  fi
  mkdir -p "$ob/bin"  # its libraries and themes, also when the driver starts it with an environment of its own
  printf "#!/bin/sh\nLD_LIBRARY_PATH=%s XDG_DATA_DIRS=%s:/usr/share exec %s \"\$@\"\n" "$ob/root/usr/lib/x86_64-linux-gnu" "$ob/root/usr/share" "$ob/root/usr/bin/openbox" > "$ob/bin/openbox"
  chmod +x "$ob/bin/openbox"
  ln -sf "$ob/root/usr/bin/strace" "$ob/bin/strace"  # for test_apart
fi
