#!/usr/bin/env python3
"""Make a large made-up graph: make-large-graph.py OUT_DIR [--pages N] [--seed S] [--journal-share F]

The same arguments give the same bytes. OUT_DIR must be empty or absent. Markdown only.
Links follow a power law: a few pages are linked from very many blocks, most from a handful or none.
A few pages are very long, a few lines are very long.
"""
import argparse
import datetime as dt
import itertools
import pathlib
import random
import uuid

WORDS = ("garden soil seed water light shade harvest bed path fence shed tool paint wood stone leaf root branch "
         "morning evening week month plan note idea question answer draft review meeting budget price order "
         "letter book chapter page reader library river bridge station train ticket journey map north south "
         "recipe bread salt flour oven kitchen table chair window lamp winter spring summer autumn "
         "zahrada voda kniha cesta okno jaro léto podzim zima 庭 水 本 道 窓 κήπος νερό βιβλίο сад вода книга").split()
MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
DAYS = "Mon Tue Wed Thu Fri Sat Sun".split()
TODAY = dt.date(2026, 12, 10)


def ordinal(n):
    return f"{n}{'th' if 10 < n % 100 < 14 else {1: 'st', 2: 'nd', 3: 'rd'}.get(n % 10, 'th')}"


def title_of(day):
    return f"{MONTHS[day.month - 1]} {ordinal(day.day)}, {day.year}"


class Maker:
    def __init__(self, pages, seed, journal_share):
        self.rng = random.Random(seed)
        journals = int(pages * journal_share)
        self.days = [TODAY - dt.timedelta(days=i) for i in range(journals)]
        self.names = self.page_names(pages - journals)
        # Popularity: rank r is picked with weight 1 / r^1.1.
        ranked = self.names + [title_of(d) for d in self.days]
        self.rng.shuffle(ranked)
        self.ranked = ranked
        self.cum = list(itertools.accumulate(1 / (r ** 1.1) for r in range(1, len(ranked) + 1)))
        self.ids = []

    def words(self, low, high):
        return " ".join(self.rng.choices(WORDS, k=self.rng.randint(low, high)))

    def page_names(self, count):
        names, seen, parents = [], set(), []
        for i in range(count):
            name = f"{self.words(1, 3)} {i}".capitalize()
            if parents and self.rng.random() < 0.15:
                name = f"{self.rng.choice(parents)}/{name}"
            elif self.rng.random() < 0.02:
                name += self.rng.choice(["?", " (draft)", " & more", ", part 2", " #1", ": notes", " 🌱"])
            if name.casefold() in seen:
                continue
            seen.add(name.casefold())
            names.append(name)
            if len(parents) < max(5, count // 50) and self.rng.random() < 0.05:
                parents.append(name)
        return names

    def target(self):
        return self.rng.choices(self.ranked, cum_weights=self.cum)[0]

    def inline(self):
        r, roll = self.rng, self.rng.random()
        if roll < 0.55:
            return f"[[{self.target()}]]"
        if roll < 0.70:
            name = self.target()
            return f"#[[{name}]]" if any(c in name for c in " ,#?:()&") else f"#{name}"
        if roll < 0.80 and self.ids:
            return f"(({r.choice(self.ids)}))"
        if roll < 0.90:
            return f"**{self.words(1, 3)}**"
        return f"[{self.words(1, 2)}](https://example.org/{r.randrange(10 ** 6)})"

    def block(self, depth):
        r = self.rng
        pad = "\t" * depth
        parts = [self.words(3, 14)]
        for _ in range(r.choices([0, 1, 2, 4], weights=[55, 30, 12, 3])[0]):
            parts.insert(r.randint(0, len(parts)), self.inline())
        text = " ".join(parts)
        props, dates = [], []
        if r.random() < 0.12:
            marker = r.choices(["TODO", "DOING", "DONE", "LATER", "NOW", "WAITING", "CANCELED"],
                               weights=[30, 4, 45, 10, 3, 4, 4])[0]
            priority = r.choice(["", "", "", "[#A] ", "[#B] ", "[#C] "])
            text = f"{marker} {priority}{text}"
            if r.random() < 0.3:
                day = TODAY + dt.timedelta(days=r.randint(-200, 60))
                kind = r.choice(["SCHEDULED", "DEADLINE"])
                repeat = r.choice(["", "", "", " +1w", " .+2d", " ++1m"])
                dates.append(f"{kind}: <{day.isoformat()} {DAYS[day.weekday()]}{repeat}>")
        if r.random() < 0.05:
            props.append(f"{r.choice(['status', 'rating', 'source', 'area'])}:: {r.choice(['open', 'done', '3', '5', self.words(1, 2)])}")
        if r.random() < 0.03:
            ident = str(uuid.UUID(int=r.getrandbits(128), version=4))
            self.ids.append(ident)
            props.append(f"id:: {ident}")
        lines = [f"{pad}- {text}"]
        lines += [f"{pad}  {line}" for line in dates + props]
        if r.random() < 0.02:
            lines += [f"{pad}  ```python", f"{pad}  total = {r.randrange(100)} * 2", f"{pad}  ```"]
        elif r.random() < 0.04:
            lines.append(f"{pad}  {self.words(8, 30)}")
        return lines

    def body(self, blocks, line_sizes=()):
        out, depth = [], 0
        for _ in range(blocks):
            out += self.block(depth)
            depth = max(0, min(8, depth + self.rng.choices([-2, -1, 0, 1], weights=[5, 17, 48, 30])[0]))
        for size in line_sizes:
            out.append("- " + self.words(size // 6, size // 6))
        return "\n".join(out) + "\n"

    def size(self):
        # Most pages are small; the tail is long.
        return min(600, int(self.rng.paretovariate(1.2) * 3))


def stem(name):
    out = []
    for c in name:
        if c == "/":
            out.append("___")
        elif c in '<>:"\\|?*#%' or ord(c) < 32:
            out.append(f"%{ord(c):02X}")
        else:
            out.append(c)
    return "".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=pathlib.Path)
    parser.add_argument("--pages", type=int, default=2000, help="pages and journal days together")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--journal-share", type=float, default=0.3)
    args = parser.parse_args()
    if args.out.exists() and any(args.out.iterdir()):
        parser.error(f"{args.out} is not empty")
    for folder in ("logseq", "pages", "journals"):
        (args.out / folder).mkdir(parents=True, exist_ok=True)
    maker = Maker(args.pages, args.seed, args.journal_share)

    def write(path, text):
        with open(args.out / path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)

    write("logseq/config.edn", "{:meta/version 1\n :file/name-format :triple-lowbar\n :preferred-workflow :now}\n")
    long_pages = max(1, min(8, len(maker.names) // 500))
    long_at = set(maker.rng.sample(range(len(maker.names)), long_pages))
    lines_at = set(maker.rng.sample(range(len(maker.names)), min(len(maker.names), long_pages * 3)))
    for i, name in enumerate(maker.names):
        head = ""
        if maker.rng.random() < 0.05:
            head += f"alias:: {maker.words(1, 2)} alias {i}\n"
        if maker.rng.random() < 0.15:
            head += f"tags:: {maker.target().replace(',', '')}\n"
        if head:
            head += "\n"
        blocks = maker.rng.randint(3000, 8000) if i in long_at else maker.size()
        sizes = [maker.rng.choice([10_000, 40_000, 200_000])] if i in lines_at else []
        write(f"pages/{stem(name)}.md", head + maker.body(blocks, sizes))
    for day in maker.days:
        write(f"journals/{day:%Y_%m_%d}.md", maker.body(maker.size()))


if __name__ == "__main__":
    main()
