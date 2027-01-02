"""The settings: found by words, in force at once and in every window, true when saving fails (chapter 18; row 100, S184)."""
import json
from tinekit import *
from test_frame import begin

CONFIG = "logseq/config.edn"
# the lines of the list that the window shows; those with a `when` stand there only sometimes
LIST = pathlib.Path(__file__).resolve().parents[3] / "ui/src/shell/settings/list.ts"
LINES = re.search(r"settings: readonly Line\[\] = \[\n(.*?)\n\];", LIST.read_text(), re.S)[1].split("\n")
ALWAYS = [re.match(r'  (?:{ \.\.\.)?\w+(?:<[^(]*>)?\((?:"\w+", )?"(\w+)"', line)[1] for line in LINES if " when: " not in line]


def look(w):
    """every setting that is seen, with what its control says"""
    return dict(w.js("""[...document.querySelectorAll('.setting')].map((s) => [s.querySelector('span').innerText,
        s.querySelector('[role=switch]')?.getAttribute('aria-checked') ?? s.querySelector('select')?.selectedOptions[0].text ?? s.querySelector('.choices [aria-checked=true]')?.innerText ?? s.querySelector('.choices')?.innerText])"""))


def is_open(w):
    return w.js("document.querySelector('.settings') !== null")


def show(app, w, words=""):
    w.press("Escape", "Escape")
    w.press("ctrl+comma")
    app.wait(lambda: is_open(w), "the settings")
    if words:
        w.type(words)
        app.wait(lambda: w.js("document.activeElement.value") == words, "the search words")


def press(w, setting, choice=None):
    """the control of this setting, or this choice of it, by its words; scrolled to, as one does"""
    listed = w.js(f"""(() => {{
        const line = [...document.querySelectorAll('.setting')].find((s) => s.querySelector('span').innerText === {json.dumps(setting)});
        const list = line.querySelector('select'), it = list && [...list.options].find((o) => o.text.startsWith({json.dumps(choice)}));
        document.querySelectorAll('[data-it]').forEach((e) => e.removeAttribute('data-it'));
        if (it) {{ list.setAttribute('data-it', ''); list.value = it.value; list.dispatchEvent(new Event('change', {{ bubbles: true }})); }}
        return !!it;
    }})()""")
    if listed:
        return  # the list that opens belongs to the system
    w.js(f"""(() => {{
        const line = [...document.querySelectorAll('.setting')].find((s) => s.querySelector('span').innerText === {json.dumps(setting)});
        const it = [...line.querySelectorAll('button:not(.source)')].find((b) => {json.dumps(choice)} === null || b.innerText.startsWith({json.dumps(choice)}));
        it.setAttribute('data-it', '');
        it.scrollIntoView({{ block: 'center' }});
    }})()""")
    w.click("[data-it]")


def test_a_setting_is_found_by_words_and_changes_only_its_entry(apps):
    config = "{:meta/version 1 ; mine\n :hidden [\"private\"]\n :own {:a 1}}\n"
    app = begin(apps, "- one [[Ferry]]\n", **{CONFIG: config})
    w = app.main
    show(app, w)
    app.wait(lambda: "Light or dark" in look(w), "they are listed")
    assert "Seconds in time records" not in look(w), "seldom ones are folded away"
    w.type("sec tas")
    expect(app, lambda: look(w), {"Seconds in time records": "true"}, "found by words, though it is folded away")
    w.press("Return", "space")  # jump to the first match and change it
    expect(app, lambda: look(w).get("Seconds in time records"), "false", "by the keyboard alone")
    expect(app, lambda: app.read(CONFIG), config[:-2] + "\n :logbook/settings {:with-second-support? false}}\n", "only that entry")
    w.press("Escape")
    app.wait(lambda: not is_open(w), "closed")


