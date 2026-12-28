/-!
# The plain join: no text that only one side wrote goes

The rule is `designs/plain-join.md`, rules 1 to 4 and the one `id::`. Everything here holds for **any** pairing of blocks
and words: a script is only said to fit its two pages. Nothing is said about parents (rule 5) or that a pairing is a good one.
What the parser does is taken as given: it says which text a block has after its `id` was taken out, and which
joined text it reads as one block (`both`).
-/

namespace PlainJoin
set_option linter.unusedSectionVars false

/-! ## The words of one block -/

section Words
variable {W : Type} [DecidableEq W]

/-- What stood between two words that nobody touched, on the three sides. -/
structure Stretch (W : Type) where
  o : List W
  m : List W
  t : List W

/-- What both changes of one stretch become. `solid`: a word, no blank. `line`: a list of words begins a new line. Blanks
are compared nowhere but in the first line: alone they are no change beside another one. -/
def stretch (solid : W → Bool) (line : List W → Bool) (s : Stretch W) : Option (List W) :=
  if s.m = s.o then some s.t
  else if s.t.filter solid = s.o.filter solid ∨ s.t.filter solid = s.m.filter solid then some s.m
  else if s.m.filter solid = s.o.filter solid then some s.t
  else if s.o <+: s.t ∧ line (s.t.drop s.o.length) then some (s.m ++ s.t.drop s.o.length)
  else if s.o <+: s.m ∧ line (s.m.drop s.o.length) then some (s.t ++ s.m.drop s.o.length)
  else none

/-- A text: stretches, each with the untouched word after it, and the last one. -/
abbrev Texts (W : Type) := List (Stretch W × W) × Stretch W

def side (f : Stretch W → List W) (x : Texts W) : List W := (x.1.map fun p => f p.1 ++ [p.2]).flatten ++ f x.2

def words (solid : W → Bool) (line : List W → Bool) : List (Stretch W × W) → Stretch W → Option (List W)
  | [], l => stretch solid line l
  | (s, w) :: r, l => do return (← stretch solid line s) ++ w :: (← words solid line r l)

/-- How often both wrote `w` and wrote the same: it stands once. -/
def agreed (solid : W → Bool) (w : W) (s : Stretch W) : Nat :=
  if s.t.filter solid = s.m.filter solid then s.m.count w - s.o.count w else 0

theorem count_solid {solid : W → Bool} {w : W} (h : solid w) {a b : List W} (e : a.filter solid = b.filter solid) :
    a.count w = b.count w := by
  rw [← List.count_filter (l := a) h, ← List.count_filter (l := b) h, e]

theorem count_prefix {o x : List W} (h : o <+: x) (w : W) : x.count w = o.count w + (x.drop o.length).count w := by
  obtain ⟨r, rfl⟩ := h
  simp

/-- A stretch has all words of both sides, but for those of the older text that one side took out. What both wrote alike
counts once. -/
theorem stretch_keeps {solid : W → Bool} {line : List W → Bool} {s : Stretch W} {r : List W}
    (h : stretch solid line s = some r) {w : W} (hw : solid w) :
    s.m.count w + s.t.count w ≤ r.count w + s.o.count w + agreed solid w s := by
  unfold stretch at h
  unfold agreed
  split at h
  · rename_i e; cases h; rw [e]; omega
  · split at h
    · rename_i c; cases h
      rcases c with e | e
      · have := count_solid hw e; omega
      · have := count_solid hw e; rw [if_pos e]; omega
    · split at h
      · rename_i e; cases h
        have := count_solid hw e; omega
      · split at h
        · rename_i p; cases h
          have := count_prefix p.1 w
          simp only [List.count_append]; omega
        · split at h
          · rename_i p; cases h
            have := count_prefix p.1 w
            simp only [List.count_append]; omega
          · cases h

def alike (solid : W → Bool) (w : W) (x : Texts W) : Nat := (x.1.map fun p => agreed solid w p.1).sum + agreed solid w x.2

