"""A screen of its own under Wayland: Plasma's compositor (kwin_wayland of Debian 13, tests/app/webkit WITH=plasma), which draws into an
Xvfb, so that there are pictures. The same hands and eyes as x11.py. Keys and mouse go in where KWin takes them from a real device, as
the numbers of keys: what they mean is said by the layout that KWin has. README.md, "On Wayland"."""
import functools, os, pathlib, select, socket, struct, subprocess, tempfile, threading, time
import xml.etree.ElementTree as xml

import x11

WEBKIT = pathlib.Path(__file__).resolve().parent / "webkit"
SPEAKS = ("plasma-wayland-protocols/fake-input", "plasma-wayland-protocols/plasma-window-management", "wayland/wayland",
          "wayland-protocols/stable/xdg-shell/xdg-shell", "wayland-protocols/staging/ext-data-control/ext-data-control-v1",
          "wayland-protocols/staging/xdg-activation/xdg-activation-v1", "plasma-wayland-protocols/kde-output-device-v2",
          "plasma-wayland-protocols/kde-output-management-v2")


@functools.cache
def _system():
    """the folder of the unpacked Debian 13 that has Plasma in it"""
    env = dict(os.environ, WITH="plasma")
    subprocess.run([WEBKIT, "make"], env=env, check=True)
    return pathlib.Path(subprocess.run([WEBKIT, "where"], env=env, stdout=subprocess.PIPE, text=True, check=True).stdout.strip())


@functools.cache
def _spoken():
    """{interface: (requests, events)}, each a list of (name, kinds of its arguments, interface of what it makes)"""
    all = {}
    for name in SPEAKS:
        for i in xml.parse(_system() / f"usr/share/{name}.xml").getroot().iter("interface"):
            of = lambda tag: [(m.get("name"), [a.get("type") for a in m.iter("arg")], next((a.get("interface") for a in m.iter("arg") if a.get("type") == "new_id"), None))
                              for m in i.iter(tag)]
            all[i.get("name")] = of("request"), of("event")
    for name in [n for n in all if n.startswith("ext_data_control_")]:  # the older name of the same
        new = lambda ms: [(m, kinds, made and made.replace("ext_", "zwlr_")) for m, kinds, made in ms]
        all[name.replace("ext_", "zwlr_")] = tuple(map(new, all[name]))
    return all


class Thing:
    """something that the compositor and we both have a number for; `on` has what is done when it says something"""

    def __init__(self, link, kind, number):
        self.link, self.kind, self.number, self.on = link, kind, number, {}
        self.says, self.hears = _spoken()[kind]

    def __getattr__(self, name):
        if name.startswith("__") or name not in [m[0] for m in self.says]:
            raise AttributeError(name)
        return functools.partial(self.link.send, self, [m[0] for m in self.says].index(name))


