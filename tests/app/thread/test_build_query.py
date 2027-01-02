"""Chapter 08, S156. A condition is a view of its own letters."""
import pytest
from test_queries import begin, heads, picture
from tinekit import JOURNAL, boot, end_of, expect, in_text, rows, write

pytestmark = pytest.mark.needs("window")


def build(app):
    app.wait(lambda: heads(app.main), "a query")
    app.main.click(".query .build")
    app.wait(lambda: app.main.js("!!document.querySelector('.builder select')"), "a sentence")


def choose(app, label, words):
    app.main.js(f"""(() => {{
      const field = document.querySelector('.builder select[aria-label="{label}"]');
      const option = [...field.options].find(o => o.textContent === {words!r});
      field.value = option.value;
      field.dispatchEvent(new Event('change', {{bubbles:true}}));
    }})()""")


def test_one_condition(apps):
    text = '- Š ∙ {{query (and   (task TODO) (or  (task TODO)  (content-regex "dig")))  {:title "Work"}}}\n'
    app = begin(apps, **{JOURNAL: text})
    build(app)
    choose(app, "Task", "DONE")
    expect(app, lambda: app.read(JOURNAL), text.replace("TODO", "DONE", 1), "only the first occurrence")
    expect(app, lambda: heads(app.main)[1], "0 results", "results follow")
    app.main.click(".builder .why")
    app.wait(lambda: "without" in app.main.js("document.querySelector('.builder').innerText"), "the counts")
    picture(app, "build-query")
    app.press("ctrl+z")
    expect(app, lambda: app.read(JOURNAL), text, "Undo")


def test_empty_and_keyboard(apps):
    app = begin(apps, **{JOURNAL: "- {{query }}\n"})
    build(app)
    choose(app, "Add condition", "Text")
    app.wait(lambda: app.main.js("document.activeElement.matches('.builder input')"), "a value")
    app.type("mend")
    expect(app, lambda: app.main.js("document.activeElement.value"), "mend", "all letters went to the value")
    app.press("Return")
    expect(app, lambda: app.read(JOURNAL), '- {{query "mend"}}\n', "only the value")
    expect(app, lambda: heads(app.main)[1], "1 result", "the new condition")


def test_file_changes_with_the_builder_open(apps):
    text = "- {{tine-query @block and task = 'TODO' and any(children, task = 'DONE')  {:title \"Old\"}}}\n"
    app = begin(apps, **{JOURNAL: text})
    build(app)
    new = text.replace("TODO", "DONE").replace("Old", "New")
    write(app.graph, JOURNAL, new)
    expect(app, lambda: heads(app.main)[0], "New", "the external title")
    expect(app, lambda: app.main.js("""document.querySelector('.builder select[aria-label="Task"]')?.value"""), "DONE", "the new row")
    choose(app, "Task", "TODO")
    expect(app, lambda: app.read(JOURNAL), new.replace("DONE", "TODO", 1), "only this condition changes")


def test_broken_text_and_changed_title_survive_restart(apps):
    text = '- {{query (task TODO) {:title "Old"}}}\n- after\n'
    app = begin(apps, **{JOURNAL: text})
    build(app)
    app.main.click(".builder button", text="Edit as text")
    app.wait(lambda: "(task TODO)" in rows(app.main)[0], "the text")
    app.press("Home", *(["Right"] * len("{{query (task TODO")))
    app.type("x")
    in_text(app.main, "after")
    broken = text.replace("TODO", "TODOx")
    expect(app, lambda: app.read(JOURNAL), broken, "the mistake is in the block")
    app.wait(lambda: "TODOx" in str(heads(app.main)), "the mistaken word")
    changed = broken.replace("Old", "New")
    write(app.graph, JOURNAL, changed)
    app.wait(lambda: heads(app.main)[0] == "New", "a change of title")
    assert app.close() == 0
    again = boot(apps, app.graph)
    again.wait(lambda: "TODOx" in str(heads(again.main)), "the error on reopening")
    assert heads(again.main)[0] == "New"
    assert again.read(JOURNAL) == changed


