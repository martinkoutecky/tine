"""Interface languages: Simplified Chinese and Persian, live switch in every window, English search, core messages (chapter 18; row 102)."""
import json, os, pathlib, re, time

import pytest

from test_files import clip
from test_frame import begin, tabs
from test_settings import CONFIG, look, press, show
from tinekit import *

pytestmark = pytest.mark.needs("window")


def shot(app, name):
    if folder := os.environ.get("PICTURES"):
        pathlib.Path(folder).mkdir(parents=True, exist_ok=True)
        time.sleep(1.5)  # a first paint with a font of 16 MB is slow
        app.picture(pathlib.Path(folder, f"{name}.png"))


def clipped_buttons(w, within):
    """visible buttons inside `within` whose text overflows horizontally"""
    return w.js(f"""[...document.querySelectorAll({json.dumps(within + ' button')})]
        .filter((b) => {{ const r = b.getBoundingClientRect(); return r.width > 0 && r.height > 0 && b.scrollWidth > b.clientWidth + 2; }})
        .map((b) => [b.innerText.trim(), Math.round(b.clientWidth), Math.round(b.scrollWidth)])""")


def bare(text):
    """without the isolates that stand around what is put into a Persian sentence"""
    return re.sub("[\u2066-\u2069]", "", text)


def settings_overflow(w):
    """horizontal overflow in settings (e.g. a radio row wider than the dialog)"""
    return w.js("""(() => { const g = document.querySelector('.settings .groups'); return g ? Math.max(0, Math.round(g.scrollWidth - g.clientWidth)) : 0; })()""")


def test_switching_language_updates_every_window_and_persists(apps):
    graph = apps.graph({
        JOURNAL: "- TODO water [[Garden]]\n- {{query (task TODO)}}\n",
        "pages/Garden.md": "- beds\n",
    })
    home = apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: any("water" in r for r in rows(w)), "today is shown")
    other = second_window(app)
    other.click(text="Garden")
    app.wait(lambda: other.js("document.querySelector('.references .list-name')?.title") == "1 linked reference", "other window shows Garden")
    shot(app, "en-main")

    show(app, w)
    app.wait(lambda: "Language" in look(w), "Language setting is shown")
    shot(app, "en-settings")
    assert clipped_buttons(w, ".settings") == [], "no clipped buttons in English settings"
    assert settings_overflow(w) <= 2, f"no horizontal overflow in English settings: {settings_overflow(w)}"

    # Switch to Simplified Chinese: both windows update at once
    press(w, "Language", "简体中文")
    for win in (w, other):
        expect(app, lambda win=win: win.js("[document.documentElement.lang, document.documentElement.dataset.speech]"),
               ["zh-CN", "zh"], "window switched to Chinese")
    app.wait(lambda: "语言" in look(w) and w.js("document.querySelector('[role=dialog]')?.getAttribute('aria-label')") == "设置" and "外观" in w.text(".settings"), "settings in Chinese")
    app.wait(lambda: "日志" in w.text(".side.left") and "所有页面" in w.text(".side.left"), "left sidebar in Chinese")
    app.wait(lambda: "1 条结果" in w.text(".split") and "查询" in w.text(".split"), "query head in Chinese")
    app.wait(lambda: other.js("document.querySelector('.references .list-name')?.title") == "1 条链接引用", "other window references in Chinese")
    assert clipped_buttons(w, ".settings") == [], "no clipped buttons in Chinese settings"
    assert settings_overflow(w) <= 2, f"no horizontal overflow in Chinese settings: {settings_overflow(w)}"
    assert clipped_buttons(w, ".side.left") == [], "no clipped buttons in Chinese sidebar"
    shot(app, "zh-settings")
    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.settings')"), "settings closed")
    shot(app, "zh-main")

    # Switch to Persian. Both windows mirror at once.
    show(app, w)
    press(w, "语言", "فارسی")
    for win in (w, other):
        expect(app, lambda win=win: win.js("[document.documentElement.lang, document.documentElement.dataset.speech]"),
               ["fa", "fa"], "window switched to Persian")
    app.wait(lambda: "زبان" in look(w) and w.js("document.querySelector('[role=dialog]')?.getAttribute('aria-label')") == "تنظیمات" and "ظاهر" in w.text(".settings"), "settings in Persian")
    app.wait(lambda: "روزنگار" in w.text(".side.left") and "همهٔ صفحه‌ها" in w.text(".side.left"), "left sidebar in Persian")
    app.wait(lambda: "۱ نتیجه" in bare(w.text(".split")) and "پرس‌وجو" in w.text(".split"), "query head in Persian")
    app.wait(lambda: "۱ ارجاع پیوندشده" in bare(other.js("document.querySelector('.references .list-name')?.title ?? ''")), "other window references in Persian")
    assert clipped_buttons(w, ".settings") == [], "no clipped buttons in Persian settings"
    assert settings_overflow(w) <= 2, f"no horizontal overflow in Persian settings: {settings_overflow(w)}"
    assert clipped_buttons(w, ".side.left") == [], "no clipped buttons in Persian sidebar"
    shot(app, "fa-settings")

    for win in (w, other):
        assert win.js("""(() => {
            const box = s => document.querySelector(s).getBoundingClientRect();
            return box('.side.left').left >= box('.split').right && box('.side.left').right >= innerWidth - 1;
        })()"""), "navigation stands at the right edge"
    assert w.js("""(() => {
        const row = document.querySelector('.setting');
        return row.querySelector('span').getBoundingClientRect().left > row.querySelector('select').getBoundingClientRect().left;
    })()"""), "the setting name stands to the right of the choices"

    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.settings')"), "settings closed")
    shot(app, "fa-main")

    # User files and graph config are never touched by the device language setting
    assert not (graph / CONFIG).exists(), "graph config untouched"
    assert "TODO water [[Garden]]" in app.read(JOURNAL) and "{{query (task TODO)}}" in app.read(JOURNAL)

    # Persists across restart
    app.settle()
    assert app.close() == 0
    app = boot(apps, graph, home)
    expect(app, lambda: app.main.js("[document.documentElement.lang, document.documentElement.dataset.speech]"),
           ["fa", "fa"], "Persian persists after restart")
    app.wait(lambda: "روزنگار" in app.main.text(".side.left"), "sidebar starts in Persian")


