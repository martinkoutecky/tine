#!/usr/bin/env python3
"""Freeze s3 scenarios/oracles and full-state random Quint traces into Rust fixtures.

Parser adapted from the read-only lean1/replay.py (same frozen syntax).
All generated models, logs and ITF files stay in this worktree's scratch/.
"""
import argparse, ast, hashlib, json, os, re, subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

def lex(s):
    return re.findall(r'"[^"]*"|\d+|[A-Za-z_][\w\x27]*|==|!=|>=|<=|->|=>|[^\s]', s)

class Parser:
    def __init__(self, s):
        self.ts = lex(s); self.i = 0
    def pop(self, t=None):
        x = self.ts[self.i]; self.i += 1
        if t is not None: assert x == t, (x,t,self.ts[self.i-8:self.i+8])
        return x
    def peek(self): return self.ts[self.i] if self.i < len(self.ts) else None
    def expr(self, minprec=0):
        t = self.pop()
        if t == '(':
            x = self.expr(); self.pop(')')
        elif t == 'if':
            self.pop('('); c = self.expr(); self.pop(')')
            a = self.expr(1); self.pop('else'); b = self.expr(1)
            x = ('if', c, a, b)
        elif t == '-': x = ('neg', self.expr(9))
        elif t == '{':
            fields = []
            while self.peek() != '}':
                field = self.pop(); self.pop(':'); fields.append((field, self.expr()))
                if self.peek() == ',': self.pop()
            self.pop('}'); x = ('record', fields)
        else: x = ('id',t)
        while True:
            t = self.peek()
            if t == '(':
                self.pop(); args=[]
                if self.peek() != ')':
                    args.append(self.expr())
                    while self.peek() == ',': self.pop(); args.append(self.expr())
                self.pop(')'); x = ('call',x,args)
            elif t == '.':
                self.pop(); x=('dot',x,self.pop())
            elif t in {'->':1,'=>':1,'or':2,'and':3,'==':4,'!=':4,'>':4,'<':4,'>=':4,'<=':4,'+':5,'-':5}:
                prec={'->':1,'=>':1,'or':2,'and':3,'==':4,'!=':4,'>':4,'<':4,'>=':4,'<=':4,'+':5,'-':5}[t]
                if prec < minprec: break
                self.pop(); x=('bin',t,x,self.expr(prec+1))
            else: break
        return x

def parse(s):
    p=Parser(s); e=p.expr(); assert p.i == len(p.ts), p.ts[p.i:]; return e

def name(e):
    return e[1] if e[0]=='id' else None


SHA = "d40a4445b85439a54f25e5cae8fa94b515698ab17a78087cee56c4c75d9ad908"
SCENARIO_SHA = "e7edfc51b5a27faf15c0d1c8ba5fc054e35114cedc3d4b5f617adae2f73ae460"
SCENARIO_COUNT = 271
VEHICLE_SCENARIO_SHA = "f42bf32221e7b8e9529a47c8555b13489afd68ce0f837c57804e8f0effc56e16"
VEHICLE_PAGES = 5
PROFILES = {
    "base": 'Set("crash", "power")',
    "R1": 'Set("crash", "power", "R1")',
    "weak": 'Set("crash", "power", "weak")',
    "all": 'Set("crash", "power", "R1", "weak")',
}
PACKED_APPLY = """  action opApplyPacked(e0: bool, e1: bool, e2: bool, t0: int, t1: int, t2: int, c0: int, c1: int, c2: int, dst: int, src: int): bool =
    opApply(PAGES.filter(p => (p == 0 and e0) or (p == 1 and e1) or (p == 2 and e2)).mapBy(p => if (p == 0) t0 else if (p == 1) t1 else t2),
      Map(0 -> c0, 1 -> c1, 2 -> c2), dst, src)
"""