def test_kinds_counts_and_text_mode(apps):
    text = "- {{tine-query @block and prop('cost') > 5 and task = 'DONE'}}\n- after\n"
    app = begin(apps, **{JOURNAL: text, "pages/cost.md": "tine.type:: number\n",
                        "pages/Boats.md": "- TODO ferry\n  cost:: 9\n- small\n  cost:: many\n"})
    build(app)
    shown = lambda: app.main.js("document.querySelector('.builder').innerText")
    app.wait(lambda: "1 value does not fit" in shown(), "declared kind and bad example")
    app.main.click(".builder .why")
    app.wait(lambda: "0 alone · 1 without this" in shown(), "there is a ferry without the task condition")
    app.main.click(".builder input")
    app.press("ctrl+a")
    app.type("10")
    app.press("Return")
    expect(app, lambda: app.read(JOURNAL), text.replace("> 5", "> 10"), "a numeric comparison")
    app.main.click(".builder button", text="Edit as text")
    app.wait(lambda: "prop('cost') > 10" in rows(app.main)[0], "the same question in words")


def test_add_date_and_undo(apps):
    text = '- {{query (task TODO)   {:title "Plans"}}}\n- after\n'
    app = begin(apps, **{JOURNAL: text})
    build(app)
    choose(app, "Add condition", "Scheduled")
    expected = text.replace("query (task TODO)", "tine-query @block and task = 'TODO' and scheduled = today")
    app.wait(lambda: app.main.js("document.querySelector('[role=dialog], dialog') !== null"), "the question")
    assert app.read(JOURNAL) == text, "nothing before the answer"
    picture(app, "build-leaves")
    app.main.click("[role=dialog] button, dialog button", text="Do it")
    expect(app, lambda: app.read(JOURNAL), expected, "the simple test and its title travel with the date")
    app.wait(lambda: "Logseq" in app.main.js("document.querySelector('.builder').innerText"), "the notice")
    app.press("ctrl+z")
    expect(app, lambda: app.read(JOURNAL), text, "one Undo")
    app.wait(lambda: "Logseq" not in app.main.js("document.querySelector('.builder').innerText"), "the original rows")
    app.press("ctrl+shift+z")
    expect(app, lambda: app.read(JOURNAL), expected, "Redo from the same control")


def fill(app, words, end="Return"):
    app.wait(lambda: app.main.js("document.activeElement.matches('.builder input')"), "a field")
    app.type(words)
    app.press(end)


def test_names_as_they_are_written_in_the_text(apps):
    app = begin(apps, **{JOURNAL: "- {{query }}\n- after\n", "pages/Eva Novak.md": "- she\n", "pages/Talk.md": "- with [[Eva Novak]]\n- #home\n"})
    build(app)
    choose(app, "Add condition", "Links to or under")
    fill(app, "[[Eva Novak]]")
    expect(app, lambda: app.read(JOURNAL).split("\n")[0], "- {{query [[Eva Novak]]}}", "as Logseq reads it")
    choose(app, "Add condition", "Links to or under")
    fill(app, "#home")
    expect(app, lambda: app.read(JOURNAL).split("\n")[0], "- {{query (and [[Eva Novak]] [[home]])}}", "the name")


def test_undo_with_the_cursor_in_its_row(apps):
    app = begin(apps, **{JOURNAL: "- first\n- after\n"})
    end_of(app.main, "first", ["Return"])
    app.type("/query")
    app.wait(lambda: app.main.js("!!document.querySelector('[role=option]')"), "the offers")
    app.press("Return")
    app.wait(lambda: "{{query" in str(rows(app.main)), "the braces")
    app.press("Escape", "ctrl+shift+p")
    app.type("Build query")
    app.press("Return")
    app.wait(lambda: app.main.js("!!document.querySelector('.builder select')"), "the builder")
    choose(app, "Add condition", "Task")
    expect(app, lambda: "{{query (task " in app.read(JOURNAL), True, "the condition")
    app.wait(lambda: "result" in str(heads(app.main)), "its answer")
    app.press("ctrl+z")
    expect(app, lambda: "(task" in app.read(JOURNAL), False, "Undo")
    expect(app, lambda: "result" in str(heads(app.main)), False, "no old answer beside the query")


