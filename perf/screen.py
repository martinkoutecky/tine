"""A screen of its own (Xvfb), real keys and clicks (XTest), and the pixels of that screen read straight from its memory."""
import ctypes, mmap, os, pathlib, struct, subprocess, tempfile, time, zlib

from leaves import with_parent

now = time.perf_counter
KEYS = {"Enter": 0xFF0D, "Tab": 0xFF09, "Escape": 0xFF1B, "BackSpace": 0xFF08, "Up": 0xFF52, "Down": 0xFF54, "Left": 0xFF51, "Right": 0xFF53,
        "End": 0xFF57, "Home": 0xFF50, "ctrl": 0xFFE3, "shift": 0xFFE1, "alt": 0xFFE9}
CARET = 3  # a difference at most this many pixels wide is a blinking cursor, not a result


class Screen:
    def __init__(self, width=1280, height=900):
        self.dir = tempfile.TemporaryDirectory(prefix="perf-screen-")
        r, w = os.pipe()
        self.server = subprocess.Popen(["Xvfb", "-displayfd", str(w), "-screen", "0", f"{width}x{height}x24", "-fbdir", self.dir.name,
                                        "-nolisten", "tcp", "-nocursor"], pass_fds=[w], stderr=subprocess.DEVNULL, preexec_fn=with_parent)
        os.close(w)
        with os.fdopen(r) as number:  # the whole line: Xvfb dies if the pipe closes between the digits and the line's end
            self.name = ":" + number.readline().strip()
        rc = pathlib.Path(self.dir.name) / "rc.xml"  # every window fills the screen, without a frame
        rc.write_text('<openbox_config xmlns="http://openbox.org/3.4/rc"><applications><application class="*"><decor>no</decor>'
                      '<maximized>yes</maximized><focus>yes</focus></application></applications></openbox_config>')
        env = dict(os.environ, DISPLAY=self.name)
        self.wm = subprocess.Popen(["openbox", "--config-file", str(rc)], env=env, stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL, preexec_fn=with_parent)
        self.x, self.xt = ctypes.CDLL("libX11.so.6"), ctypes.CDLL("libXtst.so.6")
        self.x.XOpenDisplay.restype = ctypes.c_void_p
        self.x.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x.XKeysymToKeycode.restype = ctypes.c_ubyte
        self.x.XkbKeycodeToKeysym.argtypes = [ctypes.c_void_p, ctypes.c_ubyte, ctypes.c_int, ctypes.c_int]
        self.x.XkbKeycodeToKeysym.restype = ctypes.c_ulong
        self.d = ctypes.c_void_p(self.x.XOpenDisplay(self.name.encode()))
        self.x.XkbSetAutoRepeatRate(self.d, 0x100, 400, 33)  # a held key: first pause 400 ms, then 30 a second
        f = open(f"{self.dir.name}/Xvfb_screen0", "rb")
        self.fb = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
        h = struct.unpack(">25I", self.fb[:100])
        self.w, self.h, self.stride, self.off = h[4], h[5], h[12], h[0] + h[19] * 12

    # ---- hands
    def _key(self, code, down):
        self.xt.XTestFakeKeyEvent(self.d, code, down, 0)

    def key(self, combo):
        """'a', 'Tab', 'ctrl+shift+k': pressed and released at once; answers the moment of the press"""
        *mods, last = combo.split("+") if len(combo) > 1 else [combo]
        sym = KEYS.get(last) or ord(last)
        code = self.x.XKeysymToKeycode(self.d, sym)
        if len(last) == 1 and self.x.XkbKeycodeToKeysym(self.d, code, 0, 0) != sym and "shift" not in mods:
            mods.append("shift")
        held = [self.x.XKeysymToKeycode(self.d, KEYS[m]) for m in mods]
        for c in held:
            self._key(c, 1)
        self._key(code, 1)
        self.x.XFlush(self.d)
        t = now()
        for c in [code, *reversed(held)]:
            self._key(c, 0)
        self.x.XSync(self.d, 0)
        return t

    def type(self, text, gap=0.04):
        for c in text:
            t = self.key(c)
            time.sleep(gap)
        return t

    def hold(self, key, down):
        self._key(self.x.XKeysymToKeycode(self.d, KEYS.get(key) or ord(key)), down)
        self.x.XSync(self.d, 0)
        return now()

    def move(self, x, y):
        self.xt.XTestFakeMotionEvent(self.d, -1, int(x), int(y), 0)
        self.x.XSync(self.d, 0)

    def click(self, x, y):
        self.move(x, y)
        time.sleep(0.03)
        self.xt.XTestFakeButtonEvent(self.d, 1, 1, 0)
        self.x.XFlush(self.d)
        t = now()
        self.xt.XTestFakeButtonEvent(self.d, 1, 0, 0)
        self.x.XSync(self.d, 0)
        return t

    # ---- eyes. A rectangle is (x, y, w, h) in pixels of the screen; a grab is the full rows from y to y + h.
    def grab(self, y=0, h=None):
        h = self.h - y if h is None else h
        a = self.off + y * self.stride
        return self.fb[a:a + h * self.stride]

    def differs(self, a, b, rect, top=0):
        """do two grabs that begin at row `top` differ inside rect by more than a cursor?"""
        x, y, w, h = clip(rect, self.w, self.h)
        lo, hi = None, None
        for r in range(y - top, y - top + h):
            s = r * self.stride + x * 4
            p, q = a[s:s + w * 4], b[s:s + w * 4]
            if p != q:
                d = int.from_bytes(p, "little") ^ int.from_bytes(q, "little")
                first, last = ((d & -d).bit_length() - 1) // 32, (d.bit_length() - 1) // 32
                lo, hi = first if lo is None else min(lo, first), last if hi is None else max(hi, last)
                if hi - lo + 1 > CARET:
                    return True
        return False

    def record(self, act, rect=None, quiet=0.5, limit=5.0, most=150):
        """does act(), then keeps every new picture until nothing but a cursor has changed in rect for `quiet` seconds.
        Answers (moment of the act, [(moment, grab)], first is the picture before)"""
        rect = clip(rect or (0, 0, self.w, self.h), self.w, self.h)
        y, h = rect[1], rect[3]
        last = self.grab(y, h)
        shots, moved = [(None, last)], None
        t0 = act()
        while True:
            g, t = self.grab(y, h), now()
            if g != last:
                if self.differs(last, g, rect, y):
                    moved = t
                last = g
                shots.append((t, g))
            if t - t0 > limit or (moved and t - moved > quiet) or len(shots) >= most:
                return t0, shots, y
            time.sleep(0.0003)

    def settled(self, recording, rect):
        """seconds from the act until rect looked as it did in the end; None if it never changed"""
        t0, shots, top = recording
        final = shots[-1][1]
        k = len(shots)
        while k > 0 and not self.differs(shots[k - 1][1], final, rect, top):
            k -= 1
        return None if k == 0 else shots[k][0] - t0

    def png(self, path):
        raw = b"".join(b"\0" + b"".join(bytes((row[i + 2], row[i + 1], row[i])) for i in range(0, self.w * 4, 4))
                       for row in (self.grab(y, 1) for y in range(self.h)))
        part = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
        pathlib.Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", self.w, self.h, 8, 2, 0, 0, 0))
                                       + part(b"IDAT", zlib.compress(raw, 1)) + part(b"IEND", b""))

    def close(self):
        self.x.XCloseDisplay(self.d)
        for p in (self.wm, self.server):
            p.terminate()
            p.wait()
        self.dir.cleanup()


def clip(rect, w, h):
    x, y = max(0, int(rect[0])), max(0, int(rect[1]))
    return x, y, max(1, min(w - x, int(rect[2] + 0.99))), max(1, min(h - y, int(rect[3] + 0.99)))