def scenarios(source):
    source = re.sub(r"//[^\n]*", "", source)
    matches = list(re.finditer(r"\b(action|val|run)\s+(\w+)\s*(\([^\n]*?\))?\s*(?::\s*[\w\s\[\]>-]+?)?\s*=", source))
    definitions, runs = {}, []
    for i, m in enumerate(matches):
        kind, n, params = m.groups()
        if n in ["noop", "ok", "planCreate"]: continue
        body = source[m.end():matches[i+1].start() if i+1 < len(matches) else len(source)].strip()
        definitions[n] = (re.findall(r"(\w+)\s*:", params or ""), parse(body))
        if kind == "run": runs.append(n)
    def predicate(e):
        if isinstance(e, list): return [predicate(a) for a in e]
        if not isinstance(e, tuple): return e
        if e[0] == "id" and e[1] in definitions and not definitions[e[1]][0]:
            return predicate(definitions[e[1]][1])
        return tuple(predicate(a) for a in e)
    def expand(e, stack=()):
        if e[0] == "call" and e[1][0] == "dot" and e[1][2] in ["then", "expect"]:
            pre = expand(e[1][1], stack)
            return pre + (expand(e[2][0], stack) if e[1][2] == "then" else [["expect", predicate(e[2][0])]])
        if e[0] == "if":
            return [["if", e[1], expand(e[2], stack), expand(e[3], stack)]]
        if e[0] == "id" and e[1] == "init": return [["init"]]
        if e[0] == "id" and e[1] == "noop": return []
        if e[0] == "call" and e[1][0] == "dot" and e[1][2] == "fail":
            return [["fail", expand(e[1][1], stack)]]
        n = name(e) if e[0] == "id" else name(e[1]) if e[0] == "call" else None
        if n in definitions:
            params, body = definitions[n]
            mapping = dict(zip(params, e[2] if e[0] == "call" else []))
            def subst(t):
                if isinstance(t, list): return [subst(a) for a in t]
                if not isinstance(t, tuple): return t
                if t[0] == "id" and t[1] in mapping: return mapping[t[1]]
                return tuple(subst(a) for a in t)
            assert n not in stack
            return expand(subst(body), stack+(n,))
        assert n is not None, e
        return [["action", n, e[2] if e[0] == "call" else []]]
    return {n: expand(("id", n)) for n in runs}

def command(args, log, env):
    if Path(str(args[0])).name == "quint":
        agents = Path(env.get("TINE_AGENTS", ROOT.parent / "tine-agents"))
        args = ["flock", agents / "og/.tlc.lock", *args]
    r = subprocess.run([*map(str, args)], text=True, capture_output=True, env=env)
    log.write_text(r.stdout+r.stderr)
    return r


def scenario_outcomes(quint, model, source, work, suffix, profile, mutant, reuse, env):
    path = work / f"{profile}-{mutant}{suffix}.qnt"
    path.write_text(model.replace("  // @@SCENARIOS@@", source))
    log = work / f"scenarios-{profile}-{mutant}{suffix}.log"
    if not reuse:
        result = command([quint, "test", path, "--backend", "typescript", "--max-samples", "1",
                          "--verbosity", "2", "--match", "^(max|own|q|m)[A-Z]"], log, env)
        assert result.returncode in [0, 1], log.read_text()
    out = log.read_text()
    statuses = {n: "pass" for n in re.findall(r"ok (\w+) passed", out)}
    errors = re.findall(r"\n\s+\d+\) (\w+):\n\s+Error \[(QNT\d+)\]: ([^\n]*)", out)
    for name, code, message in errors:
        # A disabled action can prevent reaching an expect, without evaluating its predicate.
        if code == "QNT508" and message.startswith('Cannot continue to "expect"'):
            statuses[name] = "disabled"
        else:
            statuses[name] = {"QNT508": "assertion", "QNT507": "disabled", "QNT513": "disabled",
                              "QNT511": "false"}.get(code, code)
    return statuses

def decode(v):
    if isinstance(v, list): return [decode(x) for x in v]
    if not isinstance(v, dict): return v
    if "#bigint" in v: return int(v["#bigint"])
    if "#map" in v:
        pairs = v["#map"]
        assert sorted(int(decode(k)) for k, _ in pairs) == list(range(len(pairs)))
        return [decode(x) for _, x in sorted(pairs, key=lambda kv: int(decode(kv[0])))]
    if "#set" in v: return sorted((decode(x) for x in v["#set"]), key=lambda x: x)
    if "#tup" in v: return [decode(x) for x in v["#tup"]]
    return {k: decode(x) for k, x in v.items() if k != "#meta"}

