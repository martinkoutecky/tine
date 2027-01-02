"""Finishing a repeating task in the real window (06, S113): the key, the file, one Undo."""
from tinekit import *


def test_s113_the_key_moves_the_date_on_and_one_undo_takes_it_back(apps):
    week = TODAY + datetime.timedelta(days=7)
    before = "- DOING water\n  SCHEDULED: <2026-03-02 Mon .+1w>\n"
    app = boot(apps, apps.graph({JOURNAL: before}))
    app.wait(lambda: rows(app.main) and "water" in rows(app.main)[0], "today is shown")
    end_of(app.main, "water")
    app.main.press("ctrl+Return")
    app.wait(lambda: f"SCHEDULED: <{week:%Y-%m-%d %a} .+1w>" in app.read(JOURNAL), "the date is a week on")
    text = app.read(JOURNAL)
    assert outline(text)[0].splitlines()[0] == "LATER water", text  # the habit of a graph that says none
    assert '* State "DONE" from "DOING" [' in text, text
    app.main.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == before, "the file is as it was")
