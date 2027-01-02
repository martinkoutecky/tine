"""What the program under test offers at all, found out once in a run, within seconds. Of the tests that wait for something
absent the first fails with that reason, and the others are skipped instead of waiting out their limits."""
import functools, subprocess, time

from app import Session
from tinekit import *


def _window(apps):
    start(apps, "- one\n")


def _second(apps):
    second_window(start(apps, "- one\n"), like=False)


def _joins(apps):
    app = start(apps, "- one\n")
    end_of(app.main, "one")
    write(app.graph, JOURNAL, "- one\n- two\n")
    app.wait(lambda: rows(app.main) == ["one", "two"], "a line another program added is shown in the window that has the cursor", 5)


def _shared(apps):
    app = start(apps, "- one\n")
    other = second_window(app, like=False)
    end_of(app.main, "one")
    app.type("x")
    app.wait(lambda: rows(other) == ["onex"], "what is typed in one window is shown in the other", 5)


def _links(apps):
    app = start(apps, {JOURNAL: "- [[Other]]\n", "pages/Other.md": "- there\n"})
    app.click(text="Other")
    app.wait(lambda: rows(app.main)[:1] == ["there"], "a click on a link opens the page", 5)


def _days(apps):
    app = start(apps, {JOURNAL: "- today\n", YESTERDAY: "- yesterday\n"})
    app.wait(lambda: "yesterday" in rows(app.main), "the day before is shown under today", 5)


def _composing(apps):
    from test_composition import LANGS, compose, keyboard
    app = keyboard(apps, {JOURNAL: "- one\n"})
    end_of(app.main, "one")
    compose(app, "en", app.main)


def _save_switch(apps):
    app = start(apps, "- one\n", save_ms=2000)
    end_of(app.main, "one")
    app.type("x")
    app.wait(lambda: saving(app.graph), "TINE_TEST_SAVE_MS holds a temporary file in logseq/.tine-tmp", 5)


def _command_line(apps):
    graph = apps.graph({"logseq/config.edn": "{}\n"})
    cli = Cli(apps.home(), graph)
    code, _, err = cli("add", "one", "--page", "a", limit=8)
    assert code == 0 and "one" in (graph / "pages/a.md").read_text(), f"`tine add`: exit {code}, {err}"


def _serve(apps):
    cli = Cli(apps.home(), apps.graph({"logseq/config.edn": "{}\n"}))
    try:
        cli.serve(limit=5)
    finally:
        cli.close()


ALL = {"window": _window, "second window": _second, "joins": _joins, "shared windows": _shared, "links": _links, "journal days": _days,
       "composing": _composing, "save switch": _save_switch, "command line": _command_line, "serve": _serve}
# what each needs before it is worth asking
FIRST = {"second window": "window", "joins": "window", "shared windows": "second window", "links": "window", "journal days": "window", "composing": "window",
         "save switch": "window", "serve": "command line"}


@functools.cache
def missing(name):
    """None if it is there, else why not, in one line"""
    if name in FIRST and missing(FIRST[name]):
        return f"no {FIRST[name]}"
    session = Session()
    try:
        ALL[name](session)
    except Exception as e:  # whatever stops it from being there is the reason
        seen = session.evidence("offers-" + name.replace(" ", "-")) if session.apps else "no window"
        return f"{type(e).__name__}: {e}".split("\n")[0][:200] + f"; {seen}"
    finally:
        session.close()
