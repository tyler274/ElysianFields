//! Verus deductive specification for G44 Formal Proof Ratchet V:
//! 1. Hidden-info spectator and player redaction non-interference & broadcast delay.
//! 2. Reconnect-window monotonic expiration and in-window seat preservation.
//! 3. Replay archive seek bounds, monotonicity, idempotency, and version monotonicity.
//! 4. Spatial audio bus gain clamp and symmetric peak-limiter safety.
//! 5. Chaos-sim card conservation across zone transfers, loop cap, and commander lethality.

use vstd::prelude::*;

verus! {

/* ============================================================================
 * 1. Hidden-Info Spectator Redaction & Broadcast Delay
 * ============================================================================ */

pub struct FourSeatPodState {
    pub life: (int, int, int, int),
    pub hand_counts: (nat, nat, nat, nat),
    pub hands: (nat, nat, nat, nat),
    pub libraries: (nat, nat, nat, nat),
    pub face_down_exile: (nat, nat, nat, nat),
}

pub struct RedactedPodView {
    pub life: (int, int, int, int),
    pub hand_counts: (nat, nat, nat, nat),
    pub own_hand: Option<nat>,
}

pub open spec fn project_pod_view(state: FourSeatPodState, viewer: Option<nat>) -> RedactedPodView {
    let own_hand = match viewer {
        Some(seat) => {
            if seat == 0 {
                Some(state.hands.0)
            } else if seat == 1 {
                Some(state.hands.1)
            } else if seat == 2 {
                Some(state.hands.2)
            } else if seat == 3 {
                Some(state.hands.3)
            } else {
                None
            }
        }
        None => None,
    };
    RedactedPodView {
        life: state.life,
        hand_counts: state.hand_counts,
        own_hand,
    }
}

/// Non-interference for spectators: modifying any seat's private hand, library,
/// or face-down exile leaves the spectator projection completely unchanged.
pub proof fn lemma_spectator_view_non_interference(
    s1: FourSeatPodState,
    s2: FourSeatPodState,
)
    requires
        s1.life == s2.life,
        s1.hand_counts == s2.hand_counts,
    ensures
        project_pod_view(s1, None) == project_pod_view(s2, None),
        project_pod_view(s1, None).own_hand.is_none(),
{
}

/// Non-interference for seated players: modifying opponents' private hands or any
/// seat's library/face-down exile does not alter the viewer's redacted projection.
pub proof fn lemma_player_view_isolates_opponents_and_library(
    s1: FourSeatPodState,
    s2: FourSeatPodState,
    seat: nat,
)
    requires
        seat < 4,
        s1.life == s2.life,
        s1.hand_counts == s2.hand_counts,
        seat == 0 ==> s1.hands.0 == s2.hands.0,
        seat == 1 ==> s1.hands.1 == s2.hands.1,
        seat == 2 ==> s1.hands.2 == s2.hands.2,
        seat == 3 ==> s1.hands.3 == s2.hands.3,
    ensures
        project_pod_view(s1, Some(seat)) == project_pod_view(s2, Some(seat)),
{
}

pub open spec fn spectator_can_observe(tick: nat, current_tick: nat, delay_ticks: nat) -> bool {
    tick + delay_ticks <= current_tick
}

/// Broadcast delay blocks unrevealed ticks and is monotonically preserved as time advances.
pub proof fn lemma_spectator_delay_blocks_unrevealed_ticks(
    tick: nat,
    t1: nat,
    t2: nat,
    delay_ticks: nat,
)
    requires
        t1 <= t2,
    ensures
        spectator_can_observe(tick, t1, delay_ticks) ==> spectator_can_observe(tick, t2, delay_ticks),
        tick + delay_ticks > t1 ==> !spectator_can_observe(tick, t1, delay_ticks),
        delay_ticks > 0 ==> !spectator_can_observe(t1, t1, delay_ticks),
{
}

/* ============================================================================
 * 2. Reconnect-Window Expiration & Seat Preservation
 * ============================================================================ */

pub struct ReconnectSession {
    pub seat_id: nat,
    pub epoch: nat,
    pub disconnect_ms: nat,
    pub grace_ms: nat,
}

pub open spec fn can_reconnect(session: ReconnectSession, now_ms: nat) -> bool {
    now_ms >= session.disconnect_ms && now_ms <= session.disconnect_ms + session.grace_ms
}

/// Once the reconnect grace window expires, all later timestamps remain rejected.
pub proof fn lemma_reconnect_window_monotonic_expiration(
    session: ReconnectSession,
    now_ms: nat,
    later_ms: nat,
)
    requires
        now_ms > session.disconnect_ms + session.grace_ms,
        later_ms >= now_ms,
    ensures
        !can_reconnect(session, now_ms),
        !can_reconnect(session, later_ms),
{
}

pub open spec fn attempt_reconnect(
    session: ReconnectSession,
    now_ms: nat,
) -> Option<(nat, nat)> {
    if can_reconnect(session, now_ms) {
        Some((session.seat_id, session.epoch + 1))
    } else {
        None
    }
}

/// Reconnecting within the grace window succeeds, preserves the seat id, and
/// strictly advances the session epoch.
pub proof fn lemma_reconnect_within_window_preserves_seat(
    session: ReconnectSession,
    now_ms: nat,
)
    requires
        now_ms >= session.disconnect_ms,
        now_ms <= session.disconnect_ms + session.grace_ms,
    ensures
        attempt_reconnect(session, now_ms).is_some(),
        attempt_reconnect(session, now_ms).unwrap().0 == session.seat_id,
        attempt_reconnect(session, now_ms).unwrap().1 > session.epoch,
{
}

/* ============================================================================
 * 3. Replay Archive Seek Bounds & Version Monotonicity
 * ============================================================================ */

pub open spec fn clamp_keyframe(target: nat, count: nat) -> nat {
    if count == 0 {
        0
    } else if target < count {
        target
    } else {
        (count - 1) as nat
    }
}

/// Seeking into a replay archive stays strictly in bounds when non-empty,
/// maps empty archives to index `0`, and is idempotent.
pub proof fn lemma_replay_seek_index_in_bounds(target: nat, count: nat)
    ensures
        count == 0 ==> clamp_keyframe(target, count) == 0,
        count > 0 ==> clamp_keyframe(target, count) < count,
        clamp_keyframe(clamp_keyframe(target, count), count) == clamp_keyframe(target, count),
{
}

pub struct ReplayArchiveMeta {
    pub version: nat,
    pub frame_count: nat,
    pub cursor: nat,
}

pub open spec fn replay_seek_step(meta: ReplayArchiveMeta, target: nat) -> ReplayArchiveMeta {
    ReplayArchiveMeta {
        version: meta.version + 1,
        frame_count: meta.frame_count,
        cursor: clamp_keyframe(target, meta.frame_count),
    }
}

/// Keyframe clamping is monotonically non-decreasing in target index, and seeking
/// preserves the archive length.
pub proof fn lemma_replay_seek_monotone_and_preserves_len(
    meta: ReplayArchiveMeta,
    t1: nat,
    t2: nat,
)
    requires
        t1 <= t2,
    ensures
        clamp_keyframe(t1, meta.frame_count) <= clamp_keyframe(t2, meta.frame_count),
        replay_seek_step(meta, t1).frame_count == meta.frame_count,
        replay_seek_step(meta, t2).frame_count == meta.frame_count,
{
}

/// Replay version strictly increases on every seek step and across two sequential seeks.
pub proof fn lemma_replay_version_strictly_monotonic(
    meta: ReplayArchiveMeta,
    t1: nat,
    t2: nat,
)
    ensures
        replay_seek_step(meta, t1).version > meta.version,
        replay_seek_step(replay_seek_step(meta, t1), t2).version > replay_seek_step(meta, t1).version,
        replay_seek_step(replay_seek_step(meta, t1), t2).version == meta.version + 2,
{
}

/* ============================================================================
 * 4. Spatial Audio Bus Peak-Clamp Bounds
 * ============================================================================ */

pub open spec fn clamp_gain_bps(raw_gain: nat, max_gain: nat) -> nat {
    if raw_gain <= max_gain {
        raw_gain
    } else {
        max_gain
    }
}

pub open spec fn apply_peak_limiter(sample: int, peak_limit: nat) -> int {
    let hi = peak_limit as int;
    let lo = -hi;
    if sample < lo {
        lo
    } else if sample > hi {
        hi
    } else {
        sample
    }
}

/// Spatial audio gain clamping is bounded by `max_gain`, idempotent, and monotone.
pub proof fn lemma_spatial_bus_gain_clamp_bounded_and_idempotent(
    g1: nat,
    g2: nat,
    max_gain: nat,
)
    requires
        g1 <= g2,
    ensures
        clamp_gain_bps(g1, max_gain) <= max_gain,
        clamp_gain_bps(clamp_gain_bps(g1, max_gain), max_gain) == clamp_gain_bps(g1, max_gain),
        clamp_gain_bps(g1, max_gain) <= clamp_gain_bps(g2, max_gain),
{
}

/// Symmetric spatial bus peak limiting clamps into `[-peak_limit, peak_limit]`,
/// preserves odd symmetry, and is idempotent.
pub proof fn lemma_spatial_bus_peak_limiter_safe_and_symmetric(
    sample: int,
    peak_limit: nat,
)
    ensures
        -(peak_limit as int) <= apply_peak_limiter(sample, peak_limit),
        apply_peak_limiter(sample, peak_limit) <= peak_limit as int,
        apply_peak_limiter(-sample, peak_limit) == -apply_peak_limiter(sample, peak_limit),
        apply_peak_limiter(apply_peak_limiter(sample, peak_limit), peak_limit)
            == apply_peak_limiter(sample, peak_limit),
{
}

/* ============================================================================
 * 5. Chaos-Sim Card Conservation & Commander Lethality
 * ============================================================================ */

pub open spec fn commander_pod_total_cards() -> nat {
    400
}

/// Moving a single card between any two zones strictly conserves both that
/// seat's 100-card total and the full 4-player Commander pod total (400).
pub proof fn lemma_chaos_pod_zone_transfer_conserves_cards(
    other_seats_total: nat,
    other_zones_total: nat,
    src_zone: nat,
    dst_zone: nat,
)
    requires
        src_zone >= 1,
        other_zones_total + src_zone + dst_zone == 100,
        other_seats_total + other_zones_total + src_zone + dst_zone == commander_pod_total_cards(),
    ensures
        other_zones_total + (src_zone - 1) + (dst_zone + 1) == 100,
        other_seats_total + other_zones_total + (src_zone - 1) + (dst_zone + 1) == 400,
{
}

pub open spec fn step_chaos_loop(iter: nat, max_iter: nat) -> (nat, bool) {
    if iter < max_iter {
        (iter + 1, false)
    } else {
        (max_iter, true)
    }
}

pub open spec fn is_commander_lethal(dmg: nat) -> bool {
    dmg >= 21
}

/// Chaos-sim mandatory loop guard caps iterations at `max_iter`, triggers a draw
/// once reached, and commander lethality (`>= 21`) is monotonically absorbing.
pub proof fn lemma_chaos_sim_loop_and_commander_damage_invariants(
    iter: nat,
    max_iter: nat,
    cur_dmg: nat,
    dealt: nat,
)
    ensures
        step_chaos_loop(iter, max_iter).0 <= max_iter,
        iter >= max_iter ==> step_chaos_loop(iter, max_iter).1,
        cur_dmg + dealt >= cur_dmg,
        is_commander_lethal(cur_dmg) ==> is_commander_lethal(cur_dmg + dealt),
        !is_commander_lethal(20),
        is_commander_lethal(21),
{
}

} // verus!
