//! Deterministic showcase runner and JSON report for `ef-multiplayer-pod-server`.

use ef_commander_lobby::{PowerBracket, RoomPhase, Rule0Agreement};
use ef_mtg_politics::{VoteProposal, VoteStyle};
use ef_net_session_sync::{DeltaOp, SeatZoneState};
use serde::{Deserialize, Serialize};

use crate::clock::{ClockConfig, ClockEvent};
use crate::error::PodServerError;
use crate::host::PodDirectoryHost;
use crate::pod::{PodAction, PodConfig, ReconnectRequest};

/// Reconnect and token-verification checks captured by the showcase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectChecks {
    /// Disconnected seat caught up cleanly inside its grace window.
    pub catchup_verified: bool,
    /// Disconnected seat past its grace window was expired and rejected.
    pub grace_expiry_verified: bool,
    /// Malformed resume token was rejected fail-closed.
    pub malformed_token_rejected: bool,
}

/// Turn clock and timeout checks captured by the showcase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeoutChecks {
    /// Turn timer expiry auto-passed priority to the next alive seat.
    pub auto_pass_verified: bool,
    /// Exceeding timeout strikes eliminated the offending seat.
    pub elimination_verified: bool,
    /// Clock pause halted time consumption cleanly.
    pub pause_verified: bool,
}

/// Hidden-information redaction and sibling integration checks captured by the showcase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityAndBridgeChecks {
    /// Zero opponent hands, libraries, face-down exiles, or tokens leaked across seats.
    pub zero_hidden_info_leaks: bool,
    /// Spectators observed zero private hands, libraries, face-down exiles, or tokens.
    pub spectator_redaction_verified: bool,
    /// Politics vote (`ef-mtg-politics`) and interactive duel (`ef-interactive-duel`) bridged.
    pub politics_and_duel_bridged: bool,
}

/// Serializable showcase summary emitted by [`run_multiplayer_pod_server_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultiplayerPodServerReport {
    /// Directory host identifier.
    pub host_id: String,
    /// Total concurrent pods hosted in the showcase.
    pub pod_count: usize,
    /// Identifier of the 4-player Commander pod.
    pub pod_4p_id: String,
    /// Identifier of the 6-player Commander pod.
    pub pod_6p_id: String,
    /// Final lifecycle phase of the 4-player pod.
    pub pod_4p_final_phase: RoomPhase,
    /// Final lifecycle phase of the 6-player pod.
    pub pod_6p_final_phase: RoomPhase,
    /// Monotonic event sequence reached in the 4-player pod.
    pub pod_4p_final_seq: u64,
    /// Monotonic event sequence reached in the 6-player pod.
    pub pod_6p_final_seq: u64,
    /// Authoritative sync checksum of the 4-player pod.
    pub pod_4p_sync_checksum: u64,
    /// Authoritative sync checksum of the 6-player pod.
    pub pod_6p_sync_checksum: u64,
    /// Framed `ef-net-transport` packets emitted by the 4-player pod.
    pub pod_4p_framed_packets: usize,
    /// Framed `ef-net-transport` bytes emitted by the 4-player pod.
    pub pod_4p_framed_bytes: usize,
    /// Reconnect and token-verification outcomes.
    pub reconnect: ReconnectChecks,
    /// Clock pause, auto-pass, and timeout elimination outcomes.
    pub timeouts: TimeoutChecks,
    /// Hidden-info redaction and sibling bridge outcomes.
    pub security: SecurityAndBridgeChecks,
    /// Deterministic FNV-1a 64-bit directory audit digest.
    pub directory_audit_digest: u64,
}

fn make_seat_zones(seat: usize, name: &str) -> SeatZoneState {
    let mut zones = SeatZoneState::new(seat, name);
    zones.command_zone = vec![format!("Commander_{seat}")];
    zones.hand = vec![
        format!("SecretHand_{seat}_A"),
        format!("SecretHand_{seat}_B"),
    ];
    zones.library = vec![
        format!("SecretLib_{seat}_Top"),
        format!("SecretLib_{seat}_2"),
    ];
    zones.exile_face_down = vec![format!("SecretFaceDown_{seat}")];
    zones
}

