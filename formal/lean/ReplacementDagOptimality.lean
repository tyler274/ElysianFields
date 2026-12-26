/-
Self-contained Lean 4 core-library mechanization for:
  1. CR 616 replacement DAG ordering optimality for Doubling Season (* 2) and
     Hardened Scales (+ 1), plus generalized additive (+ k) vs multiplicative (* 2)
     optimality under MaximizeFirst and MinimizeFirst.
  2. SaveProfileV1 primary/backup checksum recovery soundness, atomic fallback,
     and fail-closed rejection when both slots are invalid or absent.
  3. 4-player hidden-info redaction non-interference, cross-seat isolation,
     spectator opacity, and idempotence.

Uses Lean 4 core Init only (zero external packages, zero unproven holes).
-/

namespace ElysianReplacementDag

/-! ## 1. CR 616 Replacement Ordering Optimality -/

/-- Doubling Season replacement transformation (`amount * 2`). -/
def applyDouble (a : Nat) : Nat := a * 2

/-- Hardened Scales replacement transformation (`amount + 1`). -/
def applyPlusOne (a : Nat) : Nat := a + 1

/-- Order A: Doubling Season first, then Hardened Scales (`2a + 1`). -/
def dsThenHs (a : Nat) : Nat := applyPlusOne (applyDouble a)

/-- Order B: Hardened Scales first, then Doubling Season (`2a + 2`). -/
def hsThenDs (a : Nat) : Nat := applyDouble (applyPlusOne a)

/-- CR 616 `MaximizeFirst` outcome over `{dsThenHs, hsThenDs}`. -/
def resolveMaxFirst (a : Nat) : Nat := max (hsThenDs a) (dsThenHs a)

/-- CR 616 `MinimizeFirst` outcome over `{dsThenHs, hsThenDs}`. -/
def resolveMinFirst (a : Nat) : Nat := min (hsThenDs a) (dsThenHs a)

theorem ds_hs_strict_gap (a : Nat) :
    hsThenDs a = dsThenHs a + 1 := by
  unfold hsThenDs dsThenHs applyDouble applyPlusOne
  omega

theorem ds_hs_hsFirst_gt_dsFirst (a : Nat) :
    dsThenHs a < hsThenDs a := by
  rw [ds_hs_strict_gap]
  exact Nat.lt_succ_self (dsThenHs a)

theorem resolveMaxFirst_eq_hsThenDs (a : Nat) :
    resolveMaxFirst a = hsThenDs a := by
  unfold resolveMaxFirst
  have h : dsThenHs a ≤ hsThenDs a := Nat.le_of_lt (ds_hs_hsFirst_gt_dsFirst a)
  exact Nat.max_eq_left h

theorem resolveMinFirst_eq_dsThenHs (a : Nat) :
    resolveMinFirst a = dsThenHs a := by
  unfold resolveMinFirst
  have h : dsThenHs a ≤ hsThenDs a := Nat.le_of_lt (ds_hs_hsFirst_gt_dsFirst a)
  exact Nat.min_eq_right h

theorem resolveMaxFirst_ge_resolveMinFirst (a : Nat) :
    resolveMinFirst a ≤ resolveMaxFirst a := by
  rw [resolveMaxFirst_eq_hsThenDs, resolveMinFirst_eq_dsThenHs]
  exact Nat.le_of_lt (ds_hs_hsFirst_gt_dsFirst a)

theorem ds_hs_witness_three :
    resolveMaxFirst 3 = 8 ∧ resolveMinFirst 3 = 7 := by
  rw [resolveMaxFirst_eq_hsThenDs, resolveMinFirst_eq_dsThenHs]
  decide

theorem ds_hs_witness_one :
    resolveMaxFirst 1 = 4 ∧ resolveMinFirst 1 = 3 := by
  rw [resolveMaxFirst_eq_hsThenDs, resolveMinFirst_eq_dsThenHs]
  decide

