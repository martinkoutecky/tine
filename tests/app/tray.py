"""A system tray for the tests: `org.kde.StatusNotifierWatcher` and its host on the bus of one app, as Plasma has them. It sees the icons
that stand there, reads and presses what is in their menus, and can go away as Plasma does: the whole, or only the panel (`drop_host`)."""
import os
import select
import socket
import struct
import threading

WATCHER_NAME = "org.kde.StatusNotifierWatcher"
WATCHER_PATH = "/StatusNotifierWatcher"
ITEM_IFACE = "org.kde.StatusNotifierItem"
MENU_IFACE = "com.canonical.dbusmenu"
DBUS_NAME = "org.freedesktop.DBus"
DBUS_PATH = "/org/freedesktop/DBus"
PROPS_IFACE = "org.freedesktop.DBus.Properties"


# ---- What goes over the bus, as far as a tray needs it

def _split_sig(sig):
    out, i = [], 0
    while i < len(sig):
        start = i
        c = sig[i]
        if c == "a":
            i += 1
            if sig[i] in "({":
                close = ")" if sig[i] == "(" else "}"
                depth = 0
                while i < len(sig):
                    if sig[i] == sig[start + 1]:
                        depth += 1
                    elif sig[i] == close:
                        depth -= 1
                        if depth == 0:
                            i += 1
                            break
                    i += 1
            else:
                i += 1
        elif c in "({":
            close = ")" if c == "(" else "}"
            depth = 0
            while i < len(sig):
                if sig[i] == c:
                    depth += 1
                elif sig[i] == close:
                    depth -= 1
                    if depth == 0:
                        i += 1
                        break
                i += 1
        else:
            i += 1
        out.append(sig[start:i])
    return out


def _align_of(t):
    if t[0] in "yg":
        return 1
    if t[0] in "nq":
        return 2
    if t[0] in "biusoah":
        return 4
    if t[0] in "xt({d":
        return 8
    return 1


def _pad(buf, n):
    rem = len(buf) % n
    if rem:
        buf.extend(b"\0" * (n - rem))


def _encode(buf, sig, values):
    for t, v in zip(_split_sig(sig), values):
        _encode_one(buf, t, v)


def _encode_one(buf, t, v):
    if t == "y":
        buf.append(v)
    elif t == "b":
        _pad(buf, 4)
        buf.extend(struct.pack("<I", 1 if v else 0))
    elif t == "i":
        _pad(buf, 4)
        buf.extend(struct.pack("<i", v))
    elif t == "u":
        _pad(buf, 4)
        buf.extend(struct.pack("<I", v))
    elif t in ("s", "o"):
        _pad(buf, 4)
        b = v.encode("utf-8")
        buf.extend(struct.pack("<I", len(b)))
        buf.extend(b)
        buf.append(0)
    elif t == "g":
        b = v.encode("ascii")
        buf.append(len(b))
        buf.extend(b)
        buf.append(0)
    elif t == "v":
        inner_sig, inner_val = v
        _encode_one(buf, "g", inner_sig)
        _encode_one(buf, inner_sig, inner_val)
    elif t.startswith("a"):
        elem = t[1:]
        _pad(buf, 4)
        len_pos = len(buf)
        buf.extend(b"\0\0\0\0")
        _pad(buf, _align_of(elem))
        start = len(buf)
        if elem.startswith("{"):
            k_sig, v_sig = _split_sig(elem[1:-1])
            for k, val in (v.items() if isinstance(v, dict) else v):
                _pad(buf, 8)
                _encode_one(buf, k_sig, k)
                _encode_one(buf, v_sig, val)
        elif elem == "y" and isinstance(v, (bytes, bytearray)):
            buf.extend(v)
        else:
            for item in v:
                _encode_one(buf, elem, item)
        struct.pack_into("<I", buf, len_pos, len(buf) - start)
    elif t.startswith("("):
        _pad(buf, 8)
        _encode(buf, t[1:-1], v)
    else:
        raise ValueError(f"unsupported dbus encode type {t!r}")