/-- **The words of a joined block**: every word of your text and every word of the program's, as often as they have it
together, less what stood in the older text (it was in both) and what both wrote alike. So a word is missing only if one
side took it out. -/
theorem words_keep {solid : W → Bool} {line : List W → Bool} {w : W} (hw : solid w) (l : Stretch W) :
    ∀ (x : List (Stretch W × W)) {r : List W}, words solid line x l = some r →
    (side Stretch.m (x, l)).count w + (side Stretch.t (x, l)).count w
      ≤ r.count w + (side Stretch.o (x, l)).count w + alike solid w (x, l)
  | [], r, h => by
    have := stretch_keeps h hw
    simpa [side, alike] using this
  | (s, v) :: x, r, h => by
    simp only [words, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def, Option.some.injEq] at h
    obtain ⟨a, ha, b, hb, rfl⟩ := h
    have h1 := stretch_keeps ha hw
    have h2 := words_keep hw l x hb
    simp only [side, alike, List.map_cons, List.sum_cons, List.flatten_cons, List.count_append, List.count_cons,
      List.count_nil] at h1 h2 ⊢
    omega

end Words

/-! ## The blocks of a page -/

section Blocks
variable {T I : Type} [DecidableEq T] [DecidableEq I]

structure Block (T : Type) where
  depth : Nat
  text : T
deriving DecidableEq

/-- What one side made of one old block: what it wrote before it, what the block is now, and whether it wrote under it. -/
structure Step (T : Type) where
  new : List (Block T)
  now : Option (Block T)
  under : Bool

/-- An old block with what each side made of it. A block that both wrote alike at one place counts as an old one that
nobody touched: `old`, `m.now` and `t.now` are that block. -/
structure Row (T : Type) where
  old : Block T
  m : Step T
  t : Step T

/-- One block of the joined page: `yours` is the text it has on your page. `second` the program's version of it. -/
structure Out (T : Type) where
  depth : Nat
  text : T
  yours : Option T
  second : Option T
  look : Bool

def one (yours : Bool) (b : Block T) (look : Bool := false) : Out T :=
  { depth := b.depth, text := b.text, yours := if yours then some b.text else none, second := none, look }

/-- What each wrote at one place, yours first. -/
def gap (m t : List (Block T)) : List (Out T) := m.map (one true) ++ t.map (one false)

/-- Which new block replaces which old one, where blocks were replaced: the first the first, the second the second, and so
on. Where on both pages more blocks stand than there were, what both wrote alike replaces none; `there`: the other page has it
where more stand than there were. The proofs hold for any pairing; `Check.lean` compares the prototype's with this one. -/
def replacing {O N : Type} (there : N → Bool) (old : List O) (new : List N) : List (O × N) :=
  old.zip (if new.length ≤ old.length then new else new.filter (!there ·))

/-- Where no more blocks stand than there were, none is left over, whatever stands on the other page. -/
theorem replacing_all {O N : Type} (there : N → Bool) (old : List O) (new : List N) (h : new.length ≤ old.length) :
    (replacing there old new).map Prod.snd = new := by
  simp [replacing, h, List.map_snd_zip]

variable (both : T → T → T → Option T)

/-- What becomes of one old block. -/
def fate (r : Row T) : List (Out T) :=
  match r.m.now, r.t.now with
  | none, none => []
  | some x, none => if x.text ≠ r.old.text ∨ r.m.under then [one true x true] else []
  | none, some y => if y.text ≠ r.old.text ∨ r.t.under then [one false y true] else []
  | some x, some y =>
    let o : Out T := { one true x with depth := if x.depth = r.old.depth then y.depth else x.depth }
    if x.text = r.old.text then [{ o with text := y.text }]
    else if y.text = r.old.text ∨ y.text = x.text then [o]
    else match both r.old.text x.text y.text with
      | some j => [{ o with text := j }]
      | none => [{ o with second := some y.text }]

/-- The page before one `id` is made to stand once. -/
def join : List (Row T) → List (Block T) → List (Block T) → List (Out T)
  | [], m, t => gap m t
  | r :: rs, m, t => gap r.m.new r.t.new ++ fate both r ++ join rs m t

/-- The pages of the sides. A script fits a page if this gives it. -/
def page (f : Row T → Step T) : List (Row T) → List (Block T) → List (Block T)
  | [], l => l
  | r :: rs, l => (f r).new ++ (f r).now.toList ++ page f rs l

/-! ### No text goes -/

