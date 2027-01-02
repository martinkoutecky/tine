#!/usr/bin/env python3
"""Times questions from outside, by the command line with `tine serve` holding the graph: what the core and the way out of it
take, without a window. The rows of perf/run.py with the same budgets measure the same questions on the screen.

  perf/commands.py PROGRAM [--graph large|small] [--n 20] [--dry]       run it by: bin/build timing -- perf/commands.py ...

One line per row goes to perf/results.jsonl (--dry: only to the screen), in the form of perf/run.py: `ok`, `tight` (too slow for
the old laptop) or `over`. Ends with 1 if a row is over or an answer is wrong.
"""
import argparse, json, math, os, pathlib, shutil, subprocess, sys, tempfile, time

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import graph as graphs
from run import CPU, RESULTS, WORK

PAGES = {"large": 10_000, "small": 500}
#      row              budget in chapter 20, ms; the command; what its answer must hold
ROWS = {
    "ask-status": (100, ["status"], lambda a: a["state"] == "ready"),  # a program started, connected and gone: in all the others, too
    "ask-names": (100, ["search", "quok", "--blocks", "0"], lambda a: len(a["hits"]) == 5),
    "ask-names-many": (100, ["search", "a", "--blocks", "0"], lambda a: len(a["hits"]) == 20 and a["has_more"]["pages"]),
    "ask-rare": (1000, ["search", "zanzibarque", "--pages", "0"], lambda a: len(a["hits"]) == 30),
    "ask-common": (1000, ["search", "perf", "--pages", "0"], lambda a: len(a["hits"]) == 50 and a["has_more"]["blocks"]),
    "ask-nothing": (1000, ["search", "no such words", "--pages", "0"], lambda a: a["hits"] == []),
    "ask-refs": (500, ["refs", "perf renamed"], lambda a: sum(len(g["blocks"]) for g in a["groups"]) >= 200),
    # no row in chapter 20: held to the one of a search in all blocks
    "ask-query": (1000, ["query", "(and (task TODO) (priority A) (not [[perf renamed]]))"], lambda a: a["total"] > 100 and not a["diagnostics"]),
    "ask-query-words": (1000, ["query", '(and "perf" (between -30d today))'], lambda a: a["anchor"] == "block"),
    "ask-query-all": (1000, ["query", "(property status)"], lambda a: a["total"] > 1000),  # each result printed
    "ask-query-pages": (1000, ["query", "(page-property tags)"], lambda a: a["anchor"] == "page" and a["total"] > 10),
}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("program", type=pathlib.Path)
    ap.add_argument("--graph", default="large", choices=PAGES)
    ap.add_argument("--n", type=int, default=20)
    ap.add_argument("--dry", action="store_true")
    a = ap.parse_args()
    program = str(a.program.resolve())
    original = graphs.make(WORK / f"graph-{a.graph}", PAGES[a.graph])
    folder = pathlib.Path(tempfile.mkdtemp(prefix="c-", dir=WORK))
    graph = folder / "graph"
    graphs.fresh_copy(original, graph)
    home = folder / "home"
    home.mkdir()
    (folder / "r").mkdir(mode=0o700)  # a socket's path must be short
    env = {**os.environ, "HOME": str(home), "XDG_RUNTIME_DIR": str(folder / "r")} | {f"XDG_{n}_HOME": str(home / n.lower()) for n in ("DATA", "CONFIG", "CACHE", "STATE")}

    def ask(words):
        start = time.perf_counter()
        said = subprocess.run([program, "-g", str(graph), "--json", *words], env=env, capture_output=True, text=True, timeout=120)
        took = (time.perf_counter() - start) * 1000
        if said.returncode:
            sys.exit(f"{words}: {said.stderr}")
        return took, json.loads(said.stdout)

    bad, git = False, lambda *c: subprocess.run(["git", "-C", str(RESULTS.parent), *c], capture_output=True, text=True).stdout.strip()

    def out(row, budget, values):
        nonlocal bad
        values = sorted(values)
        p95 = values[math.ceil(0.95 * len(values)) - 1]
        status = "ok" if p95 <= budget / CPU else "tight" if p95 <= budget else "over"
        bad |= status == "over"
        line = {"when": time.strftime("%Y-%m-%dT%H:%M:%S"), "rev": git("rev-parse", "--short=10", "HEAD"), "app": "commands", "graph": a.graph, "row": row,
                "n": len(values), "load": round(os.getloadavg()[0], 1), "p50": round(values[len(values) // 2], 1), "p95": round(p95, 1),
                "max": round(values[-1], 1), "budget": budget, "here": budget / CPU, "status": status}
        print(json.dumps(line), flush=True)
        if not a.dry:
            with open(RESULTS, "a") as f:
                f.write(json.dumps(line) + "\n")

    try:
        took, said = ask(ROWS["ask-rare"][1])  # starts `serve`, which reads the graph
        if said.get("still_reading"):
            sys.exit("the graph was not read after eight seconds")
        out("ask-first", 10_000, [took])
        for row, (budget, words, is_right) in ROWS.items():
            answers = [ask(words) for _ in range(a.n)]
            if not all(is_right(said) for _, said in answers):
                sys.exit(f"{row}: a wrong answer: {str(answers[0][1])[:500]}")
            out(row, budget, [took for took, _ in answers])
    finally:
        subprocess.run([program, "serve", str(graph), "--stop"], env=env, timeout=60)
        shutil.rmtree(folder, ignore_errors=True)
    sys.exit(bad)


if __name__ == "__main__":
    main()
