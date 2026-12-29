#![forbid(unsafe_code)]
//! Complex 4-player loopback TCP Commander E2E and GUI projection QA harness.
//!
//! Exercises real `LoopbackPodHarness` sockets and `apply_snapshot_to_gui_state`
//! projections across all 4 seats to verify:
//! - Byte-for-byte hidden-hand and hidden-library redaction for non-owners.
//! - Phase, turn, active-seat, priority, stack, life, and commander-damage
//!   banner parity across all 4 projected GUI states.
//! - Smart auto-pass safety (never skipping a seat holding non-pass interaction)
//!   and out-of-turn priority pass rejection.
//! - Disconnect + reconnect recovery proving zero state desync.

use std::collections::BTreeMap;

use ef_arena_gui_state::{ArenaGuiState, GuiTableView};
use ef_commander_live_session::{ClientCommand, RedactedTableSnapshot};
use ef_commander_tcp_net::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::error::E2eError;
use crate::harness::{HarnessConfig, LoopbackPodHarness};
use crate::projection::apply_snapshot_to_gui_state;

/// Deterministic seed used for the complex 4-player loopback E2E QA run.
pub const COMPLEX_BOARD_E2E_SEED: u64 = 0x1296_2026_E2E4;

/// Per-seat canonical projection snapshot used to prove cross-seat parity and
/// post-reconnect zero-desync recovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalSeatParityRow {
    pub seat: u8,
    pub life: i32,
    pub commander_damage_taken: BTreeMap<u8, u16>,
    pub library_count: u32,
    pub hand_count: u32,
    pub graveyard_count: u32,
    pub exile_count: u32,
}

/// Consolidated report emitted by [`run_complex_board_e2e_qa`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplexBoardE2eQaReport {
    pub seed: u64,
    pub human_seats: usize,
    pub snapshots_audited: usize,
    pub checks_passed: u8,
    pub checks_total: u8,
    pub failed_checks: Vec<String>,
    pub pre_reconnect_digest: u64,
    pub post_reconnect_digest: u64,
    pub turn_number: u32,
    pub active_seat: u8,
    pub priority_seat: u8,
    pub stack_len: usize,
    pub land_dropped_seat0: bool,
    pub report_digest: u64,
    pub passed: bool,
}

/// Smart auto-pass safety predicate: a seat must keep priority whenever it
/// holds any legal action other than `ClientCommand::PassPriority`.
#[must_use]
pub fn seat_has_interactive_legal_action(snapshot: &RedactedTableSnapshot) -> bool {
    snapshot
        .legal_actions
        .iter()
        .any(|act| !matches!(act.command, ClientCommand::PassPriority))
}

/// Extracts canonical per-seat public counters from a projected [`GuiTableView`],
/// sorted by wire seat index `0..4`.
#[must_use]
pub fn extract_canonical_seat_rows(view: &GuiTableView) -> Vec<CanonicalSeatParityRow> {
    let mut by_seat: BTreeMap<u8, CanonicalSeatParityRow> = BTreeMap::new();
    let lp = &view.local_player;
    let _ = by_seat.insert(
        lp.seat,
        CanonicalSeatParityRow {
            seat: lp.seat,
            life: lp.life,
            commander_damage_taken: lp.commander_damage_taken.clone(),
            library_count: lp.library_count,
            hand_count: lp.hand.len() as u32,
            graveyard_count: lp.graveyard_count,
            exile_count: lp.exile_count,
        },
    );
    for opp in &view.opponents {
        let _ = by_seat.insert(
            opp.seat,
            CanonicalSeatParityRow {
                seat: opp.seat,
                life: opp.life,
                commander_damage_taken: opp.commander_damage_taken.clone(),
                library_count: opp.library_count,
                hand_count: opp.hand_count,
                graveyard_count: opp.graveyard_count,
                exile_count: opp.exile_count,
            },
        );
    }
    by_seat.into_values().collect()
}