def test_a_setting_of_the_graph_holds_at_once_in_every_window(apps):
    app = begin(apps, "- one\n- two\n", **{CONFIG: "{:preferred-workflow :now}\n"})
    w = app.main
    other = second_window(app)
    show(app, other, "new task")
    show(app, w, "new task")
    press(w, "A new task goes through", "TODO, DOING, DONE")
    expect(app, lambda: look(other)["A new task goes through"], "TODO, DOING, DONE", "the other window")
    app.wait(lambda: app.read(CONFIG) == "{:preferred-workflow :todo}\n", "in the file")
    w.press("Escape")
    w.click(text="two", at=(1, 0.5))
    w.press("ctrl+Return")
    app.wait(lambda: "- TODO two" in app.read(JOURNAL), "and what it is for follows it")


def test_who_reads_one_setting_hears_only_of_that_one(apps):
    app = begin(apps, "- one\n- a -> b\n")
    w = app.main
    show(app, w)
    app.wait(lambda: "Light or dark" in look(w), "they are listed")
    w.js("""(() => { const view = document.querySelector('.cm-content').cmTile.view, tell = view.dispatch.bind(view);
        window.told = 0; view.dispatch = (...a) => { window.told++; tell(...a); }; })()""")
    press(w, "Light or dark", "Dark")
    app.wait(lambda: w.js("document.documentElement.dataset.look") == "Dark", "it is dark")
    w.settle()
    assert w.js("window.told") == 0, "no row is drawn anew for that"
    w.press("Escape")
    show(app, w, "arrows")
    app.wait(lambda: len(look(w)) == 1, "found")
    w.js("window.told = 0")
    press(w, "Arrows and dashes", "Left as")
    app.wait(lambda: w.js("window.told") > 0, "the arrows are other ones, and so are the rows with one")


def test_a_setting_that_can_not_be_saved_stands_as_it_was(apps):  # S184
    app = begin(apps, "- one\n", **{CONFIG: "{:preferred-workflow :now}\n"})
    w = app.main
    file = app.graph / CONFIG
    show(app, w, "new task")
    app.wait(lambda: look(w).get("A new task goes through") == "LATER, NOW, DONE", "as the file says")
    file.write_text("{:preferred-workflow :now :hidden [\"pri")
    still(app)
    time.sleep(1.5)  # another program is in the middle of writing it
    press(w, "A new task goes through", "TODO, DOING, DONE")
    app.wait(lambda: notices(w), "he is told")
    assert look(w)["A new task goes through"] == "LATER, NOW, DONE", "the control says what is in force"
    assert w.js("(() => { const r = document.querySelector('.notices').getBoundingClientRect(); return document.elementFromPoint(r.x + 5, r.y + r.height / 2)?.closest('.notices') !== null })()"), "the notice is seen over the settings"
    assert file.read_text() == "{:preferred-workflow :now :hidden [\"pri", "nothing is written into a broken file"


def scheme(w):
    """what one sees: whether the page itself is dark, and its words light"""
    seen = w.js("(({ backgroundColor, color }) => [backgroundColor, color])(getComputedStyle(document.body))")  # both of one moment
    back, words = (sum(int(v) for v in re.findall(r"\d+", c)[:3]) > 3 * 128 for c in seen)
    assert back != words, "words can be read"
    return "light" if back else "dark"


def test_the_look_belongs_to_the_device(apps):
    graph, home = apps.graph({JOURNAL: "- one\n"}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: rows(w) == ["one"], "today")
    other = second_window(app)
    show(app, w)
    press(w, "Light or dark", "Dark")
    for window in (w, other):
        expect(app, lambda: scheme(window), "dark", "in every window, at once")
    assert not (graph / CONFIG).exists(), "the graph knows nothing of it"
    app.settle()
    assert app.close() == 0
    app = boot(apps, graph, home)
    expect(app, lambda: scheme(app.main), "dark", "after a new start")


def test_the_settings_stay_in_a_window_that_shrinks(apps):
    app = begin(apps, "- one\n")
    w = app.main
    show(app, w)
    app.screen.place(w.xid, 0, 0, 520, 500)
    seen = lambda: w.js("""(() => { const b = document.querySelector('.settings').getBoundingClientRect();
        return innerWidth < 600 && b.left >= 0 && b.top >= 0 && b.right <= innerWidth && b.bottom <= innerHeight })()""")
    app.wait(seen, "all of it is in the window")