theorem ds_hs_monotone_max {a b : Nat} (h : a ≤ b) :
    resolveMaxFirst a ≤ resolveMaxFirst b := by
  rw [resolveMaxFirst_eq_hsThenDs, resolveMaxFirst_eq_hsThenDs]
  unfold hsThenDs applyDouble applyPlusOne
  omega

theorem ds_hs_monotone_min {a b : Nat} (h : a ≤ b) :
    resolveMinFirst a ≤ resolveMinFirst b := by
  rw [resolveMinFirst_eq_dsThenHs, resolveMinFirst_eq_dsThenHs]
  unfold dsThenHs applyDouble applyPlusOne
  omega

theorem ds_hs_generalized_optimal (a k : Nat) (_h : 1 ≤ k) :
    (a * 2) + k ≤ (a + k) * 2 := by
  omega

theorem ds_hs_generalized_strict_gap (a k : Nat) (h : 0 < k) :
    (a * 2) + k < (a + k) * 2 := by
  omega

/-! ## 2. SaveProfileV1 Primary/Backup Checksum Recovery -/

/-- Minimal modeled save slot carrying payload, monotonic revision, and checksum. -/
structure SaveSlot where
  payload : Nat
  revision : Nat
  checksum : Nat
  deriving DecidableEq, Repr

/-- Checksum validity predicate parameterized by a pure checksum function. -/
def slotValid (chk : Nat → Nat → Nat) (s : SaveSlot) : Bool :=
  s.checksum == chk s.payload s.revision

/-- Atomic two-slot loader returning `(slot, repairedFromBackup)` on success. -/
def loadWithRecovery
    (chk : Nat → Nat → Nat)
    (primary backup : Option SaveSlot) : Option (SaveSlot × Bool) :=
  match primary with
  | some p =>
    if slotValid chk p then
      some (p, false)
    else
      match backup with
      | some b => if slotValid chk b then some (b, true) else none
      | none => none
  | none =>
    match backup with
    | some b => if slotValid chk b then some (b, true) else none
    | none => none

theorem recovery_returns_primary_when_valid
    (chk : Nat → Nat → Nat)
    (p : SaveSlot)
    (backup : Option SaveSlot)
    (hP : slotValid chk p = true) :
    loadWithRecovery chk (some p) backup = some (p, false) := by
  simp [loadWithRecovery, hP]

theorem recovery_falls_back_to_backup_when_primary_corrupt
    (chk : Nat → Nat → Nat)
    (p b : SaveSlot)
    (hP : slotValid chk p = false)
    (hB : slotValid chk b = true) :
    loadWithRecovery chk (some p) (some b) = some (b, true) := by
  simp [loadWithRecovery, hP, hB]

theorem recovery_fail_closed_both_invalid
    (chk : Nat → Nat → Nat)
    (p b : SaveSlot)
    (hP : slotValid chk p = false)
    (hB : slotValid chk b = false) :
    loadWithRecovery chk (some p) (some b) = none := by
  simp [loadWithRecovery, hP, hB]

theorem recovery_soundness
    (chk : Nat → Nat → Nat)
    (primary backup : Option SaveSlot)
    (s : SaveSlot)
    (repaired : Bool)
    (hLoad : loadWithRecovery chk primary backup = some (s, repaired)) :
    slotValid chk s = true ∧
      ((repaired = false ∧ primary = some s) ∨ (repaired = true ∧ backup = some s)) := by
  cases primary with
  | none =>
    cases backup with
    | none =>
      simp [loadWithRecovery] at hLoad
    | some b =>
      by_cases hB : slotValid chk b = true
      · simp [loadWithRecovery, hB] at hLoad
        rcases hLoad with ⟨rfl, rfl⟩
        exact ⟨hB, Or.inr ⟨rfl, rfl⟩⟩
      · have hBf : slotValid chk b = false := by
          cases h : slotValid chk b <;> simp_all
        simp [loadWithRecovery, hBf] at hLoad
  | some p =>
    by_cases hP : slotValid chk p = true
    · simp [loadWithRecovery, hP] at hLoad
      rcases hLoad with ⟨rfl, rfl⟩
      exact ⟨hP, Or.inl ⟨rfl, rfl⟩⟩
    · have hPf : slotValid chk p = false := by
        cases h : slotValid chk p <;> simp_all
      cases backup with
      | none =>
        simp [loadWithRecovery, hPf] at hLoad
      | some b =>
        by_cases hB : slotValid chk b = true
        · simp [loadWithRecovery, hPf, hB] at hLoad
          rcases hLoad with ⟨rfl, rfl⟩
          exact ⟨hB, Or.inr ⟨rfl, rfl⟩⟩
        · have hBf : slotValid chk b = false := by
            cases h : slotValid chk b <;> simp_all
          simp [loadWithRecovery, hPf, hBf] at hLoad

