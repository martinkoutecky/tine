"""The head of a page in each of its forms (chapters 05 and 13): one quiet box, and signs only where one writes."""
import pytest
from test_own_face import go, said
from tinekit import *

pytestmark = pytest.mark.needs("window")

FORMS = {
    "Lines.md": "title:: Lines\ntags:: G\ntine.foo:: x\nicon:: 🌿\nalias:: Un, [[Uno]]\n\n- b\n",
    "Front.md": "---\ntitle: Front\ntags: G\ntine.foo: x\nicon: 🌿\nalias: Deux, [[Duo]]\n---\n- b\n",
    "Words.md": "---\ntags: G\ntitle: Words\nalias: Trois, [[Trio]]\n---\nIntro\n\n- b\n",
    "Orgline.org": "#+title: Orgline\n#+tags: G\n#+tine.foo: x\n#+icon: 🌿\n#+alias: Quatre, [[Quartet]]\n* b\n",
    "Drawer.org": ":PROPERTIES:\n:title: Drawer\n:tags: G\n:tine.foo: x\n:icon: 🌿\n:alias: Cinq, [[Quintet]]\n:END:\n* b\n",
}

# the lines that one sees in the head, and how many boxes they are: one begins where a line has a round corner above
SEEN = """(() => {
  const rows = [...document.querySelectorAll('.split .cm-content .row.Head')].filter((r) => r.getBoundingClientRect().height > 1);
  const ground = (r) => getComputedStyle(r, '::after').backgroundColor;
  const boxes = rows.filter((r) => parseFloat(getComputedStyle(r, '::after').borderTopLeftRadius) > 0 && ground(r) !== 'rgba(0, 0, 0, 0)');
  return [rows.map((r) => r.innerText.replace(/[\\u200b\\ufeff]/g, '').trim()), boxes.length]; })()"""


def test_one_quiet_box_in_every_form(apps):
    app = start(apps, {JOURNAL: "- today\n", **{f"pages/{name}": text for name, text in FORMS.items()}})
    w = app.main
    for name, text in FORMS.items():
        page = name.split(".")[0]
        go(app, page)
        names = text.split("lias")[1].split("\n")[0].lstrip(": ").replace("[[", "").replace("]]", "")
        words = ["Intro"] if "Intro" in text else []
        expect(app, lambda: w.js(SEEN), [["tags: G", f"alias: {names}", *words], 1], f"{name}: one box, and no signs")
        if folder := os.environ.get("PICTURES"):
            app.picture(pathlib.Path(folder, f"{page}.png"))
        assert said(w, ".row.Head .mark.PageLink[data-to]")[-2:] == names.split(", "), "each other name is a link"
        assert app.read(f"pages/{name}") == text


def test_a_line_that_is_no_property_is_told_once(apps):
    app = start(apps, {JOURNAL: "- today\n", "pages/Front.md": "---\nstatus: draft\n---\n- b\n"})
    w = app.main
    go(app, "Front")
    w.click(".row.Head", text="draft")
    w.press("End", "Return")
    w.type("just words")
    w.click(".cm-content .row:not(.Head)", text="b")
    app.wait(lambda: "is no property" in "".join(said(w, ".notices")), "he is told")
    expect(app, lambda: app.read("pages/Front.md"), "---\nstatus: draft\njust words\n---\n- b\n", "it is still there")
