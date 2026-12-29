#![forbid(unsafe_code)]
//! Authoritative multiplayer Commander delta-snapshot sync, reconnect catch-up, and auto-recovery.

pub mod coordinator;
pub mod protocol;
#[cfg(feature = "bevy-replicon-plugin")]
pub mod replicon_plugin;
pub mod session_sequence_and_delta_bounds;

pub use coordinator::{
    AuthoritativeSyncCoordinator, ClientSyncCursor, DeltaLogEntry, RecoveryChecks, RedactionChecks,
    SeatConnectionStatus, SessionSyncReport, SpectatorCursor, SyncCheckpoint,
    run_net_session_sync_showcase,
};
pub use protocol::{
    DEFAULT_CHECKPOINT_INTERVAL, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, DeltaOp,
    MAX_SYNC_COMMANDER_SEATS, MIN_SYNC_COMMANDER_SEATS, RedactedDeltaOp, RedactedSeatState,
    SeatZoneState, SessionSyncEnvelope, SyncEnvelopeKind, SyncError, SyncPacket,
    compute_authoritative_checksum, compute_payload_digest, redact_seats_for_viewer,
    verify_delta_redaction, verify_redaction,
};
#[cfg(feature = "bevy-replicon-plugin")]
pub use replicon_plugin::{
    ProjectedTierEntities, SessionSyncCardBackCount, SessionSyncCoordinatorResource,
    SessionSyncPrivateFaceDown, SessionSyncPrivateHand, SessionSyncPublicHeader,
    SessionSyncPublicSeat, SessionSyncRepliconPlugin, SessionSyncRepliconProtocolPlugin,
    SessionSyncSecurityMetrics, SessionSyncServerLibrary, SessionSyncServerSecretToken,
    SessionSyncTier2Filter, SessionSyncTier3Filter, audit_session_sync_tier2_filter_guard,
    audit_session_sync_tier3_isolation, build_session_sync_replicon_app, fail_closed_owner_filter,
    project_seat_zones_to_world, seat_id_checked, spawn_session_private_face_down,
    spawn_session_private_hand, spawn_session_public_header,
};
pub use session_sequence_and_delta_bounds::{
    MAX_DELTA_BYTES, MAX_IN_FLIGHT_PACKETS, MIN_DELTA_BYTES,
    SESSION_SYNC_BOUNDS_KANI_HARNESS_COUNT, SessionPacketFlowState, SessionSyncBoundsError,
    advance_session_seq_pure, check_packet_flow_conservation_pure, checked_next_seq_pure,
    clamp_delta_bytes_pure, validate_delta_bytes_pure,
};

#[cfg(test)]
mod tests {
    use super::*;
    use ef_commander_lobby::{PowerBracket, RoomPhase};
    use ef_net_commander::BetrayalModeFlag;
    use ef_spectator_broadcast_ui::SpectatorOverlayMode;

    fn make_pod(count: usize) -> Vec<SeatZoneState> {
        (0..count)
            .map(|i| {
                let mut seat = SeatZoneState::new(i, format!("Seat {i}"));
                seat.command_zone = vec![format!("Commander {i}")];
                seat.hand = vec![format!("SecretHand_{i}"), format!("ManaRock_{i}")];
                seat.library = vec![format!("SecretLib_{i}"), format!("SecretDraw_{i}")];
                seat.exile_face_down = vec![format!("SecretFaceDown_{i}")];
                seat
            })
            .collect()
    }

    fn make_coordinator(count: usize) -> AuthoritativeSyncCoordinator {
        AuthoritativeSyncCoordinator::new(
            format!("pod-{count}p"),
            make_pod(count),
            DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
            2,
        )
        .expect("valid coordinator")
    }

    #[test]
    fn rejects_invalid_seat_counts() {
        for bad_count in [0usize, 1, 2, 3, 7, 10] {
            let err = AuthoritativeSyncCoordinator::new("bad", make_pod(bad_count), 30, 2)
                .expect_err("seat count outside 4..=6 must fail");
            assert!(matches!(err, SyncError::InvalidSeatCount { count, .. } if count == bad_count));
        }
    }

    #[test]
    fn accepts_four_to_six_player_pods() {
        for count in 4..=6 {
            let coord = make_coordinator(count);
            assert_eq!(coord.seat_count(), count);
            assert_eq!(coord.power_bracket(), PowerBracket::Upgraded3);
        }
    }

