"""The copy of somebody's folder before Tine writes there for the first time, on a real Windows or Mac, by real keys.
TINE_BIN is the program, PICTURES a folder for what the screen showed. The exit code: how much was wrong."""
import ctypes, datetime, os, pathlib, random, shutil, subprocess, sys, tempfile, threading, time

WINDOWS = sys.platform == "win32"
TOP = pathlib.Path(__file__).resolve().parent.parent
TINE = os.path.abspath(os.environ["TINE_BIN"])
WORK = pathlib.Path(tempfile.mkdtemp(prefix="copy ", dir=pathlib.Path.home())).resolve()
PICTURES = pathlib.Path(os.environ.get("PICTURES", WORK / "pictures"))
PICTURES.mkdir(parents=True, exist_ok=True)
LEFT_OUT = (".git/", "logseq/bak/", "logseq/.recycle/", "logseq/.tine-tmp", "logseq/tine-graph-id")
TODAY = f"journals/{datetime.date.today():%Y_%m_%d}.md"
wrong = 0


def say(*words):
    print(*words, flush=True)


def check(is_right, what, more=""):
    global wrong
    wrong += not is_right
    say("right:" if is_right else "WRONG:", what, "" if is_right else more)


if WINDOWS:
    from ctypes import wintypes as w
    user = ctypes.WinDLL("user32", use_last_error=True)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    user.keybd_event.argtypes = [ctypes.c_ubyte, ctypes.c_ubyte, w.DWORD, ctypes.c_size_t]
    user.mouse_event.argtypes = [w.DWORD] * 4 + [ctypes.c_size_t]
    user.SetWindowPos.argtypes = [w.HWND, w.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, w.UINT]
    EACH = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

    def window_of(pid):
        found = []

        def each(window, _):
            its = w.DWORD()
            user.GetWindowThreadProcessId(w.HWND(window), ctypes.byref(its))
            if its.value == pid and user.IsWindowVisible(w.HWND(window)) and user.GetWindowTextLengthW(w.HWND(window)):
                found.append(window)
            return True
        user.EnumWindows(EACH(each), 0)
        return found[0] if found else None

    def to_front(window, pid):
        user.SetWindowPos(window, None, 10, 10, 1000, 640, 0x40)
        user.SetForegroundWindow(w.HWND(window))

    def click():
        user.SetCursorPos(450, 440)
        user.mouse_event(2, 0, 0, 0, 0)
        user.mouse_event(4, 0, 0, 0, 0)

    def press(code, held=None):
        for key, how in [(held, 0), (code, 0), (code, 2), (held, 2)]:
            if key:
                user.keybd_event(key, 0, how, 0)
                time.sleep(0.005)

    def types(text):
        for letter in text:
            press(ord(letter.upper()))

    def quits():
        press(ord("Q"), held=0x11)

    def picture(name):
        script = ("Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Size;"
                  "$i = New-Object Drawing.Bitmap $s.Width, $s.Height; [Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $s);"
                  f"$i.Save('{PICTURES / name}.png')")
        subprocess.run(["powershell", "-NoProfile", "-Command", script])
else:
    def script(text):
        return subprocess.run(["osascript", "-e", f'tell application "System Events" to {text}'], capture_output=True, text=True).stdout.strip()

    def of(pid, text):
        return script(f"tell (first process whose unix id is {pid}) to {text}")

    def window_of(pid):
        return of(pid, "count windows") == "1" or None

    def to_front(window, pid):
        of(pid, "set frontmost to true")
        of(pid, "set position of window 1 to {40, 60}")
        of(pid, "set size of window 1 to {960, 640}")

    def click():
        subprocess.run(["osascript", "-l", "JavaScript", TOP / "tests/first-minute/click-mac.js", "540", "620"])

    def types(text):
        script(f'keystroke "{text}"')

    def quits():
        script('keystroke "q" using command down')

    def picture(name):
        subprocess.run(["screencapture", "-x", PICTURES / f"{name}.png"])


def tree(folder):
    out = {}
    for path in folder.rglob("*"):
        way = path.relative_to(folder).as_posix()
        if path.is_file() and not way.startswith(LEFT_OUT):
            out[way] = path.read_bytes()
    return out


