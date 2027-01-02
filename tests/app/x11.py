"""A screen of its own (Xvfb with openbox), and everything a person does at it, sent through the X server."""
import ctypes as C, os, queue, select, struct, subprocess, threading, time, zlib

L = C.CDLL("libX11.so.6")
XT = C.CDLL("libXtst.so.6")
XID = C.c_ulong


def _proto(f, res, *args):
    f.restype, f.argtypes = res, list(args)


_proto(L.XInitThreads, C.c_int)
_proto(L.XOpenDisplay, C.c_void_p, C.c_char_p)
_proto(L.XCloseDisplay, C.c_int, C.c_void_p)
_proto(L.XDefaultRootWindow, XID, C.c_void_p)
_proto(L.XInternAtom, XID, C.c_void_p, C.c_char_p, C.c_int)
_proto(L.XSync, C.c_int, C.c_void_p, C.c_int)
_proto(L.XFlush, C.c_int, C.c_void_p)
_proto(L.XFree, C.c_int, C.c_void_p)
_proto(L.XStringToKeysym, XID, C.c_char_p)
_proto(L.XKeysymToKeycode, C.c_ubyte, C.c_void_p, XID)
_proto(L.XkbKeycodeToKeysym, XID, C.c_void_p, C.c_ubyte, C.c_int, C.c_int)
_proto(L.XDisplayKeycodes, C.c_int, C.c_void_p, C.POINTER(C.c_int), C.POINTER(C.c_int))
_proto(L.XChangeKeyboardMapping, C.c_int, C.c_void_p, C.c_int, C.c_int, C.POINTER(XID), C.c_int)
_proto(L.XGetWindowProperty, C.c_int, C.c_void_p, XID, XID, C.c_long, C.c_long, C.c_int, XID, C.POINTER(XID), C.POINTER(C.c_int),
       C.POINTER(C.c_ulong), C.POINTER(C.c_ulong), C.POINTER(C.c_void_p))
_proto(L.XChangeProperty, C.c_int, C.c_void_p, XID, XID, XID, C.c_int, C.c_int, C.c_void_p, C.c_int)
_proto(L.XSendEvent, C.c_int, C.c_void_p, XID, C.c_int, C.c_long, C.c_void_p)
_proto(L.XTranslateCoordinates, C.c_int, C.c_void_p, XID, XID, C.c_int, C.c_int, C.POINTER(C.c_int), C.POINTER(C.c_int), C.POINTER(XID))
_proto(L.XGetGeometry, C.c_int, C.c_void_p, XID, C.POINTER(XID), C.POINTER(C.c_int), C.POINTER(C.c_int), C.POINTER(C.c_uint),
       C.POINTER(C.c_uint), C.POINTER(C.c_uint), C.POINTER(C.c_uint))
_proto(L.XQueryTree, C.c_int, C.c_void_p, XID, C.POINTER(XID), C.POINTER(XID), C.POINTER(C.POINTER(XID)), C.POINTER(C.c_uint))
_proto(L.XGetWindowAttributes, C.c_int, C.c_void_p, XID, C.c_void_p)
_proto(L.XMoveResizeWindow, C.c_int, C.c_void_p, XID, C.c_int, C.c_int, C.c_uint, C.c_uint)
_proto(L.XCreateSimpleWindow, XID, C.c_void_p, XID, C.c_int, C.c_int, C.c_uint, C.c_uint, C.c_uint, C.c_ulong, C.c_ulong)
_proto(L.XSetSelectionOwner, C.c_int, C.c_void_p, XID, XID, C.c_ulong)
_proto(L.XGetSelectionOwner, XID, C.c_void_p, XID)
_proto(L.XConvertSelection, C.c_int, C.c_void_p, XID, XID, XID, XID, C.c_ulong)
_proto(L.XPending, C.c_int, C.c_void_p)
_proto(L.XNextEvent, C.c_int, C.c_void_p, C.c_void_p)
_proto(L.XConnectionNumber, C.c_int, C.c_void_p)
_proto(XT.XTestFakeKeyEvent, C.c_int, C.c_void_p, C.c_uint, C.c_int, C.c_ulong)
_proto(XT.XTestFakeButtonEvent, C.c_int, C.c_void_p, C.c_uint, C.c_int, C.c_ulong)
_proto(XT.XTestFakeMotionEvent, C.c_int, C.c_void_p, C.c_int, C.c_int, C.c_int, C.c_ulong)


