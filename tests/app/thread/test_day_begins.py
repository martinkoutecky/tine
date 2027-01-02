"""A day begins with its template, once (chapter 06, row 38). What happens with several devices and crashes: `authority/tests/today.rs`."""
import pytest

from test_dates import day
from tinekit import *

pytestmark = pytest.mark.needs("window")

CONFIG = 'logseq/config.edn'
FILES = {CONFIG: '{:default-templates {:journals "daily"}}\n',
         "pages/Templates.md": "- Day\n  template:: Daily\n  template-including-parent:: false\n\t- Morning of <% today %>\n\t\t- weigh in\n",
         f"journals/{day(-1):%Y_%m_%d}.md": "- of yesterday\n"}


def shown(app):
    return [r for r in rows(app.main)][:2]


def test_today_begins_with_its_template_which_is_no_doing_of_his(apps):
    app = start(apps, FILES)
    app.wait(lambda: (app.read(JOURNAL) or "").startswith("- Morning of [["), "it is in the file")
    begun = app.read(JOURNAL)
    assert begun.endswith("]]\n\t- weigh in\n")
    end_of(app.main, "weigh in")
    app.type(" at 7")
    app.wait(lambda: app.read(JOURNAL) == begun.replace("weigh in", "weigh in at 7"), "one writes in it")
    app.press("ctrl+z", "ctrl+z", "ctrl+z")  # two words, and there is nothing else
    app.wait(lambda: app.read(JOURNAL) == begun, "the letters are taken back")
    app.main.settle()
    assert app.read(JOURNAL) == begun, "and the template stays"


def test_what_stands_there_already_stays_and_gets_no_template(apps):
    app = start(apps, FILES | {JOURNAL: "- begun on the telephone\n"})
    end_of(app.main, "telephone")
    app.type(" at 7")
    app.wait(lambda: app.read(JOURNAL) == "- begun on the telephone at 7\n", "only what was written")


def test_a_template_that_is_not_there_is_told_once(apps):
    app = start(apps, FILES | {CONFIG: '{:default-templates {:journals "weekly"}}\n'})
    app.wait(lambda: "weekly" in app.main.js("document.body.textContent"), "its name is told")
    app.main.settle()
    assert app.read(JOURNAL) in (None, ""), "and nothing is put there"
    assert not app.main.js("[...document.querySelectorAll('.notices button')].some(b => b.textContent === 'Insert it now')")
    write(app.graph, "pages/Later.md", "- Week\n  template:: weekly\n  template-including-parent:: false\n\t- plan\n")
    app.wait(lambda: app.main.js("[...document.querySelectorAll('.notices button')].some(b => b.textContent === 'Insert it now')"), "it has come by sync, and the same notice offers it")
    app.main.js("[...document.querySelectorAll('.notices button')].find(b => b.textContent === 'Insert it now').click()")
    app.wait(lambda: app.read(JOURNAL) == "- plan\n", "it stands on the day")
    assert not app.main.js("document.querySelector('.notices').textContent.includes('weekly')"), "and the notice has gone"
