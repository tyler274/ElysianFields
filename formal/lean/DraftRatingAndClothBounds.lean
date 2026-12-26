/-
Self-contained Lean 4 core-library mechanization for G40 Formal Proof Ratchet IV:
  1. 8-player booster draft card conservation and L-R-L pass bijection.
  2. Integer Glicko-2 / Elo rating conservation, floor clamping, and band monotonicity.
  3. XPBD cloth pinned-vertex immutability and edge-length bound / idempotency.
  4. LSS hair segment non-degeneracy, bounds, and idempotency.

Uses Lean 4 core Init only (zero external packages, zero unproven holes).
-/

namespace ElysianDraftRatingCloth

/-! ## 1. 8-Player Booster Draft Card Conservation & L-R-L Pass Bijection -/

/-- Number of seats in a standard booster draft pod. -/
def draftPodSeats : Nat := 8

/-- Number of packs per player in a standard booster draft. -/
def draftPacksPerPlayer : Nat := 3

/-- Number of cards per booster pack in a standard booster draft. -/
def draftCardsPerPack : Nat := 15

/-- Total cards circulating in a standard 8-player booster draft pod (`360`). -/
def draftPodTotalCards : Nat := draftPodSeats * draftPacksPerPlayer * draftCardsPerPack

/-- Pass one seat to the left around the 8-seat pod (`(seat + 1) % 8`). -/
def passLeft (seat : Nat) : Nat := (seat + 1) % draftPodSeats

/-- Pass one seat to the right around the 8-seat pod (`(seat + 7) % 8`). -/
def passRight (seat : Nat) : Nat := (seat + 7) % draftPodSeats

/-- Pack pass direction: `true` = Left (packs 0, 2), `false` = Right (pack 1) for L-R-L. -/
def packPassLeft (packIdx : Nat) : Bool := packIdx % 2 == 0

/-- Forward pass target seat for pack `packIdx` under L-R-L passing. -/
def passSeat (packIdx seat : Nat) : Nat :=
  if packPassLeft packIdx then passLeft seat else passRight seat

/-- Inverse pass seat mapping for pack `packIdx` under L-R-L passing. -/
def unpassSeat (packIdx seat : Nat) : Nat :=
  if packPassLeft packIdx then passRight seat else passLeft seat

/-- Picking one card from a non-empty pack moves it into the player's drafted pool
    and strictly conserves `pool + pack`. -/
theorem draft_pack_pick_conserves_cards (pool pack : Nat) (hNonEmpty : 1 ≤ pack) :
    (pool + 1) + (pack - 1) = pool + pack := by
  omega

/-- A single pick step preserves the full 8-player, 3-pack, 15-card pod invariant (`360`). -/
theorem draft_full_pod_card_conservation
    (otherCards pool pack : Nat)
    (hNonEmpty : 1 ≤ pack)
    (hTotal : otherCards + pool + pack = draftPodTotalCards) :
    otherCards + (pool + 1) + (pack - 1) = 360 := by
  unfold draftPodTotalCards draftPodSeats draftPacksPerPlayer draftCardsPerPack at hTotal
  omega

/-- Passing left then right returns every seat `< 8` to its original seat. -/
theorem draft_pass_left_right_involution (seat : Nat) (hSeat : seat < draftPodSeats) :
    passRight (passLeft seat) = seat := by
  unfold passRight passLeft draftPodSeats at *
  omega

/-- Passing right then left returns every seat `< 8` to its original seat. -/
theorem draft_pass_right_left_involution (seat : Nat) (hSeat : seat < draftPodSeats) :
    passLeft (passRight seat) = seat := by
  unfold passLeft passRight draftPodSeats at *
  omega

/-- L-R-L passing defines an exact bijection on seats `0..7` for every pack index. -/
theorem draft_lrl_pass_bijective (packIdx seat : Nat) (hSeat : seat < draftPodSeats) :
    unpassSeat packIdx (passSeat packIdx seat) = seat ∧
      passSeat packIdx (unpassSeat packIdx seat) = seat := by
  unfold unpassSeat passSeat
  cases hDir : packPassLeft packIdx
  · simp [draft_pass_right_left_involution seat hSeat, draft_pass_left_right_involution seat hSeat]
  · simp [draft_pass_left_right_involution seat hSeat, draft_pass_right_left_involution seat hSeat]

/-- Standard 3-pack draft direction schedule follows Left, Right, Left. -/
theorem draft_lrl_direction_pattern :
    packPassLeft 0 = true ∧ packPassLeft 1 = false ∧ packPassLeft 2 = true := by
  decide

/-- Forward L-R-L pass target is always a valid seat index `< 8`. -/
theorem draft_pass_bounds (packIdx seat : Nat) :
    passSeat packIdx seat < draftPodSeats := by
  unfold passSeat passLeft passRight draftPodSeats
  cases packPassLeft packIdx <;> simp <;> omega

/-! ## 2. Integer Glicko-2 / Elo Rating Conservation & Floor Clamping -/

/-- Clamp a rating upward to at least `floor`. -/
def floorClamp (floor x : Nat) : Nat :=
  if x < floor then floor else x

