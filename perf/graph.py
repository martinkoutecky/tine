"""The graphs of chapter 20 for the timings: the fixture generator with that chapter's page sizes, plus pages whose texts perf/run.py knows."""
import datetime, importlib.util, json, math, os, pathlib, random, shutil, sys

HERE = pathlib.Path(__file__).resolve().parent
VERSION = 4  # raise it when anything here changes: old graphs are then made again


def generator():
    sys.dont_write_bytecode = True
    spec = importlib.util.spec_from_file_location("large", HERE.parent / "fixtures/make-large-graph.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)

    class Sized(mod.Maker):  # median page 6 blocks, 1 in 100 above 800; 10,000 pages give 650,000 blocks and 44 MB
        def size(self):
            return max(1, min(8000, int(self.rng.lognormvariate(math.log(6), 2.15))))

        def words(self, low, high):
            return super().words(max(1, low * 2 // 3), max(1, high * 2 // 3))

    mod.Maker = Sized
    return mod


def today_file():
    return f"journals/{datetime.date.today():%Y_%m_%d}.md"


def today_text():
    links = ["perf ordinary", "perf long", "perf find", "perf popular", "perf renamed", "perf beside"]
    return "- perf today first\n- perf today second\n- perf scribble\n" + "".join(f"- [[{l}]]\n" for l in links) + "- {{query (task TODO DOING)}}\n"


def make(out, pages, seed=1):
    """makes the untouched original once, and answers its folder"""
    out = pathlib.Path(out)
    stamp = out.with_suffix(".json")
    want = {"version": VERSION, "pages": pages, "seed": seed}
    if not (stamp.exists() and json.loads(stamp.read_text()) == want):
        shutil.rmtree(out, ignore_errors=True)
        mod = generator()
        sys.argv = ["make", str(out), "--pages", str(pages), "--seed", str(seed)]
        mod.main()
        maker = mod.Maker(1000, seed + 1, 0.3)
        page = lambda name, text: (out / f"pages/{name}.md").write_text(text, encoding="utf-8")
        page("perf ordinary", "- perf ordinary first\n" + maker.body(20))
        operand = "- perf above\n- perf operand\n\t- perf child one\n\t- perf child two\n- perf below\n"
        page("perf long", "- perf long first\n- [[perf ordinary]]\n" + operand + maker.body(1992) + "- perf long last\n")
        body = maker.body(4000).split("\n")
        body[3:3] = ["- perf quixotic near the top"]
        page("perf find", "- perf find first\n" + "\n".join(body))
        page("perf popular", "- perf popular first\n" + maker.body(8))
        page("perf renamed", "- perf renamed first\n" + maker.body(8))
        for n in ["Quokka ledger", "Quokbar", "Quokbin", "Quokbox", "Quokbit"]:
            page(n, "- a page for its name\n")
        files = sorted(p for p in (out / "pages").iterdir() if not p.name.startswith(("perf", "Quok")) and p.stat().st_size < 100_000)
        rng = random.Random(seed)
        for kind, count in (("popular", min(3000, len(files) * 2 // 3)), ("renamed", 200), ("zanzibarque", 30)):
            for i, p in enumerate(rng.sample(files, count)):
                with open(p, "a", encoding="utf-8") as f:
                    f.write(f"- perf {kind} hit {i:04}" + ("" if kind == "zanzibarque" else f" [[perf {kind}]]") + "\n")
        stamp.write_text(json.dumps(want))
    return out


def fresh_copy(original, to):
    """a working copy with today's page of the real date"""
    shutil.rmtree(to, ignore_errors=True)
    shutil.copytree(original, to)
    spent = "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:15:05] =>  00:45:00\n  :END:\n"
    beside = "".join(f"- {'perf beside first' if i == 0 else f'DONE beside {i}'}\n{spent if i else ''}" for i in range(2000))
    (pathlib.Path(to) / "pages/perf beside.md").write_text(beside, encoding="utf-8")
    path = pathlib.Path(to) / today_file()
    path.write_text(today_text(), encoding="utf-8")
    return pathlib.Path(to)
