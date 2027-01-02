"""Reads the pages of a WebKitGTK app through its remote inspector (WEBKIT_INSPECTOR_SERVER), without taking control of it.

The protocol is WebKit's own (RemoteInspectorServer.cpp and SocketConnection.cpp, read at 2.50.6; 2.54.5 speaks it, too): a message is
4 bytes of length (big endian), 1 byte of flags (1 = little endian), a name ending in NUL, and a GVariant.
It is internal to WebKit, so a new WebKitGTK may change it; the driver's own tests show that at once.
"""
import json, socket, struct, time


class Gone(Exception):
    """the page or the app is no longer there"""


def _offset_size(n):
    return 1 if n <= 0xFF else 2 if n <= 0xFFFF else 4


def _string(b, at):
    end = b.index(b"\0", at)
    return b[at:end].decode("utf-8", "replace"), end + 1


def _targets(body):
    """(t a(tsssb)) -> connection id, {target id: (type, title, url)}"""
    (connection,), array = struct.unpack("<Q", body[:8]), body[8:]
    out = {}
    if array:
        width = _offset_size(len(array))
        table = int.from_bytes(array[-width:], "little")
        ends = [int.from_bytes(array[i:i + width], "little") for i in range(table, len(array), width)]
        start = 0
        for end in ends:
            item = array[start:end]
            (target,) = struct.unpack("<Q", item[:8])
            kind, at = _string(item, 8)
            title, at = _string(item, at)
            url, at = _string(item, at)
            out[target] = (kind, title, url)
            start = (end + 7) & ~7
    return connection, out


class Inspector:
    def __init__(self, port, limit=20.0):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=limit)
        self.buffer = b""
        self.lists = {}  # connection -> {target id: (type, title, url)}; each of the app's processes reports its own
        self.pages = {}  # (connection, target id) -> Page, once attached
        self.limit = limit
        self._send("SetupInspectorClient", b"\0")  # (ay): an empty hash, so the reply carries the commands; unused

    def close(self):
        self.sock.close()

    def _send(self, name, body):
        data = name.encode() + b"\0" + body
        try:
            self.sock.sendall(struct.pack(">IB", len(data), 1) + data)
        except OSError as e:
            raise Gone(f"inspector: {e}") from None

    def pump(self, wait=0.0):
        """takes in what has arrived; waits at most `wait` seconds for the first byte"""
        self.sock.settimeout(wait or 0.000001)
        try:
            while True:
                got = self.sock.recv(1 << 20)
                if not got:
                    raise Gone("inspector: the app closed the connection")
                self.buffer += got
                self.sock.settimeout(0.000001)
        except (TimeoutError, BlockingIOError):
            pass
        except OSError as e:
            raise Gone(f"inspector: {e}") from None
        while len(self.buffer) >= 5:
            size, _ = struct.unpack(">IB", self.buffer[:5])
            if len(self.buffer) < 5 + size:
                break
            data, self.buffer = self.buffer[5:5 + size], self.buffer[5 + size:]
            name, _, body = data.partition(b"\0")
            self._take(name.decode(), body)

    def _take(self, name, body):
        if name == "SetTargetList":
            connection, targets = _targets(body)
            self.lists[connection] = targets
            for key in [k for k in self.pages if k[0] == connection and k[1] not in targets]:
                self.pages.pop(key).alive = False
        elif name == "SendMessageToFrontend":
            if page := self.pages.get(struct.unpack("<QQ", body[:16])):
                page._take(json.loads(body[16:].rstrip(b"\0")))

    def web_pages(self):
        """keys of the web views the app has now, oldest first"""
        self.pump()
        return sorted((c, t) for c, targets in self.lists.items() for t, (kind, _, _) in targets.items() if kind == "WebPage")

    def page(self, key):
        if key not in self.pages:
            self.pages[key] = page = Page(self, key)
            self._send("Setup", struct.pack("<QQ", *key))
            page._ready()
            if not page.alive:
                raise Gone("the page was closed")  # while it said that it is ready
        return self.pages[key]


class Page:
    """one web view"""

    def __init__(self, inspector, key):
        self.i, self.key, self.alive = inspector, key, True
        self.inner = None  # the inspector's own name of the page's current document process
        self.replies = {}
        self.console = []  # (level, text) of console calls and uncaught errors
        self.seq = 0

    def again(self):
        """its process has died and it was loaded again: the inspector doesn't say so by itself"""
        self.i._send("FrontendDidClose", struct.pack("<QQ", *self.key))
        self.inner = None
        self.i._send("Setup", struct.pack("<QQ", *self.key))
        self._ready()

    def _wait(self, done, what, limit=None):
        limit = limit or self.i.limit
        end = time.monotonic() + limit
        while not done():
            if not self.alive:
                raise Gone("the page was closed")
            if time.monotonic() > end:
                raise TimeoutError(f"inspector: no {what} within {limit} s")
            self.i.pump(0.05)

    def _ready(self):
        self._wait(lambda: self.inner, "page target")

    def _take(self, m):
        method, params = m.get("method"), m.get("params", {})
        if method == "Target.targetCreated":
            info = params["targetInfo"]
            if info.get("type") == "page" and not info.get("isProvisional"):
                self._use(info["targetId"])
        elif method == "Target.didCommitProvisionalTarget":  # a reload or a navigation changed the process
            self._use(params["newTargetId"])
        elif method == "Target.dispatchMessageFromTarget":
            self._inside(json.loads(params["message"]))

    def _use(self, inner):
        self.inner = inner
        self._post("Console.enable", {})

    def _inside(self, m):
        if "id" in m:
            self.replies[m["id"]] = m
        elif m.get("method") == "Console.messageAdded":
            msg = m["params"]["message"]
            where = f" ({msg.get('url')}:{msg.get('line')})" if msg.get("url") else ""
            self.console.append((msg.get("level"), msg.get("text", "") + where))

    def _post(self, method, params):
        self.seq += 1
        seq = self.seq
        inner = json.dumps({"id": seq, "method": method, "params": params})
        outer = json.dumps({"id": seq, "method": "Target.sendMessageToTarget", "params": {"targetId": self.inner, "message": inner}})
        self.i._send("SendMessageToBackend", struct.pack("<QQ", *self.key) + outer.encode() + b"\0")
        return seq

    def _ask(self, expression):
        def post(what):
            return self.inner, self._post("Runtime.evaluate", {"expression": what, "returnByValue": True, "doNotPauseOnExceptionsAndMuteConsole": True})

        asked, seq = post(expression)

        def answered():
            nonlocal asked, seq
            if seq not in self.replies and self.inner != asked:  # the page has another process now: whoever was asked is gone
                asked, seq = post(expression)
            return seq in self.replies

        try:
            self._wait(answered, "answer")
        except TimeoutError as e:
            _, second = post("1")
            try:
                self._wait(lambda: second in self.replies, "answer", 3)
            except TimeoutError:
                raise TimeoutError(f"{e}, nor to a second question: the page stands still") from None
            raise TimeoutError(f"{e}, but to a second question: the first one was lost, or takes so long") from None
        return self.replies.pop(seq)

    def evaluate(self, expression):
        """the value of a JavaScript expression, as JSON can carry it"""
        self.i.pump()
        reply = self._ask(expression)
        if "error" in reply:
            raise RuntimeError(f"inspector: {reply['error']}")
        result = reply["result"]
        if result.get("wasThrown"):
            raise RuntimeError(f"in the page: {result['result'].get('description')}")
        return result["result"].get("value")
