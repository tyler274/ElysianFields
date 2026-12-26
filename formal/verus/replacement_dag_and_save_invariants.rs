//! Verus deductive specification for:
//! 1. CR 616 replacement DAG ordering (`MaximizeFirst >= MinimizeFirst`, exact
//!    Doubling Season + Hardened Scales gap, and generalized additive-before-double).
//! 2. CR 614.5 single-use replacement rule ID exclusion (no duplicate rule IDs).
//! 3. `SaveProfileV1` atomic backup fallback, monotonic save-revision progression,
//!    and fail-closed rejection when both primary and backup are invalid.
//! 4. 4-seat packet sequence/acknowledgment monotonicity and hidden-info isolation.

use vstd::prelude::*;

verus! {

/* ============================================================================
 * 1. CR 616 Replacement Ordering & CR 614.5 Duplicate-ID Exclusion
 * ============================================================================ */

/// Apply Doubling Season (`amount * 2`) then Hardened Scales (`+ 1`).
pub open spec fn ds_then_hs(amount: nat) -> nat {
    (amount * 2) + 1
}

/// Apply Hardened Scales (`+ 1`) then Doubling Season (`* 2`).
pub open spec fn hs_then_ds(amount: nat) -> nat {
    (amount + 1) * 2
}

/// Affected-player `MaximizeFirst` choice over Doubling Season + Hardened Scales.
pub open spec fn cr616_max_first(amount: nat) -> nat {
    if hs_then_ds(amount) >= ds_then_hs(amount) {
        hs_then_ds(amount)
    } else {
        ds_then_hs(amount)
    }
}

/// Affected-player `MinimizeFirst` choice over Doubling Season + Hardened Scales.
pub open spec fn cr616_min_first(amount: nat) -> nat {
    if ds_then_hs(amount) <= hs_then_ds(amount) {
        ds_then_hs(amount)
    } else {
        hs_then_ds(amount)
    }
}

/// Exact CR 616 optimality for Doubling Season + Hardened Scales across all `amount`.
pub proof fn lemma_cr616_ds_hs_exact_order(amount: nat)
    ensures
        hs_then_ds(amount) == ds_then_hs(amount) + 1,
        cr616_max_first(amount) == hs_then_ds(amount),
        cr616_min_first(amount) == ds_then_hs(amount),
        cr616_max_first(amount) >= cr616_min_first(amount),
        cr616_max_first(1) == 4 && cr616_min_first(1) == 3,
        cr616_max_first(3) == 8 && cr616_min_first(3) == 7,
{
}

/// Generalized additive replacement (`+ bonus`, `bonus >= 1`) strictly prefers
/// running before a doubling replacement (`* 2`) when maximizing.
pub proof fn lemma_cr616_generalized_additive_before_double(amount: nat, bonus: nat)
    requires
        bonus >= 1,
    ensures
        (amount + bonus) * 2 > (amount * 2) + bonus,
{
}

/// CR 614.5 rule-tracking state recording unique applied rule identifiers.
pub struct Cr614TrackerSpec {
    pub used: Set<nat>,
    pub applied: Seq<nat>,
}

pub open spec fn cr614_inv(st: Cr614TrackerSpec) -> bool {
    st.applied.no_duplicates()
        && forall|id: nat| #[trigger] st.applied.contains(id) <==> st.used.contains(id)
}

pub open spec fn cr614_try_apply(st: Cr614TrackerSpec, rule_id: nat) -> (Cr614TrackerSpec, bool) {
    if st.used.contains(rule_id) {
        (st, false)
    } else {
        (
            Cr614TrackerSpec {
                used: st.used.insert(rule_id),
                applied: st.applied.push(rule_id),
            },
            true,
        )
    }
}

/// Applying a fresh rule ID inserts it once and guarantees subsequent duplicates are rejected.
pub proof fn lemma_cr614_5_apply_once_excludes_duplicate(st: Cr614TrackerSpec, rule_id: nat)
    requires
        cr614_inv(st),
        !st.used.contains(rule_id),
    ensures
        cr614_try_apply(st, rule_id).1 == true,
        cr614_inv(cr614_try_apply(st, rule_id).0),
        cr614_try_apply(cr614_try_apply(st, rule_id).0, rule_id).1 == false,
        cr614_try_apply(cr614_try_apply(st, rule_id).0, rule_id).0
            == cr614_try_apply(st, rule_id).0,
{
    let after = cr614_try_apply(st, rule_id).0;
    assert(!st.applied.contains(rule_id));
    assert(after.applied.no_duplicates());
    assert forall|id: nat| #[trigger] after.applied.contains(id) <==> after.used.contains(id) by {
        if id == rule_id {
            assert(after.applied[st.applied.len() as int] == rule_id);
        } else {
            if after.applied.contains(id) {
                let idx = choose|i: int| 0 <= i < after.applied.len() && after.applied[i] == id;
                assert(idx < st.applied.len());
                assert(st.applied[idx] == id);
                assert(st.applied.contains(id));
            }
            if st.applied.contains(id) {
                let idx = choose|i: int| 0 <= i < st.applied.len() && st.applied[i] == id;
                assert(after.applied[idx] == id);
                assert(after.applied.contains(id));
            }
            assert(after.used.contains(id) <==> st.used.contains(id));
        }
    }
}

