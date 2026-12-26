/-
Self-contained Lean 4 core-library mechanization for G44 Formal Proof Ratchet V:
  1. Pod turn-clock non-negativity, antitonic ticking, increment cap, and timeout monotonicity.
  2. Replay keyframe seek bounds, idempotency, monotonicity, and version monotonicity.
  3. Spatial audio gain/attenuation clamp and symmetric peak-limiter safety.
  4. Chaos-sim mandatory loop-bound termination and commander damage lethal monotonicity.

Uses Lean 4 core Init only (zero external packages, zero unproven holes).
-/

namespace ElysianPodReplayCompiler

/-! ## 1. Pod Turn-Clock Non-Negativity & Timeout Monotonicity -/

/-- Remaining milliseconds on a player's pod chess clock after `elapsed` ms pass. -/
def tickClock (remaining elapsed : Nat) : Nat :=
  remaining - elapsed

/-- Apply a turn increment capped at `capMs`. -/
def addIncrement (remaining inc capMs : Nat) : Nat :=
  if remaining + inc ≤ capMs then remaining + inc else capMs

/-- True when a player's turn clock has reached zero. -/
def isTimedOut (remaining : Nat) : Bool :=
  remaining == 0

/-- Remaining pod turn-clock time is always non-negative. -/
theorem pod_clock_non_negative (remaining elapsed : Nat) :
    0 ≤ tickClock remaining elapsed := by
  exact Nat.zero_le _

/-- Ticking a pod turn clock never increases remaining time. -/
theorem pod_clock_tick_le_remaining (remaining elapsed : Nat) :
    tickClock remaining elapsed ≤ remaining := by
  unfold tickClock
  omega

/-- Larger elapsed intervals leave no more remaining time on the pod clock. -/
theorem pod_clock_tick_antitone (remaining e1 e2 : Nat) (hLe : e1 ≤ e2) :
    tickClock remaining e2 ≤ tickClock remaining e1 := by
  unfold tickClock
  omega

/-- Once a pod turn clock times out, any larger elapsed duration remains timed out. -/
theorem pod_clock_timeout_monotone
    (remaining e1 e2 : Nat)
    (hLe : e1 ≤ e2)
    (hOut : isTimedOut (tickClock remaining e1) = true) :
    isTimedOut (tickClock remaining e2) = true := by
  unfold isTimedOut tickClock at *
  have h1 : remaining - e1 = 0 := beq_iff_eq.mp hOut
  have h2 : remaining - e2 = 0 := by omega
  exact beq_iff_eq.mpr h2

/-- A timed-out clock remains at zero for any further elapsed time. -/
theorem pod_clock_timeout_absorbing (elapsed : Nat) :
    tickClock 0 elapsed = 0 := by
  unfold tickClock
  omega

/-- Applying an increment never exceeds the configured clock ceiling `capMs`. -/
theorem pod_clock_increment_bounded (remaining inc capMs : Nat) :
    addIncrement remaining inc capMs ≤ capMs := by
  unfold addIncrement
  split <;> omega

/-! ## 2. Replay Keyframe Seek Idempotency & Version Monotonicity -/

/-- Clamp a requested replay keyframe index into the valid range for an archive of size `count`. -/
def clampKeyframe (target count : Nat) : Nat :=
  if count = 0 then 0 else if target < count then target else count - 1

/-- Advance a replay archive or seek-state monotonic version counter. -/
def advanceVersion (ver : Nat) : Nat :=
  ver + 1

/-- Advance a version counter by `steps` transitions. -/
def advanceVersionN (ver steps : Nat) : Nat :=
  ver + steps

/-- Seeking into a non-empty replay archive always lands strictly below `count`. -/
theorem replay_seek_in_bounds (target count : Nat) (hPos : 0 < count) :
    clampKeyframe target count < count := by
  unfold clampKeyframe
  split
  · omega
  · split <;> omega

/-- Seeking into an empty replay archive always resolves to index `0`. -/
theorem replay_seek_empty_zero (target : Nat) :
    clampKeyframe target 0 = 0 := by
  unfold clampKeyframe
  simp

/-- Replay keyframe clamping is idempotent. -/
theorem replay_seek_idempotent (target count : Nat) :
    clampKeyframe (clampKeyframe target count) count = clampKeyframe target count := by
  unfold clampKeyframe
  by_cases hEmpty : count = 0
  · simp [hEmpty]
  · by_cases hIn : target < count
    · simp [hEmpty, hIn]
    · have hSub : count - 1 < count := by omega
      simp [hEmpty, hIn, hSub]

/-- Replay keyframe clamping is monotonically non-decreasing in the target index. -/
theorem replay_seek_monotone (t1 t2 count : Nat) (hLe : t1 ≤ t2) :
    clampKeyframe t1 count ≤ clampKeyframe t2 count := by
  unfold clampKeyframe
  repeat (first | split | omega)

/-- Each replay state transition strictly advances the version counter. -/
theorem replay_version_strictly_increasing (ver : Nat) :
    ver < advanceVersion ver := by
  unfold advanceVersion
  omega

