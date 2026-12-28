//! A search for lost text on the real parser: random pages with links, dates, properties, code, ids and drawers; one to
//! three edits a side; what must hold is asked of each result. Every word that is written is new, so its way is known.
use crate::blocks::{document, flat, silent, Rng};
use std::collections::{BTreeMap, HashMap, HashSet};
use tine_text::block_regions::parse;
use tine_text::join::join_page;
use tine_text::join_trace::split;
use tine_text::Document;

pub type Page = (Option<String>, Vec<(usize, String)>);
pub struct Made<'a> { pub r: &'a mut Rng, pub n: usize, pub org: bool }
impl Made<'_> {
    /// Something to write in a line; `n` makes it one of its kind.
    pub fn word(&mut self) -> String {
        self.n += 1;
        let n = self.n;
        match self.r.to(26) {
            0 => format!("[[Page {n}]]"),
            1 => format!("((64f0a1b2-1111-4111-8111-{n:012}))"),
            2 => format!("{{{{embed [[p{n}]]}}}}"),
            3 => if self.org { format!("~c d {n}~") } else { format!("`c d {n}`") },
            4 => format!("#t{n}"),
            5 => format!("你好{n}世界"),
            6 => if self.org { format!("[[https://a.b/{n}][la bel]]") } else { format!("[la bel](https://a.b/{n})") },
            7 => format!("**bo{n} ld{n}**"),
            8 => format!("<2026-12-{:02} Mon>w{n}", 1 + n % 28),
            _ => format!("w{n}"),
        }
    }
    pub fn line(&mut self) -> String { let k = 1 + self.r.to(5); (0..k).map(|_| self.word()).collect::<Vec<_>>().join(" ") }
    /// A whole line that is no text: a property, a date, an id, a code block, a drawer.
    pub fn extra(&mut self) -> String {
        self.n += 1;
        let n = self.n;
        let key = *self.r.one(&["prio", "due", "tags", "Owner"]);
        match self.r.to(8) {
            0 | 1 => format!("id:: 64f0a1b2-2222-4222-8222-{n:012}"),
            2 => format!("SCHEDULED: <2026-11-{:02} Tue>", 1 + n % 28),
            3 => format!("DEADLINE: <2026-10-{:02} Wed>", 1 + n % 28),
            4 => format!("```\nlet a{n} = 1;\nlet b{n} = 2;\n```"),
            5 => format!(":LOGBOOK:\nCLOCK: [2026-12-0{} Mon 10:{:02}:00]\n:END:", 1 + n % 9, n % 60),
            _ => format!("{key}:: v{n}"),
        }
    }
    fn in_org(&self, raw: String) -> String {
        if !self.org { return raw }
        // Properties stand in one drawer after the title, dates before it.
        let (mut text, mut props, mut dates) = (Vec::new(), Vec::new(), Vec::new());
        for l in raw.split('\n') {
            if l == ":PROPERTIES:" || l == ":END:" && !text.iter().any(|t| *t == ":LOGBOOK:") { continue }
            match l.split_once(":: ") { Some((k, v)) => props.push(format!(":{k}: {v}")), None if l.starts_with("SCHED") || l.starts_with("DEAD") => dates.push(l.to_owned()),
                None if l.starts_with(':') && l.contains(": ") => props.push(l.to_owned()), None => text.push(l) }
        }
        let mut out = vec![if text.is_empty() { String::new() } else { text.remove(0).to_owned() }];
        out.extend(dates);
        if !props.is_empty() { out.push(":PROPERTIES:".into()); out.extend(props); out.push(":END:".into()) }
        out.extend(text.into_iter().map(|t| t.replace("```", "")));
        out.join("\n")
    }
    pub fn block(&mut self) -> String {
        if self.r.to(12) == 0 { return String::new() }
        let mut raw = ["", "", "", "TODO ", "[#A] "][self.r.to(5)].to_owned() + &self.line();
        while self.r.to(3) == 0 { raw += "\n"; raw += &if self.r.to(3) == 0 { self.line() } else { self.extra() } }
        self.in_org(raw)
    }
    pub fn page(&mut self) -> Page {
        let first = (self.r.to(3) == 0).then(|| if self.org { let (a, b) = (self.word(), self.word()); format!("#+TITLE: {a}\n#+tags: {b}") } else { self.n += 1; format!("title:: T{}\ntags:: a{}", self.n, self.n) });
        let k = 1 + self.r.to(6);
        let mut out: Vec<(usize, String)> = Vec::new();
        for _ in 0..k { let d = 1 + self.r.to(out.last().map_or(1, |b| b.0 + 1)); let b = self.block(); out.push((d, b)) }
        (first, out)
    }
    pub fn text(&mut self, raw: &str, first: bool) -> String {
        let words = split(raw, self.org);
        let mut w: Vec<String> = words;
        let at = self.r.to(w.len() + 1);
        match self.r.to(12) {
            0..=2 => { let x = self.word(); w.insert(at, format!(" {x} ")) }
            3 | 4 => { let x = self.word(); w.push(format!(" {x}")) }
            5 | 6 if !w.is_empty() => { let k = (1 + self.r.to(3)).min(w.len()); let at = at.min(w.len() - k); w.drain(at..at + k); }
            7 if !w.is_empty() => { let at = at.min(w.len() - 1); w[at] = self.word() }
            8 | 9 => { let x = if first { self.n += 1; format!("key{}:: v{}", self.n % 3, self.n) } else { self.extra() }; let s = w.concat(); let s = if s.is_empty() && first { x } else { s + "\n" + &x }; return if first { s } else { self.in_org(s) } }
            10 => { let s = w.concat(); return match s.strip_prefix("TODO ") { Some(r) => format!("DONE {r}"), None if !first => format!("{} {s}", ["TODO", "DOING"][self.r.to(2)]), None => s } }
            _ => { let i = w.concat(); let cuts: Vec<usize> = (0..=i.len()).filter(|k| i.is_char_boundary(*k)).collect(); let c = *self.r.one(&cuts); self.n += 1; return format!("{}x{}{}", &i[..c], self.n, &i[c..]) }
        }
        w.concat()
    }
    pub fn edit(&mut self, p: &mut Page) {
        let b = &mut p.1;
        let at = self.r.to(b.len());
        let end = |b: &[(usize, String)], at: usize| at + 1 + b[at + 1..].iter().take_while(|x| x.0 > b[at].0).count();
        match if b.is_empty() { 0 } else { self.r.to(20) } {
            0..=3 => { let to = if b.is_empty() { 0 } else { at + 1 }; let d = b.get(at).map_or(1, |x| x.0 + self.r.to(2)).max(b.get(to).map_or(1, |x| x.0)); let d = d.min(to.checked_sub(1).map_or(1, |p| b[p].0 + 1)); let raw = self.block(); b.insert(to, (d, raw)) }
            4 | 5 => { let e = end(b, at); b.drain(at..e); }
            6 => { b.remove(at); }
            7 => { let e = end(b, at); if at > 0 && b[at - 1].0 >= b[at].0 { b[at..e].iter_mut().for_each(|x| x.0 += 1) } }
            8 => { let e = end(b, at); let mut t: Vec<_> = b.drain(at..e).collect(); let to = self.r.to(b.len() + 1); let d = b.get(to).map_or(1, |x| x.0); let was = t[0].0; t.iter_mut().for_each(|x| x.0 = x.0 - was + d); b.splice(to..to, t); }
            9 => { let w = p.0.clone().unwrap_or_default(); let t = self.text(&w, true); p.0 = Some(t).filter(|t| !t.is_empty()) }
            _ => { let raw = b[at].1.clone(); b[at].1 = self.text(&raw, false) }
        }
    }
}