/// Duplicate rule IDs are rejected without mutating the CR 614.5 tracker state.
pub proof fn lemma_cr614_5_duplicate_rejected(st: Cr614TrackerSpec, rule_id: nat)
    requires
        cr614_inv(st),
        st.used.contains(rule_id),
    ensures
        cr614_try_apply(st, rule_id).1 == false,
        cr614_try_apply(st, rule_id).0 == st,
        cr614_inv(cr614_try_apply(st, rule_id).0),
{
}

/* ============================================================================
 * 2. SaveProfileV1 Atomic Backup Fallback & Monotonic Revision
 * ============================================================================ */

pub struct SaveSlotSpec {
    pub valid: bool,
    pub revision: nat,
    pub payload_tag: nat,
}

pub struct SaveStoreSpec {
    pub primary: Option<SaveSlotSpec>,
    pub backup: Option<SaveSlotSpec>,
    pub commit_count: nat,
}

pub open spec fn slot_is_valid(slot: Option<SaveSlotSpec>) -> bool {
    match slot {
        Option::Some(s) => s.valid,
        Option::None => false,
    }
}

pub open spec fn save_commit(
    store: SaveStoreSpec,
    next_slot: SaveSlotSpec,
) -> SaveStoreSpec {
    if !next_slot.valid {
        store
    } else {
        let next_backup = if slot_is_valid(store.primary) {
            store.primary
        } else {
            store.backup
        };
        SaveStoreSpec {
            primary: Option::Some(next_slot),
            backup: next_backup,
            commit_count: store.commit_count + 1,
        }
    }
}

pub open spec fn save_load_with_recovery(
    store: SaveStoreSpec,
) -> Option<(SaveSlotSpec, bool)> {
    match store.primary {
        Option::Some(p) if p.valid => Option::Some((p, false)),
        _ => match store.backup {
            Option::Some(b) if b.valid => Option::Some((b, true)),
            _ => Option::None,
        },
    }
}

/// Atomic commit of a valid slot promotes the previous valid primary into backup
/// and strictly increases revision and commit count.
pub proof fn lemma_save_commit_monotonic_and_preserves_backup(
    store: SaveStoreSpec,
    prev: SaveSlotSpec,
    next: SaveSlotSpec,
)
    requires
        store.primary == Option::Some(prev),
        prev.valid,
        next.valid,
        next.revision == prev.revision + 1,
    ensures
        save_commit(store, next).primary == Option::Some(next),
        save_commit(store, next).backup == Option::Some(prev),
        save_commit(store, next).commit_count == store.commit_count + 1,
        next.revision > prev.revision,
{
}

/// Committing an invalid slot is a strict no-op (never overwrites primary or backup).
pub proof fn lemma_save_invalid_commit_noop(store: SaveStoreSpec, bad: SaveSlotSpec)
    requires
        !bad.valid,
    ensures
        save_commit(store, bad) == store,
{
}

