import os, pathlib, re, sys

import pytest

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from app import Session, webkit
from fewer import Fewer

_session = pytest.StashKey()


def pytest_configure(config):
    config.addinivalue_line("markers", "many(usual): of its variants only the usual one runs, unless all are asked for (fewer.py)")
    config.pluginmanager.register(Fewer(config))


def pytest_terminal_summary(terminalreporter):
    terminalreporter.write_line(f"with {webkit()[0]}")


@pytest.fixture
def apps(request):
    """a Session: apps.start(conf, graph); everything it started is gone after the test"""
    session = Session()
    request.node.stash[_session] = session
    yield session
    session.close()


@pytest.hookimpl(wrapper=True)
def pytest_runtest_makereport(item, call):
    report = yield
    if report.failed and call.when != "teardown" and (session := item.stash.get(_session, None)):
        folder = session.evidence(re.sub(r"\W+", "-", item.name))
        # the notes themselves too: on another computer the folder stays there
        notes = "".join(f"\n{f.parent.name}: {f.read_text()[:3000]}" for f in sorted(folder.glob("*/notes.txt")))
        report.sections.append(("evidence", f"picture, page text and logs: {folder}{notes}"))
    return report


@pytest.fixture
def probe_conf():
    """the driver's own test app; APP_PROBE names the built program"""
    program = os.environ.get("APP_PROBE")
    if not program:
        pytest.fail("APP_PROBE is not set; run tests/app/run")
    return {"cmd": [program, "{graph}"], "ready": "document.getElementById('status').textContent === 'ready'"}