/-- Clamp a rating into the closed interval `[lo, hi]`. -/
def bandClamp (lo hi x : Nat) : Nat :=
  if x < lo then lo else if hi < x then hi else x

/-- Exact zero-sum integer Elo/Glicko-2 transfer conserves total rating points
    whenever the loser can absorb `delta`. -/
theorem elo_zero_sum_conserves_total (rWinner rLoser delta : Nat) (hCover : delta ≤ rLoser) :
    (rWinner + delta) + (rLoser - delta) = rWinner + rLoser := by
  omega

/-- Floor clamping always yields a rating at or above `floor`. -/
theorem elo_floor_clamp_lower_bound (floor x : Nat) :
    floor ≤ floorClamp floor x := by
  unfold floorClamp
  split <;> omega

/-- Floor clamping is idempotent. -/
theorem elo_floor_clamp_idempotent (floor x : Nat) :
    floorClamp floor (floorClamp floor x) = floorClamp floor x := by
  unfold floorClamp
  by_cases h : x < floor
  · simp [h]
  · simp [h]

/-- Band clamping always places a rating within `[lo, hi]` whenever `lo ≤ hi`. -/
theorem elo_band_clamp_bounds (lo hi x : Nat) (hOrder : lo ≤ hi) :
    lo ≤ bandClamp lo hi x ∧ bandClamp lo hi x ≤ hi := by
  unfold bandClamp
  split
  · exact ⟨Nat.le_refl lo, hOrder⟩
  · split <;> omega

/-- Band clamping is monotonically non-decreasing in the input rating. -/
theorem elo_band_clamp_monotone (lo hi x y : Nat) (hOrder : lo ≤ hi) (hLe : x ≤ y) :
    bandClamp lo hi x ≤ bandClamp lo hi y := by
  unfold bandClamp
  repeat (first | split | omega)

/-! ## 3. XPBD Cloth Pin Immutability & Length Bound -/

/-- Integer-scaled XPBD position update: zero inverse mass (`invMass = 0`) leaves
    a pinned vertex strictly immutable. -/
def xpbdUpdatePos (pos : Int) (invMass : Nat) (delta : Int) : Int :=
  if invMass = 0 then pos else pos + delta

/-- Clamp an XPBD edge length to its maximum stretch ceiling `maxLen`. -/
def xpbdClampEdgeLength (edgeLen maxLen : Nat) : Nat :=
  if edgeLen ≤ maxLen then edgeLen else maxLen

/-- A pinned cloth vertex (`invMass = 0`) never moves under any displacement. -/
theorem xpbd_pinned_vertex_immutable (pos delta : Int) :
    xpbdUpdatePos pos 0 delta = pos := by
  unfold xpbdUpdatePos
  simp

/-- Clamped XPBD edge length never exceeds `maxLen`. -/
theorem xpbd_edge_length_bounded (edgeLen maxLen : Nat) :
    xpbdClampEdgeLength edgeLen maxLen ≤ maxLen := by
  unfold xpbdClampEdgeLength
  split <;> omega

/-- XPBD edge-length clamping is idempotent. -/
theorem xpbd_edge_length_clamp_idempotent (edgeLen maxLen : Nat) :
    xpbdClampEdgeLength (xpbdClampEdgeLength edgeLen maxLen) maxLen =
      xpbdClampEdgeLength edgeLen maxLen := by
  unfold xpbdClampEdgeLength
  by_cases h : edgeLen ≤ maxLen
  · simp [h]
  · simp [h]

/-! ## 4. LSS Hair Segment Non-Degeneracy -/

/-- Clamp a Linear Swept Sphere (LSS) hair segment length into `[minLen, maxLen]`. -/
def lssClampSegmentLen (rawLen minLen maxLen : Nat) : Nat :=
  bandClamp minLen maxLen rawLen

/-- Clamped LSS hair segment length is strictly positive (non-degenerate) and
    lies inside `[minLen, maxLen]` whenever `0 < minLen ≤ maxLen`. -/
theorem lss_hair_segment_non_degenerate
    (rawLen minLen maxLen : Nat)
    (hPos : 0 < minLen)
    (hOrder : minLen ≤ maxLen) :
    0 < lssClampSegmentLen rawLen minLen maxLen ∧
      minLen ≤ lssClampSegmentLen rawLen minLen maxLen ∧
      lssClampSegmentLen rawLen minLen maxLen ≤ maxLen := by
  have hb := elo_band_clamp_bounds minLen maxLen rawLen hOrder
  unfold lssClampSegmentLen
  omega

/-- Clamping an LSS hair segment length twice equals clamping it once. -/
theorem lss_hair_segment_idempotent
    (rawLen minLen maxLen : Nat)
    (hOrder : minLen ≤ maxLen) :
    lssClampSegmentLen (lssClampSegmentLen rawLen minLen maxLen) minLen maxLen =
      lssClampSegmentLen rawLen minLen maxLen := by
  unfold lssClampSegmentLen bandClamp
  by_cases h1 : rawLen < minLen
  · have h2 : ¬ maxLen < minLen := by omega
    simp [h1, h2]
  · by_cases h2 : maxLen < rawLen
    · have h3 : ¬ maxLen < minLen := by omega
      simp [h1, h2, h3]
    · simp [h1, h2]

end ElysianDraftRatingCloth