/-- `x` stands on the page: whole, as a block or as a second version, or joined with the other side's change of the
same old block. -/
def Stands (rs : List (Row T)) (out : List (Out T)) (x : T) : Prop :=
  ∃ o ∈ out, o.text = x ∨ o.second = some x ∨ ∃ r ∈ rs, ∃ y z, r.m.now = some y ∧ r.t.now = some z ∧
    (x = y.text ∨ x = z.text) ∧ both r.old.text y.text z.text = some o.text

theorem Stands.mono {rs qs : List (Row T)} {a b : List (Out T)} (g : ∀ r ∈ rs, r ∈ qs) (h : ∀ o ∈ a, o ∈ b) {x : T} :
    Stands both rs a x → Stands both qs b x
  | ⟨o, ho, c⟩ => ⟨o, h o ho, c.imp_right (·.imp_right fun ⟨r, hr, c⟩ => ⟨r, g r hr, c⟩)⟩

theorem gap_stands (rs : List (Row T)) (m t : List (Block T)) (b : Block T) (h : b ∈ m ∨ b ∈ t) :
    Stands both rs (gap m t) b.text := by
  unfold gap
  rcases h with h | h
  · exact ⟨one true b, by simp; exact .inl ⟨b, h, rfl⟩, .inl rfl⟩
  · exact ⟨one false b, by simp; exact .inr ⟨b, h, rfl⟩, .inl rfl⟩

/-- The text of a block that a side changed stands. -/
theorem fate_stands (r : Row T) (b : Block T) (h : r.m.now = some b ∨ r.t.now = some b) (c : b.text ≠ r.old.text) :
    Stands both [r] (fate both r) b.text := by
  unfold fate
  rcases hm : r.m.now with _ | x <;> rcases ht : r.t.now with _ | y <;> simp only [hm, ht] at h ⊢
  · simp at h
  · have : y = b := by simpa using h
    subst this
    exact ⟨one false y true, by simp [c], .inl rfl⟩
  · have : x = b := by simpa using h
    subst this
    exact ⟨one true x true, by simp [c], .inl rfl⟩
  · simp only [Option.some.injEq] at h
    split
    · rename_i e
      rcases h with rfl | rfl
      · exact absurd e c
      · exact ⟨_, List.mem_singleton_self _, .inl rfl⟩
    · split
      · rename_i e
        rcases h with rfl | rfl
        · exact ⟨_, List.mem_singleton_self _, .inl rfl⟩
        · exact ⟨_, List.mem_singleton_self _, .inl (e.resolve_left c).symm⟩
      · split
        · rename_i j e
          exact ⟨_, List.mem_singleton_self _, .inr (.inr ⟨r, List.mem_singleton_self _, x, y, hm, ht,
            h.imp (congrArg _ ·.symm) (congrArg _ ·.symm), e⟩)⟩
        · rcases h with rfl | rfl
          · exact ⟨_, List.mem_singleton_self _, .inl rfl⟩
          · exact ⟨_, List.mem_singleton_self _, .inr (.inl rfl)⟩

/-- What a side wrote: its new blocks, and the old ones whose text it changed. -/
def Wrote (f : Row T → Step T) (rs : List (Row T)) (l : List (Block T)) (b : Block T) : Prop :=
  b ∈ l ∨ ∃ r ∈ rs, b ∈ (f r).new ∨ (f r).now = some b ∧ b.text ≠ r.old.text

/-- **No text that one side wrote goes**, whoever wrote it and whatever was paired with what. (What both wrote alike is an
old block here: `counted`.) -/
theorem no_text_goes (rs : List (Row T)) (m t : List (Block T)) (b : Block T)
    (h : Wrote Row.m rs m b ∨ Wrote Row.t rs t b) : Stands both rs (join both rs m t) b.text := by
  induction rs with
  | nil =>
    refine gap_stands both [] m t b (h.imp ?_ ?_) <;> (rintro (h | ⟨r, hr, _⟩); exact h; cases hr)
  | cons r rs ih =>
    have here (h : b ∈ r.m.new ∨ b ∈ r.t.new) : Stands both (r :: rs) (join both (r :: rs) m t) b.text :=
      (gap_stands both (r :: rs) _ _ b h).mono both (fun _ => id) fun o ho => by simp [join, ho]
    have now (h : r.m.now = some b ∨ r.t.now = some b) (c : b.text ≠ r.old.text) :
        Stands both (r :: rs) (join both (r :: rs) m t) b.text :=
      (fate_stands both r b h c).mono both (fun q hq => by simp [List.mem_singleton.1 hq]) fun o ho => by simp [join, ho]
    have later (h : Wrote Row.m rs m b ∨ Wrote Row.t rs t b) : Stands both (r :: rs) (join both (r :: rs) m t) b.text :=
      (ih h).mono both (fun _ => List.mem_cons_of_mem _) fun o ho => by simp [join, ho]
    rcases h with (h | ⟨q, hq, h⟩) | (h | ⟨q, hq, h⟩)
    · exact later (.inl (.inl h))
    · rcases List.mem_cons.1 hq with rfl | hq
      · exact h.elim (fun h => here (.inl h)) fun h => now (.inl h.1) h.2
      · exact later (.inl (.inr ⟨q, hq, h⟩))
    · exact later (.inr (.inl h))
    · rcases List.mem_cons.1 hq with rfl | hq
      · exact h.elim (fun h => here (.inr h)) fun h => now (.inr h.1) h.2
      · exact later (.inr (.inr ⟨q, hq, h⟩))