/-! ## 3. Four-Player Hidden-Info Redaction Non-Interference & Idempotence -/

/-- Canonical 4-player Commander seat identifier. -/
inductive Seat4 where
  | s0
  | s1
  | s2
  | s3
  deriving DecidableEq, Repr

/-- Viewer identity for fog-of-war projection. -/
inductive Viewer where
  | player (seat : Seat4)
  | spectator
  deriving DecidableEq, Repr

/-- Authoritative 4-player state with public life totals and hidden hand/library tokens. -/
structure GameState4 where
  publicLife : Seat4 → Nat
  handToken : Seat4 → Nat
  libraryToken : Seat4 → Nat

/-- Viewer-projected state with opponent hands and all libraries stripped. -/
structure RedactedView4 where
  viewer : Viewer
  publicLife : Seat4 → Nat
  visibleHand : Seat4 → Option Nat

/-- Apply 4-player fog-of-war redaction for `v`. -/
def redact4 (v : Viewer) (st : GameState4) : RedactedView4 :=
  {
    viewer := v
    publicLife := st.publicLife
    visibleHand := fun target =>
      match v with
      | Viewer.player s => if s == target then some (st.handToken target) else none
      | Viewer.spectator => none
  }

/-- Re-applying viewer authorization over an already-redacted view. -/
def reRedact4 (rv : RedactedView4) : RedactedView4 :=
  {
    viewer := rv.viewer
    publicLife := rv.publicLife
    visibleHand := fun target =>
      match rv.viewer with
      | Viewer.player s => if s == target then rv.visibleHand target else none
      | Viewer.spectator => none
  }

theorem redact4_no_cross_seat_leak
    (s t : Seat4)
    (st : GameState4)
    (hNe : s ≠ t) :
    (redact4 (Viewer.player s) st).visibleHand t = none := by
  simp only [redact4]
  have hBeq : (s == t) = false := by
    cases s <;> cases t <;> simp_all
  simp [hBeq]

theorem redact4_spectator_sees_no_hands
    (t : Seat4)
    (st : GameState4) :
    (redact4 Viewer.spectator st).visibleHand t = none := by
  simp [redact4]

theorem redact4_non_interference_player
    (s : Seat4)
    (st1 st2 : GameState4)
    (hLife : st1.publicLife = st2.publicLife)
    (hOwnHand : st1.handToken s = st2.handToken s) :
    redact4 (Viewer.player s) st1 = redact4 (Viewer.player s) st2 := by
  cases st1 with
  | mk l1 h1 lib1 =>
    cases st2 with
    | mk l2 h2 lib2 =>
      simp only at hLife hOwnHand
      subst hLife
      simp only [redact4]
      congr 1
      funext target
      by_cases hEq : s = target
      · subst hEq
        simp [hOwnHand]
      · have hBeq : (s == target) = false := by
          cases s <;> cases target <;> simp_all
        simp [hBeq]

theorem redact4_idempotent
    (v : Viewer)
    (st : GameState4) :
    reRedact4 (redact4 v st) = redact4 v st := by
  cases v with
  | spectator =>
    simp [reRedact4, redact4]
  | player s =>
    simp only [reRedact4, redact4]
    congr 1
    funext target
    by_cases hEq : s = target
    · subst hEq
      simp
    · have hBeq : (s == target) = false := by
        cases s <;> cases target <;> simp_all
      simp [hBeq]

end ElysianReplacementDag