def _upad(pos, n):
    rem = pos % n
    return pos + (n - rem) if rem else pos


def _decode(data, sig, pos=0):
    out = []
    for t in _split_sig(sig):
        v, pos = _decode_one(data, t, pos)
        out.append(v)
    return out, pos


def _decode_one(data, t, pos):
    if t == "y":
        return data[pos], pos + 1
    if t == "b":
        pos = _upad(pos, 4)
        return bool(struct.unpack_from("<I", data, pos)[0]), pos + 4
    if t == "i":
        pos = _upad(pos, 4)
        return struct.unpack_from("<i", data, pos)[0], pos + 4
    if t == "u":
        pos = _upad(pos, 4)
        return struct.unpack_from("<I", data, pos)[0], pos + 4
    if t in ("s", "o"):
        pos = _upad(pos, 4)
        n = struct.unpack_from("<I", data, pos)[0]
        pos += 4
        return data[pos:pos + n].decode("utf-8"), pos + n + 1
    if t == "g":
        n = data[pos]
        pos += 1
        return data[pos:pos + n].decode("ascii"), pos + n + 1
    if t == "v":
        inner_sig, pos = _decode_one(data, "g", pos)
        inner_val, pos = _decode_one(data, inner_sig, pos)
        return inner_val, pos
    if t.startswith("a"):
        elem = t[1:]
        pos = _upad(pos, 4)
        nbytes = struct.unpack_from("<I", data, pos)[0]
        pos = _upad(pos + 4, _align_of(elem))
        end = pos + nbytes
        if elem == "y":
            return bytes(data[pos:end]), end
        if elem.startswith("{"):
            k_sig, v_sig = _split_sig(elem[1:-1])
            d = {}
            while pos < end:
                pos = _upad(pos, 8)
                k, pos = _decode_one(data, k_sig, pos)
                val, pos = _decode_one(data, v_sig, pos)
                d[k] = val
            return d, end
        arr = []
        while pos < end:
            item, pos = _decode_one(data, elem, pos)
            arr.append(item)
        return arr, end
    if t.startswith("("):
        pos = _upad(pos, 8)
        vals, pos = _decode(data, t[1:-1], pos)
        return tuple(vals), pos
    raise ValueError(f"unsupported dbus decode type {t!r}")


def _build_msg(msg_type, serial, fields, sig="", body_vals=()):
    body = bytearray()
    if sig:
        _encode(body, sig, body_vals)
        fields = [*fields, (8, ("g", sig))]
    hdr = bytearray(struct.pack("<BBBBII", ord("l"), msg_type, 0, 1, len(body), serial))
    _encode_one(hdr, "a(yv)", fields)
    _pad(hdr, 8)
    hdr.extend(body)
    return bytes(hdr)


def _recv_exact(sock, n):
    chunks = bytearray()
    while len(chunks) < n:
        got = sock.recv(n - len(chunks))
        if not got:
            raise EOFError("dbus socket closed")
        chunks.extend(got)
    return bytes(chunks)


def _read_msg(sock):
    prefix = _recv_exact(sock, 16)
    _, msg_type, _, _, body_len, serial, fields_len = struct.unpack("<BBBBIII", prefix)
    hdr_total = _upad(16 + fields_len, 8)
    rest = _recv_exact(sock, (hdr_total - 16) + body_len)
    hdr_bytes = prefix + rest[:hdr_total - 16]
    body_bytes = rest[hdr_total - 16:]
    raw_fields, _ = _decode_one(hdr_bytes, "a(yv)", 12)
    fields = dict(raw_fields)
    sig = fields.get(8, "")
    body = _decode(body_bytes, sig, 0)[0] if (body_len and sig) else []
    return msg_type, serial, fields, body


