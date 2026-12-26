//! Verus deductive specification for G40 Formal Proof Ratchet IV:
//! 1. 8-player booster draft pack conservation, L-R-L pass bijection, and 360-card total.
//! 2. Matchmaking rating band monotonicity in wait time and pair symmetry.
//! 3. Ranked season reward claim idempotency and tier payout monotonicity.
//! 4. GPU XPBD cloth vertex immutability, cloth buffer bounds, and LSS hair segment bounds.

use vstd::prelude::*;

verus! {

/* ============================================================================
 * 1. Draft Pack Conservation & L-R-L Pass Bijection
 * ============================================================================ */

pub open spec fn draft_pod_seats() -> nat {
    8
}

pub open spec fn draft_total_cards() -> nat {
    8 * 3 * 15
}

pub open spec fn draft_pass_left(seat: nat) -> nat {
    (seat + 1) % draft_pod_seats()
}

pub open spec fn draft_pass_right(seat: nat) -> nat {
    (seat + 7) % draft_pod_seats()
}

pub open spec fn draft_pass_seat(pack_idx: nat, seat: nat) -> nat {
    if pack_idx % 2 == 0 {
        draft_pass_left(seat)
    } else {
        draft_pass_right(seat)
    }
}

pub open spec fn draft_unpass_seat(pack_idx: nat, seat: nat) -> nat {
    if pack_idx % 2 == 0 {
        draft_pass_right(seat)
    } else {
        draft_pass_left(seat)
    }
}

/// Picking a card moves it from pack to pool without creating or losing cards.
pub proof fn lemma_draft_pick_conserves_pod_cards(
    other_cards: nat,
    pool: nat,
    pack: nat,
)
    requires
        pack >= 1,
    ensures
        (pool + 1) + (pack - 1) == pool + pack,
        other_cards + (pool + 1) + (pack - 1) == other_cards + pool + pack,
{
}

/// L-R-L pack passing is a bijection on seats `0..7` for every pack index.
pub proof fn lemma_draft_lrl_pass_bijection(pack_idx: nat, seat: nat)
    requires
        seat < draft_pod_seats(),
    ensures
        draft_pass_seat(pack_idx, seat) < draft_pod_seats(),
        draft_unpass_seat(pack_idx, draft_pass_seat(pack_idx, seat)) == seat,
        draft_pass_seat(pack_idx, draft_unpass_seat(pack_idx, seat)) == seat,
        draft_pass_seat(0, seat) == draft_pass_left(seat),
        draft_pass_seat(1, seat) == draft_pass_right(seat),
        draft_pass_seat(2, seat) == draft_pass_left(seat),
{
}

/// Full 8-player × 3-pack × 15-card draft holds exactly 360 cards after a pick.
pub proof fn lemma_draft_full_pod_card_total(other_cards: nat, pool: nat, pack: nat)
    requires
        pack >= 1,
        other_cards + pool + pack == draft_total_cards(),
    ensures
        other_cards + (pool + 1) + (pack - 1) == 360,
{
}

/* ============================================================================
 * 2. Matchmaking Band Monotonicity & Symmetry
 * ============================================================================ */

pub open spec fn matchmaking_radius(
    base_radius: nat,
    step_per_tick: nat,
    wait_ticks: nat,
    max_radius: nat,
) -> nat {
    let grown = base_radius + step_per_tick * wait_ticks;
    if grown <= max_radius {
        grown
    } else {
        max_radius
    }
}

pub open spec fn abs_diff(a: nat, b: nat) -> nat {
    if a >= b { (a - b) as nat } else { (b - a) as nat }
}

pub open spec fn ratings_match(r_a: nat, r_b: nat, radius: nat) -> bool {
    abs_diff(r_a, r_b) <= radius
}

/// Matchmaking search radius stays in `[base_radius, max_radius]` and is
/// monotonically non-decreasing as wait time grows.
pub proof fn lemma_matchmaking_band_monotone_in_wait(
    base_radius: nat,
    step_per_tick: nat,
    t1: nat,
    t2: nat,
    max_radius: nat,
)
    requires
        base_radius <= max_radius,
        t1 <= t2,
    ensures
        base_radius <= matchmaking_radius(base_radius, step_per_tick, t1, max_radius),
        matchmaking_radius(base_radius, step_per_tick, t2, max_radius) <= max_radius,
        matchmaking_radius(base_radius, step_per_tick, t1, max_radius)
            <= matchmaking_radius(base_radius, step_per_tick, t2, max_radius),
{
    assert(step_per_tick * t1 <= step_per_tick * t2) by (nonlinear_arith)
        requires t1 <= t2;
}

/// Rating-band admissibility is symmetric and preserved when wait radius widens.
pub proof fn lemma_matchmaking_symmetric_pair_admissible(
    r_a: nat,
    r_b: nat,
    r1: nat,
    r2: nat,
)
    requires
        r1 <= r2,
    ensures
        ratings_match(r_a, r_b, r1) == ratings_match(r_b, r_a, r1),
        ratings_match(r_a, r_b, r1) ==> ratings_match(r_a, r_b, r2),
{
}

/* ============================================================================
 * 3. Ranked Season Reward Idempotency & Tier Monotonicity
 * ============================================================================ */

pub struct RewardLedgerSpec {
    pub balance: nat,
    pub claimed_seasons: Set<nat>,
}

pub open spec fn claim_season_reward(
    ledger: RewardLedgerSpec,
    season_id: nat,
    payout: nat,
) -> (RewardLedgerSpec, bool) {
    if ledger.claimed_seasons.contains(season_id) {
        (ledger, false)
    } else {
        (
            RewardLedgerSpec {
                balance: ledger.balance + payout,
                claimed_seasons: ledger.claimed_seasons.insert(season_id),
            },
            true,
        )
    }
}

/// Claiming a season reward once credits `payout`; claiming it a second time
/// is a strict no-op (exact idempotency).
pub proof fn lemma_ranked_reward_claim_idempotent(
    ledger: RewardLedgerSpec,
    season_id: nat,
    payout: nat,
)
    requires
        !ledger.claimed_seasons.contains(season_id),
    ensures
        claim_season_reward(ledger, season_id, payout).1 == true,
        claim_season_reward(ledger, season_id, payout).0.balance == ledger.balance + payout,
        claim_season_reward(
            claim_season_reward(ledger, season_id, payout).0,
            season_id,
            payout,
        ).1 == false,
        claim_season_reward(
            claim_season_reward(ledger, season_id, payout).0,
            season_id,
            payout,
        ).0 == claim_season_reward(ledger, season_id, payout).0,
{
}

pub open spec fn tier_reward_payout(tier: nat, base_payout: nat, per_tier_bonus: nat) -> nat {
    base_payout + tier * per_tier_bonus
}

/// Higher ranked tiers never receive a smaller seasonal payout.
pub proof fn lemma_ranked_reward_tier_monotonic(
    tier_low: nat,
    tier_high: nat,
    base_payout: nat,
    per_tier_bonus: nat,
)
    requires
        tier_low <= tier_high,
    ensures
        tier_reward_payout(tier_low, base_payout, per_tier_bonus)
            <= tier_reward_payout(tier_high, base_payout, per_tier_bonus),
{
    assert(tier_low * per_tier_bonus <= tier_high * per_tier_bonus) by (nonlinear_arith)
        requires tier_low <= tier_high;
}

/* ============================================================================
 * 4. GPU XPBD Cloth & LSS Hair Buffer Bounds and Invariants
 * ============================================================================ */

/// Any in-bounds vertex record `(idx < vertex_count)` fits strictly inside the
/// allocated flat cloth vertex buffer of `vertex_count * stride_bytes`.
pub proof fn lemma_cloth_buffer_offset_in_bounds(
    idx: nat,
    vertex_count: nat,
    stride_bytes: nat,
)
    requires
        idx < vertex_count,
    ensures
        idx * stride_bytes + stride_bytes <= vertex_count * stride_bytes,
{
    assert(idx * stride_bytes + stride_bytes == (idx + 1) * stride_bytes) by (nonlinear_arith);
    assert((idx + 1) * stride_bytes <= vertex_count * stride_bytes) by (nonlinear_arith)
        requires idx + 1 <= vertex_count;
}

pub open spec fn xpbd_apply_disp(pos: int, inv_mass: nat, disp: int) -> int {
    if inv_mass == 0 {
        pos
    } else {
        pos + disp
    }
}

/// Pinned cloth vertices (`inv_mass == 0`) remain strictly immutable.
pub proof fn lemma_cloth_pinned_vertex_immutable(pos: int, inv_mass: nat, disp: int)
    requires
        inv_mass == 0,
    ensures
        xpbd_apply_disp(pos, inv_mass, disp) == pos,
{
}

pub open spec fn clamp_seg_len(raw_len: nat, min_len: nat, max_len: nat) -> nat {
    if raw_len < min_len {
        min_len
    } else if raw_len > max_len {
        max_len
    } else {
        raw_len
    }
}

/// LSS hair segment indexing stays strictly inside `strand_count * segs_per_strand`
/// and clamped segment lengths stay strictly positive and within `[min_len, max_len]`.
pub proof fn lemma_hair_segment_buffer_bounds_and_non_degenerate(
    strand_idx: nat,
    strand_count: nat,
    seg_idx: nat,
    segs_per_strand: nat,
    raw_len: nat,
    min_len: nat,
    max_len: nat,
)
    requires
        strand_idx < strand_count,
        seg_idx < segs_per_strand,
        min_len > 0,
        min_len <= max_len,
    ensures
        strand_idx * segs_per_strand + seg_idx < strand_count * segs_per_strand,
        clamp_seg_len(raw_len, min_len, max_len) > 0,
        min_len <= clamp_seg_len(raw_len, min_len, max_len),
        clamp_seg_len(raw_len, min_len, max_len) <= max_len,
{
    assert(strand_idx * segs_per_strand + seg_idx < strand_idx * segs_per_strand + segs_per_strand);
    assert(strand_idx * segs_per_strand + segs_per_strand == (strand_idx + 1) * segs_per_strand)
        by (nonlinear_arith);
    assert((strand_idx + 1) * segs_per_strand <= strand_count * segs_per_strand)
        by (nonlinear_arith)
        requires strand_idx + 1 <= strand_count;
}

} // verus!