class Link:
    """one connection to the compositor. What it says is heard in a thread of its own."""

    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(str(path))
        self.lock, self.things, self.next, self.globals, self.fault, self.fds = threading.RLock(), {}, 1, {}, None, []
        self.display = self._new("wl_display")
        self.display.on["error"] = lambda thing, code, why: setattr(self, "fault", f"{thing and thing.kind}: {why}")
        self.display.on["delete_id"] = lambda number: self.things.pop(number, None)
        self.registry = self.display.get_registry()  # nobody hears yet
        self.registry.on["global"] = lambda number, kind, version: self.globals.__setitem__(kind, (number, version))
        threading.Thread(target=self._hear, daemon=True).start()
        self.sync()

    def _new(self, kind):
        thing = Thing(self, kind, self.next)
        self.things[self.next] = thing
        self.next += 1
        return thing

    def send(self, thing, op, *args):
        _, kinds, made = thing.says[op]
        with self.lock:
            out, fds, new, args = b"", [], None, list(args)
            for kind in kinds:
                if kind == "new_id":
                    if made is None:  # bind: its name and version go before it
                        made, version = args.pop(0), args.pop(0)
                        out += _text(made) + struct.pack("<I", version)
                    new = self._new(made)
                    out += struct.pack("<I", new.number)
                    continue
                v = args.pop(0)
                if kind == "string":
                    out += _text(v)
                elif kind == "fd":
                    fds.append(v)
                elif kind == "fixed":
                    out += struct.pack("<i", round(v * 256))
                elif kind == "object":
                    out += struct.pack("<I", v.number if v else 0)
                else:
                    out += struct.pack("<I", int(v) & 0xFFFFFFFF)
            data = struct.pack("<II", thing.number, (len(out) + 8) << 16 | op) + out
            if fds:
                socket.send_fds(self.socket, [data], fds)
            else:
                self.socket.sendall(data)
            return new

    def bind(self, kind, version=99):
        number, has = self.globals[kind]
        return self.registry.bind(number, kind, min(version, has))

    def sync(self, limit=30):
        """all that was said before has been heard by both"""
        heard = threading.Event()
        with self.lock:  # nothing is heard before somebody listens
            self.display.sync().on["done"] = lambda _: heard.set()
        if not heard.wait(limit) or self.fault:
            raise RuntimeError(f"the compositor: {self.fault or 'does not answer'}")

    def _hear(self):
        rest = b""
        try:
            while True:
                got, fds, _, _ = socket.recv_fds(self.socket, 1 << 16, 32)
                if not got:
                    return
                self.fds += fds
                rest += got
                while len(rest) >= 8 and len(rest) >= (size := struct.unpack("<I", rest[4:8])[0] >> 16):
                    number, op = struct.unpack("<IH", rest[:6])
                    with self.lock:
                        self._heard(self.things.get(number), op, rest[8:size])
                    rest = rest[size:]
        except OSError:
            return

    def _heard(self, thing, op, body):
        if not thing:
            return
        name, kinds, made = thing.hears[op]
        args, at = [], 0
        for kind in kinds:
            if kind == "fd":
                args.append(self.fds.pop(0))
                continue
            (v,) = struct.unpack_from("<i" if kind in ("int", "fixed") else "<I", body, at)
            at += 4
            if kind in ("string", "array"):
                data, at = body[at:at + v], at + (v + 3) // 4 * 4
                v = data[:-1].decode("utf-8", "replace") if kind == "string" else data
            elif kind == "fixed":
                v /= 256
            elif kind == "object":
                v = self.things.get(v)
            elif kind == "new_id":
                new = self.things[v] = Thing(self, made, v)
                v = new
            args.append(v)
        if does := thing.on.get(name):
            does(*args)
        else:
            for kind, v in zip(kinds, args):
                if kind == "fd":
                    os.close(v)

    def close(self):
        try:
            self.socket.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self.socket.close()


def _text(s):
    b = s.encode() + b"\0"
    return struct.pack("<I", len(b)) + b + b"\0" * (-len(b) % 4)


PLAIN = ("text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT")


class _Clipboard:
    """holds what is copied (or selected, for the middle button) and hands it out, as the clipboard of the desktop does"""

    def __init__(self, path, selection, contents):
        self.link = Link(path)
        self.contents = dict(contents)
        if "text/plain" in contents:
            self.contents.update({k: contents["text/plain"] for k in PLAIN})
        manager = _data_control(self.link)
        self.source = manager.create_data_source()
        self.source.on["send"] = lambda kind, fd: threading.Thread(target=self._gives, args=(kind, fd), daemon=True).start()
        for kind in self.contents:
            self.source.offer(kind)
        device = manager.get_data_device(self.link.bind("wl_seat", 5))
        (device.set_primary_selection if selection == "PRIMARY" else device.set_selection)(self.source)
        self.link.sync()

    def _gives(self, kind, fd):
        with open(fd, "wb") as f:
            try:
                f.write(self.contents[kind])
            except BrokenPipeError:
                pass

    def close(self):
        self.link.close()