def traced_model(model):
    # Instrument only the next-state driver; no original rule is changed.
    begin = model.index("  action step = any {")
    end = model.index("  // ================================================================ THE GUARANTEE", begin)
    groups = []
    # Bias toward protocol progress while retaining every original choice.
    # Unbiased simulation mostly crashes before windows can send or saves run.
    weights = {"wOpen": 8, "wSend": 20, "wRecv": 20, "wEdit": 8,
               "wResolve": 8, "wOpTo": 12, "opRename": 12, "opDelete": 8, "opApplyPacked": 12, "flushDel": 20, "deliverUp": 20, "flush": 8,
               "check": 20, "rename": 20, "dirSync": 20, "launch": 20,
               "observe": 4, "draftSync": 4, "wDiscard": 2, "wClose": 2,
               "switchReq": 2}
    def emit(n, args=(), bind=""):
        encoded = [f"if ({a}) 1 else 0" if a in ["ok", "dur", "present", "k0", "k1", "k2", "r0", "r1", "r2", "e0", "e1", "e2"] else a for a in args]
        call = n + ("(" + ", ".join(args) + ")" if args else "")
        group = bind + ' all { ' + call + ', traceAction\' = { name: "' + n + '", args: List(' + ", ".join(encoded) + ') } }'
        groups.extend([group] * weights.get(n, 1))
    for n in ["wOpen", "wSend", "wDiscard", "wClose", "wRecv", "flush", "observe", "draftSync", "load"]:
        emit(n, ["p"], "nondet p = PAGES.oneOf()")
    for n in ["wEdit", "wResolve"]:
        emit(n, ["p", "v"], "nondet p = PAGES.oneOf() nondet v = TEXTS.oneOf()")
    emit("wOpTo", ["p", "q", "dS", "dD"], "nondet p = PAGES.oneOf() nondet q = PAGES.oneOf() nondet dS = TEXTS.oneOf() nondet dD = TEXTS.oneOf()")
    for n in ["check", "rename", "saveFail", "switchReq", "switchFin", "crash", "windowCrash", "launch"]:
        emit(n)
    for n in ["dirSync", "deliverUp"]: emit(n, ["ok"], "nondet ok = BOOLS.oneOf()")
    emit("extClaim", ["p", "present"], "nondet p = PAGES.oneOf() nondet present = BOOLS.oneOf()")
    emit("extWriteD", ["p", "v", "dur"], "nondet p = PAGES.oneOf() nondet v = TEXTS.union(Set(ABSENT)).oneOf() nondet dur = BOOLS.oneOf()")
    emit("powerKBits", ["k0", "k1", "k2"], "nondet k0 = BOOLS.oneOf() nondet k1 = BOOLS.oneOf() nondet k2 = BOOLS.oneOf()")
    for n in ["opDelete", "flushDel"]: emit(n, ["p"], "nondet p = PAGES.oneOf()")
    emit("opRenamePacked", ["src", "dst", "r0", "r1", "r2", "t0", "t1", "t2"],
         "nondet src = PAGES.oneOf() nondet dst = PAGES.oneOf() nondet r0 = BOOLS.oneOf() nondet r1 = BOOLS.oneOf() nondet r2 = BOOLS.oneOf() nondet t0 = TEXTS.oneOf() nondet t1 = TEXTS.oneOf() nondet t2 = TEXTS.oneOf()")
    # s3.3: the feature plans on the bytes the pages hold now (cur); the
    # trace records them so the replay needs no state to decode the plan.
    emit("opApplyPacked", ["e0", "e1", "e2", "t0", "t1", "t2", "opCur(s, 0)", "opCur(s, 1)", "opCur(s, 2)", "dst", "if (dst == NONE) NONE else src"],
         "nondet e0 = BOOLS.oneOf() nondet e1 = BOOLS.oneOf() nondet e2 = BOOLS.oneOf() nondet t0 = TEXTS.union(Set(ABSENT)).oneOf() nondet t1 = TEXTS.union(Set(ABSENT)).oneOf() nondet t2 = TEXTS.union(Set(ABSENT)).oneOf() nondet dst = PAGES.union(Set(NONE)).oneOf() nondet src = PAGES.oneOf()")
    driver = """  action powerKBits(k0: bool, k1: bool, k2: bool): bool = powerK(PAGES.filter(p => (p == 0 and k0) or (p == 1 and k1) or (p == 2 and k2)))
  action opRenamePacked(src: int, dst: int, r0: bool, r1: bool, r2: bool, t0: int, t1: int, t2: int): bool =
    opRename(src, dst, PAGES.exclude(Set(src, dst)).filter(p => (p == 0 and r0) or (p == 1 and r1) or (p == 2 and r2)), Map(0 -> t0, 1 -> t1, 2 -> t2))
""" + PACKED_APPLY + """  var traceAction: { name: str, args: List[int] }
  action traceInit = all { init, traceAction' = { name: "init", args: List() } }
  action traceStep = any {
""" + ",\n".join(groups) + "\n  }\n"
    return model[:begin] + driver + model[end:]

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("model_dir", type=Path)
    ap.add_argument("--quint", type=Path)
    ap.add_argument("--scenario-source", type=Path, required=True, help="hash-pinned s3.5 scenarios in docs/storage-model/quint")
    ap.add_argument("--traces-per-profile", type=int, default=64)
    ap.add_argument("--steps", type=int, default=40)
    ap.add_argument("--sample", type=int, default=8, help="committed traces per profile; all generated traces are also replayed")
    ap.add_argument("--reuse", action="store_true", help="rebuild fixtures from existing logs/ITF, without claiming fresh Quint execution")
    ap.add_argument("--reuse-scenarios", action="store_true", help="reuse scenario oracle logs but generate fresh random traces")
    args = ap.parse_args()
    root = Path(__file__).resolve().parents[2]
    work = root / "target/s3"
    work.mkdir(parents=True, exist_ok=True)
    fixture = root/"crates/tine-pagehost/tests/fixtures/s2"; fixture.mkdir(parents=True, exist_ok=True)
    model = (args.model_dir/"storage-s35.qnt").read_text()
    assert hashlib.sha256(model.encode()).hexdigest() == SHA
    source = args.scenario_source.read_text()
    assert hashlib.sha256(source.encode()).hexdigest() == SCENARIO_SHA
    vehicle_source = (args.model_dir / "scenarios-vehicle-recovery.inc").read_text()
    assert hashlib.sha256(vehicle_source.encode()).hexdigest() == VEHICLE_SCENARIO_SHA
    singleton = scenarios(source)
    vehicles = scenarios(vehicle_source)
    assert len(singleton) == SCENARIO_COUNT and singleton.keys().isdisjoint(vehicles)
    muts = ast.literal_eval(re.search(r"// SWEEP-MUTS: (\{.*\})", model).group(1))
    quint = args.quint or args.model_dir.parent/"model/tools/node_modules/.bin/quint"
    env = {**os.environ, "TMPDIR": str(work)}
    jobs = [(p, "none") for p in PROFILES] + [(p, m) for m, p in muts.items()]
    outcomes = []
    for p, m in jobs:
        text = re.sub(r"pure val RACES: Set\[str\] = .*", f"pure val RACES: Set[str] = {PROFILES[p]}", model, count=1)
        text = re.sub(r'pure val MUTANT: str = ".*"', f'pure val MUTANT: str = "{m}"', text, count=1)
        reuse = args.reuse or args.reuse_scenarios
        statuses = scenario_outcomes(quint, text, source, work, "", p, m, reuse, env)
        assert statuses.keys() == singleton.keys(), (p, m, statuses.keys() ^ singleton.keys())
        if m == "none" or "m" + m in vehicles:
            expanded = text.replace("pure val PAGES = Set(0, 1, 2)",
                                    "pure val PAGES = Set(" + ", ".join(map(str, range(VEHICLE_PAGES))) + ")")
            extra = scenario_outcomes(quint, expanded, vehicle_source, work, "-vehicle", p, m, reuse, env)
            assert extra.keys() == vehicles.keys(), (p, m, extra.keys() ^ vehicles.keys())
            statuses.update(extra)
        assert m != "none" or set(statuses.values()) == {"pass"}
        assert m == "none" or statuses["m"+m] == "assertion"
        outcomes.append({"profile": p, "mutant": m, "outcomes": statuses})
        print(f"scenario oracle {p}/{m}: {len(statuses)}", flush=True)
    data = {"model_sha256": SHA, "scenario_sha256": SCENARIO_SHA, "vehicle_scenario_sha256": VEHICLE_SCENARIO_SHA,
            "scenario_pages": dict.fromkeys(vehicles, VEHICLE_PAGES), "scenarios": {**singleton, **vehicles},
            "oracles": outcomes}
    (fixture/"scenarios.json").write_text(json.dumps(data, separators=(",", ":"))+"\n")
    traces = []
    seeds = {p: str(20261009 + i * 7919) for i, p in enumerate(PROFILES)}
    for p in PROFILES:
        text = re.sub(r"pure val RACES: Set\[str\] = .*", f"pure val RACES: Set[str] = {PROFILES[p]}", model, count=1)
        path = work/f"trace-{p}.qnt"; path.write_text(traced_model(text))
        pattern = work/f"{p}-{{seq}}.itf.json"
        if not args.reuse:
            result = command([quint, "run", path, "--backend", "typescript", "--init", "traceInit", "--step", "traceStep", "--invariants", "guarantee", "orderHolds", "renameResolves", "--max-samples", args.traces_per_profile, "--n-traces", args.traces_per_profile, "--max-steps", args.steps, "--seed", seeds[p], "--verbosity", "1", "--out-itf", pattern], work/f"traces-{p}.log", env)
            assert result.returncode == 0, result.stdout+result.stderr
        paths = sorted(work.glob(f"{p}-*.itf.json"))
        assert len(paths) == args.traces_per_profile, (p, len(paths))
        for path in paths:
            states = json.loads(path.read_text())["states"]
            traces.append({"profile": p, "states": [{"action": decode(s["traceAction"]), "state": {"s": decode(s["s"]), "g": decode(s["g"])}} for s in states]})
        print(f"traces {p}: {len(paths)}", flush=True)
    seen = {s["action"]["name"] for t in traces for s in t["states"]}
    required = {"wOpen", "wSend", "wDiscard", "wClose", "wRecv", "flush", "observe", "draftSync",
                "wEdit", "wResolve", "wOpTo", "opRenamePacked", "opApplyPacked", "opDelete", "flushDel", "check", "rename", "saveFail", "switchReq", "switchFin",
                "crash", "windowCrash", "launch", "dirSync", "deliverUp", "extClaim", "extWriteD", "powerKBits", "load"}
    assert required <= seen, ("random corpus omitted actions", required-seen)
    all_data = {"model_sha256": SHA, "seeds": seeds, "max_steps": args.steps,
                "driver": "weighted-original-choices", "pages": 3, "traces": traces}
    (work/"traces.json").write_text(json.dumps(all_data, separators=(",", ":"))+"\n")
    sample = []
    for p in PROFILES:
        candidates = [t for t in traces if t["profile"] == p]
        covered = set()
        for _ in range(args.sample):
            # Deterministic greedy sample keeps rare actions (e.g. resolve)
            # instead of simply selecting the first eight random draws.
            best = max(range(len(candidates)), key=lambda i:
                       len({s["action"]["name"] for s in candidates[i]["states"]} - covered))
            chosen = candidates.pop(best)
            covered.update(s["action"]["name"] for s in chosen["states"])
            sample.append(chosen)
    from witnesses import pack
    sample = json.loads(json.dumps(sample))
    paths, actions = pack(sample, min_states=0)
    sample_data = {**all_data, "traces": sample, "paths": paths, "actions": actions}
    (fixture/"traces.json").write_text(json.dumps(sample_data, separators=(",", ":"))+"\n")
    print(f"generated {len(traces)} traces, {sum(len(t['states']) for t in traces)} states; committed {len(sample)} traces, {(fixture/'traces.json').stat().st_size} bytes")

if __name__ == "__main__": main()