/-! ### Nothing is counted away, and what nobody touched stands as often as before -/

/-- How often a text stands on the page, second versions included. -/
def stands (x : T) (out : List (Out T)) : Nat := (out.map fun o => [o.text].count x + o.second.toList.count x).sum

def texts (l : List (Block T)) : List T := l.map Block.text

theorem stands_append (x : T) (a b : List (Out T)) : stands x (a ++ b) = stands x a + stands x b := by
  simp [stands]

theorem stands_one (x : T) (y : Bool) (l : List (Block T)) : stands x (l.map (one y)) = (texts l).count x := by
  induction l with
  | nil => rfl
  | cons b l ih =>
    simp only [stands, texts, List.map_cons, List.sum_cons, List.count_cons, one] at ih ⊢
    simp at ih ⊢
    omega

theorem gap_stands_eq (x : T) (m t : List (Block T)) : stands x (gap m t) = (texts m).count x + (texts t).count x := by
  unfold gap
  rw [stands_append, stands_one, stands_one]

def news (f : Row T → Step T) : List (Row T) → List (Block T) → List (Block T)
  | [], l => l
  | r :: rs, l => (f r).new ++ news f rs l

/-- Nobody touched the text of this old block, or both wrote it alike. -/
def quiet (r : Row T) : Bool := (r.m.now.any (·.text = r.old.text)) && (r.t.now.any (·.text = r.old.text))

def quiets (x : T) (rs : List (Row T)) : Nat := ((rs.filter quiet).map (·.old.text)).count x

/-- **Counted**: all new blocks of both sides, all blocks that nobody touched and, once, those that both wrote alike
stand, each as often as written. -/
theorem counted (x : T) : ∀ (rs : List (Row T)) (m t : List (Block T)),
    (texts (news Row.m rs m)).count x + (texts (news Row.t rs t)).count x + quiets x rs ≤ stands x (join both rs m t)
  | [], m, t => by simp [news, quiets, join, gap_stands_eq]
  | r :: rs, m, t => by
    have ih := counted x rs m t
    have g := gap_stands_eq x r.m.new r.t.new
    have q : (if quiet r then [r.old.text].count x else 0) ≤ stands x (fate both r) := by
      split
      · rename_i h
        simp only [quiet, Bool.and_eq_true] at h
        unfold fate
        rcases hm : r.m.now with _ | a <;> rcases ht : r.t.now with _ | b <;> simp [hm, ht] at h ⊢
        simp [h.1, h.2, stands, one]
      · exact Nat.zero_le _
    have s : quiets x (r :: rs) = (if quiet r then [r.old.text].count x else 0) + quiets x rs := by
      simp only [quiets, List.filter_cons]
      split <;> simp [List.count_cons, Nat.add_comm]
    simp only [join, news, stands_append, texts, List.map_append, List.count_append] at ih g ⊢
    rw [s]
    omega

/-- **Not more often either**: a text stands beyond that only where a side changed an old block to it, where one side
wrote under it or took it away, or where the parser reads two changes together so. -/
def loud (x : T) (rs : List (Row T)) : Nat := ((rs.filter fun r => !quiet r).map fun r => stands x (fate both r)).sum