    #[test]
    fn emitted_envelopes_have_strictly_monotonic_sequences() {
        let mut coord = make_coordinator(4);
        let _ = coord.emit_full_checkpoint().expect("checkpoint");
        let _ = coord
            .apply_delta(4, vec![DeltaOp::AdjustLife { seat: 1, delta: -3 }])
            .expect("delta 1");
        let _ = coord
            .apply_delta(
                4,
                vec![DeltaOp::DrawCard {
                    seat: 0,
                    card: "SecretDraw_0".to_owned(),
                }],
            )
            .expect("delta 2");
        AuthoritativeSyncCoordinator::validate_monotonic_sequence(coord.emitted_envelopes())
            .expect("sequence must be strictly monotonic");

        let mut bad = coord.emitted_envelopes().to_vec();
        bad[1].seq = bad[0].seq;
        let err = AuthoritativeSyncCoordinator::validate_monotonic_sequence(&bad)
            .expect_err("regressed sequence must fail");
        assert!(matches!(err, SyncError::SequenceRegression { .. }));
    }

    #[test]
    fn envelope_validate_against_rejects_regression_unredacted_and_checksum() {
        let env = SessionSyncEnvelope {
            seq: 5,
            kind: SyncEnvelopeKind::DeltaEvent,
            recipient_seat: Some(0),
            state_checksum: 0xAA,
            hidden_zones_redacted: true,
            payload_digest: 0xBB,
            delta_ops_count: 1,
        };
        assert!(env.validate_against(Some(4), 0xAA).is_ok());
        assert!(matches!(
            env.validate_against(Some(5), 0xAA),
            Err(SyncError::SequenceRegression {
                expected_after: 5,
                got: 5
            })
        ));
        assert!(matches!(
            env.validate_against(Some(4), 0xCC),
            Err(SyncError::ChecksumMismatch {
                seat: Some(0),
                expected: 0xCC,
                got: 0xAA
            })
        ));
        let mut unredacted = env;
        unredacted.hidden_zones_redacted = false;
        assert!(matches!(
            unredacted.validate_against(Some(4), 0xAA),
            Err(SyncError::UnredactedHiddenZone { .. })
        ));
    }

    #[test]
    fn per_seat_checkpoint_redacts_opponent_hands_libraries_and_face_down_exiles() {
        let mut coord = make_coordinator(5);
        let packets = coord.emit_full_checkpoint().expect("checkpoint");
        assert_eq!(packets.len(), 5);
        for pkt in &packets {
            let viewer = pkt.envelope.recipient_seat.expect("seat viewer");
            assert!(pkt.envelope.hidden_zones_redacted);
            assert!(pkt.exposes_card_name(&format!("SecretHand_{viewer}")));
            for other in 0..5 {
                if other != viewer {
                    assert!(!pkt.exposes_card_name(&format!("SecretHand_{other}")));
                }
                assert!(!pkt.exposes_card_name(&format!("SecretLib_{other}")));
                assert!(!pkt.exposes_card_name(&format!("SecretFaceDown_{other}")));
            }
            coord.audit_packet(pkt).expect("audit must pass");
        }
    }

    #[test]
    fn redaction_verifier_rejects_opponent_hand_leak() {
        let mut coord = make_coordinator(4);
        let mut packets = coord.emit_full_checkpoint().expect("checkpoint");
        let pkt = &mut packets[0]; // viewer 0
        pkt.views[1].own_hand = Some(vec!["SecretHand_1".to_owned()]);
        let err = coord
            .audit_packet(pkt)
            .expect_err("opponent hand leak must be rejected");
        assert!(matches!(
            err,
            SyncError::UnredactedHiddenZone {
                recipient_seat: Some(0),
                leaked_owner_seat: 1,
                ..
            }
        ));
        assert_eq!(coord.redaction_leaks_blocked(), 1);
    }

    #[test]
    fn redaction_verifier_rejects_library_and_face_down_exile_leaks() {
        let mut coord = make_coordinator(4);
        let mut packets = coord.emit_full_checkpoint().expect("checkpoint");
        let pkt = &mut packets[0];
        pkt.views[0].battlefield.push("SecretLib_0".to_owned());
        let err = coord
            .audit_packet(pkt)
            .expect_err("library leak must be rejected");
        assert!(matches!(err, SyncError::UnredactedHiddenZone { .. }));

        let mut packets2 = coord.emit_full_checkpoint().expect("checkpoint");
        let pkt2 = &mut packets2[0];
        pkt2.views[2].stack.push("SecretFaceDown_2".to_owned());
        let err2 = coord
            .audit_packet(pkt2)
            .expect_err("face-down exile leak must be rejected");
        assert!(matches!(err2, SyncError::UnredactedHiddenZone { .. }));
        assert_eq!(coord.redaction_leaks_blocked(), 2);
    }

