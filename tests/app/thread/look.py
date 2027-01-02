#!/usr/bin/env python3
"""How Tine looks, beside the reference of spec/22-the-look.md: the same views of the same made-up graph, each as a picture and as a
list of what is seen, and what differs from the reference's list.

    TINE_BIN=/path/tine-next bin/build test -- python3 tests/app/thread/look.py OUT [VIEW...]

OUT/VIEW.png has the original at the left and ours at the right; OUT/VIEW.txt our list in the reference's form; OUT/VIEW-differs.txt
what stands elsewhere or looks different, or is not there. The reference is LOOK_REFERENCE, else scratch/original of the main folder."""
import collections, json, os, pathlib, re, runpy, sys, time

os.environ.setdefault("APP_WEBKIT", "system")  # the one under which the pictures of the original were made: the newer sets letters closer

sys.dont_write_bytecode = True
here = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(here), str(here.parent)]
from app import Session, real_root
from PIL import Image
from test_zoom import bullet
from tinekit import JOURNAL, in_text

REFERENCE = pathlib.Path(os.environ.get("LOOK_REFERENCE") or real_root() / "scratch/original")
SIZE = (1200, 820)

# Everything that is seen, in the order of the page: x,y wxh | words | colour size/line weight | bg | bd | r | op
LIST = r"""(() => {
  const out = [], near = (n) => Math.round(n), clear = "rgba(0, 0, 0, 0)";
  const seen = (r) => r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
  const faded = (e) => { let all = 1; for (; e; e = e.parentElement) all *= +getComputedStyle(e).opacity; return all; };
  const say = (r, words, s, op) => {
    const line = [`${near(r.left)},${near(r.top)} ${near(r.width)}x${near(r.height)}`];
    if (words) line.push(words, `${s.color} ${s.fontSize}/${s.lineHeight} w${s.fontWeight} ${s.fontFamily.split(",")[0].replace(/"/g, "")}${s.textDecorationLine === "none" ? "" : " " + s.textDecorationLine}`);
    if (s.backgroundColor !== clear) line.push(`bg ${s.backgroundColor}`);
    const sides = ["Top", "Right", "Bottom", "Left"].filter((n) => parseFloat(s[`border${n}Width`]) && s[`border${n}Style`] !== "none");
    if (sides.length) line.push("bd " + sides.map((n) => `${n[0]} ${s[`border${n}Width`]} ${s[`border${n}Color`]}`).join("; "));
    if (s.borderTopLeftRadius !== "0px") line.push(`r ${s.borderTopLeftRadius}`);
    if (op < 0.99) line.push(`op ${op.toFixed(2)}`);
    if (line.length > 1) out.push(line.join(" | "));
  };
  for (const e of document.body.querySelectorAll("*")) {
    const s = getComputedStyle(e);
    if (s.visibility === "hidden" || s.display === "none" || e.closest("svg") !== (e.tagName === "svg" ? e : null)) continue;
    const box = e.getBoundingClientRect(), op = faded(e);
    if (op < 0.02) continue;
    if (e.tagName === "svg") { if (seen(box)) out.push(`${near(box.left)},${near(box.top)} ${near(box.width)}x${near(box.height)} | svg | ${s.color}${op < 0.99 ? ` | op ${op.toFixed(2)}` : ""}`); continue; }
    const words = [...e.childNodes].filter((n) => n.nodeType === 3 && n.data.trim());
    const drawn = ["::before", "::after"].flatMap((w) => { const c = getComputedStyle(e, w).content; return /^"/.test(c) ? [c.slice(1, -1).replace(/" "/g, "")] : []; }).join(" ").trim();
    let r = box;
    if (words.length) { const range = document.createRange(); range.setStartBefore(words[0]); range.setEndAfter(words.at(-1)); r = range.getBoundingClientRect(); }
    if (seen(r)) say(r, words.map((n) => n.data.trim()).join(" ").slice(0, 60) || drawn.slice(0, 60), s, op);
    if (words.length && (s.backgroundColor !== clear) && seen(box)) say(box, "", s, op);
  }
  return out; })()"""


def go(w, *steps):
    for s in steps:
        s(w)