def test_light_on_a_dark_system(apps):
    app = start(apps, "- one\n", GTK_THEME="Adwaita:dark")
    w = app.main
    assert scheme(w) == "dark", "as the system"
    show(app, w)
    for choice, seen in (("Light", "light"), ("As the system", "dark"), ("Dark", "dark")):
        press(w, "Light or dark", choice)
        expect(app, lambda: scheme(w), seen, choice)


def test_a_broken_file_of_the_device_is_named_and_left_alone(apps):
    graph, home = apps.graph({JOURNAL: "- one\n"}), apps.home()
    app = boot(apps, graph, home)
    show(app, app.main)
    press(app.main, "Light or dark", "Dark")
    expect(app, lambda: scheme(app.main), "dark", "set")
    app.settle()
    assert app.close() == 0
    (file,) = pathlib.Path(home.folder).rglob("settings.jsonl")
    file.write_text('{"Look":"Da')
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: any(str(file) in n for n in notices(w)), "it is named")
    assert scheme(w) == "light", "the usual"
    show(app, w)
    press(w, "Light or dark", "Light")
    app.wait(lambda: any("not saved" in n for n in notices(w)), "he is told")
    assert look(w)["Light or dark"] == "As the system" and scheme(w) == "light"
    assert file.read_text() == '{"Look":"Da'


def test_the_home_page_is_chosen_by_name(apps):
    app = begin(apps, "- one [[Ferry]]\n")
    w = app.main
    show(app, w, "Home page")
    press(w, "Home page", "Choose a page")
    app.wait(lambda: w.js("document.querySelectorAll('[role=dialog]').length") == 2, "the box over the settings")
    w.type("fer")
    app.wait(lambda: "Ferry" in w.js("[...document.querySelectorAll('[role=option]')].map(e => e.innerText).join()"), "found")
    w.press("Return")
    expect(app, lambda: look(w)["Home page"].strip(), "Ferry", "it is the home page")
    app.wait(lambda: ':page "Ferry"' in (app.read(CONFIG) or ""), "in the graph's settings")


def test_settings_pages(apps):
    app = begin(apps, "- one\n")
    w = app.main
    show(app, w)
    app.screen.place(w.xid, 40, 40, 1200, 820)
    app.wait(lambda: w.js("innerWidth === 1200"), "full width")
    size = lambda: w.js("[document.querySelector('.settings').parentElement.offsetWidth, document.querySelector('.settings').parentElement.offsetHeight]")
    app.wait(lambda: size() in ([840, 573], [840, 574]), "regular size")
    w.settle()
    geometry = w.js("""(() => {
        const dialog = document.querySelector('.settings').parentElement;
        const {x, y} = dialog.getBoundingClientRect();
        return [x, y, dialog.querySelector('aside').offsetWidth, getComputedStyle(dialog.parentElement).backgroundColor];
    })()""")
    x, y, sidebar, shade = geometry
    assert abs(x - 180) <= 1 and abs(y - 98) <= 1 and sidebar == 200 and shade != "rgba(0, 0, 0, 0)", geometry
    w.click("button[aria-label='Maximize settings']")
    app.wait(lambda: size()[0] > 840 and size()[1] > 573, "larger")
    w.click("button[aria-label='Restore settings size']")
    tabs = ".settings [role=tab]"
    names = w.js(f"[...document.querySelectorAll('{tabs}')].map(e => e.innerText)")
    assert names == ["Appearance", "Themes", "Editor", "Journals", "Files", "Backups & recovery", "Graph", "Help & diagnostics", "Keyboard shortcuts", "About"]
    assert "Light or dark" in look(w) and "Home page" not in look(w)
    w.click(tabs, text="Themes")
    assert w.js("document.activeElement.matches('.settings > header input')"), "after a click one can go on typing"
    w.press("Down", "Tab")
    app.wait(lambda: w.js("document.activeElement.closest('.setting')?.innerText?.startsWith('Brackets')"), "focus on Brackets")
    show(app, w)
    assert "Brackets and quotes close themselves" in look(w)
    w.type("resume")
    w.click(".setting button", text="Editor")
    app.wait(lambda: w.js("document.activeElement.closest('.setting')?.innerText?.startsWith('Accents count')"), "focus on Accents count")
    assert "Document mode" in look(w)
    seen = []
    for name in names:
        w.click(tabs, text=name)
        if w.js("!!document.querySelector('.settings [aria-expanded=false]')"):
            w.js("document.querySelector('.settings [aria-expanded=false]').scrollIntoView()")
            w.click(".settings [aria-expanded=false]")
            w.js("document.querySelector('.settings > .groups').scrollTop = 0")
        seen.extend(w.js("[...document.querySelectorAll('.setting .name[id]')].map(e => e.id.replace('setting-', ''))"))
        if folder := os.environ.get("SETTINGS_PICTURES"):
            w.settle()
            time.sleep(0.3)
            app.picture(pathlib.Path(folder, name + ".png"))
    assert sorted(seen) == sorted(ALWAYS), "each of the list is shown once"
    w.click("button[aria-label='Close the settings']")
    app.wait(lambda: not is_open(w), "the close button")


