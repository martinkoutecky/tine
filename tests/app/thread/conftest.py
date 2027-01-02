import os, pathlib, sys

import pytest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import offers, tinekit
from app import Home

Home.told = {"TINE_TEST_COPY": "no"}  # of each new graph, before the first write: only test_first_copy.py is about that


def pytest_configure(config):
    config.addinivalue_line("markers", "needs(*names): if the program does not offer this (offers.py), the first test fails and the others are skipped")


told = set()


def pytest_runtest_setup(item):
    for mark in item.iter_markers("needs"):
        for name in mark.args:
            if why := offers.missing(name):
                is_new = name not in told
                told.add(name)
                (pytest.fail if is_new else pytest.skip)(f"not offered: {name} ({why})")


def pytest_collection_modifyitems(config, items):
    """without a program these are skipped (the driver's own tests run beside them); the judges need none.
    COMPOSED=1: only those that ask for real input methods, wherever they stand"""
    here = pathlib.Path(__file__).resolve().parent
    if os.environ.get("COMPOSED"):
        asks = lambda item: any("input-methods.sh" in mark.kwargs.get("reason", "") for mark in item.iter_markers("skipif"))
        config.hook.pytest_deselected(items=[item for item in items if not asks(item)])
        items[:] = filter(asks, items)
    for item in items:
        if here in pathlib.Path(item.fspath).parents and not tinekit.TINE_BIN and "judges" not in str(item.fspath):
            item.add_marker(pytest.mark.skip(reason="TINE_BIN is not set: no program to check"))


@pytest.fixture
def cli(apps):
    """cli(graph, app=None) -> Cli of that app's user, or of a new one; its servers end with the test"""
    made = []

    def make(graph, app=None, **env):
        made.append(tinekit.Cli(app.home if app else apps.home(), graph, **env))
        return made[-1]

    yield make
    for c in made:
        c.close()
