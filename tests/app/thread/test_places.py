"""Keys in special places (chapter 02, Typing): Enter where it adds a line, words deleted, signs drawn"""
from test_menu import begin, end_of, has, menu, offers
from tinekit import JOURNAL, outline, rows


def test_enter_in_code_and_out_of_it(apps):
    app = begin(apps, "- code\n- next\n")
    end_of(app.main, "code")
    app.press("shift+Return")
    app.type("```")
    offers(app, app.wait(lambda: menu(app.main), "the languages"))
    app.press("Return")
    app.type("x = 1")
    app.press("Return")
    app.type("y = 2")
    has(app, ["code\n```\nx = 1\ny = 2\n```", "next"])
    app.press("Return")
    app.press("Return")
    app.type("after")
    has(app, ["code\n```\nx = 1\ny = 2\n```", "after", "next"])


def test_enter_in_a_quote_and_out_of_it(apps):
    app = begin(apps, "- said\n- next\n")
    end_of(app.main, "said")
    app.press("shift+Return")
    app.type("> one")
    app.press("Return")
    app.type("two")
    has(app, ["said\n> one\n> two", "next"])
    app.press("Return")
    app.press("Return")
    app.type("after")
    has(app, ["said\n> one\n> two", "after", "next"])


def test_deleting_by_word_stops_at_the_blocks_edge(apps):
    app = begin(apps, "- one two\n- three four\n- five\n")
    end_of(app.main, "three four")
    app.press("ctrl+BackSpace")
    app.press("ctrl+BackSpace")
    app.press("ctrl+BackSpace")
    app.press("ctrl+BackSpace")
    app.type("x")
    has(app, ["one two", "x", "five"])
    app.press("ctrl+Delete")
    app.type("y")
    has(app, ["one two", "xy", "five"])


def test_arrows_are_drawn_and_the_file_keeps_the_signs(apps):
    app = begin(apps, "- alpha\n- beta\n")
    end_of(app.main, "alpha")
    app.type(" -> omega")
    app.wait(lambda: rows(app.main)[0] == "alpha → omega", "the arrow, as the cursor is not at it")
    app.click(text="beta")
    app.wait(lambda: rows(app.main)[0] == "alpha → omega", "and from elsewhere")
    has(app, ["alpha -> omega", "beta"])


def test_a_bullet_and_an_id_typed_into_a_block(apps):
    """S143"""
    app = begin(apps, "- omega\n- next\n  id:: 123\n")
    end_of(app.main, "omega")
    app.press("shift+Return")
    app.type("- milk")
    app.press("shift+Return")
    app.type("id:: 123")
    app.click(text="next")
    app.wait(lambda: rows(app.main)[:2] == ["omega", "milk"], "a block of its own")
    app.wait(lambda: outline(app.read(JOURNAL))[:1] == ["omega"], "and in the file")
    assert app.read(JOURNAL).count("- next\n  id:: 123") == 1, app.read(JOURNAL)