theorem counted_most (x : T) : ∀ (rs : List (Row T)) (m t : List (Block T)),
    stands x (join both rs m t) ≤
      (texts (news Row.m rs m)).count x + (texts (news Row.t rs t)).count x + quiets x rs + loud both x rs
  | [], m, t => by
    simp only [news, join, gap_stands_eq]
    omega
  | r :: rs, m, t => by
    have ih := counted_most x rs m t
    have g := gap_stands_eq x r.m.new r.t.new
    have s : stands x (fate both r) + (quiets x rs + loud both x rs) ≤ quiets x (r :: rs) + loud both x (r :: rs) := by
      by_cases h : quiet r
      · have e : stands x (fate both r) = [r.old.text].count x := by
          have h := h
          simp only [quiet, Bool.and_eq_true] at h
          unfold fate
          rcases hm : r.m.now with _ | a <;> rcases ht : r.t.now with _ | b <;> simp [hm, ht] at h ⊢
          simp [h.1, h.2, stands, one]
        simp [quiets, loud, h, e, List.count_cons]
        omega
      · simp [quiets, loud, h]
        omega
    simp only [join, news, stands_append, texts, List.map_append, List.count_append] at ih g ⊢
    omega

/-- You did nothing: the page is the program's, block for block. -/
theorem untouched (rs : List (Row T)) (t : List (Block T))
    (h : ∀ r ∈ rs, r.m.new = [] ∧ r.m.now = some r.old ∧ r.m.under = false) :
    (join both rs [] t).map (fun o => (⟨o.depth, o.text⟩ : Block T)) = page Row.t rs t := by
  have g (t : List (Block T)) : (gap [] t).map (fun o => (⟨o.depth, o.text⟩ : Block T)) = t := by
    simp [gap, Function.comp_def, one]
  induction rs with
  | nil => exact g t
  | cons r rs ih =>
    obtain ⟨h1, h2, h3⟩ := h r (List.mem_cons_self ..)
    have ih := ih fun q hq => h q (List.mem_cons_of_mem _ hq)
    simp only [join, page, List.map_append, h1, g, ih]
    congr 1
    congr 1
    unfold fate
    rcases ht : r.t.now with _ | y <;> simp [h2, h3, one]

/-! ### An `id` stands once -/

variable (ident : T → Option I) (strip : List I → T → T)

/-- The `id`s of the blocks that have yours. -/
def yours (o : Out T) : Bool := o.yours.any fun y => ident y = ident o.text

/-- A text that has its `id` from the program loses it if it was seen; `strip seen` takes out one after the other. -/
def once (seen : List I) (x : T) : T × List I :=
  let y := if (ident x).any (· ∈ seen) then strip seen x else x
  (y, (ident y).toList ++ seen)

def uniq : List I → List (Out T) → List (Out T)
  | _, [] => []
  | seen, o :: os =>
    let a := if yours ident o then (o.text, seen) else once ident strip seen o.text
    match o.second with
    | none => { o with text := a.1 } :: uniq a.2 os
    | some s => let b := once ident strip a.2 s; { o with text := a.1, second := some b.1 } :: uniq b.2 os

def ids (out : List (Out T)) : List I := out.flatMap fun o => (ident o.text).toList ++ (o.second.bind ident).toList

def own (out : List (Out T)) : List I := (out.filter (yours ident)).filterMap fun o => ident o.text

/-- The joined page. -/
def joined (rs : List (Row T)) (m t : List (Block T)) : List (Out T) :=
  let out := join both rs m t
  uniq ident strip (own ident out) out