def page(name):
    def open_it(w):
        if w.js("!document.querySelector(\".side.left [data-page='%s']\")" % name):  # no favourite: by its name
            w.press("ctrl+k")
            w.type(name)
            time.sleep(0.6)
            w.press("Return")
        else:
            w.click(".side.left [data-page='%s']" % name)
        w.app.wait(lambda: name in (w.text(".title") or w.js("document.querySelector('.title')?.dataset.title ?? ''")), name)
    return open_it


def wheel(n):
    return lambda w: (w.wheel(n, ".column"), time.sleep(0.6))


def press(*keys):
    return lambda w: (w.press(*keys), time.sleep(0.8))


def typed(words):
    return lambda w: (w.type(words), time.sleep(1))


def click(where, text, **how):
    return lambda w: (w.click(where, text=text, **how), time.sleep(1))


def menu_of(where, text):
    return lambda w: (w.click(where, button=3, at=(-0.2, 0.5) if text else (0.1, 0.5), **({"text": text} if text else {})), time.sleep(0.6))


def category(name):
    return lambda w: (w.press("ctrl+comma"), w.click(".settings [role=tab]", text=name))


SETTINGS = ["Appearance", "Editor", "Journals", "Files", "Backups & recovery", "Graph", "Help & diagnostics", "Keyboard shortcuts", "About"]
VIEWS = {
    "days": [], "days-below": [wheel(9)], "days-dark": [], "days-dark-below": [wheel(9)],
    "garden": [page("Garden")], "garden-below": [page("Garden"), wheel(9)], "garden-dark": [page("Garden")],
    "colours": [page("Colours")], "colours-dark": [page("Colours")],
    "queries": [page("Queries")], "queries-dark": [page("Queries")],
    "search": [press("ctrl+k"), typed("Gar")], "search-dark": [press("ctrl+k"), typed("Gar")],
    "block-menu": [page("Garden"), menu_of(".cm-content .row", "Heading two")],
    "page-menu": [page("Garden"), menu_of(".column .title", None)],
    **{f"search-for-{word}": [press("ctrl+k"), typed(word)] for word in ("sidebar", "theme", "dark", "export")},
    "search-none": [press("ctrl+k"), typed("Zanzibar")],  # the reference has none of these four: ours alone
    "headings": [page("Headings")],
    **{name: [lambda w: in_text(w, "Paper"), lambda w: time.sleep(4), *steps] for name, steps in {
        "pdf-beside": [], "pdf-help": [press("F1")], "pdf-about": [press("ctrl+comma"), category("About")], "pdf-search": [press("ctrl+k")]}.items()},
    "right-side-page": [click(".side.left .place", "Colours", mods=("shift",))],
    "right-side-block": [page("Garden"), lambda w: (bullet(w, "Heading two", mods=("shift",)), time.sleep(1))],
    "right-side-block-dark": [page("Garden"), lambda w: (bullet(w, "Heading two", mods=("shift",)), time.sleep(1))],
    "right-side-today": [lambda w: (bullet(w, "one more level", mods=("shift",)), time.sleep(1))],
    "right-side": [page("Colours"), press("Escape", "t", "r")], "all-pages": [click(".side.left .place", "All pages")],
    "settings": [press("ctrl+comma")], "settings-dark": [press("ctrl+comma")],
    **{"settings-" + re.sub(r"\W", "-", name.lower()): [category(name)] for name in SETTINGS},
}


def parsed(line):
    place, *rest = line.split(" | ")
    m = re.match(r"(-?\d+),(-?\d+) (\d+)x(\d+)", place)
    if not m or not rest:
        return None
    words = rest[0] if not re.match(r"(bg|bd|r|op|pad) |rgb|color\(", rest[0]) else ""
    look = next((r for r in rest if re.match(r"(rgb|color)\S*\(.*\) [\d.]+px", r)), "")
    colour, size = re.match(r"(.*?\)) ([\d.]+)px", look).groups() if look else ("", "")
    weight = (re.search(r" w(\d+)", look) or [0, ""])[1]
    return dict(at=tuple(map(int, m.groups())), words=re.sub(r"\W+", "", words).lower(), said=words, colour=colour, size=size, weight=weight)