def test_persian_panels_splits_and_menu(apps):
    app = start(apps, {JOURNAL: "- سلام [[Ferry]]\n- English\n", "pages/Ferry.md": "- قایق\n"}, LC_ALL="fa_IR.UTF-8")
    w = app.main
    w.click(".mark.PageLink", mods=("shift",))
    app.wait(lambda: "قایق" in w.text(".parked"), "the parked page")
    w.click(".mark.PageLink", mods=("ctrl", "shift"))
    app.wait(lambda: w.js("document.querySelectorAll('.split').length === 2"), "the second split")
    assert w.js("""(() => {
        const box = (element) => element.getBoundingClientRect(), side = (name) => box(document.querySelector('.side.' + name));
        const isFerry = (split) => split.querySelector('[role=tab]').innerText.includes('Ferry'), splits = [...document.querySelectorAll('.split')];
        const day = box(splits.find((s) => !isFerry(s))), other = box(splits.find(isFerry));
        return side('left').left >= day.right && day.left >= other.right && other.left >= side('right').right;
    })()"""), "navigation, first split, second split and parked page from right to left"
    w.click(".split [role=tab]", button=3)
    app.wait(lambda: w.js("!!document.querySelector('[role=menuitem]')"), "a tab menu")
    assert w.js("""[...document.querySelectorAll('[role=menuitem]')].every(e => {
        const r = e.getBoundingClientRect();
        return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight;
    })""")
    shot(app, "rtl-splits")


def test_persian_tab_drop(apps):
    app = start(apps, "- سلام [[Ferry/Sail]]\n- English\n", LC_ALL="fa_IR.UTF-8")
    w = app.main
    today = tabs(w)[0]
    w.click(".mark.PageLink", button=2)
    app.wait(lambda: len(tabs(w)) == 2, "opened in another tab")
    other = tabs(w)[1]
    w.drag({"selector": ".tabs .tab:nth-child(2)"}, {"selector": ".tabs .tab:first-child", "at": (0.9, 0.5)})
    expect(app, lambda: tabs(w), [other, today], "right half means before")


def test_system_language_starts_in_chinese_persian_or_english(apps):
    app = start(apps, "- one\n", LC_ALL="zh_CN.UTF-8")
    expect(app, lambda: app.main.js("[document.documentElement.lang, document.documentElement.dataset.speech]"),
           ["zh-CN", "zh"], "LC_ALL=zh_CN opens in Chinese")
    app.wait(lambda: "日志" in app.main.text(".side.left"), "sidebar in Chinese")
    assert app.close() == 0

    app = start(apps, "- one\n", LC_ALL="", LANGUAGE="", LC_MESSAGES="", LANG="fa_IR.UTF-8")
    expect(app, lambda: app.main.js("[document.documentElement.lang, document.documentElement.dataset.speech]"),
           ["fa", "fa"], "LANG=fa_IR opens in Persian")
    app.wait(lambda: "روزنگار" in app.main.text(".side.left"), "sidebar in Persian")
    assert app.close() == 0

    # Empty locale env vars fall back to English (same as absent)
    app = start(apps, "- one\n", LC_ALL="", LANGUAGE="", LC_MESSAGES="", LANG="")
    expect(app, lambda: app.main.js("[document.documentElement.lang, document.documentElement.dataset.speech]"),
           ["en", "en"], "empty locale falls back to English")
    app.wait(lambda: "Journals" in app.main.text(".side.left"), "sidebar in English")


