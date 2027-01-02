"""How one wants to write (chapter 02): the settings of it, each in force at once"""
from test_menu import begin, end_of, has, menu, offers
from test_settings import look, press, show
from tinekit import *


def set_to(app, setting, choice=None):
    w = app.main
    show(app, w, setting)
    app.wait(lambda: setting in look(w), "it is found by its words, wherever it stands")
    press(w, setting, choice)
    app.wait(lambda: app.main.js("document.querySelector('[data-it]')?.ariaChecked ?? 'none'") in ("true", "false", "none"), "it is set")
    w.press("Escape")
    app.wait(lambda: w.js("document.querySelector('.settings') === null"), "closed")


def test_pairs_and_links(apps):
    app = begin(apps, "- alpha\n- beta\n")
    set_to(app, "Brackets and quotes close themselves")
    set_to(app, "A space after a picked link")
    set_to(app, "For a half-typed name Enter takes", "What you have typed")
    end_of(app.main, "alpha")
    app.type(" (one [[coo")
    app.wait(lambda: menu(app.main) and len(menu(app.main)) > 1, "the pages")
    offers(app, ["*coo", "Cooking", "Coop shop"])
    app.press("Down")
    offers(app, ["coo", "*Cooking", "Coop shop"])
    app.press("Return")
    app.type("and")
    has(app, ["alpha (one [[Cooking]] and", "beta"])


def test_arrows_are_turned_or_left_alone(apps):
    app = begin(apps, "- first\n- alpha -> omega\n- beta\n")
    app.wait(lambda: rows(app.main)[1] == "alpha → omega", "shown as the real sign")
    set_to(app, "Arrows and dashes", "Left as they are typed")
    app.wait(lambda: rows(app.main)[1] == "alpha -> omega", "the plain signs at once")
    set_to(app, "Arrows and dashes", "Turned into real signs")
    end_of(app.main, "beta")
    app.type(" -> gamma -- delta")
    has(app, ["first", "alpha -> omega", "beta → gamma – delta"])
    app.press("Return")
    app.type("in $a -> b$ and $$c -> d$$ and `e -> f` it -> stays")
    has(app, ["first", "alpha -> omega", "beta → gamma – delta", "in $a -> b$ and $$c -> d$$ and `e -> f` it → stays"])


def test_document_mode(apps):
    app = begin(apps, "- alpha\n- beta\n")
    set_to(app, "Document mode")
    bullet = lambda: app.main.js("getComputedStyle(document.querySelector('.cm-line.row.leaf'), '::before').content")
    app.wait(lambda: bullet() in ("none", ""), "no bullets")
    end_of(app.main, "alpha")
    app.press("Return")
    app.type("more")
    app.press("shift+Return")
    app.type("new")
    has(app, ["alpha\nmore", "new", "beta"])
    app.press("Escape", "Escape")
    set_to(app, "Document mode")
    end_of(app.main, "beta")
    app.press("Return")
    app.type("last")
    has(app, ["alpha\nmore", "new", "beta", "last"])
