"""Random typing in two windows (or commands, without windows) while another program changes files, by seed. At the end
the windows, the file and the kept texts are compared (part 3; questions.md Q19).
With an even seed the person goes on in the other window once it shows the last word; then no word may be torn. With an odd
one he types there blindly: what he types stands behind the letter that window showed last (R2), be it in the middle of a
word that is still arriving. Then only the letters are counted.

    SEEDS=0:50 tests/app/thread/run -k random      STEPS=300 for long runs
Every run adds a line to scratch/app-random.jsonl; the counts over all lines are what Q19 wants watched."""
import json, os, random, time

import pytest

from app import real_root
from tinekit import *

FIRST, _, LAST = os.environ.get("SEEDS", "0:5" if FULL else "0:3").partition(":")
SEEDS = range(int(FIRST), int(LAST or int(FIRST) + 1))
STEPS = int(os.environ.get("STEPS", 100 if FULL else 30))


class Other:
    """another program: reads the page, waits or not, writes it back changed. It never changes a word the user typed, only
    adds words, rewrites and removes its own, moves and removes whole blocks, and now and then writes back an old copy.
    `words`: all it has written; `taken`: those of them it has taken away again. A word of the user's in a block that it
    removes is not in `taken`: it must be kept (chapter 12)."""

    def __init__(self, graph, chance):
        self.graph, self.chance, self.count = graph, chance, 0
        self.words, self.taken, self.copies, self.log, self.steps = [], set(), [], [], []

    def new(self):
        self.count += 1
        return word("z", self.count - 1)

    def step(self):
        text = (self.graph / JOURNAL).read_text()
        self.copies.append(text)
        blocks = []  # each with its further lines
        for line in text.split("\n"):
            if line.lstrip("\t").startswith("-") or line and not blocks:
                blocks.append([line])
            elif line:
                blocks[-1].append(line)
        c = self.chance
        what = c.choice(["append", "append", "insert", "prefix", "rewrite", "remove", "swap", "stale"]) if blocks else "append"
        i = c.randrange(len(blocks) or 1)
        if what == "append":
            blocks.append([f"- {self.new()}"])
        elif what == "insert":
            blocks.insert(i, [f"- {self.new()}"])
        elif what == "prefix" and "- " in blocks[i][0]:
            blocks[i][0] = blocks[i][0].replace("- ", f"- {self.new()} ", 1)
        elif what == "rewrite" and (mine := [w for w in words_of(blocks[i][0]) if w in self.words]):
            blocks[i][0] = blocks[i][0].replace(c.choice(mine), self.new())
        elif what == "remove" and len(blocks) > 2 and i:
            blocks.pop(i)
        elif what == "swap" and len(blocks) > 2 and i:
            blocks[i], blocks[i - 1] = blocks[i - 1], blocks[i]
        elif what == "stale" and len(self.copies) > 1:
            blocks = [[line for line in c.choice(self.copies[-4:]).split("\n") if line]]
        else:
            return
        self.log.append(what)
        written = "".join(line + "\n" for block in blocks for line in block)
        write(self.graph, JOURNAL, written)
        self.steps.append((what, text, written))
        now = {w for w in words_of(written) if w.startswith("z")}
        self.taken |= {w for w in words_of(text) if w.startswith("z")} - now
        self.words += sorted(now - set(self.words))


def judge(run, app_home, graph, typed, other, perhaps=(), blind=False):
    texts = (list(pages(graph).values()), kept(app_home) + trash(graph))
    wrong = account(typed, other.words, other.taken, texts, spare=["start"], perhaps=perhaps)
    if blind:
        wrong.update(lost=letters_lost(typed, other.words, other.taken, texts), mixed=[])
    # a stale copy brings back what that program itself had taken away, beside my wording of it: costs no text (Q19)
    twins = [w for w in wrong["doubled"] if w in other.taken]
    wrong["doubled"] = [w for w in wrong["doubled"] if w not in twins]
    record = dict(run, words=len(typed) + len(other.words), twins=len(twins), **{k: len(v) for k, v in wrong.items()})
    with open(real_root() / "scratch/app-random.jsonl", "a") as f:
        f.write(json.dumps(record) + "\n")
    # Q19: in the model 10 words in 31,000 run together or are mixed; a run of this size should show none
    allowed = record["words"] * 10 // 31000
    said = f"{run}: {wrong}\nprogram did: {other.log}\nfile:\n{(graph / JOURNAL).read_text()}"
    said += "".join(f"\n--- {what}: read, then written\n{read}---\n{written}" for what, read, written in other.steps)
    assert not wrong["lost"], said
    assert len(wrong["mixed"]) + len(wrong["doubled"]) <= allowed, said