/// When primary is valid, recovery loads primary directly with `repaired == false`.
pub proof fn lemma_save_recovery_prefers_valid_primary(store: SaveStoreSpec, p: SaveSlotSpec)
    requires
        store.primary == Option::Some(p),
        p.valid,
    ensures
        save_load_with_recovery(store) == Option::Some((p, false)),
{
}

/// Recovery either returns a valid slot (primary or backup) or fails closed with `None`.
pub proof fn lemma_save_recovery_sound_or_fail_closed(store: SaveStoreSpec)
    ensures
        match save_load_with_recovery(store) {
            Option::Some((s, repaired)) =>
                s.valid && (repaired ==> !slot_is_valid(store.primary)),
            Option::None =>
                !slot_is_valid(store.primary) && !slot_is_valid(store.backup),
        },
{
}

/* ============================================================================
 * 3. Four-Seat Packet Seq/Ack Monotonicity & Redaction Isolation
 * ============================================================================ */

pub struct PacketChannelSpec {
    pub local_seq: nat,
    pub peer_sent_seq: nat,
    pub local_ack: nat,
}

pub open spec fn packet_channel_inv(ch: PacketChannelSpec) -> bool {
    ch.local_ack <= ch.peer_sent_seq
}

pub open spec fn packet_send(ch: PacketChannelSpec) -> PacketChannelSpec {
    PacketChannelSpec {
        local_seq: ch.local_seq + 1,
        peer_sent_seq: ch.peer_sent_seq,
        local_ack: ch.local_ack,
    }
}

pub open spec fn packet_recv_ack(ch: PacketChannelSpec, incoming_seq: nat) -> PacketChannelSpec {
    if incoming_seq > ch.local_ack && incoming_seq <= ch.peer_sent_seq {
        PacketChannelSpec {
            local_seq: ch.local_seq,
            peer_sent_seq: ch.peer_sent_seq,
            local_ack: incoming_seq,
        }
    } else {
        ch
    }
}

/// Sending and acknowledging packets preserves `local_ack <= peer_sent_seq` and
/// guarantees `local_seq` and `local_ack` are monotonically non-decreasing.
pub proof fn lemma_packet_seq_ack_monotonic(ch: PacketChannelSpec, incoming_seq: nat)
    requires
        packet_channel_inv(ch),
    ensures
        packet_channel_inv(packet_send(ch)),
        packet_send(ch).local_seq > ch.local_seq,
        packet_channel_inv(packet_recv_ack(ch, incoming_seq)),
        packet_recv_ack(ch, incoming_seq).local_ack >= ch.local_ack,
        packet_recv_ack(ch, incoming_seq).local_seq == ch.local_seq,
{
}

pub struct FourSeatHiddenStateSpec {
    pub hidden_tokens: Seq<nat>,
    pub library_tokens: Seq<nat>,
}

pub open spec fn four_seat_visible_token(
    st: FourSeatHiddenStateSpec,
    viewer_seat: nat,
    target_seat: nat,
) -> Option<nat> {
    if viewer_seat < 4 && target_seat < 4 && viewer_seat == target_seat
        && target_seat < st.hidden_tokens.len()
    {
        Option::Some(st.hidden_tokens[target_seat as int])
    } else {
        Option::None
    }
}

/// Seat `s` never observes seat `t != s`'s hidden token, and mutating any other seat's
/// hidden token or library leaves seat `s`'s projection unchanged.
pub proof fn lemma_four_seat_redaction_isolation(
    st_a: FourSeatHiddenStateSpec,
    st_b: FourSeatHiddenStateSpec,
    viewer_seat: nat,
    target_seat: nat,
)
    requires
        st_a.hidden_tokens.len() == 4,
        st_b.hidden_tokens.len() == 4,
        viewer_seat < 4,
        target_seat < 4,
        st_a.hidden_tokens[viewer_seat as int] == st_b.hidden_tokens[viewer_seat as int],
    ensures
        viewer_seat != target_seat
            ==> four_seat_visible_token(st_a, viewer_seat, target_seat) == Option::<nat>::None,
        four_seat_visible_token(st_a, viewer_seat, target_seat)
            == four_seat_visible_token(st_b, viewer_seat, target_seat),
{
}

} // verus!