    #[test]
    fn redaction_verifier_rejects_unredacted_draw_and_exile_deltas() {
        let draw_leak = vec![RedactedDeltaOp::DrawCard {
            seat: 1,
            card: Some("SecretDraw_1".to_owned()),
        }];
        assert!(matches!(
            verify_delta_redaction(Some(0), &draw_leak),
            Err(SyncError::UnredactedHiddenZone {
                leaked_owner_seat: 1,
                ..
            })
        ));
        assert!(verify_delta_redaction(Some(1), &draw_leak).is_ok());

        let exile_leak = vec![RedactedDeltaOp::ExileFaceDown {
            seat: 0,
            card: Some("SecretFaceDown_0".to_owned()),
        }];
        assert!(matches!(
            verify_delta_redaction(Some(0), &exile_leak),
            Err(SyncError::UnredactedHiddenZone { .. })
        ));
    }

    #[test]
    fn delta_events_redact_draw_and_exile_face_down_per_seat() {
        let mut coord = make_coordinator(4);
        let _ = coord.emit_full_checkpoint().expect("checkpoint");
        let packets = coord
            .apply_delta(
                3,
                vec![
                    DeltaOp::DrawCard {
                        seat: 2,
                        card: "SecretDraw_2".to_owned(),
                    },
                    DeltaOp::ExileFaceDown {
                        seat: 2,
                        card: "SecretLib_2".to_owned(),
                    },
                ],
            )
            .expect("delta");
        for pkt in &packets {
            let viewer = pkt.envelope.recipient_seat.expect("seat");
            assert_eq!(pkt.envelope.delta_ops_count, 2);
            if viewer == 2 {
                assert!(pkt.exposes_card_name("SecretDraw_2"));
            } else {
                assert!(!pkt.exposes_card_name("SecretDraw_2"));
            }
            assert!(!pkt.exposes_card_name("SecretLib_2"));
            coord.audit_packet(pkt).expect("delta audit");
        }
    }

    #[test]
    fn disconnect_and_reconnect_delivers_checkpoint_plus_delta_tail() {
        let mut coord = make_coordinator(4);
        let _ = coord.emit_full_checkpoint().expect("checkpoint");
        coord.disconnect_seat(3).expect("disconnect seat 3");
        assert!(matches!(
            coord.client_cursor(3).expect("cursor").status,
            SeatConnectionStatus::Disconnected { .. }
        ));

        let delta_a = coord
            .apply_delta(
                5,
                vec![DeltaOp::CastSpell {
                    seat: 0,
                    card: "ManaRock_0".to_owned(),
                }],
            )
            .expect("delta a");
        assert!(delta_a.iter().all(|p| p.envelope.recipient_seat != Some(3)));

        let _ = coord
            .apply_delta(
                5,
                vec![
                    DeltaOp::ResolvePermanent {
                        seat: 0,
                        card: "ManaRock_0".to_owned(),
                    },
                    DeltaOp::AdjustLife { seat: 3, delta: -5 },
                ],
            )
            .expect("delta b");

        let catchup = coord.reconnect_seat(3).expect("reconnect seat 3");
        assert_eq!(catchup.envelope.kind, SyncEnvelopeKind::ReconnectCatchUp);
        assert!(catchup.checkpoint_seq.is_some());
        assert_eq!(catchup.delta_ops.len(), 3);
        assert_eq!(
            catchup.envelope.state_checksum,
            coord.authoritative_checksum()
        );
        assert!(catchup.exposes_card_name("SecretHand_3"));
        assert!(!catchup.exposes_card_name("SecretHand_0"));
        assert_eq!(coord.client_cursor(3).expect("cursor").reconnect_count, 1);
    }

    #[test]
    fn reconnect_without_checkpoint_fails_cleanly() {
        let mut coord = make_coordinator(4);
        let err = coord
            .reconnect_seat(1)
            .expect_err("reconnect without checkpoint must fail");
        assert!(matches!(err, SyncError::NoCheckpointAvailable { seat: 1 }));
    }

    #[test]
    fn desync_detection_emits_recovery_converging_to_server_checksum() {
        let mut coord = make_coordinator(4);
        let _ = coord.emit_full_checkpoint().expect("checkpoint");
        let _ = coord
            .apply_delta(2, vec![DeltaOp::AdjustLife { seat: 0, delta: -7 }])
            .expect("delta");

        let authoritative = coord.authoritative_checksum();
        assert!(
            coord
                .verify_client_checksum(1, authoritative)
                .expect("matching checksum")
                .is_none()
        );

        let recovery = coord
            .verify_client_checksum(1, authoritative ^ 0x1234_5678)
            .expect("recovery check")
            .expect("must emit desync recovery");
        assert_eq!(recovery.envelope.kind, SyncEnvelopeKind::DesyncRecovery);
        assert_eq!(recovery.envelope.state_checksum, authoritative);
        assert_eq!(coord.desyncs_detected(), 1);
        assert_eq!(coord.client_cursor(1).expect("cursor").desync_recoveries, 1);
        assert!(!recovery.exposes_card_name("SecretHand_0"));
        assert!(recovery.exposes_card_name("SecretHand_1"));
    }