class _Image(C.Structure):
    """the beginning of Xlib's XImage"""
    _fields_ = [("width", C.c_int), ("height", C.c_int), ("xoffset", C.c_int), ("format", C.c_int), ("data", C.c_void_p),
                ("byte_order", C.c_int), ("bitmap_unit", C.c_int), ("bitmap_bit_order", C.c_int), ("bitmap_pad", C.c_int),
                ("depth", C.c_int), ("bytes_per_line", C.c_int)]


_proto(L.XGetImage, C.POINTER(_Image), C.c_void_p, XID, C.c_int, C.c_int, C.c_uint, C.c_uint, C.c_ulong, C.c_int)
_proto(L.XDestroyImage, C.c_int, C.POINTER(_Image))
L.XInitThreads()

# a window that vanishes under our hands must not end the test run, which is what Xlib does by default
_ignore = C.CFUNCTYPE(C.c_int, C.c_void_p, C.c_void_p)(lambda d, e: 0)
L.XSetErrorHandler(_ignore)

NAMES = {"enter": "Return", "esc": "Escape", "backspace": "BackSpace", "delete": "Delete", "tab": "Tab", "space": "space",
         "up": "Up", "down": "Down", "left": "Left", "right": "Right", "home": "Home", "end": "End", "pageup": "Prior",
         "pagedown": "Next", "insert": "Insert", "ctrl": "Control_L", "shift": "Shift_L", "alt": "Alt_L", "meta": "Super_L",
         "altgr": "ISO_Level3_Shift"}
DOUBLE_CLICK = 0.5  # the driver's screens say so (app.py): two presses closer than this, at one spot, are a double click

# No window frames, no keys or Alt+drag taken by the window manager; a click focuses, a new window gets the focus.
RC = """<openbox_config xmlns="http://openbox.org/3.4/rc">
<focus><focusNew>yes</focusNew><followMouse>no</followMouse></focus>
<keyboard/>
<mouse><context name="Client"><mousebind button="Left" action="Press"><action name="Focus"/><action name="Raise"/></mousebind></context></mouse>
<applications><application class="*"><decor>no</decor><focus>yes</focus></application></applications>
</openbox_config>"""


class _ClientMessage(C.Structure):
    _fields_ = [("type", C.c_int), ("serial", C.c_ulong), ("send_event", C.c_int), ("display", C.c_void_p), ("window", XID),
                ("message_type", XID), ("format", C.c_int), ("data", C.c_long * 5)]


class _SelectionRequest(C.Structure):
    _fields_ = [("type", C.c_int), ("serial", C.c_ulong), ("send_event", C.c_int), ("display", C.c_void_p), ("owner", XID),
                ("requestor", XID), ("selection", XID), ("target", XID), ("property", XID), ("time", C.c_ulong)]


class _SelectionNotify(C.Structure):
    _fields_ = [("type", C.c_int), ("serial", C.c_ulong), ("send_event", C.c_int), ("display", C.c_void_p), ("requestor", XID),
                ("selection", XID), ("target", XID), ("property", XID), ("time", C.c_ulong)]


class _Event(C.Union):
    _fields_ = [("type", C.c_int), ("client", _ClientMessage), ("request", _SelectionRequest), ("notify", _SelectionNotify),
                ("pad", C.c_long * 24)]


