import Join
/-! Reads what the Rust join did, one case a line, and computes the page by the proved rule from the same scripts.
A script that is not one of its two pages is a failure: the theorems then say nothing. -/
open Join

abbrev P := StateM (Array Int × Nat)
def int : P Int := modifyGet fun (a, i) => (a[i]!, (a, i + 1))
def nat : P Nat := Int.toNat <$> int
def many {α} (n : Nat) (p : P α) : P (List α) := (List.replicate n ()).mapM fun _ => p

def block : P (Block Nat) := do
  let depth ← nat; let id ← nat
  let state ← many (← nat) (do let k ← nat; let v ← nat; return (k, v)); let n ← nat
  return { depth, id := if id = 0 then none else some id, state, text := ← many n nat }
def page : P (Page Nat) := do let n ← nat; return ⟨← block, ← many n block⟩

/-- The order of what stands once is the order of its lines, of which the rule says nothing. -/
def sorted (p : Page Nat) : Page Nat :=
  let one (b : Block Nat) := { b with state := b.state.mergeSort fun x y => x.1 ≤ y.1 }
  ⟨one p.first, p.blocks.map one⟩

/-- The script told by two numbers for each old block: how many new ones stand before it, and whether it stayed. -/
def build {β} [Inhabited β] (old new : List β) (is : List Int) : Script β :=
  let (news, told) := (new.toArray, is.toArray)
  let (steps, at_) := old.toArray.zipIdx.foldl (init := (#[], 0)) fun (steps, at_) (o, i) =>
    let to := at_ + told[2 * i]!.toNat
    let ins := (news.extract at_ to).toList
    if told[2 * i + 1]! = 0 then (steps.push { ins, old := o, now := none }, to)
    else (steps.push { ins, old := o, now := some news[to]! }, to + 1)
  { steps := steps.toList, last := (news.extract at_ news.size).toList }

instance : Inhabited (Block Nat) := ⟨⟨0, none, [], []⟩⟩

partial def wordCases (acc : List (List Nat × List Nat × List Nat × Option (List Nat))) :
    P (Option (List (List Nat × List Nat × List Nat × Option (List Nat)))) := do
  -- 1: two texts and what the words rule makes of them; 2: the same, but the parser does not read it as one block.
  let flag ← int
  if flag = 0 then return some acc
  let o ← many (← nat) nat; let m ← many (← nat) nat; let t ← many (← nat) nat
  let sm := build o m (← many (2 * o.length) int); let st := build o t (← many (2 * o.length) int)
  if !(sm.of o m && st.of o t) then return none
  let both := words (· % 2 = 0) .none (sm.steps.zip st.steps) sm.last st.last
  wordCases ((o, m, t, if flag = 2 then none else both) :: acc)

def one (line : String) : String := Id.run do
  let nums := (line.splitOn " ").toArray.map (·.toInt!)
  let look (cases : List (List Nat × List Nat × List Nat × Option (List Nat))) : Texts Nat := fun o m t =>
    ((cases.find? fun c => c.1 = o ∧ c.2.1 = m ∧ c.2.2.1 = t).map (·.2.2.2)).join
  -- A page begun in two places: the rule makes both scripts itself from the one between the two pages.
  let begun : P String := do
    let mine ← page; let theirs ← page
    let s := build mine.blocks theirs.blocks (← many (2 * mine.blocks.length) int)
    let some cases ← wordCases [] | return "words: not a script"
    let result ← page
    if !(s.of mine.blocks theirs.blocks) then return "begun: not a script"
    let want := begunPage (look cases) s mine theirs
    return if sorted want = sorted result then "ok" else s!"begun differs: {repr want}"
  let go : P String := do
    if (← int) = 1 then return ← begun
    let old ← page; let mine ← page; let theirs ← page
    let mi ← many (2 * old.blocks.length) int; let ti ← many (2 * old.blocks.length) int
    let some cases ← wordCases [] | return "words: not a script"
    let result ← page
    let mark (s : Script (Block Nat)) : Script (Block Nat) := { s with steps := (needs s.last s.steps).1 }
    let sm := mark (build old.blocks mine.blocks mi); let st := mark (build old.blocks theirs.blocks ti)
    if mine.blocks ≠ old.blocks ∧ theirs.blocks ≠ old.blocks ∧ mine.blocks ≠ theirs.blocks ∧
        !(sm.of old.blocks mine.blocks && st.of old.blocks theirs.blocks) then return "not a script"
    let texts := look cases
    let want := joinPage (fun _ new => if new = mine.blocks then sm else st) texts old mine theirs
    return if sorted want = sorted result then "ok" else s!"differs: {repr want}"
  return (go.run (nums, 0)).1

def main : IO UInt32 := do
  let input ← IO.getStdin
  let mut n := 0; let mut bad := 0
  repeat
    let line ← input.getLine
    if line.isEmpty then break
    n := n + 1
    let r := one line.trimAscii.toString
    if r ≠ "ok" then
      bad := bad + 1
      if bad ≤ 3 then IO.println s!"case {n}: {r.take 600}\n  {line.take 600}"
  IO.println s!"{n} cases, {bad} not as the rule"
  return if bad = 0 then 0 else 1