def test_settings_at_500_in_each_language(apps):
    app = begin(apps, "- one\n")
    w = app.main
    show(app, w)
    app.screen.place(w.xid, 40, 40, 500, 530)
    app.wait(lambda: w.js("innerWidth === 500"), "narrow")
    for language, label, choice in (("en", None, None), ("zh", "Language", "简体中文"), ("fa", "语言", "فارسی")):
        if choice:
            press(w, label, choice)
        app.wait(lambda: w.js("document.documentElement.dataset.speech") == language, language)
        assert w.js("getComputedStyle(document.querySelector('.settings')).direction") == ("rtl" if language == "fa" else "ltr")
        if language == "fa":
            app.wait(lambda: w.js("""(() => { const line = document.querySelector('.setting'), words = document.createRange(); words.selectNodeContents(line.querySelector('span'));
                return Math.abs(words.getBoundingClientRect().right - line.getBoundingClientRect().right) < 2 })()"""), "a name begins at the right edge")
        w.js("document.querySelector('.settings [role=tab]').focus()")
        for _ in range(10):
            assert not w.js("""[...document.querySelectorAll('.settings, .settings aside, .settings .groups, .settings button:not([role=switch])')]
                .filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.innerText.slice(0, 60))""")
            w.press("Down")
            app.wait(lambda: w.js("[...document.querySelectorAll('.settings [role=tab]')].indexOf(document.activeElement)") == (_ + 1) % 10, "next tab")


def test_language_command_leads_to_appearance(apps):
    app = begin(apps, "- one\n")
    w = app.main
    show(app, w)
    w.click(".settings [role=tab]", text="Editor")
    w.press("Escape", "ctrl+shift+p")
    w.type("Language")
    w.press("Return")
    app.wait(lambda: "Language" in look(w), "the category of the setting")


def test_the_search_field_and_the_categories_by_keys(apps):
    app = begin(apps, "- one\n")
    w = app.main
    chosen = lambda: w.js("document.querySelector('.settings [role=tab][aria-selected=true]').innerText")
    show(app, w)
    assert w.js("document.activeElement.matches('.settings > header input')"), "one can type at once"
    w.press("Down", "Down")
    expect(app, chosen, "Editor", "the arrows go from the field to the categories")
    w.type("pinyin")
    app.wait(lambda: list(look(w)) == ["Find Chinese names by Pinyin"], "a letter goes on in the field")
    w.press("Down", "Return")
    expect(app, chosen, "Editor", "from the field to what was found, and there")
    w.press("space")
    expect(app, lambda: look(w)["Find Chinese names by Pinyin"], "true", "its switch has the focus")


