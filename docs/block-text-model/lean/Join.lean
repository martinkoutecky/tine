/-!
The join of a page: `B` the text the program started from, `M` the user's page, `T` the file.
A page is a list of blocks with their depth. Three layers, each a structural recursion:
a script says what one side did to every block of `B`; `walk` makes both scripts' changes at once;
`place` and `uniq` put a program's second version behind the children and keep every `id::` once.
All theorems hold for EVERY pair of valid scripts, so no choice of the diff can break them.
-/
namespace Join
set_option linter.unusedSectionVars false

/-- What a block has once, by name: a task state, a priority, each kind of date, each property. -/
abbrev Things := List (Nat × Nat)

/-- `state`: the things it has once. -/
structure Block (ω : Type) where
  depth : Nat
  id : Option Nat
  state : Things
  text : List ω
  deriving DecidableEq, Repr

/-- What one side did at one old block: what it wrote before it, and what the block is now (none: gone).
`need`: the side wrote something below it. -/
structure Step (β : Type) where
  ins : List β
  old : β
  now : Option β
  need : Bool := false
  deriving Repr

inductive Who | base | mine | theirs | joined deriving DecidableEq, Repr

structure Out (ω : Type) where
  block : Block ω
  who : Who
  /-- The program's version of a block that stands twice. -/
  copy : Bool := false
  /-- The block has the `id::` it has on the user's page. -/
  own : Bool := false
  deriving DecidableEq, Repr

section
variable {ω : Type} [DecidableEq ω]

/-! ## Words -/

/-- Who changed something since the last word that both left alone. -/
inductive Since | none | mine | theirs deriving DecidableEq

/-- What both wrote at one place between two words. -/
def wordGap (s : Since) (m t : List ω) : Option (List ω × Since) :=
  if m = t then some (m, s)
  else if t = [] then (if s = .theirs then none else some (m, .mine))
  else if m = [] then (if s = .mine then none else some (t, .theirs))
  else none

/-- `isWord`: a blank between two words separates nothing. -/
def words (isWord : ω → Bool) : Since → List (Step ω × Step ω) → List ω → List ω → Option (List ω)
  | s, [], m, t => (wordGap s m t).map (·.1)
  | s, (m, t) :: rest, me, te =>
    match wordGap s m.ins t.ins with
    | none => none
    | some (gap, s) =>
      match m.now, t.now with
      | some x, some _ => (words isWord (if isWord x then .none else s) rest me te).map (gap ++ x :: ·)
      | none, none => (words isWord s rest me te).map (gap ++ ·)
      | none, some _ => if s = .theirs then none else (words isWord .mine rest me te).map (gap ++ ·)
      | some _, none => if s = .mine then none else (words isWord .theirs rest me te).map (gap ++ ·)

/-! ## Blocks -/

def pick {α} [DecidableEq α] (o m t : α) : α := if m = o then t else m

def get (s : Things) (k : Nat) : Option Nat := (s.find? (·.1 = k)).map (·.2)

/-- The user's things in the user's order, then those only the program has. -/
def names (m t : Things) : List Nat := m.map (·.1) ++ (t.map (·.1)).filter fun k => get m k = none

/-- Each thing by itself: the program's only where the user left it alone. -/
def once (o m t : Things) : Things :=
  (names m t).filterMap fun k => (pick (get o k) (get m k) (get t k)).map (k, ·)

/-- Depth on a side's page → depth in the result, for the open ancestors, innermost first. -/
abbrev Stack := List (Nat × Nat)

def above (d : Nat) (s : Stack) : Stack := s.dropWhile (fun e => d ≤ e.1)

/-- The depth of a block that only one side has: as far below its parent as on that side's page. -/
def follow (s : Stack) (d : Nat) : Nat :=
  match above d s with
  | [] => d
  | (a, r) :: _ => r + (d - a)

def push (s : Stack) (d r : Nat) : Stack := (d, r) :: above d s

/-- The blocks one side wrote in one place, with their depth in the result. -/
def run (s : Stack) : List (Block ω) → List (Block ω) × Stack
  | [] => ([], s)
  | b :: rest =>
    let r := follow s b.depth
    let (out, s) := run (push s b.depth r) rest
    ({ b with depth := r } :: out, s)

/-- A list of blocks as trees: a block with all below it. -/
def trees : List (Block ω) → List (List (Block ω))
  | [] => []
  | b :: rest =>
    (b :: rest.takeWhile (fun c => b.depth < c.depth)) :: trees (rest.dropWhile (fun c => b.depth < c.depth))
termination_by l => l.length
decreasing_by simp; exact Nat.lt_succ_of_le (List.dropWhile_sublist _).length_le

/-- The program's trees without those the user wrote too. -/
def extra {τ} [DecidableEq τ] : List τ → List τ → List τ
  | _, [] => []
  | m, t :: ts => if t ∈ m then extra (m.erase t) ts else t :: extra m ts

def top (t : List (Block ω)) : Nat := match t with | [] => 0 | b :: _ => b.depth

/-- Deeper trees first, so that none gets a new parent; of equals the user's first. -/
def weave : List (List (Out ω) × Nat) → List (List (Out ω) × Nat) → List (Out ω)
  | [], ts => (ts.map (·.1)).flatten
  | ms, [] => (ms.map (·.1)).flatten
  | (m, d) :: ms, (t, e) :: ts =>
    if e ≤ d then m ++ weave ms ((t, e) :: ts) else t ++ weave ((m, d) :: ms) ts
termination_by ms ts => ms.length + ts.length

def tag (who : Who) (t : List (Block ω)) : List (Out ω) × Nat :=
  (t.map fun b => { block := b, who, own := who = .mine }, top t)

def gap (m t : List (Block ω)) : List (Out ω) :=
  let ms := trees m
  weave (ms.map (tag .mine)) ((extra ms (trees t)).map (tag .theirs))

/-- What becomes of a block's text that both changed: joined, or both. -/
abbrev Texts (ω : Type) := List ω → List ω → List ω → Option (List ω)

/-- A block both still have. `r`: its depth in the result. -/
def both (texts : Texts ω) (o m t : Block ω) (r : Nat) : List (Out ω) :=
  let id := pick o.id m.id t.id
  let state := once o.state m.state t.state
  let own := id = m.id
  if m.text = o.text ∧ t.text = o.text then
    let who := if (m.id, m.state) = (o.id, o.state) ∧ (t.id, t.state) = (o.id, o.state) then .base else .joined
    [{ block := ⟨r, id, state, o.text⟩, who, own }]
  else if m.text = t.text ∨ t.text = o.text then
    [{ block := ⟨r, id, state, m.text⟩, who := .mine, own }]
  else if m.text = o.text then [{ block := ⟨r, id, state, t.text⟩, who := .theirs, own }]
  else match texts o.text m.text t.text with
    | some text => [{ block := ⟨r, id, state, text⟩, who := .joined, own }]
    | none => [{ block := ⟨r, id, state, m.text⟩, who := .mine, own },
               { block := ⟨r, none, t.state, t.text⟩, who := .theirs, copy := true }]

/-- The block says what it said; where it stands is not asked. -/
def same (o b : Block ω) : Bool := { b with depth := o.depth } = o

/-- A block that the other side removed: gone, unless this side changed it or wrote below it. -/
def only (who : Who) (o b : Block ω) (need : Bool) (r : Nat) : List (Out ω) :=
  if same o b then (if need then [{ block := { b with depth := r }, who := .base, own := who = .mine }] else [])
  else [{ block := { b with depth := r }, who, own := who = .mine }]

/-- Marks the blocks a side wrote below. `below`: the depth of the last open block of its page, read from the end. -/
def needs (last : List (Block ω)) : List (Step (Block ω)) → List (Step (Block ω)) × Nat
  | [] => ([], (last.head?.map (·.depth)).getD 0)
  | s :: rest =>
    let (rest, below) := needs last rest
    let (need, below) := match s.now with
      | none => (false, below)
      | some x => if x.depth < below then (true, x.depth) else (false, if x ≠ s.old then x.depth else below)
    ({ s with need } :: rest, (s.ins.head?.map (·.depth)).getD below)

