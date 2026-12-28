"""hooks.py <src folder>: puts what the kit needs into its copy of the prototype: the trace for Lean, and for each rule a way
to break it (BREAK=name). Fails if a line it hangs on is no longer there, so the prototype itself stays free of both."""
import re, sys
T = "crate::join_trace::"
def b(name): return f'{T}broken("{name}")'
AFTER = [  # the trace: a statement after a line
    ("join.rs", "let old = old.map_or_else(|| vec![Block { depth: 0, raw: \"\" }], flat);", "old(old.iter().map(|b| (b.depth, b.raw)));"),
    ("join.rs", "one_id(&mut out, &sides[0].page, org);\n    }", "out(out.iter().map(|o| (o.depth, &*o.raw, o.second.as_deref(), o.look, o.at)));"),
    ("join.rs", "under[up] |= wrote || under[at];\n            }\n        }", "side(other.is_some(), &now, &under);"),
    ("join.rs", "&& is_one_block(&raw, org, first);", "reads(right);"),
    ("join.rs", "let now = [mine, theirs].map(|new| kept(old, new));", "kept(&now[0], &now[1]);"),
]
JOIN = "let words = join_words(&old.words, &mine.words, &theirs.words)"
BREAK = [  # name, file, the rule, the rule broken
    ("pair", "diff.rs", "Some(m - 1 - y - k)", "Some(m - 1 - y - if {} {{ 0 }} else {{ k }})"),
    ("once", "join.rs", "Some(t) => t.map(", "Some(t) => t.filter(|_| !{}).map("),
    ("ends", "join.rs", "(kept(mine, theirs), new[1].start)", "(if {} {{ crate::join_trace::ends(mine, theirs) }} else {{ kept(mine, theirs) }}, new[1].start)"),
    ("parent", "join.rs", "up == sides[1].up[*t].map(Some)", "({} || up == sides[1].up[*t].map(Some))"),
    ("under", "join.rs", "|| sides[s].under[x]", "|| !{} && sides[s].under[x]"),
    ("below", "join.rs", "wrote || under[at]", "wrote || !{} && under[at]"),
    ("changed", "join.rs", "if b.raw != was.raw ||", "if !{} && b.raw != was.raw ||"),
    ("depth", "join.rs", "usize::from(mine.depth == was.depth)", "usize::from(!{} && mine.depth == was.depth)"),
    ("second", "join.rs", "None => first.second = Some(", "None if {} => {{}}\n None => first.second = Some("),
    ("id", "join.rs", "while id(raw).is_some_and(", "while !{} && id(raw).is_some_and("),
    ("between", "join.rs", "chain(lines(m)?)", "chain(if {} {{ lines(m).unwrap_or(m.to_vec()) }} else {{ lines(m)? }})"),
    ("lines", "join.rs", "= lines(t) {", "= lines(t).filter(|_| !{}) {{"),
    ("bare", "join.rs", "(program == was || program == yours)", "(if {} {{ t == o || t == m }} else {{ program == was || program == yours }})"),
    ("blank", "join.rs", "(Some(x), Some(y)) if is_word(word)", "(Some(x), Some(y)) if {} || is_word(word)"),
    ("keys", "join.rs", "to.mine.push(o.at[0]);", "to.mine.push(o.at[0].filter(|_| !{}));"),
    ("notice", "join.rs", "|= !there(0) && !there(1);", "|= !{} && !there(0) && !there(1);"),
    ("version", "join.rs", "if let Some(raw) = o.second {", "if let Some(raw) = o.second.filter(|_| !{}) {{"),
    ("count", "join.rs", "count(&now, x) <= count(&mine, x).max(count(&theirs, x))", "{} || count(&now, x) <= count(&mine, x).max(count(&theirs, x))"),
    ("taken", "join.rs", "Some(other) => !other.contains(&(&page[*x], &None))", "Some(other) => {} || !other.contains(&(&page[*x], &None))"),
    ("more", "join.rs", "None => next - n <= end - o", "None => !{} && next - n <= end - o"),
    ("last", "join.rs", "let new = (n..next)", "let new = (n.max(if {} {{ next - (end - o).min(next - n) }} else {{ n }})..next)"),
    ("other", "join.rs", "!texts[1..].iter().any(|new| another(", "!texts[1..].iter().any(|new| !{} && another("),
    ("read", "join.rs", "right.then_some(raw)", "(right || {}).then_some(raw)"),
]
src = {}
def change(f, old, new):
    text = src.setdefault(f, open(f"{sys.argv[1]}/{f}").read())
    if text.count(old) != 1: sys.exit(f"hooks.py: {text.count(old)} times in {f}: {old}")
    src[f] = text.replace(old, new)
for f, line, call in AFTER: change(f, line, f"{line}\n    {T}{call}")
change("join.rs", JOIN + "?;", f"{JOIN};\n    {T}words(texts, [&old.words, &mine.words, &theirs.words], words.as_deref());\n    let words = words?;")
for name, f, old, new in BREAK: change(f, old, new.format(b(name)))
for f, text in src.items(): open(f"{sys.argv[1]}/{f}", "w").write(text)