def differs(theirs, ours):
    """of what has words in the reference: where ours is not there, or stands or looks otherwise"""
    left, out = [p for p in map(parsed, ours) if p and p["words"]], []
    for t in filter(None, map(parsed, theirs)):
        if not t["words"] or t["said"] in ("svg", "img"):
            continue
        same = [o for o in left if o["words"] == t["words"]]
        if not same:
            out.append(f"not there   {t['at']} {t['said']}")
            continue
        o = min(same, key=lambda o: abs(o["at"][1] - t["at"][1]) + abs(o["at"][0] - t["at"][0]))
        left.remove(o)
        what = [f"{n} {b - a:+d}" for n, a, b in zip("xywh", t["at"], o["at"]) if abs(b - a) > 1]
        what += [f"{n} {t[n]} -> {o[n]}" for n in ("colour", "size", "weight") if t[n] and t[n] != o[n]]
        if what:
            out.append(f"{t['said'][:34]:34} {t['at'][0]},{t['at'][1]}  " + "; ".join(what))
    return out


def beside(theirs, ours, to):
    a, b = Image.open(theirs).convert("RGB"), Image.open(ours).convert("RGB")
    a = a.crop((40, 40, 40 + SIZE[0], 40 + SIZE[1]))
    both = Image.new("RGB", (a.width + b.width + 16, max(a.height, b.height)), (200, 0, 120))
    both.paste(a, (0, 0))
    both.paste(b, (a.width + 16, 0))
    both.save(to)


def look(out, names):
    made = runpy.run_path(str(REFERENCE / "graph.py"))
    files, more = made["FILES"], made.get("MORE", {})
    for name in names:
        session = Session()
        try:
            home = session.home()
            conf = {"cmd": [os.environ["TINE_BIN"], "{graph}"], "ready": "document.querySelector('.cm-content .cm-line')", "env": {"TINE_NEXT_INSPECT": "1"}}
            if name.startswith("pdf-"):
                from test_pdf import make_pdf
                more[name] = {"assets/Paper.pdf": make_pdf(["A page of the paper", "the second"]).decode("latin-1"), JOURNAL: "- [Paper](../assets/Paper.pdf)\n- a note beside it\n"}
            app = session.start(conf, session.graph({**files, **more.get(name, {})}), home=home)
            w = app.main
            app.screen.place(w.xid, 0, 0, *SIZE)
            app.wait(lambda: w.js("[innerWidth, innerHeight]") == list(SIZE), "its size")
            w.js(f"document.documentElement.dataset.look = '{'Dark' if 'dark' in name else 'Light'}'")
            app.screen.move(SIZE[0] - 4, SIZE[1] - 60)
            time.sleep(1.5)
            go(w, *VIEWS[name])
            before, still = None, 0
            for _ in range(30):  # until nothing changes any more, also where the computer has much to do
                time.sleep(0.8)
                now = w.js(LIST)
                still = still + 1 if now == before else 0
                if still == 4:
                    break
                before = now
            x, y, *_ = app.screen.geometry(w.xid)
            app.picture(out / f"{name}-ours.png")
            Image.open(out / f"{name}-ours.png").crop((x, y, x + SIZE[0], y + SIZE[1])).save(out / f"{name}-ours.png")
            ours = w.js(LIST)
            (out / f"{name}.txt").write_text("\n".join(ours) + "\n")
            if not (REFERENCE / f"{name}.txt").exists():
                print(f"{name}: ours alone", flush=True)
                continue
            found = differs((REFERENCE / f"{name}.txt").read_text().splitlines(), ours)
            (out / f"{name}-differs.txt").write_text("\n".join(found) + "\n")
            beside(REFERENCE / f"{name}.png", out / f"{name}-ours.png", out / f"{name}.png")
            print(f"{name}: {len(found)} differ, {sum(f.startswith('not there') for f in found)} of them not there", flush=True)
        except Exception as e:
            print(f"{name}: {type(e).__name__}: {e}", flush=True)
            if "app" in locals():
                app.picture(out / f"{name}-failed.png")
        finally:
            session.close()


if __name__ == "__main__":
    folder = pathlib.Path(sys.argv[1]).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    look(folder, sys.argv[2:] or list(VIEWS))