/-- Both scripts' changes made in the old page, top to bottom. -/
def walk (texts : Texts ω) : Stack → Stack → List (Step (Block ω) × Step (Block ω)) →
    List (Block ω) → List (Block ω) → List (Out ω)
  | sm, st, [], me, te => gap (run sm me).1 (run st te).1
  | sm, st, (m, t) :: rest, me, te =>
    let (mi, sm) := run sm m.ins
    let (ti, st) := run st t.ins
    gap mi ti ++
    match m.now, t.now with
    | none, none => walk texts sm st rest me te
    | some x, some y =>
      let r := pick m.old.depth x.depth y.depth
      both texts m.old x y r ++ walk texts (push sm x.depth r) (push st y.depth r) rest me te
    | some x, none =>
      let r := follow sm x.depth
      only .mine m.old x m.need r ++ walk texts (push sm x.depth r) st rest me te
    | none, some y =>
      let r := follow st y.depth
      only .theirs m.old y t.need r ++ walk texts sm (push st y.depth r) rest me te

/-- A second version waits until the children of the first have passed. -/
def place : List (Out ω) → List (Out ω) → List (Out ω)
  | held, [] => held
  | held, o :: rest =>
    let due := held.takeWhile (fun h => o.block.depth ≤ h.block.depth)
    let still := held.dropWhile (fun h => o.block.depth ≤ h.block.depth)
    if o.copy then place (o :: held) rest else due ++ o :: place still rest

/-- An `id::` that the user's page has stays there; of the others the first stays. -/
def uniq (mine : List Nat) : List Nat → List (Out ω) → List (Out ω)
  | _, [] => []
  | seen, o :: rest =>
    match o.block.id with
    | none => o :: uniq mine seen rest
    | some i =>
      if o.own then o :: uniq mine seen rest
      else if i ∈ mine ∨ i ∈ seen then { o with block := { o.block with id := none } } :: uniq mine seen rest
      else o :: uniq mine (i :: seen) rest

def ownIds (l : List (Out ω)) : List Nat := l.filterMap fun o => if o.own then o.block.id else none

/-! ## Scripts -/

structure Script (β : Type) where
  steps : List (Step β)
  last : List β
  deriving Repr

def Script.before {β} (s : Script β) : List β := s.steps.map (·.old)
def Step.page {β} (s : Step β) : List β := s.ins ++ s.now.toList
def Script.after {β} (s : Script β) : List β := s.steps.flatMap Step.page ++ s.last

def merge (texts : Texts ω) (m t : Script (Block ω)) : List (Out ω) :=
  let out := place [] (walk texts [] [] (m.steps.zip t.steps) m.last t.last)
  uniq (ownIds out) [] out

/-- The blocks a side wrote, each with the old one it was made of, if any. -/
def Step.wrote (s : Step (Block ω)) : List (Option (Block ω) × Block ω) :=
  s.ins.map (none, ·) ++ match s.now with
    | some x => if same s.old x then [] else [(some s.old, x)]
    | none => []
def Script.wrote (s : Script (Block ω)) : List (Option (Block ω) × Block ω) :=
  s.steps.flatMap Step.wrote ++ s.last.map (none, ·)

/-! ## Proofs: blocks -/
open List

theorem trees_flatten (l : List (Block ω)) : (trees l).flatten = l := by
  fun_induction trees l with
  | case1 => rfl
  | case2 b rest ih => simp [ih, takeWhile_append_dropWhile]

/-- What a block says: what it has once, and its text. -/
def Block.says (b : Block ω) : Things × List ω := (b.state, b.text)

theorem run_says (s : Stack) (l : List (Block ω)) : (run s l).1.map (·.says) = l.map (·.says) := by
  induction l generalizing s with
  | nil => rfl
  | cons b rest ih => simp only [run, map_cons, ih]; rfl

theorem run_id (s : Stack) (l : List (Block ω)) : (run s l).1.map (·.id) = l.map (·.id) := by
  induction l generalizing s with
  | nil => rfl
  | cons b rest ih => simp [run, ih]

theorem weave_perm (ms ts : List (List (Out ω) × Nat)) :
    weave ms ts ~ (ms.map (·.1)).flatten ++ (ts.map (·.1)).flatten := by
  fun_induction weave ms ts with
  | case1 => simp
  | case2 => simp
  | case3 m d ms t e ts h ih => simpa [append_assoc] using ih.append_left m
  | case4 m d ms t e ts h ih =>
    refine (ih.append_left t).trans ?_
    simp only [map_cons, flatten_cons, ← append_assoc]
    simp only [append_assoc]
    refine (perm_append_comm_assoc _ _ _).trans (Perm.append_left m ?_)
    exact perm_append_comm_assoc _ _ _

/-- Every tree of the program is there: left as it is, or the user wrote the same. -/
theorem extra_covers {τ} [DecidableEq τ] (m t : List τ) : ∃ rest, m ++ extra m t ~ t ++ rest := by
  induction t generalizing m with
  | nil => exact ⟨m, by simp [extra]⟩
  | cons t ts ih =>
    unfold extra
    split
    · rename_i h
      obtain ⟨rest, hr⟩ := ih (m.erase t)
      exact ⟨rest, ((perm_cons_erase h).append_right _).trans (by simpa using hr.cons t)⟩
    · obtain ⟨rest, hr⟩ := ih m
      exact ⟨rest, perm_middle.trans (by simpa using hr.cons t)⟩

theorem gap_perm (m t : List (Block ω)) :
    gap m t ~ (m.map fun b => { block := b, who := .mine, own := true }) ++
      ((extra (trees m) (trees t)).flatten.map fun b => { block := b, who := .theirs }) := by
  refine (weave_perm _ _).trans (Perm.of_eq ?_)
  have hm : (m.map fun b => ({ block := b, who := .mine, own := true } : Out ω)) =
      ((trees m).flatten.map fun b => { block := b, who := .mine, own := true }) := by
    rw [trees_flatten]
  rw [hm]
  simp [tag, map_flatten, Function.comp_def]

/-- `out` has, for every block that was written, one block of its own that holds what was written. -/
def Cover (holds : Option (Block ω) × Block ω → Things × List ω → Prop)
    (wrote : List (Option (Block ω) × Block ω)) (out : List (Out ω)) : Prop :=
  ∃ (l : List ((Option (Block ω) × Block ω) × (Things × List ω))) (rest : List (Things × List ω)),
    l.map (·.1) = wrote ∧ out.map (·.block.says) ~ l.map (·.2) ++ rest ∧ ∀ p ∈ l, holds p.1 p.2

theorem Cover.nil {h} (out : List (Out ω)) : Cover h [] out := ⟨[], _, rfl, Perm.refl _, by simp⟩

theorem Cover.append {h} {w₁ w₂ : List (Option (Block ω) × Block ω)} {o₁ o₂ : List (Out ω)}
    (c₁ : Cover h w₁ o₁) (c₂ : Cover h w₂ o₂) : Cover h (w₁ ++ w₂) (o₁ ++ o₂) := by
  obtain ⟨l₁, r₁, e₁, p₁, f₁⟩ := c₁; obtain ⟨l₂, r₂, e₂, p₂, f₂⟩ := c₂
  refine ⟨l₁ ++ l₂, r₁ ++ r₂, by simp [e₁, e₂], ?_, ?_⟩
  · rw [map_append, map_append]
    refine (p₁.append p₂).trans ?_
    simp only [append_assoc]
    exact Perm.append_left _ (perm_append_comm_assoc _ _ _)
  · intro p hp; rcases mem_append.1 hp with h | h
    · exact f₁ p h
    · exact f₂ p h

theorem Cover.perm {h} {w : List (Option (Block ω) × Block ω)} {o₁ o₂ : List (Out ω)}
    (c : Cover h w o₁) (p : o₁.map (·.block.says) ~ o₂.map (·.block.says)) : Cover h w o₂ := by
  obtain ⟨l, r, e, q, f⟩ := c; exact ⟨l, r, e, p.symm.trans q, f⟩

/-- `y` is what the side with these steps made of the old block `o`. -/
def Made (side : List (Step (Block ω))) (o y : Block ω) : Prop := ∃ s ∈ side, s.old = o ∧ s.now = some y

