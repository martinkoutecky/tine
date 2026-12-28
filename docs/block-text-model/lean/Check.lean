import Join
/-! Reads one case a line from the prototype (`plain-join small|random`), checks that each script fits its pages, computes
the page by the proved rule, and compares. -/
open PlainJoin

instance : Inhabited (Block Nat) := ⟨⟨0, 0⟩⟩
abbrev R := StateT (List Int) (Except String)
def int : R Int := do match ← get with
  | [] => throw "the line ends"
  | x :: xs => set xs; pure x
def nat : R Nat := do let x ← int; if x < 0 then throw s!"{x} is no number" else pure x.toNat
def many (n : Nat) (r : R α) : R (Array α) := do
  let mut a := #[]
  for _ in [0:n] do a := a.push (← r)
  pure a
def list (r : R α) : R (Array α) := do many (← nat) r
def opt : R (Option Nat) := do let x ← int; pure (if x < 0 then none else some x.toNat)
def block : R (Block Nat) := do pure ⟨← nat, ← nat⟩
def need (b : Bool) (s : String) : R Unit := if b then pure () else throw s

/-- A side wrote under a block if a block below it is new or says something else. -/
def wroteUnder (old page : Array (Block Nat)) (now : Array (Option Nat)) (under : Array Bool) : R Unit := do
  for k in [0:page.size] do
    let below := (page.toList.drop (k + 1)).zipIdx (k + 1) |>.takeWhile fun b => b.1.depth > page[k]!.depth
    let wrote := below.any fun (b, x) => match now.idxOf? (some x) with
      | none => true
      | some o => old[o]!.text != b.text
    need (page[k]!.depth == 0 || wrote == under[k]!) "written under a block"

