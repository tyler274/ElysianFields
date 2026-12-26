//! Verus deductive specification for G50 Formal Proof Ratchet VI:
//! 1. CR 727 recursive subgame stack depth bound and rounded-up life-halving return.
//! 2. CR 613.8 timestamp tiebreak total order and deterministic dependency cycle break.
//! 3. Currency Wars gold conservation across buy/sell/interest/escrow and star-merge rank conservation.
//! 4. Trashy Raccoon 1v3 betrayal loot heist conservation and per-seat redaction non-interference.
//! 5. Holo-summon hitbox floor/ceiling bounds and `<= 600 ms` combo-storm compression.

use vstd::prelude::*;

verus! {

/* ============================================================================
 * 1. CR 727 Subgame Stack Depth & Rounded-Up Life-Halving
 * ============================================================================ */

pub open spec fn enter_subgame_depth(depth: nat, max_depth: nat) -> nat {
    if depth < max_depth {
        depth + 1
    } else {
        depth
    }
}

pub open spec fn unwind_subgame_depth(depth: nat) -> nat {
    if depth > 0 {
        (depth - 1) as nat
    } else {
        0
    }
}

/// Entering or unwinding a CR 727 subgame never exceeds `max_depth` (`<= 4`)
/// and unwinding at depth `0` remains cleanly at `0`.
pub proof fn lemma_subgame_stack_depth_bounded(depth: nat, max_depth: nat)
    requires
        max_depth <= 4,
        depth <= max_depth,
    ensures
        enter_subgame_depth(depth, max_depth) <= max_depth,
        enter_subgame_depth(depth, max_depth) <= 4,
        unwind_subgame_depth(depth) <= depth,
        unwind_subgame_depth(0) == 0,
        depth < max_depth ==> unwind_subgame_depth(enter_subgame_depth(depth, max_depth)) == depth,
{
}

pub open spec fn life_loss_rounded_up(life: int) -> int {
    if life <= 0 {
        0
    } else {
        (life + 1) / 2
    }
}

/// CR 727.4 rounded-up life-halving conserves `loss + remaining == life`, keeps
/// positive life non-negative on return, and drives life `1` down to `0`.
pub proof fn lemma_subgame_unwind_life_halving_bounds(life: int)
    ensures
        life_loss_rounded_up(life) + (life - life_loss_rounded_up(life)) == life,
        life <= 0 ==> life_loss_rounded_up(life) == 0,
        life > 0 ==> life_loss_rounded_up(life) >= 1,
        life > 0 ==> life - life_loss_rounded_up(life) >= 0,
        life > 0 ==> 2 * life_loss_rounded_up(life) >= life,
        life > 0 ==> 2 * life_loss_rounded_up(life) <= life + 1,
        life == 1 ==> life - life_loss_rounded_up(life) == 0,
{
}

/* ============================================================================
 * 2. CR 613.8 Timestamp Tiebreak & Dependency Cycle Break
 * ============================================================================ */

pub struct LayerEffectKey {
    pub layer: nat,
    pub timestamp: nat,
    pub object_id: nat,
}

pub open spec fn effect_precedes(a: LayerEffectKey, b: LayerEffectKey) -> bool {
    if a.layer != b.layer {
        a.layer < b.layer
    } else if a.timestamp != b.timestamp {
        a.timestamp < b.timestamp
    } else {
        a.object_id < b.object_id
    }
}

/// CR 613.8 lexicographic ordering on `(layer, timestamp, object_id)` is
/// irreflexive, asymmetric, transitive, and trichotomous.
pub proof fn lemma_cr613_timestamp_tiebreak_total_and_antisym(
    a: LayerEffectKey,
    b: LayerEffectKey,
    c: LayerEffectKey,
)
    ensures
        !effect_precedes(a, a),
        effect_precedes(a, b) ==> !effect_precedes(b, a),
        (effect_precedes(a, b) && effect_precedes(b, c)) ==> effect_precedes(a, c),
        a == b || effect_precedes(a, b) || effect_precedes(b, a),
{
}

pub open spec fn resolve_cycle_winner(a: LayerEffectKey, b: LayerEffectKey, has_cycle: bool, a_depends_on_b: bool) -> bool {
    if has_cycle {
        effect_precedes(a, b)
    } else if a_depends_on_b {
        false
    } else {
        effect_precedes(a, b)
    }
}

/// When CR 613.8a detects a dependency cycle, tiebreak falls back deterministically
/// to timestamp order and never orders an effect before itself.
pub proof fn lemma_cr613_dependency_cycle_break_deterministic(
    a: LayerEffectKey,
    b: LayerEffectKey,
    a_depends_on_b: bool,
)
    ensures
        resolve_cycle_winner(a, b, true, a_depends_on_b) == effect_precedes(a, b),
        !resolve_cycle_winner(a, a, true, true),
        effect_precedes(a, b) ==> !resolve_cycle_winner(b, a, true, a_depends_on_b),
{
}

/* ============================================================================
 * 3. Currency Wars Ledger Conservation & Star-Merge Rank Conservation
 * ============================================================================ */

/// Buying and selling units strictly conserves combined wallet + shop bank gold.
pub proof fn lemma_currency_wars_buy_sell_conserves_gold(
    wallet: nat,
    bank: nat,
    cost: nat,
    refund: nat,
)
    requires
        wallet >= cost,
        bank + cost >= refund,
    ensures
        ((wallet - cost) as nat) + (bank + cost) == wallet + bank,
        (((wallet - cost) as nat) + refund) + (((bank + cost) - refund) as nat) == wallet + bank,
{
}

/// Capped interest payouts and auction escrow settlement strictly conserve total gold.
pub proof fn lemma_currency_wars_interest_and_escrow_conserves_gold(
    wallet: nat,
    bank: nat,
    escrow: nat,
    cap: nat,
    bid: nat,
)
    requires
        wallet >= bid,
    ensures
        ({
            let raw = wallet / 10;
            let capped = if raw <= cap { raw } else { cap };
            let payout = if capped <= bank { capped } else { bank };
            payout <= cap && (wallet + payout) + ((bank - payout) as nat) == wallet + bank
        }),
        ((wallet - bid) as nat) + (escrow + bid) + bank == wallet + escrow + bank,
        wallet + (bank + escrow) == wallet + escrow + bank,
{
}

pub open spec fn weighted_unit_power(t1: nat, t2: nat, t3: nat) -> nat {
    t1 + 3 * t2 + 9 * t3
}

/// Merging 3 lower-tier units into 1 higher-tier unit strictly conserves
/// weighted star power `t1 + 3*t2 + 9*t3`.
pub proof fn lemma_star_merge_conserves_weighted_rank(t1: nat, t2: nat, t3: nat)
    ensures
        t1 >= 3 ==> weighted_unit_power((t1 - 3) as nat, t2 + 1, t3) == weighted_unit_power(t1, t2, t3),
        t2 >= 3 ==> weighted_unit_power(t1, (t2 - 3) as nat, t3 + 1) == weighted_unit_power(t1, t2, t3),
{
}

/* ============================================================================
 * 4. Trashy Raccoon Betrayal Loot Conservation & Redaction Non-Interference
 * ============================================================================ */

pub open spec fn clamp_heist_pct_spec(raw: nat) -> nat {
    if raw < 35 {
        35
    } else if raw > 60 {
        60
    } else {
        raw
    }
}

/// Vault heist payout stays bounded within `35..=60%` and strictly conserves
/// total gold across the vault, betrayer, and remaining party seats.
pub proof fn lemma_betrayal_loot_heist_conserves_total(
    vault: nat,
    betrayer_gold: nat,
    others_gold: nat,
    raw_pct: nat,
)
    ensures
        ({
            let pct = clamp_heist_pct_spec(raw_pct);
            let stolen = (vault * pct) / 100;
            pct >= 35
                && pct <= 60
                && stolen <= vault
                && ((vault - stolen) as nat) + (betrayer_gold + stolen) + others_gold
                    == vault + betrayer_gold + others_gold
        }),
{
    let pct = clamp_heist_pct_spec(raw_pct);
    assert(pct >= 35 && pct <= 60);
    assert(vault * pct <= vault * 100) by (nonlinear_arith)
        requires pct <= 100;
    assert((vault * pct) / 100 <= vault) by (nonlinear_arith)
        requires vault * pct <= vault * 100;
}

pub struct BetrayalSecretState {
    pub public_vault: nat,
    pub triggered: bool,
    pub secret_betrayer: nat,
    pub secret_heist_pct: nat,
    pub seat_tokens: (nat, nat, nat, nat),
}

pub struct BetrayalPublicView {
    pub public_vault: nat,
    pub triggered: bool,
    pub revealed_betrayer: Option<nat>,
    pub own_token: Option<nat>,
}

pub open spec fn project_betrayal_view(
    state: BetrayalSecretState,
    viewer: Option<nat>,
) -> BetrayalPublicView {
    let revealed = if state.triggered { Some(state.secret_betrayer) } else { None };
    let own_token = match viewer {
        Some(seat) => {
            if seat == 0 {
                Some(state.seat_tokens.0)
            } else if seat == 1 {
                Some(state.seat_tokens.1)
            } else if seat == 2 {
                Some(state.seat_tokens.2)
            } else if seat == 3 {
                Some(state.seat_tokens.3)
            } else {
                None
            }
        }
        None => None,
    };
    BetrayalPublicView {
        public_vault: state.public_vault,
        triggered: state.triggered,
        revealed_betrayer: revealed,
        own_token,
    }
}

/// Before the Heel-Turn reveal, spectators and loyal players cannot distinguish
/// changes to the hidden betrayer seat, heist percentage, or other seats' tokens.
pub proof fn lemma_betrayal_redaction_non_interference(
    s1: BetrayalSecretState,
    s2: BetrayalSecretState,
    seat: nat,
)
    requires
        !s1.triggered,
        !s2.triggered,
        s1.public_vault == s2.public_vault,
        seat < 4,
        seat == 0 ==> s1.seat_tokens.0 == s2.seat_tokens.0,
        seat == 1 ==> s1.seat_tokens.1 == s2.seat_tokens.1,
        seat == 2 ==> s1.seat_tokens.2 == s2.seat_tokens.2,
        seat == 3 ==> s1.seat_tokens.3 == s2.seat_tokens.3,
    ensures
        project_betrayal_view(s1, None) == project_betrayal_view(s2, None),
        project_betrayal_view(s1, None).revealed_betrayer.is_none(),
        project_betrayal_view(s1, Some(seat)) == project_betrayal_view(s2, Some(seat)),
        project_betrayal_view(s1, Some(seat)).revealed_betrayer.is_none(),
{
}

/* ============================================================================
 * 5. Holo-Summon Hitbox Floor & Combo-Storm Compression Bounds
 * ============================================================================ */

pub open spec fn clamp_hitbox_mm(raw_mm: nat) -> nat {
    if raw_mm < 250 {
        250
    } else if raw_mm > 4000 {
        4000
    } else {
        raw_mm
    }
}

pub open spec fn compress_summon_ms(base_ms: nat, combo_depth: nat, skip: bool) -> nat {
    if skip {
        let fast = base_ms / 4;
        if fast <= 600 { fast } else { 600 }
    } else if combo_depth >= 2 {
        let scaled = base_ms / combo_depth;
        if scaled <= 600 { scaled } else { 600 }
    } else {
        base_ms
    }
}

/// Holo-summon hitbox clamping guarantees `[250, 4000]` mm bounds, idempotency,
/// and monotonicity; combo-storm / skip compression caps duration at `<= 600 ms`.
pub proof fn lemma_holo_hitbox_and_combo_storm_bounded(
    raw_a: nat,
    raw_b: nat,
    base_ms: nat,
    combo_depth: nat,
    skip: bool,
)
    requires
        raw_a <= raw_b,
    ensures
        clamp_hitbox_mm(raw_a) >= 250,
        clamp_hitbox_mm(raw_a) <= 4000,
        clamp_hitbox_mm(clamp_hitbox_mm(raw_a)) == clamp_hitbox_mm(raw_a),
        clamp_hitbox_mm(raw_a) <= clamp_hitbox_mm(raw_b),
        (skip || combo_depth >= 2) ==> compress_summon_ms(base_ms, combo_depth, skip) <= 600,
        compress_summon_ms(base_ms, combo_depth, skip) <= base_ms,
{
    if !skip && combo_depth >= 2 {
        assert(base_ms / combo_depth <= base_ms) by (nonlinear_arith)
            requires combo_depth >= 2;
    }
}

} // verus!