def test_the_looks_are_found_by_other_words_too(apps):
    app = boot(apps, apps.graph({JOURNAL: "- one\n"}))
    w = app.main
    for words, name in (("font", "Text"), ("guides", "Follow the lines"), ("color", "Accent colour"), ("missing", "Links to pages that don’t exist yet")):
        show(app, w, words)
        app.wait(lambda: name in w.js("[...document.querySelectorAll('.setting')].map((s) => s.querySelector('span').innerText)"), f"{name}, by {words}")


def test_one_search_field_finds_shortcuts_where_they_are(apps):
    app = begin(apps, "- one\n")
    w = app.main
    show(app, w)
    w.click(".settings [role=tab]", text="Keyboard shortcuts")
    app.wait(lambda: w.js("document.querySelectorAll('.shortcut').length") > 50, "all commands")
    assert w.js("document.querySelectorAll('.settings input').length") == 1
    assert w.text(".settings").count("Goes with the graph") == 1
    w.type("bold")
    app.wait(lambda: w.js("document.querySelectorAll('.shortcut').length") in range(1, 5), "found by the field at the top")


def test_days_are_called_as_chosen(apps):
    app = begin(apps, "- one [[Ferry]]\n- [[2026-01-05]]\n", **{CONFIG: '{:journal/page-title-format "yyyy.MM.dd" ; mine\n :start-of-week 2}\n'})
    w = app.main
    title = lambda: w.js("document.querySelector('.settings') ? '' : document.body.innerText")
    show(app, w)
    w.click(".settings [role=tab]", text="Journals")
    assert list(look(w))[:2] == ["How days are called", "Weeks begin on"]
    assert look(w)["How days are called"].startswith("yyyy.MM.dd — 20"), "one that is not in the list is said too"
    assert look(w)["Weeks begin on"] == "Wednesday"
    before = app.read(JOURNAL)
    press(w, "How days are called", "yyyy-MM-dd EEEE — ")
    expect(app, lambda: app.read(CONFIG), '{:journal/page-title-format "yyyy-MM-dd EEEE" ; mine\n :start-of-week 2}\n', "only that entry")
    w.press("Escape")
    app.wait(lambda: time.strftime("%Y-%m-%d %A") in title(), "today is called so")
    assert app.read(JOURNAL) == before


def test_properties_that_are_not_shown(apps):
    """Named in the settings they are gone from every row at once; the file has them as before, and the row can be written in."""
    text = "- plain\n- mood:: only\n- calm sea\n  mood:: glad\n  cost:: 3\n"
    app = begin(apps, text, **{CONFIG: "{:preferred-workflow :now}\n"})
    w = app.main
    shown = lambda: "\n".join(rows(w))
    app.wait(lambda: "glad" in shown(), "it is shown")
    show(app, w, "not shown")
    box = "document.querySelector('.settings .setting input[type=text]')"
    app.wait(lambda: w.js(f"!!{box}"), "the setting")
    w.js(f"{box}.focus()")
    w.type("mo(od")
    app.wait(lambda: w.js(f"{box}.value") == "mo(od" and "( can't stand" in w.text(".settings"), "it is said at once")
    w.js(f"{box}.select()")
    w.type("Mood, other name")
    w.press("Tab")
    app.wait(lambda: ":block-hidden-properties #{:mood :other-name}" in app.read(CONFIG), "it is in the graph's file")
    w.press("Escape")
    app.wait(lambda: not is_open(w), "closed")
    app.wait(lambda: "glad" not in shown() and "cost" in shown(), "only the other is shown")
    w.click(text="calm sea")
    w.press("Home")
    w.type("The ")
    app.wait(lambda: app.read(JOURNAL) == text.replace("calm", "The calm"), "the file has all of it")
    assert "glad" not in shown(), "nor while one writes there"
    w.click(text="plain")
    w.press("End")
    w.press("Down")
    w.press("Enter")
    w.type("below")
    app.wait(lambda: "below" in app.read(JOURNAL), "a row that holds nothing else is an empty one")
    assert "mood:: only" in [line.strip("- ") for line in app.read(JOURNAL).splitlines()], "and what it holds stays whole"
    assert "only" not in shown()
