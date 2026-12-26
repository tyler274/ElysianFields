/-
Self-contained Lean 4 core-library mechanization for G50 Formal Proof Ratchet VI:
  1. CR 727 subgame recursion depth and rounded-up life-halving arithmetic.
  2. CR 613.8 layer timestamp tiebreak strict total order.
  3. Equation synergy threshold monotonicity.
  4. Currency Wars ledger conservation, star-merge weight conservation, and betrayal loot conservation.
  5. Holo-summon hitbox floor/ceiling bounds and `<= 600 ms` combo-storm frame budget.

Uses Lean 4 core Init only (zero external packages, zero unproven holes).
-/

namespace ElysianSubgameBetrayalHolo

/-! ## 1. Subgame Depth & CR 727.4 Life-Halving Arithmetic -/

/-- Enter a CR 727 subgame frame capped at `maxDepth`. -/
def enterSubgame (depth maxDepth : Nat) : Nat :=
  if depth < maxDepth then depth + 1 else depth

/-- Rounded-up life loss on losing a CR 727 subgame (`ceil(life / 2)` for `life > 0`). -/
def lifeLossRoundedUp (life : Nat) : Nat :=
  (life + 1) / 2

/-- Remaining life after CR 727.4 rounded-up life-halving. -/
def halveLifeRoundedUp (life : Nat) : Nat :=
  life - lifeLossRoundedUp life

/-- Entering a subgame never exceeds `maxDepth`. -/
theorem subgame_depth_bounded (depth maxDepth : Nat) (hLe : depth ≤ maxDepth) :
    enterSubgame depth maxDepth ≤ maxDepth := by
  unfold enterSubgame
  split <;> omega

/-- CR 727.4 rounded-up life loss and remaining life sum exactly to starting life. -/
theorem subgame_life_loss_plus_remaining (life : Nat) :
    lifeLossRoundedUp life + halveLifeRoundedUp life = life := by
  unfold halveLifeRoundedUp lifeLossRoundedUp
  omega

/-- Rounded-up life loss satisfies `life ≤ 2 * loss ≤ life + 1`. -/
theorem subgame_life_loss_rounded_up_bounds (life : Nat) :
    life ≤ 2 * lifeLossRoundedUp life ∧ 2 * lifeLossRoundedUp life ≤ life + 1 := by
  unfold lifeLossRoundedUp
  omega

/-- Losing a subgame at `1` life reduces remaining life cleanly to `0`. -/
theorem subgame_life_one_drops_to_zero :
    halveLifeRoundedUp 1 = 0 := by
  decide

/-! ## 2. CR 613.8 Layer Cycle-Break Strict Total Order -/

/-- Canonical CR 613.8 comparison key `(layer, timestamp, objectId)`. -/
structure EffectKey where
  layer : Nat
  timestamp : Nat
  objectId : Nat
  deriving DecidableEq

/-- Lexicographic CR 613.8 precedence order used for timestamp and cycle-break sorting. -/
def effectLt (a b : EffectKey) : Prop :=
  a.layer < b.layer ∨
    (a.layer = b.layer ∧ a.timestamp < b.timestamp) ∨
    (a.layer = b.layer ∧ a.timestamp = b.timestamp ∧ a.objectId < b.objectId)

/-- CR 613.8 tiebreak order is irreflexive. -/
theorem layer_tiebreak_irreflexive (a : EffectKey) : ¬ effectLt a a := by
  unfold effectLt
  omega

/-- CR 613.8 tiebreak order is asymmetric. -/
theorem layer_tiebreak_asymmetric (a b : EffectKey) (h : effectLt a b) :
    ¬ effectLt b a := by
  unfold effectLt at *
  omega

/-- CR 613.8 tiebreak order is transitive. -/
theorem layer_tiebreak_transitive (a b c : EffectKey)
    (hab : effectLt a b) (hbc : effectLt b c) : effectLt a c := by
  unfold effectLt at *
  omega

/-- CR 613.8 tiebreak order is total across distinct effect keys. -/
theorem layer_tiebreak_total (a b : EffectKey) :
    a = b ∨ effectLt a b ∨ effectLt b a := by
  cases a with
  | mk la ta oa =>
    cases b with
    | mk lb tb ob =>
      unfold effectLt
      by_cases hl : la = lb
      · subst hl
        by_cases ht : ta = tb
        · subst ht
          by_cases ho : oa = ob
          · subst ho
            exact Or.inl rfl
          · by_cases hlt : oa < ob
            · exact Or.inr (Or.inl (Or.inr (Or.inr ⟨rfl, rfl, hlt⟩)))
            · have hgt : ob < oa := by omega
              exact Or.inr (Or.inr (Or.inr (Or.inr ⟨rfl, rfl, hgt⟩)))
        · by_cases hlt : ta < tb
          · exact Or.inr (Or.inl (Or.inr (Or.inl ⟨rfl, hlt⟩)))
          · have hgt : tb < ta := by omega
            exact Or.inr (Or.inr (Or.inr (Or.inl ⟨rfl, hgt⟩)))
      · by_cases hlt : la < lb
        · exact Or.inr (Or.inl (Or.inl hlt))
        · have hgt : lb < la := by omega
          exact Or.inr (Or.inr (Or.inl hgt))

/-! ## 3. Equation Synergy Threshold Monotonicity -/

