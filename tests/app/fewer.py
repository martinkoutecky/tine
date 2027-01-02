"""What a run of the app's tests may leave out, and says so at its end, each with how to have it all the same:

- variants: of a test marked `many("USUAL")` only the variant of that name runs (without a name the first), with VARIANTS=all,
  FULL=1 or SEEDS all of them, as in bin/beside. One that is named whole, test_x.py::test_y[a-b], runs always.
- green already: with RUN_GREEN=FOLDER (bin/build sets it) a test that has passed today with the same program, the same files
  of tests and the same switches isn't run again. AGAIN=1 runs it.
- the limit: RUN_ENDS is the time at which bin/build or bin/second ends the run. Some time before it no new test begins, and the
  run ends by itself with 124, or with 1 if something was red. The same command again goes on where it ended, as what was green is left out.
"""
import functools, hashlib, os, pathlib, re, time

import pytest

HERE = pathlib.Path(__file__).resolve().parent
ENDS = float(os.environ.get("RUN_ENDS") or "inf")
MARGIN = 60.0  # seconds: most tests take under 20; what is longer than all before it in this run is reckoned with, too
SWITCHES = "ROUNDS GAPS SEED SEEDS STEPS KILL_SEEDS STRESS_SECONDS ONLY SHORTEN FULL COMPOSED TINE_RELEASE APP_WEBKIT APP_SCREEN HAND".split()


@functools.cache
def _sum(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


@functools.cache
def _stands_on(path):
    """the test file, those it imports from, and everything here that is no test file"""
    found, left = set(), [pathlib.Path(path)]
    while left:
        file = left.pop()
        if file not in found and file.exists():
            found.add(file)
            left += [file.parent / f"{name}.py" for name in re.findall(r"^\s*(?:from|import) (test_\w+)", file.read_text(), re.M)]
    found |= {p for folder in (HERE, HERE / "thread", HERE / "thread/standin") for p in folder.glob("*") if p.is_file() and not p.name.startswith("test_")}
    return "".join(_sum(p) for p in sorted(found)) + _fixtures()


@functools.cache
def _fixtures():
    return "".join(_sum(p) for p in sorted((HERE.parent.parent / "fixtures").rglob("*")) if p.is_file())


class Fewer:
    def __init__(self, config):
        self.config, self.variants, self.green, self.left, self.longest, self.passed = config, {}, 0, [], 0.0, set()
        folder, program = os.environ.get("RUN_GREEN"), os.environ.get("TINE_BIN")
        self.list = pathlib.Path(folder, time.strftime("green-%Y%m%d")) if folder and program and not os.environ.get("TIMES") else None
        self.known = set(self.list.read_text().split()) if self.list and self.list.exists() else set()

    def key(self, item):
        switches = [f"{s}={os.environ[s]}" for s in SWITCHES if os.environ.get(s)]
        said = [_sum(os.environ["TINE_BIN"]), _stands_on(str(item.path)), item.name, *switches]
        return hashlib.sha256("\0".join(said).encode()).hexdigest()

    @pytest.hookimpl(trylast=True)  # after -k and the like
    def pytest_collection_modifyitems(self, items):
        out, usual = [], {}
        if not (os.environ.get("FULL") or os.environ.get("SEEDS") or os.environ.get("VARIANTS") == "all"):
            named = {a.rsplit("/", 1)[-1] for a in self.config.args if a.endswith("]")}
            for item in items:
                if (mark := item.get_closest_marker("many")) and hasattr(item, "callspec") and item.nodeid.rsplit("/", 1)[-1] not in named:
                    usual.setdefault(item.nodeid.split("[")[0], []).append((item.callspec.id in mark.args, item))
        for test, of in usual.items():
            stays = next((i for is_usual, i in of if is_usual), of[0][1])
            out += [i for _, i in of if i is not stays]
            if len(of) > 1:
                self.variants[test.rsplit("/", 1)[-1]] = len(of) - 1
        gone = set(out)
        if self.known and not os.environ.get("AGAIN"):
            green = [i for i in items if i not in gone and self.key(i) in self.known]
            self.green = len(green)
            gone |= set(green)
        if gone:
            self.config.hook.pytest_deselected(items=[i for i in items if i in gone])
            items[:] = [i for i in items if i not in gone]

    @pytest.hookimpl(wrapper=True)
    def pytest_runtest_protocol(self, item):
        begun = time.monotonic()
        try:
            return (yield)
        finally:
            self.longest = max(self.longest, time.monotonic() - begun)
            session, at = item.session, item.session.items.index(item)
            if time.time() + max(MARGIN, 1.5 * self.longest) > ENDS and (left := session.items[at + 1:]):
                self.left = left
                session.shouldstop = "the limit of this run is near"

    def pytest_runtest_logreport(self, report):
        if self.list and report.when == "call" and report.passed:
            self.passed.add(report.nodeid)

    @pytest.hookimpl(trylast=True)
    def pytest_runtest_teardown(self, item):
        if item.nodeid in self.passed:  # at once: a run may be ended from outside
            self.list.parent.mkdir(parents=True, exist_ok=True)
            with open(self.list, "a") as f:
                f.write(self.key(item) + "\n")

    @pytest.hookimpl(trylast=True)
    def pytest_sessionfinish(self, session, exitstatus):
        if self.left:
            session.exitstatus = 1 if session.testsfailed else 124
        elif exitstatus == 5 and self.green:
            session.exitstatus = 0  # nothing was left to do

    def pytest_terminal_summary(self, terminalreporter):
        say = terminalreporter.write_line
        for test, n in self.variants.items():
            say(f"LEFT OUT: {n} more variants of {test}; VARIANTS=all runs them, and bin/beside does")
        if self.green:
            say(f"LEFT OUT: {self.green} tests were green today with this program and these tests; AGAIN=1 runs them")
        if self.left:
            say(f"ENDED before its limit: {len(self.left)} tests were not run; the same command again goes on there:")
            for item in self.left:
                say(f"  not run: {item.nodeid}")