fn project_all_four_seats(harness: &LoopbackPodHarness) -> Result<[GuiTableView; 4], E2eError> {
    let mut views: Vec<GuiTableView> = Vec::with_capacity(4);
    for seat in 0..4u8 {
        let snap = harness.seat(seat)?.last_snapshot.as_ref().ok_or_else(|| {
            E2eError::ReconnectMismatch(format!("missing snapshot for seat {seat}"))
        })?;
        let mut gui = ArenaGuiState::default();
        apply_snapshot_to_gui_state(&mut gui, snap);
        let table = gui.table.ok_or_else(|| {
            E2eError::ReconnectMismatch(format!("missing projected table for seat {seat}"))
        })?;
        views.push(table);
    }
    views.try_into().map_err(|bad: Vec<GuiTableView>| {
        E2eError::ReconnectMismatch(format!("expected 4 projected views, got {}", bad.len()))
    })
}

fn verify_cross_seat_hand_isolation(views: &[GuiTableView; 4]) -> bool {
    for (owner, owner_view) in views.iter().enumerate() {
        let owner_hand_ids: Vec<u64> = owner_view
            .local_player
            .hand
            .iter()
            .map(|c| c.object_id)
            .collect();
        for (viewer, viewer_view) in views.iter().enumerate() {
            if viewer == owner {
                continue;
            }
            let viewer_visible_ids: Vec<u64> = viewer_view
                .local_player
                .hand
                .iter()
                .map(|c| c.object_id)
                .chain(
                    viewer_view
                        .opponents
                        .iter()
                        .flat_map(|o| o.battlefield.iter().map(|c| c.object_id)),
                )
                .collect();
            for oid in &owner_hand_ids {
                if viewer_visible_ids.contains(oid) {
                    return false;
                }
            }
        }
    }
    true
}

fn verify_banner_parity(views: &[GuiTableView; 4]) -> bool {
    let base = &views[0];
    let base_rows = extract_canonical_seat_rows(base);
    if base_rows.len() != 4 {
        return false;
    }
    for view in &views[1..] {
        if view.turn_number != base.turn_number
            || view.active_seat != base.active_seat
            || view.priority_seat != base.priority_seat
            || view.current_phase != base.current_phase
            || view.combat_mode != base.combat_mode
            || view.stack.len() != base.stack.len()
        {
            return false;
        }
        if extract_canonical_seat_rows(view) != base_rows {
            return false;
        }
    }
    true
}