pub fn doc(p: &Page, org: bool) -> Document { document(&p.1, p.0.clone(), org) }
/// As a program writes it and Tine reads it.
fn read(p: &Page, org: bool) -> Document {
    let d = doc(p, org);
    parsed(&text(&d), org)
}
pub fn parsed(text: &str, org: bool) -> Document { if org { tine_text::org::parse_org(text) } else { tine_text::doc::parse(text) } }
pub fn text(d: &Document) -> String { if d.org { tine_text::org::serialize_org(d) } else { tine_text::doc::serialize(d) } }
pub fn page(d: &Document) -> Page { (d.pre_block.clone(), flat(d)) }

/// Old page and both sides, each read from its file; the last is the old page with what both changed alike. In every third
/// one both change the text of one or two old blocks alike (a task ticked on two devices). In every third one both write at
/// one place, besides: some blocks alike (a template on two devices), what each fills in between them, and an equal child
/// under a parent of its own.
pub fn three(made: &mut Made) -> [Page; 4] {
    let org = made.org;
    let old = page(&read(&made.page(), org));
    let mut alike = old.clone();
    if made.r.to(3) == 0 && !old.1.is_empty() {
        for _ in 0..1 + made.r.to(2) { let at = made.r.to(old.1.len()); let raw = alike.1[at].1.clone(); alike.1[at].1 = made.text(&raw, false) }
        alike = page(&read(&alike, org));
    }
    let both: Vec<(usize, String)> = if made.r.to(3) == 0 { (0..1 + made.r.to(4)).map(|_| (1 + made.r.to(2), made.block())).collect() } else { vec![] };
    let place = made.r.to(2) * old.1.len();
    let sides = [0, 1].map(|_| {
        let mut p = alike.clone();
        for _ in 0..usize::from(both.is_empty() && alike == old) + made.r.to(3) { made.edit(&mut p) }
        let mut new = Vec::new();
        for (d, raw) in &both {
            if made.r.to(4) == 0 { new.push((1, made.block())) }
            new.push(((*d).min(new.last().map_or(1, |b: &(usize, String)| b.0 + 1)), raw.clone()));
            if made.r.to(2) == 0 { new.push((new.last().unwrap().0 + made.r.to(2), made.block())) }
        }
        let place = if place == 0 { 0 } else { p.1.len() };
        p.1.splice(place..place, new);
        page(&read(&p, org))
    });
    let [m, t] = sides;
    [old, m, t, alike]
}
/// The parent of a block, by its text.
fn parent(p: &Page, at: usize) -> Option<&str> { p.1[..at].iter().rev().find(|b| b.0 < p.1[at].0).map(|b| &b.1[..]) }