/-- What lies between the equal blocks that the diff paired: old ones and new ones, by their places. (Of two blocks that
replace each other none is equal: the diff is a shortest one.) -/
def gaps (old page : Array (Block Nat)) (now : Array (Option Nat)) : List (List Nat × List Nat) := Id.run do
  let mut (a, n, out) := (0, 0, #[])
  for o in [0:old.size + 1] do
    let equal := if o < old.size then now[o]!.filter (page[·]! == old[o]!) else some page.size
    if let some next := equal then
      out := out.push (List.range' a (o - a), List.range' n (next - n))
      (a, n) := (o + 1, next + 1)
  out.toList

/-- The old blocks are replaced as the rule says. -/
def replaced (old page other : Array (Block Nat)) (now there : Array (Option Nat)) : R Unit := do
  let added := (gaps old other there).flatMap fun (o, n) => if n.length ≤ o.length then [] else n.map (other[·]!)
  for (o, n) in gaps old page now do
    let pairs := replacing (fun x => added.contains page[x]!) o n
    for k in o do need (now[k]! == pairs.lookup k) "another block was replaced"

/-- The block that `k` stands under. -/
def parent (page : Array (Block Nat)) (k : Nat) : Option Nat :=
  (List.range k).reverse.find? fun p => 0 < page[p]!.depth && page[p]!.depth < page[k]!.depth

/-- The script, from the pairs that the diff chose: `mn`, `tn` for the old blocks, `twin` for those that both wrote alike,
which are old blocks that nobody touched. New blocks stand as early as they can. -/
def script (old m t : Array (Block Nat)) (mn tn : Array (Option Nat)) (mu tu : Array Bool) (twin : Array (Option Nat)) :
    R (Array (Row Nat) × List (Block Nat) × List (Block Nat)) := do
  let mut rows := #[]
  let mut (a, b) := (0, 0)
  -- What each block of yours is on the other page, so far.
  let mut same : Array (Option Nat) := m.mapIdx fun k _ => (mn.idxOf? (some k)).bind fun o => tn[o]!
  for o in [0:old.size + 1] do
    let end_ := fun (page : Array (Block Nat)) (now : Array (Option Nat)) (from_ : Nat) =>
      ((List.range page.size).find? fun k => from_ ≤ k && now.contains (some k)).getD page.size
    let (x, y) := (end_ m mn a, end_ t tn b)
    let alike := m.extract a x == t.extract b y
    let (a0, b0) := (a, b)
    for k in [a0:x] do
      let under := fun (j : Nat) => (parent m k).map (fun p => same[p]!) == (parent t j).map some
      match twin[k]! with
      | none => need (!(alike && under (b0 + k - a0))) "both wrote it alike, and it is no old block"
      | some j =>
        need (b ≤ j && j < y && m[k]! == t[j]!) "written alike, but not so"
        need (under j) "written alike under two blocks"
        same := same.set! k (some j)
        rows := rows.push ⟨m[k]!, ⟨(m.extract a k).toList, some m[k]!, mu[k]!⟩, ⟨(t.extract b j).toList, some t[j]!, tu[j]!⟩⟩
        (a, b) := (k + 1, j + 1)
    if o < old.size then
      let step := fun (page : Array (Block Nat)) (now : Array (Option Nat)) (u : Array Bool) (from_ to : Nat) =>
        (⟨(page.extract from_ to).toList, now[o]!.map (page[·]!), (now[o]!.map (u[·]!)).getD false⟩ : Step Nat)
      need (mn[o]!.all (· == x) && tn[o]!.all (· == y)) "the pairs are out of order"
      rows := rows.push ⟨old[o]!, step m mn mu a x, step t tn tu b y⟩
      (a, b) := (if mn[o]!.isSome then x + 1 else x, if tn[o]!.isSome then y + 1 else y)
  pure (rows, (m.extract a m.size).toList, (t.extract b t.size).toList)

/-- A line end is 0, a blank is odd. -/
def isWord (w : Nat) : Bool := w % 2 == 0

def texts (o m t : Array Nat) (mk tk : Array (Option Nat)) : R (Texts Nat) := do
  let mut out := #[]
  let mut (a, b, c) := (0, 0, 0)
  for k in [0:o.size] do
    if let (some x, some y) := (mk[k]!, tk[k]!) then
      if isWord o[k]! then
        need (m[x]! == o[k]! && t[y]! == o[k]! && b ≤ x && c ≤ y) "a pair of words that are not equal"
        out := out.push (⟨(o.extract a k).toList, (m.extract b x).toList, (t.extract c y).toList⟩, o[k]!)
        (a, b, c) := (k + 1, x + 1, y + 1)
  let r : Texts Nat := (out.toList, ⟨(o.extract a o.size).toList, (m.extract b m.size).toList, (t.extract c t.size).toList⟩)
  need (side Stretch.o r == o.toList && side Stretch.m r == m.toList && side Stretch.t r == t.toList) "the words do not fit"
  pure r

structure Join1 where
  key : Nat × Nat × Nat
  text : Option Nat

def join1 : R Join1 := do
  let (o, m, t) := (← nat, ← nat, ← nat)
  let (wo, wm, wt) := (← list nat, ← list nat, ← list nat)
  let mk ← many wo.size opt
  let tk ← many wo.size opt
  let x ← texts wo wm wt mk tk
  let mine := words isWord (fun l => l.find? isWord == some 0) x.1 x.2
  let n ← int
  if n < 0 then
    need (mine == none) "words: the rule joins them, the prototype does not"
    pure ⟨(o, m, t), none⟩
  else
    let w ← many n.toNat nat
    need (mine == some w.toList) s!"words: the rule says {mine}, the prototype {w}"
    pure ⟨(o, m, t), ← opt⟩

def case1 : R Nat := do
  let begun ← nat
  let old ← list block
  let m ← list block
  let t ← list block
  let mn ← many old.size opt
  let mu ← many m.size (do pure ((← nat) == 1))
  let tn ← many old.size opt
  let tu ← many t.size (do pure ((← nat) == 1))
  let twin ← many m.size opt
  wroteUnder old m mn mu
  wroteUnder old t tn tu
  replaced old m t mn tn
  replaced old t m tn mn
  let (rows, ml, tl) ← script old m t mn tn mu tu twin
  let rows := rows.toList
  need (page Row.m rows ml == m.toList && page Row.t rows tl == t.toList) "a script does not fit its page"
  let names ← list (do pure (← opt, ← nat))
  let joins ← list join1
  let both := fun o m t => (joins.find? fun j => j.key == (o, m, t)).bind (·.text)
  let ident := fun (x : Nat) => (names[x]!).1
  let strip := fun (seen : List Nat) (x : Nat) => Id.run do
    let mut x := x
    for _ in [0:9] do if ((names[x]!).1).any (· ∈ seen) then x := (names[x]!).2
    pure x
  let out := if m == old then join both rows ml tl else joined both ident strip rows ml tl
  let theirs ← list (do pure (← nat, ← nat, ← opt, ← nat))
  -- In a page begun in two places all of the program's that meets something of yours has the notice; not compared.
  let ours := out.toArray.map fun o => (o.depth, o.text, o.second, if o.look then 1 else 0)
  let f := fun (x : Nat × Nat × Option Nat × Nat) => (x.1, x.2.1, x.2.2.1, if begun == 1 then 0 else x.2.2.2)
  need (ours.map f == theirs.map f) s!"the page: the rule says {ours}, the prototype {theirs}"
  need (← get).isEmpty "more on the line"
  pure (joins.size + if begun == 1 then 1000000 else 0)

partial def main (args : List String) : IO UInt32 := do
  let h ← IO.getStdin
  let mut (n, bad, words, begun) := (0, 0, 0, 0)
  while true do
    let l ← h.getLine
    if l.isEmpty then break
    n := n + 1
    let nums := (l.trimAscii.toString.splitOn " ").map String.toInt!
    match case1.run nums with
    | .ok (k, _) => words := words + k % 1000000; begun := begun + k / 1000000
    | .error e => bad := bad + 1; if bad ≤ (if args.isEmpty then 2 else 20) then IO.println s!"line {n}: {e.take 600}"
  IO.println s!"{n} cases, {begun} begun in two places, {words} joins of words; {bad} differences"
  pure (if bad == 0 then 0 else 1)