def palette_options(w):
    return w.js("[...document.querySelectorAll('[role=option] span:first-child')].map(e => e.innerText)")


def test_commands_slash_and_settings_found_by_english_and_local_words(apps):
    app = start(apps, "- hello\n", LC_ALL="zh_CN.UTF-8")
    w = app.main
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "zh", "Chinese active")

    # Command palette finds Chinese commands by English words
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "palette open")
    w.type("settings")
    app.wait(lambda: "设置" in palette_options(w), "English 'settings' finds Chinese 设置")
    shot(app, "zh-palette")
    w.press("Escape")

    # Slash menu finds Chinese commands by English words
    end_of(w, "hello")
    w.type(" /calc")
    app.wait(lambda: "计算" in w.js("[...document.querySelectorAll('.completing [role=option]')].map(e => e.innerText).join('\\n')"),
             "English '/calc' finds Chinese 计算")
    w.press("Escape")

    # Settings search finds Chinese settings by English words
    show(app, w, "dark")
    app.wait(lambda: "浅色或深色" in look(w), "English 'dark' finds 浅色或深色")

    w.press("ctrl+a")
    app.copy("重音符号")
    w.press("ctrl+v")
    app.wait(lambda: list(look(w)) == ["搜索时区分重音符号"], "Chinese search across categories")

    # Switch to Persian and verify English search there too
    w.press("Escape")
    show(app, w)
    press(w, "语言", "فارسی")
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "fa", "Persian active")
    w.press("Escape")

    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "palette open in Persian")
    w.type("settings")
    app.wait(lambda: "تنظیمات" in palette_options(w), "English 'settings' finds Persian تنظیمات")
    assert w.js("(() => { const k = document.querySelector('.picker kbd'); return k ? getComputedStyle(k).direction : 'ltr'; })()") == "ltr", "kbd stays LTR"
    shot(app, "fa-palette")
    w.press("Escape")

    end_of(w, "hello")
    w.type(" /table")
    app.wait(lambda: "جدول" in w.js("[...document.querySelectorAll('.completing [role=option]')].map(e => e.innerText).join('\\n')"),
             "English '/table' finds Persian جدول")
    w.press("Escape")

    show(app, w, "language")
    app.wait(lambda: "زبان" in look(w), "English 'language' finds Persian زبان")
    w.press("ctrl+a")
    app.copy("گیومه")
    w.press("ctrl+v")
    app.wait(lambda: list(look(w)) == ["بستن خودکار پرانتزها و گیومه‌ها"], "Persian search across categories")


def test_calendar_numbers_days_and_file_syntax_in_chinese_and_persian(apps):
    app = start(apps, "- TODO pay\n- two\n", LC_ALL="zh_CN.UTF-8")
    w = app.main
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "zh", "Chinese active")
    end_of(w, "pay")
    w.press("ctrl+shift+d")
    app.wait(lambda: (w.js("document.querySelector('.calendar h2')?.textContent") or "").startswith("计划日期"), "Chinese calendar heading")
    zh_days = w.js("[...document.querySelectorAll('.calendar thead th')].map(e => e.innerText)")
    assert len(set(zh_days)) == 7 and all(len(d) == 1 for d in zh_days), f"7 distinct 1-char Chinese weekdays: {zh_days}"
    shot(app, "zh-calendar")
    w.press("Return")
    app.wait(lambda: "SCHEDULED: <" in app.read(JOURNAL), "SCHEDULED syntax stays English in file")

    # Switch to Persian and open calendar again
    show(app, w)
    press(w, "语言", "فارسی")
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "fa", "Persian active")
    w.press("Escape")
    end_of(w, "two")
    w.press("ctrl+shift+d")
    app.wait(lambda: bare(w.js("document.querySelector('.calendar h2')?.textContent") or "").startswith("زمان‌بندی"), "Persian calendar heading")
    fa_days = w.js("[...document.querySelectorAll('.calendar thead th')].map(e => e.innerText)")
    assert len(set(fa_days)) == 7, f"7 distinct Persian weekday headers: {fa_days}"
    day_nums = w.js("[...document.querySelectorAll('.calendar tbody button')].map(e => e.innerText)")
    assert "۱" in day_nums and "۱۵" in day_nums, f"Persian numerals on calendar days: {day_nums[:15]}"
    assert clipped_buttons(w, ".calendar") == [], "no clipped buttons in Persian calendar"
    shot(app, "fa-calendar")
    w.press("Return")
    app.wait(lambda: app.read(JOURNAL).count("SCHEDULED: <") == 2, "SCHEDULED syntax stays English in file")


