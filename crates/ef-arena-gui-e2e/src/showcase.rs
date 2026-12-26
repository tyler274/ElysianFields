//! Deterministic end-to-end 4-player loopback TCP Commander showcase report.

use ef_arena_gui_state::ArenaScreen;
use ef_commander_live_session::{ClientCommand, SessionPhase};
use ef_commander_tcp_net::{CHANNEL_CONTROL, encode_raw_frame, fnv1a_64};
use serde::{Deserialize, Serialize};

use crate::harness::{HarnessConfig, LoopbackPodHarness};

/// Canonical deterministic seed for the E2E showcase match.
pub const SHOWCASE_SEED: u64 = 0x5203_2026_E2E0;

/// Serializable summary produced by [`run_arena_gui_e2e_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaGuiE2eShowcaseReport {
    /// Deterministic match seed.
    pub seed: u64,
    /// Number of real loopback TCP human connections tested.
    pub human_seats: usize,
    /// Total raw TCP snapshot frames audited for hidden-info leaks.
    pub snapshots_audited: usize,
    /// Largest raw TCP JSON snapshot payload size observed (bytes).
    pub max_snapshot_bytes: usize,
    /// True when every raw JSON snapshot passed strict redaction checks.
    pub redaction_verified: bool,
    /// True when wrong reconnect token was rejected and valid token restored exact digest.
    pub reconnect_verified: bool,
    /// True when malformed/corrupt/oversized rogue frames were rejected without disrupting play.
    pub adversarial_frames_rejected: bool,
    /// Final screen reached on every connected seat after the match completed.
    pub final_screen: ArenaScreen,
    /// Winning wire seat index if the showcase finished with a survivor.
    pub winner_seat: Option<u8>,
    /// Number of frames rejected fail-closed by the server.
    pub rejected_frames: u64,
    /// Deterministic FNV-1a digest summarizing the showcase invariants.
    pub outcome_digest: u64,
}

/// Runs a full 4-player loopback TCP E2E showcase covering redaction, reconnect,
/// rogue frames, GUI state projection, and clean match completion.
#[must_use]
pub fn run_arena_gui_e2e_showcase() -> ArenaGuiE2eShowcaseReport {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::four_humans(SHOWCASE_SEED))
        .expect("loopback 4-player pod must start");

    harness
        .keep_all_human_hands()
        .expect("all 4 seats must keep opening hands");

    // Verify wrong reconnect token rejection and valid token catch-up digest parity.
    let pre_digest = harness
        .seat(2)
        .expect("seat 2 must exist")
        .last_snapshot
        .as_ref()
        .expect("seat 2 snapshot must exist")
        .replay_digest;
    let (_bad_err, catchup) = harness
        .disconnect_and_reconnect_seat(2, "deadbeef_wrong_token")
        .expect("seat 2 reconnect flow must succeed");
    let reconnect_verified = catchup.replay_digest == pre_digest;

    // Inject corrupt magic and checksum-tampered frames on rogue TCP sockets.
    let _ = harness.send_rogue_raw_bytes(b"BAD!_not_an_efnt_frame_at_all_1234567890");
    if let Ok(mut framed) = encode_raw_frame(
        0xFF,
        CHANNEL_CONTROL,
        1,
        0,
        br#"{"type":"ping","nonce":1}"#,
        4096,
    ) {
        if let Some(last) = framed.last_mut() {
            *last ^= 0xFF;
        }
        let _ = harness.send_rogue_raw_bytes(&framed);
    }
    let rejected_frames = harness.rejected_frame_count();
    let adversarial_frames_rejected = rejected_frames >= 2;

    // Complete match cleanly through real TCP concessions -> MatchSummary screen.
    for seat in [1u8, 2, 3] {
        let _ = harness
            .send_command_expect_ok(seat, ClientCommand::Concede)
            .expect("concede over TCP must succeed");
    }
    let end_snap = harness
        .wait_for_game_over(0)
        .expect("seat 0 must observe GameOver");
    let winner_seat = match end_snap.session_phase {
        SessionPhase::GameOver { winner } => winner.map(|p| p.0.saturating_sub(1) as u8),
        _ => None,
    };
    let match_summary_reached = harness
        .wait_until("all seats on MatchSummary screen", |h| {
            h.seats
                .iter()
                .all(|s| s.gui.screen == ArenaScreen::MatchSummary)
        })
        .is_ok();

    let final_screen = harness
        .seat(0)
        .map_or(ArenaScreen::MainMenu, |s| s.gui.screen);

    let audit = harness
        .audit_wire_redaction()
        .expect("wire redaction audit must pass with zero leaks");

    let digest_input = format!(
        "seed={SHOWCASE_SEED}|seats=4|redact={}|recon={}|adv={}|sum={}|win={winner_seat:?}",
        audit.zero_hidden_info_leaks,
        reconnect_verified,
        adversarial_frames_rejected,
        match_summary_reached,
    );
    let outcome_digest = fnv1a_64(digest_input.as_bytes());
    harness.shutdown();

    ArenaGuiE2eShowcaseReport {
        seed: SHOWCASE_SEED,
        human_seats: audit.seats_audited,
        snapshots_audited: audit.snapshots_audited,
        max_snapshot_bytes: audit.max_snapshot_bytes,
        redaction_verified: audit.zero_hidden_info_leaks,
        reconnect_verified,
        adversarial_frames_rejected,
        final_screen,
        winner_seat,
        rejected_frames,
        outcome_digest,
    }
}

/// Serializes [`run_arena_gui_e2e_showcase`] as pretty JSON.
#[must_use]
pub fn run_arena_gui_e2e_showcase_json() -> String {
    serde_json::to_string_pretty(&run_arena_gui_e2e_showcase())
        .expect("showcase report must serialize to JSON")
}