/-- Multi-step replay version advancement is monotonically non-decreasing. -/
theorem replay_version_multi_step_monotone (ver steps : Nat) :
    ver ≤ advanceVersionN ver steps := by
  unfold advanceVersionN
  omega

/-! ## 3. Spatial Audio Gain/Attenuation Clamp & Peak-Limiter Safety -/

/-- Clamp a spatial audio gain/attenuation factor (basis points) into `[0, maxGain]`. -/
def clampGainBps (rawGain maxGain : Nat) : Nat :=
  if rawGain ≤ maxGain then rawGain else maxGain

/-- Symmetric hard peak limiter clamping signed PCM samples to `[-peakLimit, peakLimit]`. -/
def applyPeakLimiter (sample : Int) (peakLimit : Nat) : Int :=
  let hi : Int := (peakLimit : Int)
  let lo : Int := -hi
  if sample < lo then lo else if hi < sample then hi else sample

/-- Clamped spatial audio gain never exceeds `maxGain`. -/
theorem audio_gain_clamp_bounded (rawGain maxGain : Nat) :
    clampGainBps rawGain maxGain ≤ maxGain := by
  unfold clampGainBps
  split <;> omega

/-- Spatial audio gain clamping is idempotent. -/
theorem audio_gain_clamp_idempotent (rawGain maxGain : Nat) :
    clampGainBps (clampGainBps rawGain maxGain) maxGain = clampGainBps rawGain maxGain := by
  unfold clampGainBps
  by_cases h : rawGain ≤ maxGain
  · simp [h]
  · simp [h]

/-- Peak-limited spatial audio samples always remain within `[-peakLimit, peakLimit]`. -/
theorem audio_peak_limiter_safe (sample : Int) (peakLimit : Nat) :
    -(peakLimit : Int) ≤ applyPeakLimiter sample peakLimit ∧
      applyPeakLimiter sample peakLimit ≤ (peakLimit : Int) := by
  have hNonNeg : (0 : Int) ≤ (peakLimit : Int) := Int.natCast_nonneg peakLimit
  unfold applyPeakLimiter
  dsimp only
  split
  · omega
  · split <;> omega

/-- Applying the peak limiter twice produces the exact same sample as applying it once. -/
theorem audio_peak_limiter_idempotent (sample : Int) (peakLimit : Nat) :
    applyPeakLimiter (applyPeakLimiter sample peakLimit) peakLimit =
      applyPeakLimiter sample peakLimit := by
  have ⟨hLo, hHi⟩ := audio_peak_limiter_safe sample peakLimit
  generalize applyPeakLimiter sample peakLimit = y at hLo hHi ⊢
  unfold applyPeakLimiter
  dsimp only
  have hNotLt : ¬ y < -(peakLimit : Int) := by omega
  have hNotGt : ¬ (peakLimit : Int) < y := by omega
  simp [hNotLt, hNotGt]

/-! ## 4. Chaos-Sim Loop-Bound Termination & Commander Damage Lethal Monotonicity -/

/-- Mandatory loop-guard step returning `(nextIterations, drawDeclared)`. -/
def stepLoopGuard (iter cap : Nat) : Nat × Bool :=
  if iter < cap then (iter + 1, false) else (cap, true)

/-- Official Commander lethal combat-damage threshold (`21`). -/
def lethalCommanderDamage : Nat := 21

/-- True once a single commander has dealt at least `21` combat damage to a seat. -/
def isCommanderLethal (dmg : Nat) : Bool :=
  lethalCommanderDamage ≤ dmg

/-- Accumulate non-negative combat damage dealt by a commander. -/
def dealCommanderDamage (cur dealt : Nat) : Nat :=
  cur + dealt

/-- A chaos-sim loop guard never lets the iteration counter exceed `cap`. -/
theorem chaos_loop_guard_bounded (iter cap : Nat) :
    (stepLoopGuard iter cap).1 ≤ cap := by
  unfold stepLoopGuard
  split <;> omega

/-- Once the loop counter reaches `cap`, stepping trips the mandatory draw flag and stops. -/
theorem chaos_loop_guard_trips_at_cap (cap : Nat) :
    (stepLoopGuard cap cap).2 = true ∧ (stepLoopGuard cap cap).1 = cap := by
  unfold stepLoopGuard
  simp

/-- Commander combat damage accumulates monotonically. -/
theorem chaos_commander_damage_monotone (cur dealt : Nat) :
    cur ≤ dealCommanderDamage cur dealt := by
  unfold dealCommanderDamage
  omega

/-- Once commander combat damage is lethal (`≥ 21`), further damage remains lethal. -/
theorem chaos_commander_lethal_monotone
    (cur dealt : Nat)
    (hLethal : isCommanderLethal cur = true) :
    isCommanderLethal (dealCommanderDamage cur dealt) = true := by
  unfold isCommanderLethal dealCommanderDamage lethalCommanderDamage at *
  simp only [decide_eq_true_eq] at *
  omega

/-- Commander lethal threshold switches sharply from `20` (non-lethal) to `21` (lethal). -/
theorem chaos_commander_threshold_exact :
    isCommanderLethal 20 = false ∧ isCommanderLethal 21 = true := by
  decide

end ElysianPodReplayCompiler