/-- How often `i` may still come: once if it was not seen, and your own ones. -/
theorem uniq_once (hs : ∀ seen x, ∀ j ∈ ident (strip seen x), j ∉ seen) (i : I) : ∀ (out : List (Out T)) (seen : List I),
    (∀ o ∈ out, yours ident o → ∀ j, ident o.text = some j → j ∈ seen) →
    (ids ident (uniq ident strip seen out)).count i ≤ (own ident out).count i + if i ∈ seen then 0 else 1
  | [], seen, _ => by simp [uniq, ids]
  | o :: os, seen, h => by
    have step (seen : List I) (x : T) : (ident (once ident strip seen x).1).toList.count i +
        (if i ∈ (once ident strip seen x).2 then 0 else 1) ≤ (if i ∈ seen then 0 else 1) ∧ seen ⊆ (once ident strip seen x).2 := by
      have new : ∀ j ∈ ident (once ident strip seen x).1, j ∉ seen := by
        unfold once
        intro j hj
        by_cases c : (ident x).any (· ∈ seen)
        · simp only [c, if_true] at hj; exact hs seen x j hj
        · simp only [c, if_false, Bool.false_eq_true] at hj
          intro hm; exact c (by rw [hj]; simpa using hm)
      have e : (once ident strip seen x).2 = (ident (once ident strip seen x).1).toList ++ seen := rfl
      rw [e]
      refine ⟨?_, fun _ => List.mem_append_right _⟩
      rcases h : ident (once ident strip seen x).1 with _ | j
      · by_cases m : i ∈ seen <;> simp [m]
      · have n := new j h
        by_cases c : i = j
        · subst c; simp [n]
        · have : ¬ j = i := fun e => c e.symm
          simp [c, this]
    have rest (s : List I) (hs' : seen ⊆ s) := uniq_once hs i os s fun q hq y j e => hs' (h q (List.mem_cons_of_mem _ hq) y j e)
    have key : ∀ (a : T × List I), (ident a.1).toList.count i + (if i ∈ a.2 then 0 else 1) ≤
          (if yours ident o then (ident o.text).toList.count i else 0) + (if i ∈ seen then 0 else 1) → seen ⊆ a.2 →
        (ids ident (match o.second with
          | none => { o with text := a.1 } :: uniq ident strip a.2 os
          | some s => { o with text := a.1, second := some (once ident strip a.2 s).1 } :: uniq ident strip (once ident strip a.2 s).2 os)).count i
        ≤ (own ident (o :: os)).count i + if i ∈ seen then 0 else 1 := by
      intro a ha hsub
      have ho : (own ident (o :: os)).count i = (if yours ident o then (ident o.text).toList.count i else 0) + (own ident os).count i := by
        unfold own
        by_cases y : yours ident o
        · rcases e : ident o.text with _ | j <;> simp [y, e, List.count_cons, Nat.add_comm]
        · simp [y]
      cases o.second with
      | none =>
        have r := rest a.2 hsub
        simp only [ids, List.flatMap_cons, List.count_append, Option.bind_none, Option.toList_none, List.count_nil] at r ⊢
        omega
      | some s =>
        have b := step a.2 s
        have r := rest _ (fun _ hx => b.2 (hsub hx))
        simp only [ids, List.flatMap_cons, List.count_append, Option.bind_some] at r ⊢
        omega
    unfold uniq
    by_cases y : yours ident o
    · simpa only [y, if_true] using key (o.text, seen) (by simp [y]) fun _ => id
    · have s := step seen o.text
      simpa only [y, if_false, Bool.false_eq_true] using key _ (by simp only [y]; simpa using s.1) s.2

/-- The blocks that have your `id` stand for different blocks of your page. -/
theorem own_sub (rs : List (Row T)) (m t : List (Block T)) :
    (own ident (join both rs m t)).Sublist ((page Row.m rs m).filterMap fun b => ident b.text) := by
  have app (a b : List (Out T)) : own ident (a ++ b) = own ident a ++ own ident b := by simp [own]
  have g (m t : List (Block T)) : own ident (gap m t) = m.filterMap fun b => ident b.text := by
    have h1 : own ident (m.map (one true)) = m.filterMap fun b => ident b.text := by
      induction m with
      | nil => rfl
      | cons b m ih =>
        have : own ident [one true b] = [b].filterMap fun b => ident b.text := by
          rcases e : ident b.text with _ | j <;> simp [own, yours, one, e]
        rw [List.map_cons, ← List.singleton_append, app, this, ih, ← List.filterMap_append, List.singleton_append]
    have h2 : own ident (t.map (one false)) = [] := by simp [own, yours, one]
    unfold gap
    rw [app, h1, h2, List.append_nil]
  have f (r : Row T) : (own ident (fate both r)).Sublist (r.m.now.toList.filterMap fun b => ident b.text) := by
    -- Every block of `fate` names your text, and counts only with that text's `id`.
    have one_ (o : Out T) (x : Block T) (h : o.yours = some x.text) :
        (own ident [o]).Sublist ([x].filterMap fun b => ident b.text) := by
      by_cases y : ident x.text = ident o.text
      · have : own ident [o] = [x].filterMap fun b => ident b.text := by
          simp [own, yours, h, y, List.filterMap_cons]
        rw [this]
        exact List.Sublist.refl _
      · simp [own, yours, h, y]
    unfold fate
    rcases r.m.now with _ | x <;> rcases r.t.now with _ | y <;> simp only [Option.toList_none, Option.toList_some]
    · exact .refl _
    · split <;> simp [own, yours, one]
    · split
      · exact one_ _ x rfl
      · simp [own]
    · split
      · exact one_ _ x rfl
      · split
        · exact one_ _ x rfl
        · split <;> exact one_ _ x rfl
  induction rs with
  | nil => simp only [join, page, g]; exact .refl _
  | cons r rs ih =>
    simp only [join, page, app, g, List.filterMap_append]
    exact ((List.Sublist.refl _).append (f r)).append ih

/-- **No `id` stands twice** if none stands twice on your page. (A second one on the program's page goes.) -/
theorem one_id (hs : ∀ seen x, ∀ j ∈ ident (strip seen x), j ∉ seen) (rs : List (Row T)) (m t : List (Block T))
    (h : ((page Row.m rs m).filterMap fun b => ident b.text).Nodup) :
    (ids ident (joined both ident strip rs m t)).Nodup := by
  rw [List.nodup_iff_count]
  intro i
  have o := (own_sub both ident rs m t).nodup h
  have u := uniq_once ident strip hs i (join both rs m t) (own ident (join both rs m t)) fun o ho y j e => by
    simp only [own, List.mem_filterMap, List.mem_filter]
    exact ⟨o, ⟨ho, y⟩, e⟩
  have c := List.nodup_iff_count.1 o i
  refine Nat.le_trans u ?_
  split
  · omega
  · rename_i n
    have : (own ident (join both rs m t)).count i = 0 := List.count_eq_zero.2 n
    omega

/-- **An `id` is taken out only of a block whose `id` stands on the page all the same**, and nothing else changes. -/
theorem uniq_same (out : List (Out T)) (seen : List I) :
    (uniq ident strip seen out).length = out.length ∧
    ∀ p ∈ (uniq ident strip seen out).zip out, (p.1.text = p.2.text ∨ ∃ s, p.1.text = strip s p.2.text) ∧
      (p.1.second = p.2.second ∨ ∃ s, p.1.second = p.2.second.map (strip s)) ∧ p.1.depth = p.2.depth ∧ p.1.look = p.2.look := by
  have a (s : List I) (x : T) : (once ident strip s x).1 = x ∨ ∃ q, (once ident strip s x).1 = strip q x := by
    unfold once
    by_cases c : (ident x).any (· ∈ s)
    · exact .inr ⟨s, by simp [c]⟩
    · exact .inl (by simp [c])
  induction out generalizing seen with
  | nil => simp [uniq]
  | cons o os ih =>
    unfold uniq
    have hx : ∀ y : Bool, (if y then (o.text, seen) else once ident strip seen o.text).1 = o.text ∨
        ∃ q, (if y then (o.text, seen) else once ident strip seen o.text).1 = strip q o.text := by
      intro y; cases y
      · simpa using a seen o.text
      · exact .inl rfl
    cases hs : o.second with
    | none =>
      refine ⟨by simp [(ih _).1], fun p hp => ?_⟩
      rcases List.mem_cons.1 (by simpa using hp) with rfl | hp
      · exact ⟨hx _, .inl hs.symm, rfl, rfl⟩
      · exact (ih _).2 p hp
    | some s =>
      refine ⟨by simp [(ih _).1], fun p hp => ?_⟩
      rcases List.mem_cons.1 (by simpa using hp) with rfl | hp
      · refine ⟨hx _, ?_, rfl, rfl⟩
        rcases a (if yours ident o then (o.text, seen) else once ident strip seen o.text).2 s with e | ⟨q, e⟩
        · exact .inl (by simp [e, hs])
        · exact .inr ⟨q, by simp [e, hs]⟩
      · exact (ih _).2 p hp

end Blocks

end PlainJoin

#print axioms PlainJoin.words_keep
#print axioms PlainJoin.replacing_all
#print axioms PlainJoin.no_text_goes
#print axioms PlainJoin.counted
#print axioms PlainJoin.counted_most
#print axioms PlainJoin.untouched
#print axioms PlainJoin.one_id
#print axioms PlainJoin.uniq_same