/-- A block of the result against a block the user wrote. Its text is that very text; or, where the program had the
same old block, the join of both, or the program's if the user had not changed the text. Each thing it has once is the
user's; or the program's, if the user had not changed that very thing. `them`: the program's steps. -/
def HoldsMine (texts : Texts ω) (them : List (Step (Block ω))) (e : Option (Block ω) × Block ω) (r : Things × List ω) : Prop :=
  (r.2 = e.2.text ∨ ∃ o y, e.1 = some o ∧ Made them o y ∧
    (e.2.text = o.text ∧ r.2 = y.text ∨ texts o.text e.2.text y.text = some r.2)) ∧
  ∀ k, get r.1 k = get e.2.state k ∨ ∃ o y, e.1 = some o ∧ Made them o y ∧ get e.2.state k = get o.state k ∧ get r.1 k = get y.state k

/-- The same for the program, whose thing also gives way to one that the user changed. -/
def HoldsTheirs (texts : Texts ω) (me : List (Step (Block ω))) (e : Option (Block ω) × Block ω) (r : Things × List ω) : Prop :=
  (r.2 = e.2.text ∨ ∃ o x, e.1 = some o ∧ Made me o x ∧
    (e.2.text = o.text ∧ r.2 = x.text ∨ texts o.text x.text e.2.text = some r.2)) ∧
  ∀ k, get r.1 k = get e.2.state k ∨ ∃ o x, e.1 = some o ∧ Made me o x ∧
    (get e.2.state k = get o.state k ∨ get x.state k ≠ get o.state k) ∧ get r.1 k = get x.state k

theorem cover_ins {h : Option (Block ω) × Block ω → Things × List ω → Prop} (hh : ∀ b, h (none, b) b.says)
    (l : List (Block ω)) (out : List (Out ω)) (rest : List (Things × List ω))
    (p : out.map (·.block.says) ~ l.map (·.says) ++ rest) : Cover h (l.map (none, ·)) out :=
  ⟨l.map fun b => ((none, b), b.says), rest, by simp [Function.comp_def],
    by simpa [Function.comp_def] using p, by simpa using fun b _ => hh b⟩

theorem gap_says (m t : List (Block ω)) : (gap m t).map (·.block.says) ~
    m.map (·.says) ++ (extra (trees m) (trees t)).flatten.map (·.says) := by
  simpa [Function.comp_def] using (gap_perm m t).map (·.block.says)

theorem gap_mine (sm st : Stack) (m t : List (Block ω)) (texts : Texts ω) (them) :
    Cover (HoldsMine texts them) (m.map (none, ·)) (gap (run sm m).1 (run st t).1) :=
  cover_ins (fun _ => ⟨.inl rfl, fun _ => .inl rfl⟩) _ _ _ (by simpa [run_says] using gap_says (run sm m).1 (run st t).1)

theorem gap_theirs (sm st : Stack) (m t : List (Block ω)) (texts : Texts ω) (me) :
    Cover (HoldsTheirs texts me) (t.map (none, ·)) (gap (run sm m).1 (run st t).1) := by
  obtain ⟨rest, h⟩ := extra_covers (trees (run sm m).1) (trees (run st t).1)
  refine cover_ins (fun _ => ⟨.inl rfl, fun _ => .inl rfl⟩) _ _ (rest.flatten.map (·.says)) ?_
  refine (gap_says _ _).trans ?_
  have := (h.flatten).map (·.says)
  simpa [trees_flatten, run_says] using this

theorem cover_one {h : Option (Block ω) × Block ω → Things × List ω → Prop} {e} {out : List (Out ω)} {b : Out ω}
    (hb : b ∈ out) (hh : h e b.block.says) : Cover h [e] out := by
  obtain ⟨s, t, rfl⟩ := append_of_mem hb
  exact ⟨[(e, b.block.says)], (s ++ t).map (·.block.says), rfl, by simp [perm_middle], by simpa using hh⟩

/-- What a side wrote at the old block itself. -/
def fate (s : Step (Block ω)) : List (Option (Block ω) × Block ω) :=
  match s.now with
  | some x => if same s.old x then [] else [(some s.old, x)]
  | none => []

theorem get_cons (a v : Nat) (s : Things) (k : Nat) : get ((a, v) :: s) k = if a = k then some v else get s k := by
  unfold get; by_cases h : a = k <;> simp [h]

