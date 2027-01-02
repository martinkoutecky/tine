"""pytest in three lanes beside each other, each with every third test: `python3 tests/app/lanes.py ARGS OF PYTEST`.
For the second computer, where a run has six cores; the tests wait much and compute little. What a test ended with is
told at once (a run that is cut off has named what was red till then), what it said when its lane is through."""
import os, re, subprocess, sys, threading

import pytest

LANES = 3
RESULT = re.compile(r"(PASSED|FAILED|ERROR|SKIPPED|XFAIL|XPASS)\b.*\[ *\d+%\]$")


@pytest.hookimpl(wrapper=True)
def pytest_collection_modifyitems(config, items):
    """As a plugin of pytest, in each lane: after all that chooses tests (-k, fewer.py and the like)."""
    yield
    nth = int(os.environ["LANE"])
    config.hook.pytest_deselected(items=[x for i, x in enumerate(items) if i % LANES != nth])
    items[:] = items[nth::LANES]



def main(args):
    turn, codes = threading.Lock(), {}

    def lane(nth):
        env = dict(os.environ, LANE=str(nth), PYTHONPATH=os.pathsep.join([os.path.dirname(os.path.realpath(__file__)), os.environ.get("PYTHONPATH", "")]), PYTHONUNBUFFERED="1")
        p = subprocess.Popen([sys.executable, "-m", "pytest", "-p", "lanes", "-v", *args], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        rest = []
        for line in p.stdout:
            if RESULT.search(line):
                with turn:
                    print(line, end="", flush=True)
            else:
                rest.append(line)
        codes[nth] = p.wait()
        with turn:
            print(f"===== lane {nth + 1} of {LANES}\n{''.join(rest)}", flush=True)

    lanes = [threading.Thread(target=lane, args=(n,)) for n in range(LANES)]
    for t in lanes:
        t.start()
    for t in lanes:
        t.join()
    ends = {c for c in codes.values() if c != 5}  # 5: a lane that has no test, for there are fewer than three
    return max(ends) if ends else 5


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