    #[test]
    fn desync_check_rejects_disconnected_and_unknown_seats() {
        let mut coord = make_coordinator(4);
        let _ = coord.emit_full_checkpoint().expect("checkpoint");
        coord.disconnect_seat(2).expect("disconnect");
        assert!(matches!(
            coord.verify_client_checksum(2, 0),
            Err(SyncError::SeatDisconnected { seat: 2 })
        ));
        assert!(matches!(
            coord.verify_client_checksum(9, 0),
            Err(SyncError::UnknownSeat {
                seat: 9,
                seat_count: 4
            })
        ));
    }

    #[test]
    fn six_player_drop_in_spectator_respects_delay_and_redaction() {
        let mut coord = make_coordinator(6);
        let _ = coord.emit_full_checkpoint().expect("checkpoint");
        coord
            .join_spectator("drop-in-public", SpectatorOverlayMode::DelayRedacted)
            .expect("join public");
        coord
            .join_spectator(
                "caster-booth",
                SpectatorOverlayMode::CasterHandRevealDelayed,
            )
            .expect("join caster");

        let _ = coord
            .apply_delta(
                10,
                vec![DeltaOp::DestroyToGraveyard {
                    seat: 5,
                    card: "ManaRock_5".to_owned(),
                }],
            )
            .expect("delta");

        assert!(
            coord
                .poll_spectator("drop-in-public")
                .expect("poll")
                .is_none()
        );
        let violation = coord
            .request_spectator_frame_at("drop-in-public", 0)
            .expect_err("early frame request must violate delay");
        assert!(matches!(
            violation,
            SyncError::SpectatorDelayViolation { .. }
        ));

        coord.advance_ticks(u64::from(DEFAULT_SYNC_SPECTATOR_DELAY_TICKS));

        let public_pkt = coord
            .poll_spectator("drop-in-public")
            .expect("public poll")
            .expect("public frame ready");
        assert!(public_pkt.envelope.is_spectator());
        assert_eq!(public_pkt.envelope.kind, SyncEnvelopeKind::SpectatorDelayed);
        for seat in 0..6 {
            assert!(!public_pkt.exposes_card_name(&format!("SecretHand_{seat}")));
            assert!(!public_pkt.exposes_card_name(&format!("SecretLib_{seat}")));
            assert!(!public_pkt.exposes_card_name(&format!("SecretFaceDown_{seat}")));
        }

        let caster_pkt = coord
            .poll_spectator("caster-booth")
            .expect("caster poll")
            .expect("caster frame ready");
        assert!(caster_pkt.exposes_card_name("SecretHand_0"));
        assert!(!caster_pkt.exposes_card_name("SecretLib_0"));
        assert!(!caster_pkt.exposes_card_name("SecretFaceDown_0"));
        assert_eq!(
            coord
                .spectator_cursor("drop-in-public")
                .expect("cursor")
                .frames_delivered,
            1
        );
    }

    #[test]
    fn betrayal_mode_and_room_phase_affect_authoritative_checksum() {
        let seats = make_pod(4);
        let c1 = compute_authoritative_checksum(
            &seats,
            0,
            1,
            RoomPhase::InMatch,
            BetrayalModeFlag::PureCoOp,
        );
        let c2 = compute_authoritative_checksum(
            &seats,
            0,
            1,
            RoomPhase::InMatch,
            BetrayalModeFlag::PvPvEEnabled,
        );
        let c3 = compute_authoritative_checksum(
            &seats,
            0,
            1,
            RoomPhase::PostGame,
            BetrayalModeFlag::PureCoOp,
        );
        assert_ne!(c1, c2);
        assert_ne!(c1, c3);
    }

    #[test]
    fn showcase_is_deterministic_and_passes_all_checks() {
        let first = run_net_session_sync_showcase();
        let second = run_net_session_sync_showcase();
        assert_eq!(first, second);
        assert_eq!(first.player_count, 4);
        assert_eq!(first.spectator_count, 1);
        assert!(first.redaction.per_seat_redacted);
        assert!(first.redaction.zero_opponent_leaks);
        assert!(first.redaction.spectator_delay_gated);
        assert!(first.recovery.monotonic_seq);
        assert!(first.recovery.reconnect_converged);
        assert!(first.recovery.desync_recovered);
        assert_eq!(first.sample_envelopes.len(), 5);
    }

    #[test]
    fn report_and_envelope_roundtrip_through_serde_json() {
        let report = run_net_session_sync_showcase();
        let json = serde_json::to_string_pretty(&report).expect("serialize report");
        let decoded: SessionSyncReport = serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(decoded, report);
    }
}