def test_a_mistake_stays_and_can_be_mended(apps):
    text = "- {{query (and (task TODO) (priority high))}}\n- after\n"
    app = begin(apps, **{JOURNAL: text})
    build(app)
    assert app.main.js("document.querySelectorAll('.builder .problem').length") == 1
    app.main.click(".builder input")
    app.press("ctrl+a")
    app.type("higher")
    app.press("Return")
    expect(app, lambda: app.read(JOURNAL), text.replace("high", "higher"), "as typed")
    app.wait(lambda: app.main.js("document.activeElement.matches('.builder input')"), "the focus stays")
    picture(app, "build-mistake")
    app.press("ctrl+a")
    app.type("b")
    app.press("Return")
    expect(app, lambda: app.read(JOURNAL), text.replace("high", "B"), "mended")
    app.wait(lambda: app.main.js("document.querySelectorAll('.builder .problem').length") == 0, "no mark")
    choose(app, "Task", "open tasks")
    app.wait(lambda: "(task TODO DOING" in app.read(JOURNAL), "all that are open, in Logseq's word")


def test_what_is_half_typed_is_not_lost(apps):
    text = "- {{query (task TODO)}}\n- after\n"
    app = begin(apps, **{JOURNAL: text})
    build(app)
    choose(app, "Add condition", "Text")
    app.wait(lambda: app.main.js("document.activeElement.matches('.builder input')"), "a field")
    app.type("dig")
    write(app.graph, JOURNAL, text.replace("TODO", "DOING"))
    app.wait(lambda: "DOING" in app.main.js("[...document.querySelectorAll('.builder select')].map(s => s.value).join()"), "a change from elsewhere")
    expect(app, lambda: app.main.js("document.activeElement.value"), "dig", "what is being typed")
    app.type("ging")
    expect(app, lambda: app.main.js("document.activeElement.value"), "digging", "all letters")
    assert app.close() == 0
    assert app.read(JOURNAL) == text.replace("(task TODO)", '(and (task DOING) "digging")')


def test_a_value_half_written_when_he_goes_to_another_page(apps):
    """by one press, which takes the field away under his letters: he has left it, as by any other press"""
    text = '- {{query "dig"}}\n- after\n'
    app = begin(apps, **{JOURNAL: text})
    build(app)
    app.main.js("document.querySelector('.builder input').focus()")
    app.press("ctrl+a")
    app.type("mend")
    app.main.click(".side.left .place", text="All pages")
    expect(app, lambda: app.read(JOURNAL), text.replace("dig", "mend"), "what he wrote")


def test_two_values_changed_one_after_the_other_both_stay(apps):
    """He goes on to the next field while the core still answers for the first."""
    text = "- {{tine-query @block and content match 'oak' and prop('cost') between 1 and 5}}\n- after\n"
    app = boot(apps, apps.graph({JOURNAL: text}), answer_ms=700)
    build(app)
    fields = "[...document.querySelectorAll('.builder input')]"
    expect(app, lambda: app.main.js(f"{fields}.length"), 3, "three values")
    app.main.js(f"{fields}[0].focus()")
    for typed in ["elm", "2", "7"]:
        app.press("ctrl+a")
        app.type(typed)
        app.wait(lambda: app.main.js("document.activeElement.value") == typed, "his letters are in the field")
        at = app.main.js(f"{fields}.indexOf(document.activeElement)")
        if at < 2:
            app.main.js(f"{fields}[{at + 1}].focus()")
    assert app.close() == 0
    assert app.read(JOURNAL) == text.replace("oak", "elm").replace("1 and 5", "2 and 7")
