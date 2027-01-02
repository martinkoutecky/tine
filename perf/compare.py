#!/usr/bin/env python3
"""Is the new app slower than the old one? For a machine that is busy with other things.

  bin/build test -- perf/compare.py --old OLD.json --new NEW.json [--rows key] [--rounds 5] [--graph small] [--n 6]

Runs perf/run.py with both apps in turns (old new, new old, ...), so both suffer the same load, and compares the
medians of each round. Tried on 28 December 2026 with eight cores kept busy: a letter dearer by 2 ms showed in every
round. It says nothing about budgets: the slowest tries of one and the same app vary threefold under load, so for
"19 times in 20" there is only perf/run.py on a quiet machine (bin/build timing).

"slower": the median of the differences is above 1 ms and above a tenth, and four rounds in five agree. Exit 1.
"""
import argparse, pathlib, re, statistics, subprocess, sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import leaves

HERE = pathlib.Path(__file__).resolve().parent


def once(app, a):
    """The median of each row, from one run; a row that did not come is missing."""
    cmd = [sys.executable, HERE / "run.py", "--app", app, "--graph", a.graph, "--rows", a.rows, "--n", str(a.n), "--dry"]
    its = leaves.sign()
    run = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, preexec_fn=leaves.with_parent)
    try:
        text, said = run.communicate(timeout=a.limit)
        why = "" if run.returncode in (0, 1) and text else said.strip()[-400:]
    except subprocess.TimeoutExpired:
        run.terminate()  # not kill: it ends its app itself
        try:
            text, said = run.communicate(timeout=20)
        except subprocess.TimeoutExpired:
            run.kill()
            run.communicate()
        text, why = "", f"not done within {a.limit} s"
    if stayed := leaves.ended(its):
        sys.exit(f"{pathlib.Path(app).stem}: still there after its run, ended by force: {stayed}")
    if why:
        print(f"{pathlib.Path(app).stem}: {why}", file=sys.stderr, flush=True)
    for line in text.splitlines():
        if "p50" not in line and re.match(r"(small|large) ", line):  # a row that did not come says why
            print(f"{pathlib.Path(app).stem}: {line.strip()[:300]}", file=sys.stderr, flush=True)
    return {m[1]: float(m[2]) for m in re.finditer(r"^\w+ +(\S+) .*?p50 +([\d.]+) ", text, re.M)}


def verdict(old, new):
    differences = [n - o for o, n in zip(old, new)]
    middle, base = statistics.median(differences), statistics.median(old)
    agree = lambda sign: sum(sign * d > 0 for d in differences) >= 0.8 * len(differences)
    clear = abs(middle) > max(1, base / 10)
    return middle, "slower" if clear and middle > 0 and agree(1) else "faster" if clear and agree(-1) else "same"


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--old", required=True)
    p.add_argument("--new", required=True)
    p.add_argument("--rows", default="key")
    p.add_argument("--graph", default="small")
    p.add_argument("--rounds", type=int, default=5)
    p.add_argument("--n", type=int, default=6)
    p.add_argument("--limit", type=int, help="seconds for one run; 60, or 300 with the large graph")
    a = p.parse_args()
    a.limit = a.limit or (300 if a.graph == "large" else 60)
    pairs, lost, turn = {}, 0, 0
    while turn < a.rounds + lost and lost <= a.rounds:
        order = ["old", "new"] if turn % 2 == 0 else ["new", "old"]
        got = {which: once(getattr(a, which), a) for which in order}
        turn += 1
        both = got["old"].keys() & got["new"].keys()
        if not both:
            lost += 1
        for row in both:
            pairs.setdefault(row, []).append((got["old"][row], got["new"][row]))
        print(f"round {turn}: " + ("  ".join(f"{r} {got['old'][r]:g} -> {got['new'][r]:g}" for r in sorted(both)) or "a run did not finish"), flush=True)
    bad = False
    for row in a.rows.split(","):
        rounds = pairs.get(row, [])
        if len(rounds) < min(3, a.rounds):
            print(f"{row}: UNKNOWN, only {len(rounds)} rounds with both")
            bad = True
            continue
        middle, word = verdict(*zip(*rounds))
        print(f"{row}: {word} ({middle:+.1f} ms in the middle, {len(rounds)} rounds)")
        bad |= word == "slower"
    sys.exit(bad)


if __name__ == "__main__":
    main()
