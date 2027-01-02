"""The core answers late, and he doesn't wait: he types for a place, goes on to another, comes back. What he typed stands where it was
meant for, what he looks at is what the tab says, and the window closes (W6, W7)."""
import pytest

from test_frame import tabs
from tinekit import *

pytestmark = pytest.mark.needs("window")
QUICK, TEA = "pages/Quick.md", "pages/Tea.md"
FILES = {JOURNAL: "- one two\n- to [[Quick]]\n- to [[Tea]]\n", QUICK: "- quick\n", TEA: "- green\n"}


class Gate:
    """what the core says is held back from `shut` to `open`"""
    def __init__(self, tmp_path):
        self.path = tmp_path / "gate"
        self.open()

    def open(self):
        self.path.write_text("")

    def shut(self):
        self.path.unlink()


def goes(app, name, row=None):
    """by the mouse, as a key waits for what has not come; `row`: what stands there"""
    app.main.click(".cm-content .PageLink", text=name)
    app.wait(lambda: rows(app.main)[:1] == [row], f"{name} is there")


def test_letters_for_the_journal_stand_there_though_he_went_on_before_its_days_came(apps, tmp_path):
    gate = Gate(tmp_path)
    app = start(apps, FILES, TINE_TEST_HELD_ASKED=f"Days:{gate.path}")
    w = app.main
    goes(app, "Quick", "quick")
    gate.shut()
    w.click(".side.left button", text="Journals")
    app.type("kept")
    app._keys_pending = False  # the barrier before a click is a key, and that waits too
    w.click(".side.left button", text="All pages")
    time.sleep(1)
    gate.open()
    has(app, ["one two", "to [[Quick]]", "to [[Tea]]", "kept"])
    still(app)
    assert app.close() == 0


def test_what_has_not_come_is_not_written_on_under_its_name(apps, tmp_path):
    """Escape gives back what was typed for it. Then the page before it is still to be seen, and the tab has the new name already."""
    gate = Gate(tmp_path)
    app = start(apps, FILES, held=f'"Quick":{gate.path}')
    w = app.main
    gate.shut()
    w.click(".cm-content .PageLink", text="Quick")
    app.type("mine")
    app.wait(lambda: any("Quick is still on its way" in n for n in notices(w)), "he is told")
    w.settle()
    app.press("Escape")
    app.wait(lambda: "mine" in " ".join(notices(w)), "they are offered back")
    app._keys_pending = False
    in_text(w, "one two", at=(1, 0.5))
    app.type("more")
    still(app)
    assert outline(app.read(JOURNAL)) == ["one two", "to [[Quick]]", "to [[Tea]]"], tabs(w)
    gate.open()
    app.wait(lambda: rows(w)[:1] == ["quick"], "it comes all the same")
    still(app)
    assert outline(app.read(JOURNAL)) == ["one two", "to [[Quick]]", "to [[Tea]]"]


@pytest.mark.parametrize("goes_on", [False, True])
def test_letters_behind_an_undo_stand_where_it_has_put_the_cursor(apps, tmp_path, goes_on):
    gate = Gate(tmp_path)
    app = start(apps, FILES, held=f"Accepted(:{gate.path}")
    w = app.main
    end_of(w, "one two")
    app.press(*["BackSpace"] * 4)
    has(app, ["one", "to [[Quick]]", "to [[Tea]]"])
    gate.shut()
    app.press("ctrl+z")
    app.type("x")
    app._keys_pending = False
    if goes_on:
        w.click(".cm-content .PageLink", text="Quick")
        app.wait(lambda: rows(w)[:1] == ["quick"], "Quick is there")
    time.sleep(1)
    gate.open()
    has(app, ["one twox", "to [[Quick]]", "to [[Tea]]"])


def test_letters_for_a_box_that_has_not_come_are_his_again_when_he_goes_on(apps, tmp_path):
    """it never comes then: in the text they would be what he never wrote there"""
    gate = Gate(tmp_path)
    app = start(apps, FILES, TINE_TEST_HELD_ASKED=f"Named:{gate.path}")
    w = app.main
    end_of(w, "one two")
    app.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "all commands")
    app.type("set page icon")
    app.wait(lambda: w.js("document.querySelectorAll('.picker [role=option]').length") == 1, "it is found")
    gate.shut()
    app.press("Return")
    app.type("mine")
    app._keys_pending = False
    w.click(".side.left button", text="All pages")
    app.wait(lambda: "mine" in " ".join(notices(w)), "they are offered back")
    gate.open()
    still(app)
    assert outline(app.read(JOURNAL)) == ["one two", "to [[Quick]]", "to [[Tea]]"]
    assert not w.js("!!document.querySelector('[role=dialog]')")


def test_a_row_goes_from_one_answer_to_the_next(apps):
    """its page is let go by the one and shown by the other, and no core is told between them"""
    jobs = "pages/Jobs.md"
    app = start(apps, {JOURNAL: "- {{query (task TODO)}}\n- {{query (task DOING)}}\n- last\n", jobs: "- TODO call\n"})
    w = app.main
    app.wait(lambda: any("call" in r for r in rows(w)), "the first has it")
    for state in ("DOING", "TODO", "DOING", "TODO"):
        write(app.graph, jobs, f"- {state} call\n")
        app.wait(lambda: any(state in r and "call" in r for r in rows(w)), f"it stands in the other: {state}")