fn all(p: &Page, org: bool) -> Vec<(String, bool)> {
    let first = p.0.iter().flat_map(|r| split(r, org)).map(|w| (w, true));
    first.chain(p.1.iter().flat_map(|b| split(&b.1, org)).map(|w| (w, false))).collect()
}
fn bag(p: &Page, org: bool) -> HashMap<String, usize> {
    let mut b = HashMap::new();
    for (w, _) in all(p, org) { if !w.trim().is_empty() { *b.entry(w).or_default() += 1 } }
    b
}
fn ids(p: &Page, org: bool) -> Vec<String> { p.0.iter().chain(p.1.iter().map(|b| &b.1)).filter_map(|r| parse(r, org).id.map(|i| i.value)).collect() }
fn things(raw: &str, org: bool) -> Vec<String> {
    let r = parse(raw, org);
    r.properties.iter().map(|p| p.key.to_lowercase()).chain(r.planning.iter().map(|p| p.kind.clone())).collect()
}

pub fn run(seed: u64, runs: usize, only: Option<&str>) {
    let mut r = Rng(seed);
    let mut bad: BTreeMap<&str, (usize, usize, String)> = BTreeMap::new();
    let (mut n, mut notices) = (0, 0);
    for _ in 0..runs {
        let org = r.to(3) == 0;
        let begun = r.to(10) == 0;
        let mut made = Made { r: &mut r, n: 0, org };
        let [old, m, t, alike] = three(&mut made);
        n += 1;
        let j = join_page((!begun).then_some(&doc(&old, org)), &doc(&m, org), &doc(&t, org));
        let quiet = tine_text::join_trace::SEEN.with_borrow(|seen| silent([&m.1, &t.1], seen, &j.look));
        notices += usize::from(!j.look.is_empty());
        let out = page(&j.document);
        let (bo, bm, bt, bj) = (if begun { HashMap::new() } else { bag(&old, org) }, bag(&m, org), bag(&t, org), bag(&out, org));
        let g = |b: &HashMap<String, usize>, w: &String| b.get(w).copied().unwrap_or(0);
        let mut say = |k: &'static str, what: String| {
            let size = [&old, &m, &t].iter().map(|p| p.1.iter().map(|b| b.1.len() + 9).sum::<usize>()).sum();
            let e = bad.entry(k).or_insert((0, usize::MAX, String::new()));
            e.0 += 1;
            if size < e.1 { *e = (e.0, size, format!("{what}\n   org {org} begun {begun}\n   before {old:?}\n   yours  {m:?}\n   theirs {t:?}\n   joined {out:?}\n   look {:?}", j.look)) }
        };
        let id = |w: &str| w.to_lowercase().trim_start_matches(':').starts_with("id:") || w == ":PROPERTIES:" || w.starts_with(":END:");
        for w in bm.keys().chain(bt.keys()).collect::<HashSet<_>>() {
            let (o, a, b, x) = (g(&bo, w), g(&bm, w), g(&bt, w), g(&bj, w));
            // An `id` that goes takes its drawer along. Both wrote it: at least as often as on one side. One did: what the other removed may be missing.
            // What stands in blocks that both wrote alike counts once.
            let alike: usize = m.1.iter().filter(|x| t.1.contains(x) && !old.1.contains(x)).map(|x| split(&x.1, org).iter().filter(|y| *y == w).count()).sum();
            let least = if a > o && b > o { a.max(b) } else { (a + b).saturating_sub(o) }.saturating_sub(alike);
            if (a > o || b > o) && x < least && !(id(w) && x > 0) { say("1 a written word is gone", w.clone()) }
            if a == o && b == o && x < o && !id(w) { say("2 an untouched word is gone", w.clone()) }
            if a == o && b == o && x > o && j.look.is_empty() { say("3 an untouched word stands more often, no notice", w.clone()) }
        }
        for w in bj.keys() { if g(&bm, w) + g(&bt, w) == 0 { say("4 a word that neither page has", w.clone()) } }
        let (im, it, ij) = (ids(&m, org), ids(&t, org), ids(&out, org));
        let twice = |l: &[String]| { let mut s = HashSet::new(); l.iter().any(|i| !s.insert(i)) };
        if !twice(&im) && !twice(&it) && twice(&ij) { say("5 an id stands twice", format!("{ij:?}")) }
        if let Some(i) = im.iter().find(|i| it.contains(i) && !ij.contains(i)) { say("6 an id that both have is gone", i.clone()) }
        for (_, raw) in &out.1 {
            let c = |r: &str, k: &String| things(r, org).iter().filter(|x| *x == k).count();
            for k in things(raw, org) {
                let most = m.1.iter().chain(&t.1).map(|b| c(&b.1, &k)).max().unwrap_or(0);
                if c(raw, &k) > most.max(1) { say("7 a property or date stands twice in a block", k) }
            }
        }
        let text = text(&j.document);
        // The last blank lines of a page are no text; a drawer that a side left open takes in what follows it.
        let bare = |d: &Document| { let mut p = page(d); p.1.iter_mut().for_each(|b| b.1.truncate(b.1.trim_end().len())); p.0 = p.0.map(|t| t.trim_end().to_owned()).filter(|t| !t.is_empty()); p };
        let open = |p: &Page| p.1.iter().any(|b| { let c = |w: &str| b.1.lines().filter(|l| l.trim().eq_ignore_ascii_case(w)).count(); c(":PROPERTIES:") + c(":LOGBOOK:") != c(":END:") || c("```") % 2 == 1 });
        if bare(&parsed(&text, org)) != bare(&j.document) && !open(&m) && !open(&t) { say("8 the page is read otherwise than it was joined", text) }
        if m == old && !begun && out != t { say("9 you did nothing and it is not theirs", String::new()) }
        if t == old && !begun && out != m { say("9b they did nothing and it is not yours", String::new()) }
        // One side did only what both did, the other changed other blocks besides and none of these again: the page is that one's.
        let kept = |p: &Page| p.0 == old.0 && [p, &alike].iter().all(|p| p.1.len() == old.1.len()) && (0..old.1.len()).all(|k| alike.1[k] == old.1[k] || p.1[k] == alike.1[k]);
        for (one, other) in [(&m, &t), (&t, &m)] {
            if alike != old && !begun && *other == alike && kept(one) && (out != *one || !j.look.is_empty()) { say("15 both changed a block alike, one side others too, and it is not that side's page", String::new()) }
        }
        // Each block is known by its text where that stands once on the page it is on.
        let only = |p: &Page, raw: &str| { let mut at = (0..p.1.len()).filter(|k| p.1[*k].1 == raw); at.next().filter(|_| at.next().is_none() && !raw.is_empty()) };
        for (k, (_, raw)) in out.1.iter().enumerate() {
            let (Some(_), Some(x), false) = (only(&out, raw), only(&m, raw), t.1.iter().any(|b| b.1 == *raw)) else { continue };
            if j.mine[k + 1] != Some(x + 1) { say("11 your block is not named", raw.clone()) }
        }
        for (x, (d, raw)) in m.1.iter().enumerate() {
            let (Some(_), Some(y), 0) = (only(&m, raw), only(&t, raw), old.1.iter().filter(|b| b.1 == *raw).count()) else { continue };
            // Written alike by both: once under one parent, and never the one for the other under two.
            let bare = |raw: &str| parse(raw, org).strip_primary_id(raw, org);
            let there = out.1.iter().filter(|b| bare(&b.1) == bare(raw)).count();
            let (pm, pt) = (parent(&m, x), parent(&t, y));
            if pm == pt && *d == t.1[y].0 && there > 1 && j.look.is_empty() { say("12 written alike by both and stands twice, no notice", raw.clone()) }
            let new = |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && !old.1.iter().any(|b| b.1 == p) && only(&out, p).is_some());
            if pm != pt && new(pm) && new(pt) && there == 1 && j.look.is_empty() { say("13 one child for two new parents, no notice", raw.clone()) }
        }
        if quiet > 0 { say("14 text under a foreign bullet, no notice", String::new()) }
        if j.mine.len() != out.1.len() + 1 { say("10 the list of your blocks has another length", String::new()) }
    }
    println!("seed {seed}: {n} pages, {notices} with a notice");
    for (k, (n, _, ex)) in &bad { println!("  {k}: {n}"); if only.is_some_and(|o| k.starts_with(o) || o == "all") { println!("   {ex}") } }
}