/// Runs a deterministic showcase exercising 4p and 6p pods, clocks, reconnects,
/// redaction, politics votes, `ef-interactive-duel` stepping, and directory digests.
#[must_use]
pub fn run_multiplayer_pod_server_showcase() -> MultiplayerPodServerReport {
    let mut host = PodDirectoryHost::new("astral-pod-host-01");

    let clock_cfg = ClockConfig {
        chess_reserve_ms: 120_000,
        turn_priority_ms: 20_000,
        warning_threshold_ms: 10_000,
        increment_ms: 2_000,
        extension_bonus_ms: 10_000,
        initial_extensions: 0,
        max_timeout_strikes: 2,
    };

    let mut cfg4 = PodConfig::new("pod-astral-4p", 4).unwrap_or_else(|err| {
        unreachable!("valid 4p pod config rejected: {err}");
    });
    cfg4.reconnect_grace_ms = 30_000;
    cfg4.clock_config = clock_cfg;
    cfg4.initial_rule0 = Rule0Agreement {
        power_bracket: PowerBracket::Upgraded3,
        free_first_mulligan: true,
        allow_proxies: false,
        banned_cards_override: vec!["Chaos Orb".to_owned()],
        turn_timer_secs: 20,
        chess_clock_secs: 120,
    };

    let mut tokens4 = Vec::new();
    let mut catchup_verified = false;
    let mut malformed_token_rejected = false;
    let mut auto_pass_verified = false;
    let mut elimination_verified = false;
    let mut pause_verified = false;
    let mut zero_hidden_info_leaks = true;
    let mut spectator_redaction_verified = false;
    let mut politics_and_duel_bridged = false;

    if let Ok(pod4) = host.create_pod(cfg4) {
        let names = ["Stelle", "March 7th", "Dan Heng", "Himeko"];
        for (idx, name) in names.iter().enumerate() {
            if let Ok(token) = pod4.join_seat(
                idx,
                *name,
                format!("Deck_{idx}"),
                format!("Commander_{idx}"),
                make_seat_zones(idx, name),
            ) {
                tokens4.push(token);
            }
        }
        for idx in 0..4 {
            let _ = pod4.vote_rule0(idx, true);
        }
        let _ = pod4.lock_rule0();
        for idx in 0..4 {
            let _ = pod4.set_ready(idx, true);
        }
        let _ = pod4.start_match();
        let _ = pod4.register_spectator("broadcast-public-01");

        // Pause check: clock ticks must not consume seat time while paused.
        let before_pause = pod4
            .clock()
            .and_then(|c| c.seat_state(0))
            .map(|s| s.chess_remaining_ms);
        let _ = pod4.pause_clock();
        let paused_events = pod4.tick_clock(5_000).unwrap_or_default();
        let after_pause = pod4
            .clock()
            .and_then(|c| c.seat_state(0))
            .map(|s| s.chess_remaining_ms);
        pause_verified = paused_events == vec![ClockEvent::None] && before_pause == after_pause;
        let _ = pod4.resume_clock();

        // Politics vote (CR 701.38) + bridged InteractiveSession step.
        let _ = pod4.open_vote(VoteProposal {
            id: "express-tribute".to_owned(),
            title: "Express Tribute".to_owned(),
            style: VoteStyle::CouncilsDilemma,
            options: vec!["Time".to_owned(), "Wealth".to_owned()],
        });
        let vote_ok = pod4
            .submit_action(
                0,
                PodAction::CastVote {
                    proposal_id: "express-tribute".to_owned(),
                    option_index: 0,
                    extra_votes: 0,
                },
            )
            .is_ok();
        let duel_action_id = pod4
            .duel_session()
            .and_then(|s| s.legal_actions().into_iter().next())
            .map(|a| a.action_id);
        let duel_ok = duel_action_id.is_some_and(|aid| {
            pod4.submit_action(0, PodAction::InteractiveStep { action_id: aid })
                .is_ok()
        });
        politics_and_duel_bridged = vote_ok && duel_ok;

        // Deterministic delta action + disconnect seat 2 + reconnect catch-up.
        let _ = pod4.submit_action(
            0,
            PodAction::Delta {
                tick_advance: 2,
                ops: vec![
                    DeltaOp::DrawCard {
                        seat: 0,
                        card: "SecretLib_0_Top".to_owned(),
                    },
                    DeltaOp::AdjustLife { seat: 1, delta: -4 },
                ],
            },
        );
        let disconnect_seq = pod4.disconnect_seat(2).unwrap_or(0);
        let _ = pod4.submit_action(0, PodAction::PassPriority);

        malformed_token_rejected = pod4
            .reconnect_seat(&ReconnectRequest {
                pod_id: "pod-astral-4p".to_owned(),
                seat_index: 2,
                last_seen_seq: disconnect_seq,
                resume_token: "BAD-TOKEN!".to_owned(),
            })
            .is_err();

        if let Some(tok2) = tokens4.get(2)
            && let Ok(catchup) = pod4.reconnect_seat(&ReconnectRequest {
                pod_id: "pod-astral-4p".to_owned(),
                seat_index: 2,
                last_seen_seq: disconnect_seq,
                resume_token: tok2.clone(),
            })
        {
            catchup_verified = catchup.sync_checksum == pod4.sync_checksum()
                && catchup.framed_bytes.is_some()
                && !catchup.sync_packet.exposes_card_name("SecretHand_0_A")
                && !catchup.sync_packet.exposes_card_name("SecretLib_2_Top");
        }

        // Turn clock auto-pass for seat 1 (strike 1), then pass back to seat 1 -> elimination (strike 2).
        let ev1 = pod4.tick_clock(20_000).unwrap_or_default();
        auto_pass_verified = ev1.iter().any(|ev| {
            matches!(
                ev,
                ClockEvent::AutoPassTimeout {
                    seat: 1,
                    timeout_strikes: 1,
                    ..
                }
            )
        });
        let _ = pod4.submit_action(2, PodAction::EndTurn);
        let _ = pod4.submit_action(3, PodAction::EndTurn);
        let _ = pod4.submit_action(0, PodAction::EndTurn);
        let ev2 = pod4.tick_clock(20_000).unwrap_or_default();
        elimination_verified = ev2
            .iter()
            .any(|ev| matches!(ev, ClockEvent::EliminatedOnTimeout { seat: 1, .. }));

        // Verify zero hidden-info leakage across all seated views and spectator view.
        for viewer in 0..4 {
            if let Ok(view) = pod4.seat_view(viewer) {
                for owner in 0..4 {
                    if owner != viewer && view.exposes_card_name(&format!("SecretHand_{owner}_A")) {
                        zero_hidden_info_leaks = false;
                    }
                    if view.exposes_card_name(&format!("SecretLib_{owner}_2"))
                        || view.exposes_card_name(&format!("SecretFaceDown_{owner}"))
                    {
                        zero_hidden_info_leaks = false;
                    }
                    if let Some(tok) = tokens4.get(owner)
                        && view.exposes_secret(tok)
                    {
                        zero_hidden_info_leaks = false;
                    }
                }
            } else {
                zero_hidden_info_leaks = false;
            }
        }
        if let Ok(spec) = pod4.spectator_view("broadcast-public-01") {
            spectator_redaction_verified = (0..4).all(|owner| {
                !spec.exposes_card_name(&format!("SecretHand_{owner}_A"))
                    && !spec.exposes_card_name(&format!("SecretLib_{owner}_2"))
                    && !spec.exposes_card_name(&format!("SecretFaceDown_{owner}"))
                    && tokens4
                        .get(owner)
                        .is_none_or(|tok| !spec.exposes_secret(tok))
            });
        }
    }

    // 6-player pod demonstrating 6p capacity, Rule-0 lock, and reconnect grace expiry.
    let mut cfg6 = PodConfig::new("pod-penacony-6p", 6).unwrap_or_else(|err| {
        unreachable!("valid 6p pod config rejected: {err}");
    });
    cfg6.reconnect_grace_ms = 10_000;
    cfg6.clock_config = clock_cfg;
    let mut grace_expiry_verified = false;
    let mut tokens6 = Vec::new();
    if let Ok(pod6) = host.create_pod(cfg6) {
        let names = [
            "Sunday",
            "Robin",
            "Aventurine",
            "Acheron",
            "Firefly",
            "Boothill",
        ];
        for (idx, name) in names.iter().enumerate() {
            if let Ok(token) = pod6.join_seat(
                idx,
                *name,
                format!("Penacony_{idx}"),
                format!("Cmd6_{idx}"),
                make_seat_zones(idx, name),
            ) {
                tokens6.push(token);
            }
        }
        for idx in 0..6 {
            let _ = pod6.vote_rule0(idx, true);
        }
        let _ = pod6.lock_rule0();
        for idx in 0..6 {
            let _ = pod6.set_ready(idx, true);
        }
        let _ = pod6.start_match();
        let dseq = pod6.disconnect_seat(5).unwrap_or(0);
        let _ = pod6.tick_clock(12_000);
        if let Some(tok5) = tokens6.get(5) {
            grace_expiry_verified = matches!(
                pod6.reconnect_seat(&ReconnectRequest {
                    pod_id: "pod-penacony-6p".to_owned(),
                    seat_index: 5,
                    last_seen_seq: dseq,
                    resume_token: tok5.clone(),
                }),
                Err(PodServerError::ReconnectGraceExpired { seat: 5, .. })
            );
        }
    }

    let pod4_summary = host.pod("pod-astral-4p").map(|p| {
        (
            p.summary(),
            p.framed_packets_emitted(),
            p.framed_bytes_emitted(),
        )
    });
    let pod6_summary = host.pod("pod-penacony-6p").map(|p| p.summary());

    let (
        pod_4p_final_phase,
        pod_4p_final_seq,
        pod_4p_sync_checksum,
        pod_4p_framed_packets,
        pod_4p_framed_bytes,
    ) = match pod4_summary {
        Ok((s, pkts, bytes)) => (s.phase, s.server_seq, s.sync_checksum, pkts, bytes),
        Err(_) => (RoomPhase::Open, 0, 0, 0, 0),
    };
    let (pod_6p_final_phase, pod_6p_final_seq, pod_6p_sync_checksum) = match pod6_summary {
        Ok(s) => (s.phase, s.server_seq, s.sync_checksum),
        Err(_) => (RoomPhase::Open, 0, 0),
    };

    MultiplayerPodServerReport {
        host_id: host.host_id().to_owned(),
        pod_count: host.pod_count(),
        pod_4p_id: "pod-astral-4p".to_owned(),
        pod_6p_id: "pod-penacony-6p".to_owned(),
        pod_4p_final_phase,
        pod_6p_final_phase,
        pod_4p_final_seq,
        pod_6p_final_seq,
        pod_4p_sync_checksum,
        pod_6p_sync_checksum,
        pod_4p_framed_packets,
        pod_4p_framed_bytes,
        reconnect: ReconnectChecks {
            catchup_verified,
            grace_expiry_verified,
            malformed_token_rejected,
        },
        timeouts: TimeoutChecks {
            auto_pass_verified,
            elimination_verified,
            pause_verified,
        },
        security: SecurityAndBridgeChecks {
            zero_hidden_info_leaks,
            spectator_redaction_verified,
            politics_and_duel_bridged,
        },
        directory_audit_digest: host.directory_audit_digest(),
    }
}

/// Runs [`run_multiplayer_pod_server_showcase`] and returns pretty-printed JSON.
pub fn run_multiplayer_pod_server_showcase_json() -> Result<String, PodServerError> {
    let report = run_multiplayer_pod_server_showcase();
    serde_json::to_string_pretty(&report)
        .map_err(|err| PodServerError::Serialization(err.to_string()))
}