/-- Whether an Equation synergy is active given `count` matching traits and `threshold`. -/
def isEquationActive (count threshold : Nat) : Bool :=
  threshold ≤ count

/-- Raising trait count never deactivates an already-active Equation synergy. -/
theorem equation_threshold_monotone (c1 c2 threshold : Nat)
    (hLe : c1 ≤ c2) (hActive : isEquationActive c1 threshold = true) :
    isEquationActive c2 threshold = true := by
  unfold isEquationActive at *
  simp only [decide_eq_true_eq] at *
  omega

/-- Meeting the exact threshold activates the Equation synergy. -/
theorem equation_exact_threshold_active (threshold : Nat) :
    isEquationActive threshold threshold = true := by
  unfold isEquationActive
  simp only [decide_eq_true_eq]
  omega

/-- Being strictly below the threshold leaves the Equation synergy inactive. -/
theorem equation_below_threshold_inactive (count threshold : Nat) (hLt : count < threshold) :
    isEquationActive count threshold = false := by
  unfold isEquationActive
  simp only [decide_eq_false_iff_not]
  omega

/-! ## 4. Currency Wars Ledger, Star-Merge & Betrayal Loot Conservation -/

/-- Buying then refunding a unit at the same price conserves `wallet + bank`. -/
theorem cw_buy_sell_roundtrip_conserves_gold (wallet bank cost : Nat) (hCanBuy : cost ≤ wallet) :
    ((wallet - cost) + cost) + ((bank + cost) - cost) = wallet + bank := by
  omega

/-- Interest payout capped at `cap` never exceeds `cap`. -/
def cappedInterest (wallet cap : Nat) : Nat :=
  let raw := wallet / 10
  if raw ≤ cap then raw else cap

/-- Capped round interest is always bounded above by `cap`. -/
theorem cw_interest_bounded_by_cap (wallet cap : Nat) :
    cappedInterest wallet cap ≤ cap := by
  unfold cappedInterest
  dsimp only
  split <;> omega

/-- Weighted unit power across Tier-1, Tier-2, and Tier-3 ranks. -/
def starWeight (t1 t2 t3 : Nat) : Nat :=
  t1 + 3 * t2 + 9 * t3

/-- Merging three Tier-1 units into one Tier-2 unit strictly conserves weighted star power. -/
theorem star_merge_conserves_unit_weight (t1 t2 t3 : Nat) (hEnough : 3 ≤ t1) :
    starWeight (t1 - 3) (t2 + 1) t3 = starWeight t1 t2 t3 := by
  unfold starWeight
  omega

/-- Moving `stolen ≤ vault` from the shared raid vault to the betrayer conserves total gold. -/
theorem betrayal_heist_conserves_total_gold (vault betrayer others stolen : Nat)
    (hBound : stolen ≤ vault) :
    (vault - stolen) + (betrayer + stolen) + others = vault + betrayer + others := by
  omega

/-! ## 5. Holo-Summon Hitbox Floor & Combo-Storm Frame Budget -/

/-- Clamp a holo-summon hitbox radius (mm) into `[250, 4000]`. -/
def clampHitboxMm (raw : Nat) : Nat :=
  if raw < 250 then 250 else if 4000 < raw then 4000 else raw

/-- Clamped holo-summon hitbox radius always stays within `[250, 4000]` mm. -/
theorem holo_hitbox_clamp_bounds (raw : Nat) :
    250 ≤ clampHitboxMm raw ∧ clampHitboxMm raw ≤ 4000 := by
  unfold clampHitboxMm
  split
  · omega
  · split <;> omega

/-- Hitbox clamping is idempotent. -/
theorem holo_hitbox_clamp_idempotent (raw : Nat) :
    clampHitboxMm (clampHitboxMm raw) = clampHitboxMm raw := by
  have ⟨hLo, hHi⟩ := holo_hitbox_clamp_bounds raw
  generalize clampHitboxMm raw = y at hLo hHi ⊢
  unfold clampHitboxMm
  have hNotLt : ¬ y < 250 := by omega
  have hNotGt : ¬ 4000 < y := by omega
  simp [hNotLt, hNotGt]

/-- Compress summon presentation duration during combo storms or skips (`≤ 600 ms`). -/
def compressSummonMs (baseMs comboDepth : Nat) (skip : Bool) : Nat :=
  if skip then
    let fast := baseMs / 4
    if fast ≤ 600 then fast else 600
  else if 2 ≤ comboDepth then
    let scaled := baseMs / comboDepth
    if scaled ≤ 600 then scaled else 600
  else
    baseMs

/-- Any skip request or combo storm (`comboDepth ≥ 2`) compresses summon duration to `≤ 600 ms`. -/
theorem combo_storm_duration_le_600ms (baseMs comboDepth : Nat) (skip : Bool)
    (hTrig : skip = true ∨ 2 ≤ comboDepth) :
    compressSummonMs baseMs comboDepth skip ≤ 600 := by
  unfold compressSummonMs
  cases skip
  · have hGe : 2 ≤ comboDepth := by
      cases hTrig with
      | inl h => contradiction
      | inr h => exact h
    simp only [Bool.false_eq_true, ↓reduceIte, hGe]
    split <;> omega
  · simp only [↓reduceIte]
    split <;> omega

end ElysianSubgameBetrayalHolo