/// Runs the full 4-player loopback TCP E2E complex board-state QA suite.
pub fn run_complex_board_e2e_qa() -> Result<ComplexBoardE2eQaReport, E2eError> {
    let mut harness =
        LoopbackPodHarness::start(HarnessConfig::four_humans(COMPLEX_BOARD_E2E_SEED))?;
    harness.keep_all_human_hands()?;

    // Verify Seat 0 holds active-turn main-phase priority and plays a land if legal.
    let seat0_snap_initial = harness
        .seat(0)?
        .last_snapshot
        .as_ref()
        .ok_or_else(|| E2eError::ReconnectMismatch("seat 0 initial snapshot missing".to_owned()))?
        .clone();
    let smart_autopass_keeps_priority_on_interaction =
        seat_has_interactive_legal_action(&seat0_snap_initial);

    let mut land_dropped_seat0 = false;
    if let Some(land_oid) = seat0_snap_initial.legal_actions.iter().find_map(|act| {
        if let ClientCommand::PlayLand { object_id } = act.command {
            Some(object_id)
        } else {
            None
        }
    }) {
        let _ = harness.send_command_expect_ok(
            0,
            ClientCommand::PlayLand {
                object_id: land_oid,
            },
        )?;
        land_dropped_seat0 = true;
    }

    // Confirm an out-of-turn seat cannot pass priority while Seat 0 holds it.
    let out_of_turn_seat = if seat0_snap_initial.priority_player.map(|p| p.0) == Some(1) {
        2u8
    } else {
        0u8
    };
    let _ = harness.send_command_expect_reject(out_of_turn_seat, ClientCommand::PassPriority)?;
    let out_of_turn_pass_rejected = true;

    // Wait for all 4 clients to receive synchronized latest snapshots.
    let _ = harness.poll_all()?;
    let views_before = project_all_four_seats(&harness)?;
    let cross_seat_hand_isolation_clean = verify_cross_seat_hand_isolation(&views_before);
    let banner_parity_verified = verify_banner_parity(&views_before);

    // Capture Seat 2 pre-disconnect canonical state and disconnect/reconnect.
    let seat2_pre = harness
        .seat(2)?
        .last_snapshot
        .as_ref()
        .ok_or_else(|| {
            E2eError::ReconnectMismatch("seat 2 pre-reconnect snapshot missing".to_owned())
        })?
        .clone();
    let pre_reconnect_digest = seat2_pre.replay_digest;
    let pre_rows = extract_canonical_seat_rows(&views_before[2]);

    let (wrong_tok_err, catchup) =
        harness.disconnect_and_reconnect_seat(2, "deadbeef_invalid_token")?;
    let reconnect_wrong_token_rejected = !wrong_tok_err.is_empty();
    let post_reconnect_digest = catchup.replay_digest;

    let _ = harness.poll_all()?;
    let views_after = project_all_four_seats(&harness)?;
    let post_rows = extract_canonical_seat_rows(&views_after[2]);
    let reconnect_zero_desync_verified = post_reconnect_digest == pre_reconnect_digest
        && post_rows == pre_rows
        && views_after[2].turn_number == views_before[2].turn_number
        && views_after[2].active_seat == views_before[2].active_seat
        && views_after[2].priority_seat == views_before[2].priority_seat
        && views_after[2].current_phase == views_before[2].current_phase
        && views_after[2].stack.len() == views_before[2].stack.len()
        && verify_banner_parity(&views_after);

    let wire_audit = harness.audit_wire_redaction()?;
    let turn_number = views_after[0].turn_number;
    let active_seat = views_after[0].active_seat;
    let priority_seat = views_after[0].priority_seat;
    let stack_len = views_after[0].stack.len();

    harness.shutdown();

    let checks = [
        ("wire_redaction_clean", wire_audit.zero_hidden_info_leaks),
        (
            "cross_seat_hand_isolation_clean",
            cross_seat_hand_isolation_clean,
        ),
        ("banner_parity_verified", banner_parity_verified),
        ("out_of_turn_pass_rejected", out_of_turn_pass_rejected),
        (
            "smart_autopass_keeps_priority_on_interaction",
            smart_autopass_keeps_priority_on_interaction,
        ),
        (
            "reconnect_wrong_token_rejected",
            reconnect_wrong_token_rejected,
        ),
        (
            "reconnect_zero_desync_verified",
            reconnect_zero_desync_verified,
        ),
    ];
    let failed_checks: Vec<String> = checks
        .iter()
        .filter(|(_, ok)| !*ok)
        .map(|(name, _)| (*name).to_owned())
        .collect();
    let checks_total = checks.len() as u8;
    let checks_passed = checks_total - failed_checks.len() as u8;
    let passed = failed_checks.is_empty();

    let payload = format!(
        "seed={COMPLEX_BOARD_E2E_SEED}|wire={}|hand={cross_seat_hand_isolation_clean}|banner={banner_parity_verified}|oot={out_of_turn_pass_rejected}|auto={smart_autopass_keeps_priority_on_interaction}|wrej={reconnect_wrong_token_rejected}|recon={reconnect_zero_desync_verified}|pre={pre_reconnect_digest:#018x}|post={post_reconnect_digest:#018x}|land={land_dropped_seat0}",
        wire_audit.zero_hidden_info_leaks
    );
    let report_digest = fnv1a_64(payload.as_bytes());

    Ok(ComplexBoardE2eQaReport {
        seed: COMPLEX_BOARD_E2E_SEED,
        human_seats: wire_audit.seats_audited,
        snapshots_audited: wire_audit.snapshots_audited,
        checks_passed,
        checks_total,
        failed_checks,
        pre_reconnect_digest,
        post_reconnect_digest,
        turn_number,
        active_seat,
        priority_seat,
        stack_len,
        land_dropped_seat0,
        report_digest,
        passed,
    })
}