class Tine:
    """It runs with a home of its own, so that it has never seen the folder."""
    def __init__(self, name, graph):
        self.home, self.graph = WORK / f"home {name}", graph
        self.data = self.home / ("local" if WINDOWS else "Library/Application Support") / "net.tine.next"
        self.data.parent.mkdir(parents=True)
        env = {**os.environ, **({"LOCALAPPDATA": str(self.data.parent)} if WINDOWS else {"HOME": str(self.home)})}
        self.began = time.perf_counter()
        self.said = open(WORK / f"{name}.txt", "wb")
        self.it = subprocess.Popen([TINE, "-g", str(graph)], env=env, stdout=self.said, stderr=self.said)

    def now(self):
        return time.perf_counter() - self.began

    def window(self):
        while self.now() < 90:
            if found := window_of(self.it.pid):
                to_front(found, self.it.pid)
                return True
            time.sleep(0.05)
        picture("no-window")
        check(False, "a window within 90 s")

    def copies(self, end="*-first-copy"):
        return sorted((self.data / "backups").glob(f"*/{end}")) if self.data.exists() else []

    def ends(self):
        quits()
        try:
            self.it.wait(30)
        except subprocess.TimeoutExpired:
            check(False, "it ends within 30 s")
            self.it.kill()
        self.said.close()


def within(seconds, asks):
    until = time.perf_counter() + seconds
    while time.perf_counter() < until:
        if found := asks():
            return found
        time.sleep(0.1)


def small(name):
    graph = WORK / name / "Poznámky"
    shutil.copytree(TOP / "fixtures/graphs/notebook", graph)
    (graph / "logseq/custom.css").unlink()  # with it Tine says something about his styles, too
    # it opens with today's journal, where a press of the mouse low in the window is below the last block
    files = {TODAY: b"- first\n", "logseq/config.edn": b"{:meta/version 1}\n", "pages/Příliš žluťoučký kůň.md": "- ďábelské ódy\n".encode(), "pages/held.md": b"- held\n",
             "assets/within/deeper/a picture.png": random.Random(1).randbytes(300_000), "assets/empty.png": b"",
             ".git/HEAD": b"ref: refs/heads/main\n", "logseq/bak/pages/a/old.md": b"- old\n"}
    for way, text in files.items():
        (graph / way).parent.mkdir(parents=True, exist_ok=True)
        (graph / way).write_bytes(text)
    return graph


def only_today(graph):
    """A press low in the window would else land in an older day"""
    for day in (graph / "journals").glob("*.md"):
        if day.name != Path(TODAY).name:
            day.unlink()


def first_time():
    """A folder nobody has opened: the copy is what it was before"""
    graph = small("first")
    only_today(graph)
    before = tree(graph)
    tine = Tine("first", graph)
    if not tine.window():
        return
    time.sleep(12)
    click()
    time.sleep(1)
    types("typedone")
    check(within(20, lambda: b"typedone" in (graph / TODAY).read_bytes()), "what is typed is in the file", (graph / TODAY).read_bytes())
    found = within(20, tine.copies) or []
    picture("first-time")
    check(len(found) == 1, "one copy stands in Tine's folder", str([str(p) for p in tine.data.rglob("*first-copy*")]))
    if found:
        say("   it lies in", found[0])
        copy = tree(found[0])
        other = [way for way in sorted({*before, *copy}) if before.get(way) != copy.get(way)]
        check(not other, f"all {len(before)} files are in it, byte for byte, and no other", str(other[:12]))
        check(not [out for out in (".git", "logseq/bak") if (found[0] / out).exists()], "without .git and logseq/bak")
        check(b"typedone" not in copy.get(TODAY, b""), "what was typed is not in the copy")
        ours = [way for way in before if way != TODAY and before[way] != (graph / way).read_bytes()]
        check(not ours, "the other files of the folder are as they were", str(ours[:12]))
    tine.ends()


def held():
    """Windows: another program holds a note and shares it with nobody"""
    graph = small("held")
    kernel.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, ctypes.c_void_p, w.DWORD, w.DWORD, w.HANDLE]
    kernel.CreateFileW.restype = w.HANDLE
    hand = kernel.CreateFileW(str(graph / "pages/held.md"), 0xC0000000, 0, None, 3, 0, None)
    check(hand not in (None, ctypes.c_void_p(-1).value), "pages/held.md is held open", ctypes.get_last_error())
    tine = Tine("held", graph)
    if not tine.window():
        return
    found = within(40, tine.copies) or []
    time.sleep(6)
    picture("held")
    check(len(found) == 1, "the copy is made all the same", str([str(p) for p in tine.data.rglob("*first-copy*")]))
    if found:
        check(not (found[0] / "pages/held.md").exists(), "the note that was held is not in it")
    notes = [p.read_bytes() for p in tine.data.glob("*/first-copy")]
    check(any(b"held.md" in note for note in notes), "and Tine knows which one is missing (whether it says so: held.png)", str(notes)[:600])
    say("   its note:", str(notes)[:400])
    kernel.CloseHandle(w.HANDLE(hand))
    tine.ends()