theorem get_map (l : List Nat) (f : Nat → Option Nat) (k : Nat) :
    get (l.filterMap fun k => (f k).map (k, ·)) k = if k ∈ l then f k else none := by
  induction l with
  | nil => rfl
  | cons a l ih =>
    cases hf : f a with
    | none =>
      rw [filterMap_cons_none (by simp [hf]), ih]
      by_cases h : k = a
      · subst h; simp [hf]
      · simp [h]
    | some v =>
      rw [filterMap_cons_some (b := (a, v)) (by simp [hf]), get_cons, ih]
      by_cases h : a = k
      · subst h; simp [hf]
      · have h' : k ≠ a := fun e => h e.symm
        simp [h, h']

theorem get_none (s : Things) (k : Nat) (h : k ∉ s.map (·.1)) : get s k = none := by
  unfold get
  rw [Option.map_eq_none_iff, find?_eq_none]
  intro x hx e
  exact h (mem_map.2 ⟨x, hx, by simpa using e⟩)

/-- **Every thing is joined by itself**, whatever else the block has. -/
theorem get_once (o m t : Things) (k : Nat) : get (once o m t) k = pick (get o k) (get m k) (get t k) := by
  unfold once
  rw [get_map]
  split
  · rfl
  · rename_i h
    have hm : get m k = none := get_none m k fun c => h (mem_append.2 (.inl c))
    have ht : get t k = none := by
      by_cases c : k ∈ t.map (·.1)
      · exact absurd (mem_append.2 (.inr (mem_filter.2 ⟨c, by simp [hm]⟩))) h
      · exact get_none t k c
    simp [hm, ht, pick]

theorem pick_mine {α} [DecidableEq α] (o m t : α) : pick o m t = m ∨ m = o ∧ pick o m t = t := by
  unfold pick; split <;> simp_all
theorem pick_theirs {α} [DecidableEq α] (o m t : α) : pick o m t = t ∨ (t = o ∨ m ≠ o) ∧ pick o m t = m := by
  unfold pick; split <;> simp_all

theorem both_mine (texts : Texts ω) (them) (o x y : Block ω) (hy : Made them o y) (r : Nat) :
    ∃ b ∈ both texts o x y r, HoldsMine texts them (some o, x) b.block.says := by
  have st : ∀ k, get (once o.state x.state y.state) k = get x.state k ∨ ∃ o' y', some o = some o' ∧ Made them o' y' ∧
      get x.state k = get o'.state k ∧ get (once o.state x.state y.state) k = get y'.state k := fun k => by
    rw [get_once]; exact (pick_mine _ _ _).imp_right fun h => ⟨o, y, rfl, hy, h⟩
  unfold both HoldsMine Block.says
  by_cases h1 : x.text = o.text ∧ y.text = o.text
  · rw [if_pos h1]; exact ⟨_, mem_singleton_self _, .inl h1.1.symm, st⟩
  rw [if_neg h1]
  by_cases h2 : x.text = y.text ∨ y.text = o.text
  · rw [if_pos h2]; exact ⟨_, mem_singleton_self _, .inl rfl, st⟩
  rw [if_neg h2]
  by_cases h3 : x.text = o.text
  · rw [if_pos h3]; exact ⟨_, mem_singleton_self _, .inr ⟨o, y, rfl, hy, .inl ⟨h3, rfl⟩⟩, st⟩
  rw [if_neg h3]
  cases h : texts o.text x.text y.text with
  | none => exact ⟨_, mem_cons_self, .inl rfl, st⟩
  | some z => exact ⟨_, mem_singleton_self _, .inr ⟨o, y, rfl, hy, .inr h⟩, st⟩

theorem both_theirs (texts : Texts ω) (me) (o x y : Block ω) (hx : Made me o x) (r : Nat) :
    ∃ b ∈ both texts o x y r, HoldsTheirs texts me (some o, y) b.block.says := by
  have st : ∀ k, get (once o.state x.state y.state) k = get y.state k ∨ ∃ o' x', some o = some o' ∧ Made me o' x' ∧
      (get y.state k = get o'.state k ∨ get x'.state k ≠ get o'.state k) ∧ get (once o.state x.state y.state) k = get x'.state k := fun k => by
    rw [get_once]; exact (pick_theirs _ _ _).imp_right fun h => ⟨o, x, rfl, hx, h⟩
  unfold both HoldsTheirs Block.says
  by_cases h1 : x.text = o.text ∧ y.text = o.text
  · rw [if_pos h1]; exact ⟨_, mem_singleton_self _, .inl h1.2.symm, st⟩
  rw [if_neg h1]
  by_cases h2 : x.text = y.text ∨ y.text = o.text
  · rw [if_pos h2]
    exact ⟨_, mem_singleton_self _, h2.elim .inl fun h => .inr ⟨o, x, rfl, hx, .inl ⟨h, rfl⟩⟩, st⟩
  rw [if_neg h2]
  by_cases h3 : x.text = o.text
  · rw [if_pos h3]; exact ⟨_, mem_singleton_self _, .inl rfl, st⟩
  rw [if_neg h3]
  cases h : texts o.text x.text y.text with
  | none => exact ⟨_, mem_cons_of_mem _ (mem_singleton_self _), .inl rfl, fun _ => .inl rfl⟩
  | some z => exact ⟨_, mem_singleton_self _, .inr ⟨o, x, rfl, hx, .inr h⟩, st⟩

theorem only_cover {h : Option (Block ω) × Block ω → Things × List ω → Prop} (hh : ∀ o b, h (some o, b) b.says)
    (who : Who) (o b : Block ω) (need : Bool) (r : Nat) :
    Cover h (if same o b then [] else [(some o, b)]) (only who o b need r) := by
  unfold only
  split
  · exact .nil _
  · exact cover_one (mem_singleton_self _) (hh _ _)

/-- The old pages of the two scripts are one. -/
def Same (ps : List (Step (Block ω) × Step (Block ω))) : Prop := ∀ p ∈ ps, p.1.old = p.2.old

theorem walk_mine (texts : Texts ω) (them) (sm st : Stack) (ps) (hs : Same ps) (hp : ∀ p ∈ ps, p.2 ∈ them)
    (me te : List (Block ω)) :
    Cover (HoldsMine texts them) (ps.flatMap (fun p => p.1.wrote) ++ me.map (none, ·)) (walk texts sm st ps me te) := by
  induction ps generalizing sm st with
  | nil => simpa [walk] using gap_mine sm st me te texts them
  | cons p ps ih =>
    obtain ⟨m, t⟩ := p
    have ho : m.old = t.old := hs (m, t) (by simp)
    have ht' : t ∈ them := hp (m, t) (by simp)
    have ih := fun sm st => ih sm st (fun p h => hs p (mem_cons_of_mem _ h)) (fun p h => hp p (mem_cons_of_mem _ h))
    have g := gap_mine sm st m.ins t.ins texts them
    rw [flatMap_cons]
    show Cover _ (((m.ins.map (none, ·) ++ fate m) ++ _) ++ _) _
    simp only [append_assoc]
    unfold walk fate
    refine Cover.append g ?_
    cases hm : m.now with
    | none =>
      cases ht : t.now with
      | none => simpa using ih _ _
      | some y => exact (Cover.nil _).append (ih _ _)
    | some x =>
      cases ht : t.now with
      | none => exact (only_cover (fun _ _ => ⟨.inl rfl, fun _ => .inl rfl⟩) ..).append (ih _ _)
      | some y =>
        refine Cover.append ?_ (ih _ _)
        dsimp only
        split
        · exact .nil _
        · obtain ⟨b, hb, h⟩ := both_mine texts them m.old x y ⟨t, ht', ho.symm, ht⟩ _
          exact cover_one hb h

theorem walk_theirs (texts : Texts ω) (us) (sm st : Stack) (ps) (hs : Same ps) (hp : ∀ p ∈ ps, p.1 ∈ us)
    (me te : List (Block ω)) :
    Cover (HoldsTheirs texts us) (ps.flatMap (fun p => p.2.wrote) ++ te.map (none, ·)) (walk texts sm st ps me te) := by
  induction ps generalizing sm st with
  | nil => simpa [walk] using gap_theirs sm st me te texts us
  | cons p ps ih =>
    obtain ⟨m, t⟩ := p
    have ho : m.old = t.old := hs (m, t) (by simp)
    have hm' : m ∈ us := hp (m, t) (by simp)
    have ih := fun sm st => ih sm st (fun p h => hs p (mem_cons_of_mem _ h)) (fun p h => hp p (mem_cons_of_mem _ h))
    have g := gap_theirs sm st m.ins t.ins texts us
    rw [flatMap_cons]
    show Cover _ (((t.ins.map (none, ·) ++ fate t) ++ _) ++ _) _
    simp only [append_assoc]
    unfold walk fate
    refine Cover.append g ?_
    rw [ho]
    cases hm : m.now with
    | none =>
      cases ht : t.now with
      | none => simpa using ih _ _
      | some y => exact (only_cover (fun _ _ => ⟨.inl rfl, fun _ => .inl rfl⟩) ..).append (ih _ _)
    | some x =>
      cases ht : t.now with
      | none => exact (Cover.nil _).append (ih _ _)
      | some y =>
        refine Cover.append ?_ (ih _ _)
        dsimp only
        split
        · exact .nil _
        · obtain ⟨b, hb, h⟩ := both_theirs texts us t.old x y ⟨m, hm', ho, hm⟩ _
          exact cover_one hb h

/-! What no side touched, and what one side removed. -/

/-- The old block, where it stays as it was: both left it alone, or one side removed it and the other wrote
below it. -/
def stays (p : Step (Block ω) × Step (Block ω)) : List (List ω) :=
  match p.1.now, p.2.now with
  | some x, some y => if same p.1.old x ∧ same p.1.old y then [p.1.old.text] else []
  | some x, none => if same p.1.old x ∧ p.1.need then [p.1.old.text] else []
  | none, some y => if same p.1.old y ∧ p.2.need then [p.1.old.text] else []
  | none, none => []

def basis (l : List (Out ω)) : List (List ω) := (l.filter (·.who = .base)).map (·.block.text)

@[simp] theorem basis_append (a b : List (Out ω)) : basis (a ++ b) = basis a ++ basis b := by simp [basis]

theorem basis_perm {a b : List (Out ω)} (h : a ~ b) : basis a ~ basis b := (h.filter _).map _

theorem basis_gap (m t : List (Block ω)) : basis (gap m t) = [] := by
  refine Perm.eq_nil ((basis_perm (gap_perm m t)).trans (Perm.of_eq ?_))
  simp [basis, filter_map, Function.comp_def]

theorem same_iff (o b : Block ω) : same o b = true ↔ b.id = o.id ∧ b.state = o.state ∧ b.text = o.text := by
  cases o; cases b; simp [same]

theorem basis_both (texts : Texts ω) (o x y : Block ω) (r : Nat) :
    basis (both texts o x y r) = if same o x ∧ same o y then [o.text] else [] := by
  have k : (same o x = true ∧ same o y = true) ↔ (x.id = o.id ∧ x.state = o.state ∧ x.text = o.text) ∧
      y.id = o.id ∧ y.state = o.state ∧ y.text = o.text := by rw [same_iff, same_iff]
  unfold both
  by_cases hs : same o x = true ∧ same o y = true
  · rw [if_pos hs, if_pos ⟨(k.1 hs).1.2.2, (k.1 hs).2.2.2⟩]
    have h : (x.id, x.state) = (o.id, o.state) ∧ (y.id, y.state) = (o.id, o.state) := by
      simp only [Prod.mk.injEq]; exact ⟨⟨(k.1 hs).1.1, (k.1 hs).1.2.1⟩, (k.1 hs).2.1, (k.1 hs).2.2.1⟩
    simp only [if_pos h]; rfl
  · rw [if_neg hs]
    dsimp only
    split
    · rename_i h1
      have h : ¬((x.id, x.state) = (o.id, o.state) ∧ (y.id, y.state) = (o.id, o.state)) := by
        simp only [Prod.mk.injEq]
        exact fun q => hs (k.2 ⟨⟨q.1.1, q.1.2, h1.1⟩, q.2.1, q.2.2, h1.2⟩)
      simp only [if_neg h]; rfl
    split
    · rfl
    split
    · rfl
    split <;> rfl

theorem basis_only (who : Who) (hw : who ≠ .base) (o b : Block ω) (need : Bool) (r : Nat) :
    basis (only who o b need r) = if same o b ∧ need then [o.text] else [] := by
  unfold only
  by_cases h : same o b = true
  · have := (same_iff o b).1 h
    cases need <;> simp [h, basis, this.2.2]
  · simp [h, basis, hw]

theorem walk_basis (texts : Texts ω) (sm st : Stack) (ps) (me te : List (Block ω)) :
    basis (walk texts sm st ps me te) = ps.flatMap stays := by
  induction ps generalizing sm st with
  | nil => simpa [walk] using basis_gap _ _
  | cons p ps ih =>
    obtain ⟨m, t⟩ := p
    unfold walk
    rw [flatMap_cons, basis_append, basis_gap]
    cases hm : m.now <;> cases ht : t.now <;> simp [ih, basis_both, basis_only, stays, hm, ht]

/-! Second versions, and `id::`. -/

theorem place_perm (held l : List (Out ω)) : place held l ~ held ++ l := by
  induction l generalizing held with
  | nil => simp [place]
  | cons o rest ih =>
    simp only [place]
    split
    · exact (ih _).trans (by simpa using perm_middle.symm)
    · refine (((ih _).cons o).append_left _).trans ?_
      refine Perm.trans ?_ (Perm.of_eq (congrArg (· ++ o :: rest)
        (takeWhile_append_dropWhile (p := fun h => decide (o.block.depth ≤ h.block.depth)) (l := held))))
      simp only [append_assoc]
      exact Perm.append_left _ perm_middle.symm

theorem uniq_same (mine seen : List Nat) (l : List (Out ω)) :
    (uniq mine seen l).map (fun o => (o.who, o.block.says)) = l.map (fun o => (o.who, o.block.says)) := by
  fun_induction uniq mine seen l <;> simp_all [Block.says]

def ids (l : List (Out ω)) : List Nat := l.filterMap (·.block.id)

theorem ownIds_cons (o : Out ω) (l) :
    ownIds (o :: l) = (if o.own then o.block.id.toList else []) ++ ownIds l := by
  unfold ownIds
  rw [filterMap_cons]
  cases o.own <;> cases o.block.id <;> simp

theorem uniq_ids (mine seen : List Nat) (l : List (Out ω)) (hn : (ownIds l).Nodup)
    (hs : ∀ i ∈ ownIds l, i ∈ mine) :
    (∀ i ∈ ids (uniq mine seen l), i ∈ ownIds l ∨ i ∉ mine ∧ i ∉ seen) ∧ (ids (uniq mine seen l)).Nodup := by
  fun_induction uniq mine seen l with
  | case1 => simp [ids]
  | case2 seen o rest h ih =>
    rw [ownIds_cons] at hn hs ⊢
    simp only [h, Option.toList_none, ite_self, nil_append] at hn hs ⊢
    simpa [ids, h] using ih hn hs
  | case3 seen o rest i h own ih =>
    rw [ownIds_cons] at hn hs ⊢
    simp only [own, h, if_true, Option.toList_some, singleton_append, nodup_cons, mem_cons] at hn hs ⊢
    obtain ⟨ha, hb⟩ := ih hn.2 fun i hi => hs i (.inr hi)
    simp only [ids, filterMap_cons, h, nodup_cons, mem_cons] at ha hb ⊢
    refine ⟨fun j hj => ?_, fun hi => ?_, hb⟩
    · rcases hj with rfl | hj
      · exact .inl (.inl rfl)
      · exact (ha j hj).imp_left .inr
    · rcases ha i hi with h | h
      · exact hn.1 h
      · exact h.1 (hs i (.inl rfl))
  | case4 seen o rest i h own hm ih =>
    rw [ownIds_cons] at hn hs ⊢
    simp only [own, if_false, nil_append, Bool.false_eq_true] at hn hs ⊢
    simpa [ids] using ih hn hs
  | case5 seen o rest i h own hm ih =>
    rw [ownIds_cons] at hn hs ⊢
    simp only [own, if_false, nil_append, Bool.false_eq_true] at hn hs ⊢
    obtain ⟨ha, hb⟩ := ih hn hs
    rw [not_or] at hm
    simp only [ids, filterMap_cons, h, nodup_cons, mem_cons] at ha hb ⊢
    refine ⟨fun j hj => ?_, fun hi => ?_, hb⟩
    · rcases hj with rfl | hj
      · exact .inr hm
      · exact (ha j hj).imp_right fun h => ⟨h.1, fun h' => h.2 (.inr h')⟩
    · rcases ha i hi with h | h
      · exact hm.1 (hs i h)
      · exact h.2 (.inl rfl)

/-- The user's `id::` are each on one block of the user's page. -/
def Within (a b : List Nat) : Prop := ∃ rest, b ~ a ++ rest

theorem Within.append {a₁ a₂ b₁ b₂ : List Nat} (h₁ : Within a₁ b₁) (h₂ : Within a₂ b₂) :
    Within (a₁ ++ a₂) (b₁ ++ b₂) := by
  obtain ⟨r₁, p₁⟩ := h₁; obtain ⟨r₂, p₂⟩ := h₂
  refine ⟨r₁ ++ r₂, (p₁.append p₂).trans ?_⟩
  simp only [append_assoc]
  exact Perm.append_left _ (perm_append_comm_assoc _ _ _)

theorem Within.nil (b : List Nat) : Within [] b := ⟨b, Perm.refl _⟩
theorem Within.refl (b : List Nat) : Within b b := ⟨[], by simp⟩

@[simp] theorem ownIds_append (a b : List (Out ω)) : ownIds (a ++ b) = ownIds a ++ ownIds b := by simp [ownIds]

def pageIds (l : List (Block ω)) : List Nat := l.filterMap (·.id)
@[simp] theorem pageIds_append (a b : List (Block ω)) : pageIds (a ++ b) = pageIds a ++ pageIds b := by simp [pageIds]

theorem gap_own (s : Stack) (m t : List (Block ω)) : Within (ownIds (gap (run s m).1 t)) (pageIds m) := by
  refine ⟨[], ?_⟩
  have h := (gap_perm (run s m).1 t).filterMap (fun o => if o.own then o.block.id else none)
  have e : pageIds m = (run s m).1.filterMap (·.id) := by
    have := congrArg (filterMap id) (run_id s m)
    simpa [filterMap_map, pageIds, Function.comp_def] using this.symm
  have z : ∀ l : List (Block ω), filterMap (fun _ => (none : Option Nat)) l = [] := by
    intro l; induction l <;> simp_all
  rw [e]
  simpa [filterMap_append, filterMap_map, Function.comp_def, ownIds, z, map_const'] using h.symm

theorem both_own (texts : Texts ω) (o x y : Block ω) (r : Nat) :
    Within (ownIds (both texts o x y r)) x.id.toList := by
  have key : ∀ (b : Block ω) (who : Who) (c : Bool), b.id = pick o.id x.id y.id →
      Within (ownIds [({ block := b, who, copy := c, own := decide (pick o.id x.id y.id = x.id) } : Out ω)])
        x.id.toList := by
    intro b who c hb
    by_cases h : pick o.id x.id y.id = x.id
    · rw [ownIds_cons]; simp only [h, decide_true, if_true, hb]; simpa [ownIds] using Within.refl _
    · rw [ownIds_cons]; simp only [h, decide_false]; simpa [ownIds] using Within.nil _
  unfold both
  dsimp only
  split
  · exact key _ _ _ rfl
  split
  · exact key _ _ _ rfl
  split
  · exact key _ _ _ rfl
  split
  · exact key _ _ _ rfl
  · exact key ⟨r, pick o.id x.id y.id, once o.state x.state y.state, x.text⟩ .mine false rfl

theorem walk_own (texts : Texts ω) (sm st : Stack) (ps) (me te : List (Block ω)) :
    Within (ownIds (walk texts sm st ps me te)) (pageIds (ps.flatMap (fun p => p.1.page) ++ me)) := by
  induction ps generalizing sm st with
  | nil => simpa [walk] using gap_own _ _ _
  | cons p ps ih =>
    obtain ⟨m, t⟩ := p
    unfold walk
    rw [flatMap_cons, ownIds_append, show (m, t).1.page = m.ins ++ m.now.toList from rfl]
    simp only [append_assoc, pageIds_append]
    refine (gap_own _ _ _).append ?_
    simp only [pageIds_append] at ih
    cases hm : m.now with
    | none =>
      cases t.now with
      | none => simpa [pageIds] using ih _ _
      | some y =>
        have e : ownIds (only .theirs m.old y t.need (follow (run st t.ins).2 y.depth)) = [] := by
          unfold only; repeat' split
          all_goals simp [ownIds]
        simp only [ownIds_append, e]
        simpa [pageIds] using ih _ _
    | some x =>
      have hx : pageIds (some x).toList = x.id.toList := by cases h : x.id <;> simp [pageIds, h]
      rw [hx]
      cases t.now with
      | none =>
        dsimp only
        rw [ownIds_append]
        refine Within.append ?_ (ih _ _)
        unfold only; repeat' split
        · cases h : x.id <;> simp [ownIds, h, Within.refl, Within.nil]
        · exact .nil _
        · cases h : x.id <;> simp [ownIds, h, Within.refl, Within.nil]
      | some y => dsimp only; rw [ownIds_append]; exact (both_own ..).append (ih _ _)

/-! ## The join itself -/

variable (texts : Texts ω) (m t : Script (Block ω))

/-- Both scripts start from one old page. -/
def Fits (m t : Script (Block ω)) : Prop := m.before = t.before

theorem Fits.length {m t : Script (Block ω)} (h : Fits m t) : m.steps.length = t.steps.length := by
  have h : m.steps.map (·.old) = t.steps.map (·.old) := h
  have := congrArg List.length h
  simpa using this

theorem Fits.same {m t : Script (Block ω)} (h : Fits m t) : Same (m.steps.zip t.steps) := by
  unfold Fits Script.before at h
  generalize m.steps = a at h; generalize t.steps = b at h
  induction a generalizing b with
  | nil => intro p hp; simp at hp
  | cons x xs ih =>
    cases b with
    | nil => intro p hp; simp at hp
    | cons y ys =>
      simp only [map_cons, cons.injEq] at h
      intro p hp
      rcases mem_cons.1 hp with rfl | hp
      · exact h.1
      · exact ih ys h.2 p hp

theorem merge_says : (merge texts m t).map (·.block.says) ~
    (walk texts [] [] (m.steps.zip t.steps) m.last t.last).map (·.block.says) := by
  have h := congrArg (map Prod.snd) (uniq_same (ownIds (place [] (walk texts [] [] (m.steps.zip t.steps) m.last t.last))) []
    (place [] (walk texts [] [] (m.steps.zip t.steps) m.last t.last)))
  simp only [map_map, Function.comp_def] at h
  unfold merge
  simp only [h]
  simpa using (place_perm [] _).map (·.block.says)

/-- **Nothing the user wrote is missing**, a tick no less than a word. Every block the user added or changed has a
block of its own in the result, with the user's text whole or joined with the program's change of the same block, and
with every state, date and property the user changed. -/
theorem mine_is_there (h : Fits m t) : Cover (HoldsMine texts t.steps) m.wrote (merge texts m t) := by
  have := walk_mine texts t.steps [] [] (m.steps.zip t.steps) h.same (fun p hp => (of_mem_zip hp).2) m.last t.last
  rw [show (m.steps.zip t.steps).flatMap (fun p => p.1.wrote) = m.steps.flatMap Step.wrote by
    rw [← flatMap_map, map_fst_zip (Nat.le_of_eq h.length)]] at this
  exact this.perm (merge_says texts m t).symm

/-- **Nothing the program wrote is missing**, but for a state, date or property that the user changed too. -/
theorem theirs_is_there (h : Fits m t) : Cover (HoldsTheirs texts m.steps) t.wrote (merge texts m t) := by
  have := walk_theirs texts m.steps [] [] (m.steps.zip t.steps) h.same (fun p hp => (of_mem_zip hp).1) m.last t.last
  rw [show (m.steps.zip t.steps).flatMap (fun p => p.2.wrote) = t.steps.flatMap Step.wrote by
    rw [← flatMap_map, map_snd_zip (Nat.le_of_eq h.length.symm)]] at this
  exact this.perm (merge_says texts m t).symm

/-- **What nobody wrote stands exactly as often as before**, and what one side removed is gone, unless the other
wrote below it: the blocks of the result that nobody wrote are, one for one, those `stays` names. -/
theorem rest_as_before : basis (merge texts m t) ~ (m.steps.zip t.steps).flatMap stays := by
  rw [← walk_basis texts [] [] _ m.last t.last]
  have h : ∀ a b : List (Out ω), a.map (fun o => (o.who, o.block.says)) = b.map (fun o => (o.who, o.block.says)) →
      basis a = basis b := by
    intro a b h
    have := congrArg (fun l => (l.filter (fun p => p.1 = Who.base)).map (·.2.2)) h
    simpa [basis, filter_map, Function.comp_def, Block.says] using this
  unfold merge
  rw [h _ _ (uniq_same _ _ _)]
  simpa using basis_perm (place_perm [] _)

/-! Nothing stands more often than it was written. -/

theorem extra_len (m t : List (List (Block ω))) : (extra m t).flatten.length ≤ t.flatten.length := by
  induction t generalizing m with
  | nil => simp [extra]
  | cons x t ih =>
    unfold extra
    split
    · rw [flatten_cons, length_append]; exact Nat.le_trans (ih _) (Nat.le_add_left _ _)
    · rw [flatten_cons, flatten_cons, length_append, length_append]; exact Nat.add_le_add_left (ih m) _

theorem run_len (s : Stack) (l : List (Block ω)) : (run s l).1.length = l.length := by
  simpa using congrArg List.length (run_says s l)

theorem gap_len (sm st : Stack) (m t : List (Block ω)) :
    (gap (run sm m).1 (run st t).1).length ≤ m.length + t.length := by
  have a := (gap_perm (run sm m).1 (run st t).1).length_eq
  have b := extra_len (trees (run sm m).1) (trees (run st t).1)
  simp only [length_append, length_map, trees_flatten, run_len] at a b
  omega

theorem both_len (texts : Texts ω) (o x y : Block ω) (r : Nat) : (both texts o x y r).length ≤
    (if same o x ∧ same o y then [o.text] else []).length + (if same o x then 0 else 1) + (if same o y then 0 else 1) := by
  have two : (both texts o x y r).length ≤ 2 := by
    unfold both; dsimp only
    by_cases h1 : x.text = o.text ∧ y.text = o.text
    · rw [if_pos h1]; simp
    rw [if_neg h1]
    by_cases h2 : x.text = y.text ∨ y.text = o.text
    · rw [if_pos h2]; simp
    rw [if_neg h2]
    by_cases h3 : x.text = o.text
    · rw [if_pos h3]; simp
    rw [if_neg h3]
    cases texts o.text x.text y.text <;> simp
  have one : (x.text = o.text ∨ y.text = o.text) → (both texts o x y r).length = 1 := by
    intro h; unfold both; dsimp only
    by_cases h1 : x.text = o.text ∧ y.text = o.text
    · rw [if_pos h1]; rfl
    rw [if_neg h1]
    by_cases h2 : x.text = y.text ∨ y.text = o.text
    · rw [if_pos h2]; rfl
    rw [if_neg h2, if_pos (h.resolve_right fun k => h2 (.inr k))]; rfl
  have sx := fun h => ((same_iff o x).1 h).2.2
  have sy := fun h => ((same_iff o y).1 h).2.2
  by_cases hx : same o x = true <;> by_cases hy : same o y = true
  · have := one (.inl (sx hx)); rw [if_pos ⟨hx, hy⟩, if_pos hx, if_pos hy, this]; exact Nat.le_refl _
  · have := one (.inl (sx hx)); rw [if_neg (fun h => hy h.2), if_pos hx, if_neg hy, this]; exact Nat.le_refl _
  · have := one (.inr (sy hy)); rw [if_neg (fun h => hx h.1), if_neg hx, if_pos hy, this]; exact Nat.le_refl _
  · rw [if_neg (fun h => hx h.1), if_neg hx, if_neg hy]; exact two

theorem only_len (who : Who) (o b : Block ω) (need : Bool) (r : Nat) :
    (only who o b need r).length = (if same o b ∧ need then [o.text] else []).length + (if same o b then 0 else 1) := by
  unfold only; by_cases h : same o b = true <;> cases need <;> simp [h]

theorem fate_some (s : Step (Block ω)) (x : Block ω) (h : s.now = some x) : (fate s).length = if same s.old x then 0 else 1 := by
  simp only [fate, h]; split <;> rfl

theorem fate_len (s : Step (Block ω)) : s.wrote.length = s.ins.length + (fate s).length := by
  simp [Step.wrote, fate]

theorem walk_len (texts : Texts ω) (sm st : Stack) (ps) (hs : Same ps) (me te : List (Block ω)) :
    (walk texts sm st ps me te).length ≤ (ps.flatMap stays).length +
      ((ps.flatMap (fun p => p.1.wrote)).length + me.length) + ((ps.flatMap (fun p => p.2.wrote)).length + te.length) := by
  induction ps generalizing sm st with
  | nil => have := gap_len sm st me te; simp [walk]; omega
  | cons p ps ih =>
    obtain ⟨m, t⟩ := p
    have ho : m.old = t.old := hs (m, t) (by simp)
    have ih := fun sm st => ih sm st (fun p h => hs p (mem_cons_of_mem _ h))
    have g := gap_len sm st m.ins t.ins
    unfold walk
    simp only [flatMap_cons, length_append, fate_len]
    cases hm : m.now <;> cases ht : t.now <;> simp only [stays, hm, ht, length_append, length_nil]
    · have := ih (run sm m.ins).2 (run st t.ins).2; omega
    · rename_i y
      have := ih (run sm m.ins).2 (push (run st t.ins).2 y.depth (follow (run st t.ins).2 y.depth))
      have a := only_len .theirs m.old y t.need (follow (run st t.ins).2 y.depth)
      have b := fate_some t y ht; rw [← ho] at b; omega
    · rename_i x
      have := ih (push (run sm m.ins).2 x.depth (follow (run sm m.ins).2 x.depth)) (run st t.ins).2
      have a := only_len .mine m.old x m.need (follow (run sm m.ins).2 x.depth)
      have b := fate_some m x hm; omega
    · rename_i x y
      have := ih (push (run sm m.ins).2 x.depth (pick m.old.depth x.depth y.depth))
        (push (run st t.ins).2 y.depth (pick m.old.depth x.depth y.depth))
      have a := both_len texts m.old x y (pick m.old.depth x.depth y.depth)
      have b := fate_some m x hm; have c := fate_some t y ht; rw [← ho] at c; omega

/-- **Nothing stands twice that was written once**: the result has at most as many blocks as there are blocks that
nobody wrote and that stay, blocks the user wrote, and blocks the program wrote. As each of these has one of its own
(above), no block is left over that says something a second time. -/
theorem no_more_than_written (h : Fits m t) : (merge texts m t).length ≤
    ((m.steps.zip t.steps).flatMap stays).length + m.wrote.length + t.wrote.length := by
  have a := (merge_says texts m t).length_eq
  have b := walk_len texts [] [] (m.steps.zip t.steps) h.same m.last t.last
  rw [show (m.steps.zip t.steps).flatMap (fun p => p.1.wrote) = m.steps.flatMap Step.wrote by
    rw [← flatMap_map, map_fst_zip (Nat.le_of_eq h.length)],
    show (m.steps.zip t.steps).flatMap (fun p => p.2.wrote) = t.steps.flatMap Step.wrote by
    rw [← flatMap_map, map_snd_zip (Nat.le_of_eq h.length.symm)]] at b
  simp only [length_map] at a
  simp only [Script.wrote, length_append, length_map]
  omega

/-- **No two blocks have one `id::`**, if none have on the user's page. -/
theorem ids_once (h : Fits m t) (hn : (pageIds m.after).Nodup) : (ids (merge texts m t)).Nodup := by
  unfold merge
  refine (uniq_ids _ _ _ ?_ (fun _ h => h)).2
  obtain ⟨rest, p⟩ := walk_own texts [] [] (m.steps.zip t.steps) m.last t.last
  rw [show (m.steps.zip t.steps).flatMap (fun p => p.1.page) = m.steps.flatMap Step.page by
    rw [← flatMap_map, map_fst_zip (Nat.le_of_eq h.length)]] at p
  have := (nodup_append.1 (p.nodup hn)).1
  refine Perm.nodup ?_ this
  simpa [ownIds] using (place_perm [] _).symm.filterMap _

/-! ## Proofs: words -/

/-- What both wrote between two words: the same once. -/
def gapWords (m t : List ω) : List ω := if m = t then m else m ++ t

/-- The old words that both kept, and what each wrote between them. -/
def joined (ps : List (Step ω × Step ω)) (me te : List ω) : List ω :=
  ps.flatMap (fun p => gapWords p.1.ins p.2.ins ++
    match p.1.now, p.2.now with
    | some x, some _ => [x]
    | _, _ => []) ++ gapWords me te

theorem wordGap_eq {s s' : Since} {m t g : List ω} (h : wordGap s m t = some (g, s')) : g = gapWords m t := by
  unfold wordGap at h; unfold gapWords
  repeat' split at h
  all_goals simp_all

/-- **If words are joined, the text is exactly** what both left alone and what each wrote, each once, in order.
Otherwise both versions stand. There is no third outcome. -/
theorem words_eq (isWord : ω → Bool) (s : Since) (ps : List (Step ω × Step ω)) (me te r : List ω)
    (h : words isWord s ps me te = some r) : r = joined ps me te := by
  induction ps generalizing s r with
  | nil =>
    simp only [words, Option.map_eq_some_iff] at h
    obtain ⟨⟨g, s'⟩, h, rfl⟩ := h
    simpa [joined] using wordGap_eq h
  | cons p ps ih =>
    obtain ⟨m, t⟩ := p
    unfold words at h
    split at h
    · cases h
    · rename_i g s' hg
      have := wordGap_eq hg
      subst this
      cases hm : m.now <;> cases ht : t.now <;> simp only [hm, ht] at h
      all_goals try split at h
      all_goals first
        | cases h; done
        | (simp only [Option.map_eq_some_iff] at h; obtain ⟨r', h, rfl⟩ := h
           have := ih _ _ h; subst this; simp [joined, hm, ht])

/-! ## The function the program runs -/

/-- Whether a script is one of this old page and this page. A diff need not be trusted: it is checked. -/
def Script.of {β} [DecidableEq β] (s : Script β) (old new : List β) : Bool :=
  s.before = old ∧ s.after = new

/-- **The join.** `diff` may be any function; a script it gives that does not fit is not used. -/
def join (diff : List (Block ω) → List (Block ω) → Script (Block ω)) (texts : Texts ω)
    (old mine theirs : List (Block ω)) : List (Block ω) :=
  if mine = old then theirs
  else if theirs = old ∨ theirs = mine then mine
  else (merge texts (diff old mine) (diff old theirs)).map (·.block)

/-- **One side changed nothing: the page is the other side's, to the last blank.** -/
theorem join_theirs (diff) (texts : Texts ω) (old theirs) : join diff texts old old theirs = theirs := by
  simp [join]
theorem join_mine (diff) (texts : Texts ω) (old mine) : join diff texts old mine old = mine := by
  unfold join; split <;> simp_all
theorem join_same (diff) (texts : Texts ω) (old page) : join diff texts old page page = page := by
  unfold join; split <;> simp_all

/-! ## The page: the text before the first bullet is no block of the list -/

/-- `first`: always there, perhaps empty; its depth and `id` say nothing. -/
structure Page (ω : Type) where
  first : Block ω
  blocks : List (Block ω)
  deriving DecidableEq, Repr

/-- The first text with both changes, and the program's second version of it as a block, if one stands. -/
def joinFirst (texts : Texts ω) (o m t : Block ω) : Block ω × List (Block ω) :=
  let of (text : List ω) : Block ω := ⟨0, none, once o.state m.state t.state, text⟩
  if t.text = o.text ∨ t.text = m.text then (of m.text, [])
  else if m.text = o.text ∨ m.text = [] then (of t.text, [])
  else if t.text = [] then (of m.text, [])
  else match texts o.text m.text t.text with
    | some text => (of text, [])
    | none => (of m.text, [⟨1, none, [], t.text⟩])

def joinPage (diff : List (Block ω) → List (Block ω) → Script (Block ω)) (texts : Texts ω) (old mine theirs : Page ω) : Page ω :=
  let (first, second) := joinFirst texts old.first mine.first theirs.first
  ⟨first, second ++ join diff texts old.blocks mine.blocks theirs.blocks⟩

/-- **The blocks of the page are those of the lists**, after a second version of the first text: nothing of the list
can come before the first text, and it never becomes part of a block. -/
theorem page_blocks (diff) (texts : Texts ω) (o m t : Page ω) : ∃ second, (joinPage diff texts o m t).blocks =
    second ++ join diff texts o.blocks m.blocks t.blocks ∧ (second = [] ∨ second = [⟨1, none, [], t.first.text⟩]) := by
  refine ⟨(joinFirst texts o.first m.first t.first).2, rfl, ?_⟩
  unfold joinFirst; dsimp only; repeat' split
  all_goals simp

/-- **Nothing the user wrote in the first text is missing**, and a property the user changed is as the user has it. -/
theorem first_mine (texts : Texts ω) (o m t : Block ω) (h : m.text ≠ o.text) (e : m.text ≠ []) :
    (joinFirst texts o m t).1.text = m.text ∨ texts o.text m.text t.text = some (joinFirst texts o m t).1.text := by
  unfold joinFirst
  by_cases h1 : t.text = o.text ∨ t.text = m.text
  · rw [if_pos h1]; exact .inl rfl
  rw [if_neg h1, if_neg (by simp [h, e])]
  split
  · exact .inl rfl
  · split
    · rename_i z hz; exact .inr hz
    · exact .inl rfl

/-- **Nor what the program wrote there**: it is the first text, joined into it, or the first bullet. -/
theorem first_theirs (texts : Texts ω) (o m t : Block ω) (h : t.text ≠ o.text) (e : t.text ≠ []) :
    (joinFirst texts o m t).1.text = t.text ∨ texts o.text m.text t.text = some (joinFirst texts o m t).1.text ∨
    ∃ b ∈ (joinFirst texts o m t).2, b.text = t.text := by
  unfold joinFirst
  by_cases h1 : t.text = o.text ∨ t.text = m.text
  · rw [if_pos h1]; exact .inl (h1.elim (absurd · h) Eq.symm)
  rw [if_neg h1]
  by_cases h2 : m.text = o.text ∨ m.text = []
  · rw [if_pos h2]; exact .inl rfl
  rw [if_neg h2, if_neg e]
  cases hz : texts o.text m.text t.text with
  | some z => exact .inr (.inl rfl)
  | none => exact .inr (.inr ⟨_, mem_singleton_self _, rfl⟩)

theorem first_state (texts : Texts ω) (o m t : Block ω) (k : Nat) :
    get (joinFirst texts o m t).1.state k = pick (get o.state k) (get m.state k) (get t.state k) := by
  rw [← get_once]; unfold joinFirst; repeat' split
  all_goals rfl

/-! ## Two texts of a page and no older one: begun in two places -/

/-- **Everything of both stands, and what stands in both once.** The old page is what both have (`kept`), so no side
removed or changed anything of it. -/
theorem begun_twice (h : Fits m t) (km : ∀ s ∈ m.steps, s.now = some s.old) (kt : ∀ s ∈ t.steps, s.now = some s.old) :
    basis (merge texts m t) ~ m.before.map (·.text) := by
  refine (rest_as_before texts m t).trans (Perm.of_eq ?_)
  have hs := h.same
  have hl := h.length
  unfold Script.before
  generalize m.steps = a at *; generalize t.steps = b at *
  clear h
  induction a generalizing b with
  | nil => rfl
  | cons x xs ih =>
    cases b with
    | nil => simp at hl
    | cons y ys =>
      have hx := km x (by simp); have hy := kt y (by simp)
      have ho : x.old = y.old := hs (x, y) (by simp)
      have := ih (fun s h => km s (by simp [h])) ys (fun s h => kt s (by simp [h]))
        (fun p h => hs p (by simp [h])) (by simpa using hl)
      simp [stays, hx, hy, ho, same, this]

/-- From one script between the two pages: what stands unchanged in both is the old page, and each side wrote the rest
of its page. `mi`, `ti`: what each wrote since the last block that both have. -/
def begunScripts : List (Block ω) → List (Block ω) → List (Step (Block ω)) → List (Block ω) → Script (Block ω) × Script (Block ω)
  | mi, ti, [], last => (⟨[], mi⟩, ⟨[], ti ++ last⟩)
  | mi, ti, s :: rest, last =>
    if s.now = some s.old then
      let r := begunScripts [] [] rest last
      (⟨⟨mi, s.old, some s.old, false⟩ :: r.1.steps, r.1.last⟩, ⟨⟨ti ++ s.ins, s.old, some s.old, false⟩ :: r.2.steps, r.2.last⟩)
    else begunScripts (mi ++ [s.old]) (ti ++ s.ins ++ s.now.toList) rest last

/-- The two scripts are of one old page, each of its own side's page, and no side changed anything of the old one. -/
theorem begun_scripts (mi ti : List (Block ω)) (steps : List (Step (Block ω))) (last : List (Block ω)) :
    let r := begunScripts mi ti steps last
    Fits r.1 r.2 ∧ r.1.after = mi ++ steps.map (·.old) ∧ r.2.after = ti ++ steps.flatMap Step.page ++ last ∧
    (∀ s ∈ r.1.steps, s.now = some s.old) ∧ (∀ s ∈ r.2.steps, s.now = some s.old) := by
  induction steps generalizing mi ti with
  | nil => simp [begunScripts, Fits, Script.before, Script.after]
  | cons s rest ih =>
    unfold begunScripts
    split
    · rename_i h
      obtain ⟨a, b, c, d, e⟩ := ih [] []
      refine ⟨?_, ?_, ?_, ?_, ?_⟩
      · simpa [Fits, Script.before] using a
      · simpa [Script.after, Step.page] using b
      · simpa [Script.after, Step.page, h] using c
      · intro x hx; rcases mem_cons.1 hx with rfl | hx
        · rfl
        · exact d x hx
      · intro x hx; rcases mem_cons.1 hx with rfl | hx
        · rfl
        · exact e x hx
    · obtain ⟨a, b, c, d, e⟩ := ih (mi ++ [s.old]) (ti ++ s.ins ++ s.now.toList)
      exact ⟨a, by simpa using b, by simpa [Step.page] using c, d, e⟩

/-- **A page begun in two places.** `s`: a script from the user's page to the program's. Of the text before the first
bullet the old one is what both have. -/
def begunPage (texts : Texts ω) (s : Script (Block ω)) (m t : Page ω) : Page ω :=
  let old : Block ω := ⟨0, none, m.first.state.filter (· ∈ t.first.state), if m.first.text = t.first.text then m.first.text else []⟩
  let (first, second) := joinFirst texts old m.first t.first
  let r := begunScripts [] [] s.steps s.last
  ⟨first, second ++ (merge texts r.1 r.2).map (·.block)⟩

/-- **Every block of both pages has one of its own there, whole**, and with all it has once. -/
theorem begun_has_both (texts : Texts ω) (s : Script (Block ω)) :
    let r := begunScripts [] [] s.steps s.last
    Cover (HoldsMine texts r.2.steps) r.1.wrote (merge texts r.1 r.2) ∧
    Cover (HoldsTheirs texts r.1.steps) r.2.wrote (merge texts r.1 r.2) ∧
    basis (merge texts r.1 r.2) ~ r.1.before.map (·.text) := by
  obtain ⟨a, _, _, d, e⟩ := begun_scripts [] [] s.steps s.last
  exact ⟨mine_is_there texts _ _ a, theirs_is_there texts _ _ a, begun_twice texts _ _ a d e⟩
end

/-! ## What the proofs rest on -/
#print axioms mine_is_there
#print axioms theirs_is_there
#print axioms rest_as_before
#print axioms ids_once
#print axioms words_eq
#print axioms join_theirs
#print axioms no_more_than_written
#print axioms page_blocks
#print axioms first_mine
#print axioms first_theirs
#print axioms begun_twice
#print axioms begun_scripts
#print axioms begun_has_both
#print axioms get_once
#print axioms first_state
end Join