def _data_control(link):
    return link.bind(next(k for k in ("ext_data_control_manager_v1", "zwlr_data_control_manager_v1") if k in link.globals))


class _Other:
    """a small window of another program, from which something is dragged or started"""

    def __init__(self, path, contents):
        self.link, self.contents, self.serial, self.heard = Link(path), contents, None, {}
        link, heard = self.link, self.heard
        with link.lock:
            shell = link.bind("xdg_wm_base", 1)
            shell.on["ping"] = shell.pong
            self.surface = link.bind("wl_compositor", 4).create_surface()
            own = shell.get_xdg_surface(self.surface)
            own.on["configure"] = lambda serial: (own.ack_configure(serial), self._draws())
            top = own.get_toplevel()
            top.set_title("another program")
            self.seat = seat = link.bind("wl_seat", 5)
            seat.get_pointer().on["button"] = lambda serial, *_: setattr(self, "serial", serial)
            manager = link.bind("wl_data_device_manager", 3)
            self.device, self.source = manager.get_data_device(seat), manager.create_data_source()
            self.source.on.update(target=lambda kind: heard.update(target=kind), action=lambda which: heard.update(action=which), cancelled=lambda: heard.update(end=False),
                                  dnd_finished=lambda: heard.update(end=True), send=lambda kind, fd: threading.Thread(target=self._gives, args=(kind, fd), daemon=True).start())
            for kind in contents:
                self.source.offer(kind)
            self.source.set_actions(1)  # to copy
            self.surface.commit()
        link.sync()

    SIZE = 60, 40

    def _draws(self):
        w, h = self.SIZE
        with tempfile.TemporaryFile() as f:
            f.write(b"\x40\x80\xc0\xff" * (w * h))
            f.flush()
            self.surface.attach(self.link.bind("wl_shm", 1).create_pool(f.fileno(), 4 * w * h).create_buffer(0, w, h, 4 * w, 1), 0, 0)
            self.surface.damage(0, 0, w, h)
            self.surface.commit()

    _gives = _Clipboard._gives

    def token(self):
        """what a program hands to one that it starts, so that it may come to the front (XDG_ACTIVATION_TOKEN)"""
        said = []
        with self.link.lock:
            asked = self.link.bind("xdg_activation_v1").get_activation_token()
            asked.on["done"] = said.append
            asked.set_serial(self.serial, self.seat)
            asked.set_surface(self.surface)
            asked.commit()
        self.link.sync()
        return said[0]

    def begins(self):
        self.device.start_drag(self.source, self.surface, None, self.serial)
        self.link.sync()


class _Window:
    def __init__(self, thing, uuid):
        self.uuid = uuid
        self.thing, self.title, self.pid, self.flags, self.box, self.is_there = thing, "", None, 0, (0, 0, 0, 0), False
        on = thing.on
        on["title_changed"] = lambda title: setattr(self, "title", title)
        on["pid_changed"] = lambda pid: setattr(self, "pid", pid)
        on["state_changed"] = lambda flags: setattr(self, "flags", flags)
        on["client_geometry"] = lambda *box: setattr(self, "box", box)
        on["initial_state"] = lambda: setattr(self, "is_there", True)
        on["unmapped"] = lambda: setattr(self, "is_there", None)