def large(name):
    """10,000 notes and 50 pictures, opened for the first time, and he types at once: how long until it is in his file?"""
    graph = WORK / name
    subprocess.run([sys.executable, TOP / "fixtures/make-large-graph.py", graph, "--pages", "10000"], check=True)
    (graph / "assets").mkdir()
    chance = random.Random(2)
    for n in range(50):
        (graph / f"assets/{n}.png").write_bytes(chance.randbytes(300_000))
    only_today(graph)
    (graph / TODAY).write_bytes(b"- first\n")
    began = time.time()
    tine = Tine(name, graph)
    at, is_over = {}, threading.Event()
    notes = sum(1 for _ in (graph / "pages").iterdir())

    def looks():
        while not is_over.is_set():
            part = tine.copies("*-first-copy.unfinished")
            if part:
                at.setdefault("the copy begins", tine.now())
                if "the copy begins" in at and "the notes are copied" not in at and any((part[0] / "assets").glob("*.png")):
                    at["the notes are copied"] = tine.now()
                if "all notes have their names, the flushes follow" not in at and (part[0] / "pages").is_dir() and len(os.listdir(part[0] / "pages")) >= notes:
                    at["all notes have their names, the flushes follow"] = tine.now()
            if tine.copies():
                at.setdefault("the copy is whole", tine.now())
            if "the file has changed" not in at and (graph / TODAY).stat().st_size != 8:
                at["the file has changed"] = tine.now()
            time.sleep(0.02)
    looking = threading.Thread(target=looks)
    looking.start()
    typed = {}
    if tine.window():
        at["a window stands"] = tine.now()
        # a letter is heard as soon as the page is drawn, which nobody tells us; each bears its time
        for letter in "abcdefghijklmnopqrstuvwxyz":
            click()
            typed[letter] = tine.now()
            types(letter)
            if "the file has changed" in at:
                break
            time.sleep(0.25)
        within(180, lambda: "the file has changed" in at and "the copy is whole" in at)
        picture(name)
    time.sleep(10)
    is_over.set()
    looking.join()
    text = (graph / TODAY).read_text(encoding="utf-8")
    came = [letter for letter in typed if letter in text.replace("- first", "", 1)]
    for what, when in sorted(at.items(), key=lambda one: one[1]):
        say(f"   {when:6.2f} s  {what}")
    check(came and "the copy is whole" in at, "it came into the file, and the copy is whole", repr(text))
    others = [str(p.relative_to(graph)) for part in ("journals", "pages") for p in (graph / part).glob("*.md") if p.name != Path(TODAY).name and p.stat().st_mtime > began]
    check(not others, "no other note has changed", str([(way, (graph / way).read_text(encoding="utf-8")[:200]) for way in others[:5]]))
    if came and "the file has changed" in at:
        say(f"NUMBER {name}: {at['the file has changed'] - typed[came[0]]:.2f} s from the first letter heard ('{came[0]}', at {typed[came[0]]:.2f} s) "
            f"to the file; the copy took {at.get('the copy is whole', 0) - at.get('the copy begins', 0):.2f} s")
    tine.ends()


def writes_alone(name):
    """What the drive itself takes for the same: 500 small files written and flushed, one after the other"""
    folder = WORK / name
    folder.mkdir()
    began = time.perf_counter()
    for n in range(500):
        with open(folder / f"{n}.md", "wb") as file:
            file.write(b"- a note\n" * 60)
            file.flush()
            os.fsync(file.fileno())
    say(f"   the drive: {(time.perf_counter() - began) * 2:.2f} ms for a small file with its flush, one after the other")


def defender(is_on):
    subprocess.run(["powershell", "-NoProfile", "-Command", f"(Get-MpPreference).ExclusionPath | ForEach-Object {{ Remove-MpPreference -ExclusionPath $_ }}; Set-MpPreference -DisableRealtimeMonitoring ${str(not is_on).lower()}; Start-Sleep 8;"
                    "'   Windows looks through files as they are written: ' + (Get-MpComputerStatus).RealTimeProtectionEnabled; "
                    "'   left out of that: ' + ((Get-MpPreference).ExclusionPath -join ', ')"])


for step in [first_time] + [held] * WINDOWS:
    say("=====", step.__name__)
    step()
say("===== large")
writes_alone("drive")
large("large-1")
large("large-2")
if WINDOWS:
    say("===== large, and Windows looks through each file, as on most computers")
    defender(True)
    writes_alone("drive-watched")
    large("large-watched")
for path in sorted(WORK.glob("*.txt")):
    if said := path.read_text(encoding="utf-8", errors="replace").strip():
        say("--- the program said,", path.stem + ":", said[:1500])
say("===== wrong:", wrong)
sys.exit(wrong)