class TrayWatcher:
    """Private-bus org.kde.StatusNotifierWatcher + host mock for testing real Tine tray behavior."""

    def __init__(self, bus_address, host_registered=True):
        assert bus_address.startswith("unix:path="), bus_address
        self._path = bus_address.removeprefix("unix:path=").split(",", 1)[0]
        self.host_registered = host_registered
        self.items = []  # [(bus_name, object_path)]
        self.layout_updates = 0
        self._serial = 0
        self._lock = threading.Lock()
        self._pending = {}  # serial -> (Event, result)
        self._stop_r, self._stop_w = os.pipe()
        self._closed = False
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(self._path)
        uid_hex = str(os.getuid()).encode().hex().encode()
        self.sock.sendall(b"\0AUTH EXTERNAL " + uid_hex + b"\r\n")
        line = b""
        while not line.endswith(b"\r\n"):
            line += self.sock.recv(1)
        assert line.startswith(b"OK "), line
        self.sock.sendall(b"BEGIN\r\n")
        self._thread = threading.Thread(target=self._loop, daemon=True)
        self._thread.start()
        self.unique_name = self.call(DBUS_NAME, DBUS_PATH, DBUS_NAME, "Hello")[0]
        code = self.call(DBUS_NAME, DBUS_PATH, DBUS_NAME, "RequestName", "su", (WATCHER_NAME, 4))[0]
        assert code in (1, 4), f"RequestName({WATCHER_NAME}) -> {code}"
        self.call(DBUS_NAME, DBUS_PATH, DBUS_NAME, "AddMatch", "s", ("type='signal',interface='org.freedesktop.DBus',member='NameOwnerChanged'",))
        self.call(DBUS_NAME, DBUS_PATH, DBUS_NAME, "AddMatch", "s", ("type='signal',interface='com.canonical.dbusmenu',member='LayoutUpdated'",))

    def _next_serial(self):
        with self._lock:
            self._serial += 1
            return self._serial

    def _send(self, raw):
        with self._lock:
            if not self._closed:
                self.sock.sendall(raw)

    def call(self, dest, path, iface, member, sig="", args=(), timeout=5.0):
        serial = self._next_serial()
        ev = threading.Event()
        with self._lock:
            self._pending[serial] = [ev, None, None]
        fields = [(1, ("o", path)), (2, ("s", iface)), (3, ("s", member)), (6, ("s", dest))]
        self._send(_build_msg(1, serial, fields, sig, args))
        if not ev.wait(timeout):
            raise TimeoutError(f"dbus call {dest} {iface}.{member} timed out")
        with self._lock:
            _, ok, val = self._pending.pop(serial)
        if not ok:
            raise RuntimeError(f"dbus error from {dest} {iface}.{member}: {val}")
        return val

    def _emit_signal(self, path, iface, member, sig="", args=()):
        serial = self._next_serial()
        fields = [(1, ("o", path)), (2, ("s", iface)), (3, ("s", member))]
        self._send(_build_msg(4, serial, fields, sig, args))

    def _reply(self, to_serial, dest, sig="", args=()):
        serial = self._next_serial()
        fields = [(5, ("u", to_serial)), (6, ("s", dest))]
        self._send(_build_msg(2, serial, fields, sig, args))

    def _error(self, to_serial, dest, name, text):
        serial = self._next_serial()
        fields = [(4, ("s", name)), (5, ("u", to_serial)), (6, ("s", dest))]
        self._send(_build_msg(3, serial, fields, "s", (text,)))

    def _loop(self):
        while not self._closed:
            r, _, _ = select.select([self.sock, self._stop_r], [], [], 0.5)
            if self._stop_r in r:
                break
            if self.sock not in r:
                continue
            try:
                msg_type, serial, fields, body = _read_msg(self.sock)
            except (EOFError, OSError):
                break
            if msg_type in (2, 3):  # METHOD_RETURN / ERROR
                reply_to = fields.get(5)
                with self._lock:
                    slot = self._pending.get(reply_to)
                if slot is not None:
                    slot[1] = msg_type == 2
                    slot[2] = body
                    slot[0].set()
            elif msg_type == 4:  # SIGNAL
                iface, member = fields.get(2), fields.get(3)
                if iface == DBUS_NAME and member == "NameOwnerChanged" and len(body) >= 3:
                    name, _old, new = body[:3]
                    if not new:
                        with self._lock:
                            self.items = [it for it in self.items if it[0] != name]
                elif iface == MENU_IFACE and member == "LayoutUpdated":
                    with self._lock:
                        self.layout_updates += 1
            elif msg_type == 1:  # METHOD_CALL
                sender = fields.get(7, "")
                iface, member = fields.get(2, ""), fields.get(3, "")
                if iface == PROPS_IFACE and member == "Get" and len(body) == 2:
                    prop = body[1]
                    if prop == "IsStatusNotifierHostRegistered":
                        self._reply(serial, sender, "v", (("b", self.host_registered),))
                    elif prop == "RegisteredStatusNotifierItems":
                        names = [f"{b}{p}" for b, p in self.items]
                        self._reply(serial, sender, "v", (("as", names),))
                    elif prop == "ProtocolVersion":
                        self._reply(serial, sender, "v", (("i", 0),))
                    else:
                        self._error(serial, sender, "org.freedesktop.DBus.Error.InvalidArgs", f"unknown prop {prop}")
                elif iface == WATCHER_NAME and member == "RegisterStatusNotifierItem" and len(body) == 1:
                    arg = body[0]
                    entry = (sender, arg) if arg.startswith("/") else (arg, "/StatusNotifierItem")
                    with self._lock:
                        if entry not in self.items:
                            self.items.append(entry)
                    self._reply(serial, sender)
                    self._emit_signal(WATCHER_PATH, WATCHER_NAME, "StatusNotifierItemRegistered", "s", (arg,))
                elif iface == "org.freedesktop.DBus.Peer" and member == "Ping":
                    self._reply(serial, sender)
                else:
                    self._error(serial, sender, "org.freedesktop.DBus.Error.UnknownMethod", f"{iface}.{member}")

    def drop_host(self):
        self.host_registered = False
        self._emit_signal(WATCHER_PATH, WATCHER_NAME, "StatusNotifierHostUnregistered")

    def restore_host(self):
        self.host_registered = True
        self._emit_signal(WATCHER_PATH, WATCHER_NAME, "StatusNotifierHostRegistered")

    def item_props(self):
        bus_name, path = self.items[0]
        return self.call(bus_name, path, PROPS_IFACE, "GetAll", "s", (ITEM_IFACE,))[0]

    def menu_items(self):
        bus_name, _ = self.items[0]
        self.call(bus_name, "/MenuBar", MENU_IFACE, "AboutToShow", "i", (0,))
        _rev, root = self.call(bus_name, "/MenuBar", MENU_IFACE, "GetLayout", "iias", (0, -1, []))
        return [(child[0], child[1].get("label"), child[1].get("enabled"), child[1].get("type")) for child in root[2]]

    def click_menu(self, item_id):
        bus_name, _ = self.items[0]
        self.call(bus_name, "/MenuBar", MENU_IFACE, "Event", "isvu", (item_id, "clicked", ("s", ""), 0))

    def click_label(self, needle):
        items = self.menu_items()
        found = next((i for i, label, _, _ in items if label and needle in label), None)
        assert found is not None, f"no tray menu item matching {needle!r} in {items!r}"
        self.click_menu(found)

    def activate(self, token=None):
        bus_name, path = self.items[0]
        if token:
            self.call(bus_name, path, ITEM_IFACE, "ProvideXdgActivationToken", "s", (token,))
        self.call(bus_name, path, ITEM_IFACE, "Activate", "ii", (0, 0))

    def close(self):
        if self._closed:
            return
        self._closed = True
        os.write(self._stop_w, b"x")
        self._thread.join(timeout=5)
        self.sock.close()
        os.close(self._stop_r)
        os.close(self._stop_w)