def test_core_messages_follow_language_switch_at_runtime(apps, tmp_path):
    """Rust core notices (e.g. adding a folder) use the active language immediately after switching."""
    folder = tmp_path / "not-a-file"
    folder.mkdir()
    app = start(apps, "- one\n")
    w = app.main

    show(app, w)
    press(w, "Language", "简体中文")
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "zh", "Chinese active")
    w.press("Escape")

    end_of(w, "one")
    clip(app, **{"text_uri-list": folder.as_uri() + "\r\n", "text_plain": str(folder)})
    app.press("ctrl+v")
    app.wait(lambda: any("这是一个文件夹，只能添加文件。" in n for n in notices(w)), "core folder error in Chinese")

    show(app, w)
    press(w, "语言", "فارسی")
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "fa", "Persian active")
    w.press("Escape")

    end_of(w, "one")
    clip(app, **{"text_uri-list": folder.as_uri() + "\r\n", "text_plain": str(folder)})
    app.press("ctrl+v")
    app.wait(lambda: any("این یک پوشه است و فقط فایل می‌توان افزود." in n for n in notices(w)), "core folder error in Persian")


SAME = {
    CONFIG: '{:default-templates {:journals "day"}}\n',
    "pages/T.md": "- filled\n  template:: day\n\t- <% today %> <% tomorrow %> <% yesterday %> at <% time %>\n"
                  "\t- pay\n\t- {{query (task LATER NOW DONE)}}\n",
}


def said_in(lang, key):
    """the sentence of a key as the window says it in that language"""
    for file in (pathlib.Path(__file__).parents[3] / "words" / lang).glob("*.txt"):
        for line in file.read_text().splitlines():
            if line.startswith(f"{key} ="):
                return line.split("=", 1)[1].strip()
    raise KeyError(key)


def by_english(app, words):
    """a command by its English name, which every language finds"""
    w = app.main
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "the list of commands")
    w.type(words)
    app.wait(lambda: w.js("document.querySelector('.picker input')?.value") == words, "the name is typed")
    w.press("Return")
    app.wait(lambda: w.js("!document.querySelector('.picker')"), "the list is gone")


def made_in(apps, locale, lang, clock, two):
    """does the same things by key in a window that speaks `lang`; what then stands in the files"""
    app = start(apps, SAME, LC_ALL=locale)
    w = app.main
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == lang, f"{lang} active")

    def filed(part):
        app.wait(lambda: part in (app.read(JOURNAL) or ""), f"{lang}: {part!r} in the file")

    filed("pay")  # today is begun from the template
    end_of(w, "pay")
    w.press("ctrl+Return")
    filed("LATER pay")  # the task word of the graph's workflow
    by_english(app, "Give priority A")
    filed("[#A] pay")
    by_english(app, "Numbered list")
    filed("logseq.order-list-type:: number")
    by_english(app, "Insert a link to tomorrow")
    app.wait(lambda: app.read(JOURNAL).count("]]") == 4, "a fourth day is linked")

    w.press("ctrl+shift+d")
    app.wait(lambda: w.js("!!document.querySelector('.calendar input')"), "the calendar")
    w.click(".calendar .chosen")
    app.wait(lambda: w.js("!!document.querySelector('.menu')"), "how it repeats")
    w.press("Down", "Down", "Return")
    app.wait(lambda: w.js("!!document.querySelector('.calendar .every')"), "it repeats")
    w.click(".calendar .every", count=3)
    w.type(two)
    w.click(".calendar input:not(.every)", count=3)
    w.type(clock)
    w.click(".calendar .buttons .yes")
    filed("14:30 +2w>")

    by_english(app, "Make a template…")
    app.wait(lambda: w.js("!!document.querySelector('.dialog input')"), "its name is asked")
    w.type("Tea")
    w.press("Return")
    filed("template:: Tea")

    w.click(".query .picture")
    app.wait(lambda: w.js("!!document.querySelector('.menu')"), "the menu of the query")
    w.click(".menu button", text=said_in(lang, "command.query/sample"))
    app.wait(lambda: w.js("!!document.querySelector('.dialog input')"), "how many")
    w.type(two)
    w.click(".dialog .yes")
    filed("tine.sample:: 2")

    app.settle()
    graph = app.graph
    assert app.close() == 0
    files = [p for folder in ("journals", "pages") for p in sorted((graph / folder).glob("*.md"))] + [graph / CONFIG]
    # the time of day is the only thing that may differ
    return {str(p.relative_to(graph)): re.sub(r" at \d\d:\d\d", " at TIME", p.read_text()) for p in files}