class Display:
    """one connection to an X server"""

    def __init__(self, name):
        self.d = L.XOpenDisplay(name.encode())
        if not self.d:
            raise RuntimeError(f"cannot open screen {name}")
        self.root = L.XDefaultRootWindow(self.d)

    def atom(self, name):
        return L.XInternAtom(self.d, name.encode(), 0)

    def prop(self, window, name):
        """a window property as (format, bytes or list of numbers); (0, None) if there is none"""
        kind, form, n, rest, data = XID(), C.c_int(), C.c_ulong(), C.c_ulong(), C.c_void_p()
        if L.XGetWindowProperty(self.d, window, self.atom(name), 0, 1 << 20, 0, 0, kind, form, n, rest, data):
            return 0, None
        if not data:
            return 0, None
        if form.value == 32:
            value = list(C.cast(data, C.POINTER(C.c_ulong))[: n.value])
        else:
            value = C.string_at(data, n.value * form.value // 8)
        L.XFree(data)
        return form.value, value

    def wait_event(self, stop, limit=None):
        """the next event; None when `stop` (a file descriptor) is readable or `limit` seconds have passed"""
        fd, end = L.XConnectionNumber(self.d), None if limit is None else time.monotonic() + limit
        while not L.XPending(self.d):
            left = None if end is None else max(0, end - time.monotonic())
            ready, _, _ = select.select([fd] + ([] if stop is None else [stop]), [], [], left)
            if not ready or stop in ready:
                return None
        event = _Event()
        L.XNextEvent(self.d, C.byref(event))
        return event

    def close(self):
        L.XCloseDisplay(self.d)


class _Clipboard(threading.Thread):
    """holds a selection and hands it out to whoever pastes, as another program would"""

    def __init__(self, name, selection, contents):
        super().__init__(daemon=True)
        self.x = Display(name)
        self.stop_read, self.stop_write = os.pipe()
        x = self.x
        self.contents = {x.atom(k): v for k, v in contents.items()}
        self.told = queue.Queue()  # messages of the program over which something is dragged: (kind, five numbers)
        if "text/plain" in contents:
            for k in ("UTF8_STRING", "text/plain;charset=utf-8", "STRING", "TEXT"):
                self.contents[x.atom(k)] = contents["text/plain"]
        self.window = L.XCreateSimpleWindow(x.d, x.root, 0, 0, 1, 1, 0, 0, 0)
        L.XSetSelectionOwner(x.d, x.atom(selection), self.window, 0)
        if L.XGetSelectionOwner(x.d, x.atom(selection)) != self.window:
            raise RuntimeError("cannot take the clipboard")
        L.XSync(x.d, 0)
        self.start()

    def run(self):
        x = self.x
        while event := x.wait_event(self.stop_read):
            if event.type == 33:  # ClientMessage
                self.told.put((event.client.message_type, list(event.client.data)))
            if event.type != 30:  # SelectionRequest
                continue
            r = event.request
            prop = r.property or r.target
            if r.target == x.atom("TARGETS"):
                offered = [x.atom("TARGETS"), *self.contents]
                L.XChangeProperty(x.d, r.requestor, prop, 4, 32, 0, (XID * len(offered))(*offered), len(offered))  # 4: ATOM
            elif r.target in self.contents:
                data = self.contents[r.target]
                L.XChangeProperty(x.d, r.requestor, prop, r.target, 8, 0, data, len(data))
            else:
                prop = 0
            reply = _Event()
            reply.notify = _SelectionNotify(31, 0, 1, x.d, r.requestor, r.selection, r.target, prop, r.time)
            L.XSendEvent(x.d, r.requestor, 0, 0, C.byref(reply))
            L.XFlush(x.d)

    def close(self):
        os.write(self.stop_write, b"x")
        self.join()
        os.close(self.stop_read)
        os.close(self.stop_write)
        self.x.close()


def _xvfb(env, folder, width, height):
    """(process, display name) of a new X server that listens"""
    r, w = os.pipe()
    with open(os.path.join(folder, "xvfb.log"), "wb") as log:
        server = subprocess.Popen(["Xvfb", "-displayfd", str(w), "-screen", "0", f"{width}x{height}x24", "-nolisten", "tcp", "-nocursor"],
                                  pass_fds=[w], env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log)
    os.close(w)
    said = b""
    # The number and its newline come in two writes, and Xvfb dies if nobody is there for the second: read the whole line.
    while not said.endswith(b"\n") and select.select([r], [], [], 30)[0]:
        got = os.read(r, 20)
        if not got:
            break
        said += got
    os.close(r)
    if not said.endswith(b"\n"):
        server.kill()
        server.wait()
        with open(os.path.join(folder, "xvfb.log"), errors="replace") as log:
            raise RuntimeError(f"Xvfb did not start: {log.read()[-1000:]}")
    return server, ":" + said.decode().strip()


class Screen:
    def __init__(self, folder, env, width=1280, height=900):
        """`folder` must exist and be empty; `env` is given to the two processes, so that they can be found again"""
        self.server, self.name = _xvfb(env, folder, width, height)
        self.env = {"DISPLAY": self.name, "GDK_BACKEND": "x11"}  # for a program that is to be on this screen
        rc = os.path.join(folder, "openbox.xml")
        with open(rc, "w") as f:
            f.write(RC)
        self.wm_log = os.path.join(folder, "openbox.log")
        self.wm = subprocess.Popen(["openbox", "--sm-disable", "--debug-focus", "--config-file", rc], env=dict(env, DISPLAY=self.name), stdin=subprocess.DEVNULL,
                                   stdout=open(self.wm_log, "wb"), stderr=subprocess.STDOUT)
        self.x = Display(self.name)
        end = time.monotonic() + 30
        while not self.x.prop(self.x.root, "_NET_SUPPORTING_WM_CHECK")[1]:
            if time.monotonic() > end or self.wm.poll() is not None:
                raise RuntimeError("the window manager did not start")
            time.sleep(0.01)
        low, high = C.c_int(), C.c_int()
        L.XDisplayKeycodes(self.x.d, low, high)
        self.spare = [c for c in range(high.value, low.value, -1) if not any(L.XkbKeycodeToKeysym(self.x.d, c, 0, i) for i in range(4))]
        self.mapped = {}  # keysym -> spare keycode
        self.clipboards = {}
        self.last_click = (0.0, -100, -100, 1)

    def close(self):
        for c in self.clipboards.values():
            c.close()
        self.x.close()
        for p in (self.wm, self.server):
            p.terminate()
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()

    # ---- keys
    def _code(self, name):
        """(keycode, needs shift) for a key's name or a single character"""
        if len(name) == 1 and name not in "\n\t":
            sym = ord(name) if 0x20 <= ord(name) < 0x7F or 0xA0 <= ord(name) <= 0xFF else 0x01000000 + ord(name)
        else:
            real = {"\n": "Return", "\t": "Tab"}.get(name) or NAMES.get(name.lower(), name)
            sym = L.XStringToKeysym(real.encode())
            if not sym:
                raise ValueError(f"no key {name!r}")
        d = self.x.d
        if sym in self.mapped:
            return self.mapped[sym], False
        code = L.XKeysymToKeycode(d, sym)
        if code in self.spare:
            code = 0  # what it meant before it was freed
        if code and L.XkbKeycodeToKeysym(d, code, 0, 0) == sym:
            return code, False
        if code and L.XkbKeycodeToKeysym(d, code, 0, 1) == sym:
            return code, True
        if not self.spare:
            raise RuntimeError("no free key is left for an unusual character: App.type frees them")
        code = self.spare.pop()
        L.XChangeKeyboardMapping(d, code, 2, (XID * 2)(sym, sym), 1)
        L.XSync(d, 0)
        self.mapped[sym] = code
        return code, False

    def has_key(self, char):
        """is there one for it, or a free one that it can get"""
        if self.spare or 0x1000000 + ord(char) in self.mapped or ord(char) in self.mapped:
            return True
        try:
            return bool(self._code(char))
        except RuntimeError:
            return False

    def frees_keys(self):
        """The keys that were given to unusual characters can get others. Only when the app has been given all that were
        pressed: it looks up what a key means when it reads it."""
        self.spare = list(self.mapped.values())
        self.mapped = {}

    def _key(self, code, down):
        XT.XTestFakeKeyEvent(self.x.d, code, down, 0)

    def press(self, combo):
        """'a', 'Enter', 'ctrl+shift+k', 'ctrl++': pressed and released"""
        *mods, last = combo[:-1].split("+")[:-1] + [combo[-1]] if combo.endswith("+") else combo.split("+")
        code, shift = self._code(last)
        held = [self._code(m)[0] for m in mods]
        if shift and "shift" not in [m.lower() for m in mods]:
            held.append(self._code("shift")[0])
        for c in held:
            self._key(c, 1)
        self._key(code, 1)
        self._key(code, 0)
        for c in reversed(held):
            self._key(c, 0)
        L.XSync(self.x.d, 0)

    def type(self, text):
        for c in text:
            self.press(c)

    def layout(self, name, variant=""):
        """from now on the keys mean what they do on this one; press them by `_key`, by their place"""
        subprocess.run(["setxkbmap", "-layout", name, "-variant", variant], env=dict(os.environ, DISPLAY=self.name), check=True)

    def key(self, number, *held):
        """the key with this number (linux/input-event-codes.h), whatever it means now; `held` are numbers, too"""
        for n, down in [(n, True) for n in held] + [(number, True), (number, False)] + [(n, False) for n in reversed(held)]:
            self._key(n + 8, down)
        L.XSync(self.x.d, 0)

    def hold(self, name, down):
        self._key(self._code(name)[0], int(down))
        L.XSync(self.x.d, 0)

    # ---- mouse
    def move(self, x, y):
        XT.XTestFakeMotionEvent(self.x.d, -1, round(x), round(y), 0)
        L.XSync(self.x.d, 0)

    def button(self, down, button=1):
        XT.XTestFakeButtonEvent(self.x.d, button, int(down), 0)
        L.XSync(self.x.d, 0)

    def click(self, x, y, button=1, count=1, mods=(), each=None):
        """each(n) is called after the n-th of `count` clicks; a caller waits there until the app has it"""
        t, lx, ly, clicks = self.last_click
        if abs(x - lx) < 8 and abs(y - ly) < 8:
            # the one pause by the clock: a person's next click that does not join the last ones comes later than this
            # (GDK makes a triple click of a press that follows a double click within twice the time)
            time.sleep(max(0.0, t + DOUBLE_CLICK * min(clicks, 2) + 0.05 - time.monotonic()))
        for m in mods:
            self.hold(m, True)
        self.move(x, y)
        for n in range(1, count + 1):
            self.button(True, button)
            self.button(False, button)
            if each:
                each(n)
        for m in reversed(mods):
            self.hold(m, False)
        self.last_click = (time.monotonic(), x, y, count)

    def drag(self, start, end, button=1, steps=12, pressed=None):
        """pressed() is called once the button is down"""
        self.move(*start)
        self.button(True, button)
        if pressed:
            pressed()
        for i in range(1, steps + 1):
            self.move(start[0] + (end[0] - start[0]) * i / steps, start[1] + (end[1] - start[1]) * i / steps)
        self.button(False, button)
        self.last_click = (0.0, -100, -100, 1)

    def drop(self, x, y, contents):
        """another program drags this here and lets it go (XDND); contents as for set_clipboard. True: it was taken"""
        d, x, y = self.x, round(x), round(y)
        data = {k: v.encode() if isinstance(v, str) else bytes(v) for k, v in contents.items()}
        source = _Clipboard(self.name, "XdndSelection", data)
        try:
            over, below, at = d.root, XID(), (C.c_int(), C.c_int())
            while not d.prop(over, "XdndAware")[1]:
                L.XTranslateCoordinates(d.d, d.root, over, x, y, at[0], at[1], below)
                if not below.value:
                    raise RuntimeError("nothing there takes what is dropped")
                over = below.value

            def tell(kind, *numbers):
                event = _Event()
                event.client = _ClientMessage(33, 0, 1, d.d, over, d.atom(kind), 32, (C.c_long * 5)(source.window, *numbers))
                L.XSendEvent(d.d, over, 0, 0, C.byref(event))
                L.XFlush(d.d)

            def answer(kind, limit):
                end = time.monotonic() + limit
                while True:
                    said, numbers = source.told.get(timeout=max(0.01, end - time.monotonic()))
                    if said == d.atom(kind):
                        return numbers

            types = [d.atom(k) for k in list(data)[:3]]
            tell("XdndEnter", 5 << 24, *types, *[0] * (3 - len(types)))
            end = time.monotonic() + 10
            while True:  # the page is asked meanwhile, so the first answers may be no
                tell("XdndPosition", 0, x << 16 | y, 0, d.atom("XdndActionCopy"))
                if answer("XdndStatus", 10)[1] & 1:
                    break
                if time.monotonic() > end:
                    tell("XdndLeave", 0, 0, 0, 0)
                    return False
                time.sleep(0.02)
            tell("XdndDrop", 0, 0, 0, 0)
            answer("XdndFinished", 10)
            return True
        finally:
            source.close()

    def wheel(self, x, y, notches):
        """positive: down"""
        self.move(x, y)
        for _ in range(abs(notches)):
            self.button(True, 5 if notches > 0 else 4)
            self.button(False, 5 if notches > 0 else 4)

    # ---- clipboard
    def set_clipboard(self, contents, selection="CLIPBOARD"):
        """contents: {'text/plain': str, 'text/html': str, 'image/png': bytes}; 'PRIMARY' is what the middle button pastes"""
        if old := self.clipboards.pop(selection, None):
            old.close()
        data = {k: v.encode() if isinstance(v, str) else bytes(v) for k, v in contents.items()}
        self.clipboards[selection] = _Clipboard(self.name, selection, data)

    def get_clipboard(self, kind="text/plain", selection="CLIPBOARD", limit=10.0):
        """what a program that pastes would get now; None if nothing of that kind is offered"""
        x = Display(self.name)
        try:
            window = L.XCreateSimpleWindow(x.d, x.root, 0, 0, 1, 1, 0, 0, 0)
            target = x.atom("UTF8_STRING" if kind == "text/plain" else kind)
            L.XConvertSelection(x.d, x.atom(selection), target, x.atom("APPTEST"), window, 0)
            L.XFlush(x.d)
            while True:
                event = x.wait_event(None, limit)
                if event is None:
                    raise TimeoutError("the owner of the clipboard did not answer")
                if event.type == 31:
                    break
            if not event.notify.property:
                return None
            form, value = x.prop(window, "APPTEST")
            if form != 8:
                raise RuntimeError("the clipboard is too large for this driver (it comes in pieces)")
            return value.decode() if kind.startswith("text/") else value
        finally:
            x.close()

    # ---- windows
    def _nudge(self):
        """openbox 3.6.1 can leave an event lying in its own queue (a new window then stays unmapped) until
        something else arrives. A changed property of the root window is such a thing and means nothing."""
        L.XChangeProperty(self.x.d, self.x.root, self.x.atom("APPTEST_NUDGE"), 6, 32, 2, None, 0)  # 6: CARDINAL, 2: append nothing
        L.XSync(self.x.d, 0)

    def windows(self, pid=None):
        """ids of the windows on this screen (of one process), in the order in which they appeared"""
        self._nudge()
        ids = self.x.prop(self.x.root, "_NET_CLIENT_LIST")[1] or []
        return [w for w in ids if pid is None or (self.x.prop(w, "_NET_WM_PID")[1] or [None])[0] == pid]

    def title(self, window):
        return (self.x.prop(window, "_NET_WM_NAME")[1] or self.x.prop(window, "WM_NAME")[1] or b"").decode("utf-8", "replace")

    def is_over(self, x, y, window):
        """what lies uppermost at this point is this window, and not another one or a label that floats over it"""
        d, over, below, at = self.x.d, self.x.root, XID(), (C.c_int(), C.c_int())
        while over != window:
            L.XTranslateCoordinates(d, self.x.root, over, round(x), round(y), at[0], at[1], below)
            if not below.value:
                return False
            over = below.value
        return True

    def geometry(self, window):
        """(x, y, width, height) of the window's inside, on the screen"""
        d, root = self.x.d, self.x.root
        r, x, y, w, h, b, depth = XID(), C.c_int(), C.c_int(), C.c_uint(), C.c_uint(), C.c_uint(), C.c_uint()
        L.XGetGeometry(d, window, r, x, y, w, h, b, depth)
        child = XID()
        L.XTranslateCoordinates(d, window, root, 0, 0, x, y, child)
        return x.value, y.value, w.value, h.value

    def on_it(self):
        """all that stands on the screen itself, whether a window manager knows it or not (labels, menus, frames)"""
        root, parent, children, count = XID(), XID(), C.POINTER(XID)(), C.c_uint()
        L.XQueryTree(self.x.d, self.x.root, root, parent, children, count)
        all_ = [children[n] for n in range(count.value)]
        if all_:
            L.XFree(children)
        return [window for window in all_ if self._is_mapped(window)]

    def _is_mapped(self, window):
        at = (C.c_int * 64)()  # XWindowAttributes: map_state lies behind x .. backing_planes, colormap and map_installed
        return bool(L.XGetWindowAttributes(self.x.d, window, at)) and at[23] != 0

    def active(self):
        self._nudge()
        return (self.x.prop(self.x.root, "_NET_ACTIVE_WINDOW")[1] or [0])[0]

    def _ask_wm(self, window, message, *data):
        e = _Event()
        e.client = _ClientMessage(33, 0, 1, self.x.d, window, self.x.atom(message), 32, (C.c_long * 5)(*data))
        L.XSendEvent(self.x.d, self.x.root, 0, (1 << 19) | (1 << 20), C.byref(e))
        L.XSync(self.x.d, 0)

    def activate(self, window):
        self._ask_wm(window, "_NET_ACTIVE_WINDOW", 2)

    def close_window(self, window):
        """as the close button does"""
        self._ask_wm(window, "_NET_CLOSE_WINDOW", 0, 2)

    def place(self, window, x, y, width, height):
        L.XMoveResizeWindow(self.x.d, window, x, y, width, height)
        L.XSync(self.x.d, 0)

    def _seen(self):
        """the whole screen: width, height, bytes of a row, and the bytes: four a pixel, blue first"""
        _, _, w, h = self.geometry(self.x.root)
        image = L.XGetImage(self.x.d, self.x.root, 0, 0, w, h, C.c_ulong(-1).value, 2)  # ZPixmap
        if not image:
            raise RuntimeError("no picture of the screen")
        try:
            step = image.contents.bytes_per_line
            return w, h, step, C.string_at(image.contents.data, step * h)
        finally:
            L.XDestroyImage(image)

    def colours(self, x, y, width, height):
        """of the pixels in this part of the screen, row by row, as (red, green, blue)"""
        _, _, step, bgrx = self._seen()
        at = (row * step + 4 * column for row in range(round(y), round(y + height)) for column in range(round(x), round(x + width)))
        return [(bgrx[i + 2], bgrx[i + 1], bgrx[i]) for i in at]

    def bytes(self, x, y, width, height):
        """this part of the screen as it is, to be compared with itself later"""
        _, _, step, bgrx = self._seen()
        return b"".join(bgrx[row * step + 4 * x:row * step + 4 * (x + width)] for row in range(y, y + height))

    def picture(self, path):
        """the whole screen, as PNG"""
        w, h, step, bgrx = self._seen()
        rows = bytearray()
        for y in range(h):
            row, rgb = bgrx[y * step:y * step + 4 * w], bytearray(3 * w)
            rgb[0::3], rgb[1::3], rgb[2::3] = row[2::4], row[1::4], row[0::4]
            rows += b"\0" + rgb
        part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
        with open(path, "wb") as f:
            f.write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", w, h, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows, 1)) + part(b"IEND", b""))