class Screen(x11.Screen):
    def __init__(self, folder, env, width=1280, height=900, scale=1.0, layout=None, input_method=None, flags=()):
        """width, height: in the pixels of the picture. input_method: of fcitx5 ("unikey", "hangul", "keyboard-cz"), which KWin starts as Plasma's settings would have it"""
        self.folder, self.scale = pathlib.Path(folder), scale
        self.server, self.display_name = x11._xvfb(env, folder, width, height)
        self.x = x11.Display(self.display_name)
        # a key that KWin has a name for; GTK hears nothing of key 255
        self.spare = [c for c in sorted(_named(), reverse=True) if c < 255 and not any(x11.L.XkbKeycodeToKeysym(self.x.d, c, 0, i) for i in range(4))]
        self.mapped, self.clipboards, self.last_click, self.keymaps, self.layouts = {}, {}, (0.0, -100, -100, 1), 0, 0
        (config := self.folder / "config").mkdir()
        # KWin tiles windows by these and keeps them; a user of ours has them for Tine
        (config / "kglobalshortcutsrc").write_text("[kwin]\nWindow Quick Tile Top=none,Meta+Up,Top\nWindow Quick Tile Bottom=none,Meta+Down,Bottom\n")
        (config / "kwinrc").write_text("[Plugins]\nscreenedgeEnabled=false\nzoomEnabled=false\n[Xwayland]\nScale=1\n"
                                     + ("[Wayland]\nInputMethod=/usr/share/applications/fcitx5-wayland-launcher.desktop\n" if input_method else ""))
        if input_method:
            (config / "fcitx5").mkdir()
            (config / "fcitx5/profile").write_text(f"[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM={input_method}\n"
                                                   + "".join(f"[Groups/0/Items/{n}]\nName={name}\nLayout=\n" for n, name in enumerate(dict.fromkeys(["keyboard-us", input_method])))
                                                   + "[GroupOrder]\n0=Default\n")
        (config / "kdeglobals").write_text("[KDE]\nAnimationDurationFactor=0\n")
        (self.folder / "services").mkdir()
        (self.folder / "services/org.fcitx.Fcitx5.service").write_text(f"[D-BUS Service]\nName=org.fcitx.Fcitx5\nExec=/bin/sh -c \"exec {WEBKIT} in /usr/bin/fcitx5 > {self.folder}/fcitx.log 2>&1\"\n")
        (self.folder / "bus.conf").write_text(
            f'<busconfig><type>session</type><listen>unix:path={self.folder}/bus</listen><servicedir>{self.folder}/services</servicedir><auth>EXTERNAL</auth>'
            '<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>')
        self.env_of_kwin = {**{k: v for k, v in env.items() if k not in ("DISPLAY", "LD_LIBRARY_PATH")}, "XDG_CONFIG_HOME": str(config), "WITH": "plasma",
                            "DBUS_SESSION_BUS_ADDRESS": f"unix:path={self.folder}/bus", "KWIN_WAYLAND_NO_PERMISSION_CHECKS": "1", "KWIN_COMPOSE": "Q"}
        self._meaning(layout)
        self.bus = subprocess.Popen(["/usr/bin/dbus-daemon", "--nofork", "--print-address=1", f"--config-file={self.folder}/bus.conf"],
                                    env=self.env_of_kwin, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.bus.stdout.readline()
        self.name = f"wayland-{self.folder.name}"
        self.path = pathlib.Path(env["XDG_RUNTIME_DIR"]) / self.name
        _system()
        command = [WEBKIT, "in", "kwin_wayland", "--x11-display", self.display_name, "--width", str(width), "--height", str(height),
                   "--no-lockscreen", "--socket", self.name, *flags]
        self.wm_log = self.folder / "kwin.log"
        with open(self.wm_log, "wb") as log:
            self.wm = subprocess.Popen(list(map(str, command)), env=self.env_of_kwin, stdin=subprocess.DEVNULL, stdout=log, stderr=log)
        end = time.monotonic() + 30
        while True:
            try:
                self.link = Link(self.path)
                break
            except OSError:
                if time.monotonic() > end or self.wm.poll() is not None:
                    raise RuntimeError(f"kwin did not start: {(self.folder / 'kwin.log').read_text()[-2000:]}") from None
                time.sleep(0.02)
        self.env = {"WAYLAND_DISPLAY": self.name, "GDK_BACKEND": "wayland", "XDG_SESSION_TYPE": "wayland", "XDG_CURRENT_DESKTOP": "KDE"}
        self._windows, self.order = {}, []
        self.hand = self.link.bind("org_kde_kwin_fake_input")
        self.hand.authenticate("tests/app", "a test")
        with self.link.lock:
            self.link.bind("wl_seat", 5).get_keyboard().on["keymap"] = self._told
            self.manager = self.link.bind("org_kde_plasma_window_management")
            self.manager.on["window_with_uuid"] = lambda number, uuid: self._windows.setdefault(number, _Window(self.manager.get_window_by_uuid(uuid), uuid))
        self.link.sync()
        self._wait(lambda: self.keymaps, "a keyboard")
        if scale != 1:
            self._scales()
        if input_method:
            self._wait(lambda: self._fcitx("--check") is not None, "fcitx5")

    def _wait(self, condition, what, limit=20):
        end = time.monotonic() + limit
        while not condition():
            if time.monotonic() > end or self.wm.poll() is not None:
                raise RuntimeError(f"kwin: {what} does not come: {(self.folder / 'kwin.log').read_text(errors='replace')[-1000:]}")
            time.sleep(0.002)

    def _scales(self):
        """as the settings of Plasma do it; the switch --scale does nothing for a KWin in a window"""
        said = []
        with self.link.lock:
            screen = self.link.bind("kde_output_device_v2")
            screen.on["scale"] = said.append
            new = self.link.bind("kde_output_management_v2").create_configuration()
            new.on["failed"] = lambda: said.append("failed")
            new.scale(screen, self.scale)
            new.apply()
        self._wait(lambda: self.scale in said or "failed" in said, "the scale")
        if "failed" in said:
            raise RuntimeError("kwin: the scale is refused")

    def _told(self, form, fd, size):
        self.keymap = os.pread(fd, size, 0).decode(errors="replace")
        os.close(fd)
        self.keymaps += 1

    def close(self):
        for c in self.clipboards.values():
            c.close()
        self.link.close()
        self.x.close()
        for p in (self.wm, self.bus, self.server):
            p.terminate()
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()
        self.bus.stdout.close()

    # ---- keys
    def _meaning(self, layout):
        """writes what KWin reads; layout: ("cz", "qwerty"). None: the English one, with the unusual characters of `mapped` on keys that mean nothing"""
        self.real = layout
        self.layouts += 1
        name, variant = layout or (f"apptest{self.layouts}", "")
        if not layout:
            symbols = self.folder / "config/xkb/symbols"
            symbols.mkdir(parents=True, exist_ok=True)
            keys = "".join(f"key <{_named()[c]}> {{ [ 0x{s:x}, 0x{s:x} ] }};\n" for s, c in self.mapped.items())
            (symbols / name).write_text(f'default xkb_symbols "basic" {{ include "us"\n{keys}}};\n')
        (self.folder / "config/kxkbrc").write_text(f"[Layout]\nUse=true\nLayoutList={name}\nVariantList={variant}\nLayoutLoopCount=-1\n")

    def layout(self, name, variant=""):
        """as the settings of Plasma do: from now on the keys mean this. Press them by `key`."""
        self._reload((name, variant) if name else None)

    def _reload(self, layout):
        before = self.keymaps
        self._meaning(layout)
        self._bus("signal", "/Layouts", "org.kde.keyboard.reloadConfig")
        self._wait(lambda: self.keymaps > before, "the layout")

    def _bus(self, kind, path, what, *args, to=()):
        return subprocess.run(["dbus-send", "--session", f"--type={kind}", *to, path, what, *args], env=self.env_of_kwin, check=True, stdout=subprocess.PIPE, text=True).stdout

    def _fcitx(self, *args):
        done = subprocess.run([WEBKIT, "in", "fcitx5-remote", *args], env=self.env_of_kwin, capture_output=True, text=True)
        return done.stdout.strip() if not done.returncode else None

    def engine(self, name):
        """of fcitx5, from now on; for whom the keyboard has now"""
        self._wait(lambda: (self._fcitx("-o"), self._fcitx("-s", name), self._fcitx("-n"))[-1] == name, f"the input method {name}")

    def _code(self, name):
        before = len(self.mapped)
        found = super()._code(name)
        if len(self.mapped) > before:
            self._reload(None)
        return found

    def _key(self, code, down):
        self.hand.keyboard_key(code - 8, down)  # X counts from 8

    def key(self, number, *held):
        super().key(number, *held)
        self.link.sync()

    def press(self, combo):
        super().press(combo)
        self.link.sync()

    def hold(self, name, down):
        super().hold(name, down)
        self.link.sync()

    # ---- mouse
    def move(self, x, y):
        self.hand.pointer_motion_absolute(round(x), round(y))
        self.link.sync()

    def button(self, down, button=1):
        if button in (4, 5):  # as far as a notch goes on X
            return self.smooth(0, 10 if button == 5 else -10) if down else None
        self.hand.button({1: 0x110, 2: 0x112, 3: 0x111, 8: 0x113, 9: 0x114}[button], int(down))
        self.link.sync()

    def pressed(self, contents=()):
        """a small window of another program, in the corner; its button is held down"""
        other = _Other(self.path, contents)
        found = lambda: next((n for n, w in self._now().items() if w.title == "another program" and w.box[2]), None)
        self._wait(found, "the other program")
        (_, _, width, height), (w, h) = self.geometry(self.x.root), other.SIZE
        corner = round(width / self.scale) - w - 30, round(height / self.scale) - h - 50
        self.place(found(), *corner, w, h)
        self._wait(lambda: abs(self.geometry(found())[0] - corner[0]) < 9, "its place")
        x, y, *_ = self.geometry(found())
        self.move(x + w / 2, y + h / 2)
        self.button(True)
        self._wait(lambda: other.serial, "the press")
        return other

    def drop(self, x, y, contents):
        """another program drags this here and lets it go; contents as for set_clipboard. True: it was taken"""
        other = self.pressed({k: v.encode() if isinstance(v, str) else bytes(v) for k, v in contents.items()})
        try:
            other.begins()
            begun, turn, taken = time.monotonic(), 0, lambda: other.heard.get("target") and other.heard.get("action")
            while time.monotonic() < begun + (0.5 if taken() else 10):  # as long as a hand needs; the page is asked meanwhile, GTK says yes before it
                self.move(x + turn, y)
                other.link.sync()
                turn = 1 - turn
                time.sleep(0.02)
            self.button(False)
            self._wait(lambda: "end" in other.heard, "the end of the drag")
            return other.heard["end"]
        finally:
            other.link.close()

    def notch(self, axis, way):
        """as far as a notch of a mouse goes in Plasma; KWin in a window of X makes eighty times as much of the buttons 4 and 5"""
        self.smooth(axis, 15 * way)

    def smooth(self, axis, way):
        """two fingers on a touch pad: so many pixels"""
        self.hand.axis(axis, way)
        self.link.sync()

    # ---- clipboard
    def set_clipboard(self, contents, selection="CLIPBOARD"):
        data = {k: v.encode() if isinstance(v, str) else bytes(v) for k, v in contents.items()}
        old, self.clipboards[selection] = self.clipboards.get(selection), _Clipboard(self.path, selection, data)
        if old:
            old.close()

    def offered(self, selection="CLIPBOARD"):
        """(the connection, what is offered, its kinds)"""
        link, kinds, now = Link(self.path), {}, {}
        manager, seat = _data_control(link), link.bind("wl_seat", 5)

        def offer(thing):
            kinds[thing] = []
            thing.on["offer"] = kinds[thing].append

        with link.lock:
            device = manager.get_data_device(seat)
            device.on["data_offer"] = offer
            device.on["selection"] = lambda thing: now.update(CLIPBOARD=thing)
            device.on["primary_selection"] = lambda thing: now.update(PRIMARY=thing)
        link.sync()
        link.sync()
        return link, now.get(selection), kinds.get(now.get(selection), [])

    def get_clipboard(self, kind="text/plain", selection="CLIPBOARD", limit=10.0):
        link, thing, kinds = self.offered(selection)
        try:
            kind = next((k for k in (PLAIN if kind == "text/plain" else (kind,)) if k in kinds), None)
            if not kind:
                return None
            r, w = os.pipe()
            thing.receive(kind, w)
            os.close(w)
            link.sync()
            out, end = b"", time.monotonic() + limit
            while True:
                if not select.select([r], [], [], max(0, end - time.monotonic()))[0]:
                    os.close(r)
                    raise TimeoutError("the owner of the clipboard did not answer")
                got = os.read(r, 1 << 16)
                if not got:
                    break
                out += got
            os.close(r)
            return out.decode() if kind.startswith("text/") or kind in PLAIN else out
        finally:
            link.close()

    def other(self, *command):
        """a program of the unpacked system, beside the app"""
        return subprocess.Popen([WEBKIT, "in", *map(str, command)], env={**self.env_of_kwin, **self.env, "QT_QPA_PLATFORM": "wayland"},
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    # ---- windows
    def _now(self):
        self.link.sync()
        self.link.sync()  # a window is asked for when it is told of, and answers then
        return {n: w for n, w in list(self._windows.items()) if w.is_there}

    def windows(self, pid=None):
        return [n for n, w in self._now().items() if pid is None or w.pid == pid]

    def title(self, window):
        return self._now()[window].title if window in self._now() else ""

    def is_over(self, x, y, window):
        """of the windows; small ones without a name (menus, labels) KWin tells nobody"""
        now, order, heard = self._now(), [], threading.Event()
        with self.link.lock:
            asked = self.manager.get_stacking_order()
            asked.on["window"], asked.on["done"] = order.append, heard.set
        heard.wait(5)
        over = [n for uuid in order for n, w in now.items() if w.uuid == uuid and not w.flags & 2 and _in(w.box, x, y)]
        return over[-1:] == [window]

    def geometry(self, window):
        if window == self.x.root:
            return super().geometry(window)
        w = self._now().get(window)
        return w.box if w else (0, 0, 0, 0)

    def active(self):
        return next((n for n, w in self._now().items() if w.flags & 1), 0)

    def activate(self, window):
        """as its button in the bar of the desktop does"""
        if w := self._now().get(window):
            w.thing.set_state(1, 1)
            self.link.sync()

    def close_window(self, window):
        if w := self._now().get(window):
            w.thing.close()
            self.link.sync()

    def place(self, window, x, y, width, height):
        """width, height: without its frame, as on X"""
        self.script(f"""for (const w of workspace.windowList()) if (String(w.internalId).includes('{self._windows[window].uuid.strip('{}')}')) {{
            const all = w.frameGeometry, own = w.clientGeometry;
            w.frameGeometry = {{x: {x}, y: {y}, width: {width} + all.width - own.width, height: {height} + all.height - own.height}};
        }}""")

    def script(self, text):
        """done by KWin itself (its scripting)"""
        with tempfile.NamedTemporaryFile("w", suffix=".js", dir=self.folder, delete=False) as f:
            f.write(text)
        to = ("--dest=org.kde.KWin", "--print-reply")
        number = self._bus("method_call", "/Scripting", "org.kde.kwin.Scripting.loadScript", f"string:{f.name}", to=to).split()[-1]
        self._bus("method_call", f"/Scripting/Script{number}", "org.kde.kwin.Script.run", to=to)


def _in(box, x, y):
    return box[0] <= x < box[0] + box[2] and box[1] <= y < box[1] + box[3]


@functools.cache
def _named():
    """{number of a key as X counts: its name in the files of layouts}"""
    found = {}
    for line in (_system() / "usr/share/X11/xkb/keycodes/evdev").read_text().split("indicator")[0].splitlines():
        if line.strip().startswith("<") and "=" in line:
            name, number = line.strip().rstrip(";").split("//")[0].split("=")
            found.setdefault(int(number.strip().rstrip(";")), name.strip().strip("<>"))
    return found