def test_what_goes_into_the_files_is_the_same_in_every_language(apps):
    """journal pages, dates, properties, task words, templates and queries (chapter 18, "Same everywhere")"""
    english = made_in(apps, "en_US.UTF-8", "en", "14:30", "2")
    assert made_in(apps, "zh_CN.UTF-8", "zh", "14:30", "2") == english
    assert made_in(apps, "fa_IR.UTF-8", "fa", "۱۴:۳۰", "۲") == english


def test_commands_are_found_as_one_types_them_in_chinese_and_the_better_match_stands_first(apps):
    """no blanks in Chinese; in Persian "delete page" is not the favourite that has these words inside"""
    app = start(apps, "- hello\n", LC_ALL="zh_CN.UTF-8")
    w = app.main
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "zh", "Chinese active")
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "the list of commands")
    for typed, first in (("删除页面", "删除此页面…"), ("重命名页面", "重命名此页面…"), ("复制链接", "复制页面链接")):
        w.click(".picker input", count=3)
        w.type(typed)
        expect(app, lambda: palette_options(w)[:1], [first], f"{typed} finds {first}")
    w.press("Escape")
    assert app.close() == 0

    app = start(apps, {"pages/Garden.md": "- beds\n", JOURNAL: "- [[Garden]]\n"}, LC_ALL="fa_IR.UTF-8")
    w = app.main
    app.wait(lambda: w.js("document.documentElement.dataset.speech") == "fa", "Persian active")
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "the list of commands")
    for typed in ("حذف این صفحه", "حذف"):
        w.click(".picker input", count=3)
        w.type(typed)
        app.wait(lambda: palette_options(w)[:1] and palette_options(w)[0].startswith("حذف"), f"{typed}: what begins so is first: {palette_options(w)[:3]}")


def test_what_stands_open_follows_a_change_of_language(apps):
    """another window changes the language: the list of commands, the search box, a page's menu and the question for renaming"""
    app = start(apps, {"pages/Garden.md": "- beds\n", JOURNAL: "- [[Garden]]\n"})
    w = app.main
    app.wait(lambda: any("Garden" in r for r in rows(w)), "today is shown")
    other = second_window(app)

    def speak(name):
        show(app, other)
        press(other, {"简体中文": "Language", "English": "语言"}[name], name)
        app.wait(lambda: w.js("document.documentElement.lang") == {"简体中文": "zh-CN", "English": "en"}[name], f"{name} active")
        other.press("Escape")
        app.wait(lambda: other.js("!document.querySelector('.settings')"), "settings closed")

    def both(open_it, there, english, chinese, name):
        open_it()
        app.wait(lambda: w.js(f"!!document.querySelector({json.dumps(there)})"), f"{name} is open")
        app.wait(lambda: english in w.text(there), f"{name} in English")
        speak("简体中文")
        app.wait(lambda: chinese in w.text(there), f"{name} follows to Chinese: {w.text(there)[:200]}")
        speak("English")
        app.wait(lambda: english in w.text(there), f"{name} follows back to English")
        w.press("Escape")
        app.wait(lambda: w.js(f"!document.querySelector({json.dumps(there)})"), f"{name} is closed")

    both(lambda: w.press("ctrl+shift+p"), ".picker", "Settings", "设置", "the list of commands")
    both(lambda: w.press("ctrl+k"), ".picker", "All", "全部", "the search box")

    def menu_of_page():
        w.click(text="Garden")
        app.wait(lambda: "beds" in rows(w), "Garden is shown")
        w.click(".split .title", button=3)

    both(menu_of_page, ".menu", "Rename page", "重命名此页面", "the menu of a page")

    def rename():
        w.press("ctrl+shift+p")
        app.wait(lambda: w.js("!!document.querySelector('.picker')"), "the list of commands")
        w.type("rename page")
        w.press("Return")

    both(rename, ".dialog", "Cancel", "取消", "the question for renaming")
    assert app.read("pages/Garden.md") == "- beds\n"