def sees(window, typed):
    """waits until the window shows the last word typed in either of them, unless the other program has taken it away"""
    try:
        window.app.wait(lambda: not typed or any(typed[-1] in row for row in rows(window)), "the last word", 2)
    except TimeoutError:
        pass


@pytest.mark.needs("shared windows", "joins")
@pytest.mark.parametrize("seed", SEEDS)
def test_random_two_windows_and_another_program(apps, seed):
    chance = random.Random(seed)
    late = chance.choice(["0", "100,0", "300,50"])  # also drawn in a release build, so that a seed stays one run
    app = start(apps, "- start\n", answer_ms="0" if RELEASE else late)
    windows = [app.main, second_window(app)]
    for w in windows:
        end_of(w, "start")
    other = Other(app.graph, random.Random(seed + 1))
    typed, blind, before = [], seed % 2 == 1, None
    for _ in range(STEPS):
        roll = chance.random()
        w = chance.choice(windows)
        if roll < 0.55 and w is not before:
            if not blind:
                sees(w, typed)
            before = w
        if roll < 0.45:
            typed.append(word("q", len(typed)))
            w.press("End")
            w.type(" " + typed[-1])
        elif roll < 0.55:
            w.press("End", "Return")
            typed.append(word("q", len(typed)))
            w.type(typed[-1])
        elif roll < 0.7:
            w.press(chance.choice(["Up", "Down"]), "End")
        elif roll < 0.73:
            w.press("Tab" if chance.random() < 0.5 else "shift+Tab")
        else:
            other.step()
        time.sleep(chance.choice([0, 0.02, 0.2, 1.2]) if chance.random() < 0.3 else 0)
    still(app, seconds=3, limit=20)

    def alike():
        shown = [b.strip() for b in outline(app.read(JOURNAL))]
        return all([r.strip() for r in rows(w, but_held=True)] == shown for w in windows)

    try:
        app.wait(alike, "windows and file show the same", 10)
    except TimeoutError:
        raise AssertionError(f"seed {seed}: {[rows(w) for w in windows]}, struck out {[taken_away(w) for w in windows]}, but the file holds {app.read(JOURNAL)!r}")
    judge({"seed": seed, "steps": STEPS, "mode": "windows"}, app.home, app.graph, typed, other, blind=blind)


@pytest.mark.needs("serve")
@pytest.mark.parametrize("seed", SEEDS)
def test_random_commands_and_another_program(apps, cli, seed):
    chance = random.Random(seed)
    graph = apps.graph({"logseq/config.edn": "{}\n", JOURNAL: "- start\n"})
    home = apps.home()
    tine = cli(graph)
    tine.env = dict(home.env)
    tine.serve()
    other = Other(graph, random.Random(seed + 1))
    running = []
    for _ in range(STEPS):
        if chance.random() < 0.5:
            w = word("q", len(running))
            running.append((w, tine.start("add", w, "--journal")))
        else:
            other.step()
        time.sleep(chance.choice([0, 0.02, 0.2, 1.2]))
    typed, perhaps = [], []
    for w, p in running:
        code = p.wait(15)
        if code == 0:
            typed.append(w)
        elif code == 8:  # nobody knows whether it was done
            perhaps.append(w)
    tine.ok("add", "start", "--journal")
    time.sleep(3)
    judge({"seed": seed, "steps": STEPS, "mode": "commands"}, home, graph, typed, other, perhaps)
