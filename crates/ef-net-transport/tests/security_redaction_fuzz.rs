#![forbid(unsafe_code)]
//! Deterministic seeded fuzz/property integration tests for `ef-net-transport`
//! verifying 4-seat Commander + spectator hidden-information redaction,
//! post-reconnect resync wire-byte parity, PvPvE covert role isolation,
//! Fog-of-War perspective switching, and ASCII-safe labels/errors.

use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, DeltaOp, SeatZoneState,
    SyncEnvelopeKind, redact_seats_for_viewer, verify_delta_redaction, verify_redaction,
};
use ef_net_transport::{
    CommanderPodTransport, FOUR_SEATS, FaultConfig, FramedPacket, POD_SEAT_COUNT,
    PvPvEPodTransport, SEAT_COMMANDERS, SEAT_NAMES, SERVER_SEAT_ID, SplitMix64, TransportError,
    TransportPayload, build_four_seat_zone_states, decode_frame, encode_frame,
    verify_commander_packet_redaction, verify_pvpve_frame_redaction,
};
use ef_roguelike_pvpve::RedactedAllegianceView;

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack.windows(needle.len()).any(|w| w == needle)
}

fn assert_wire_zero_hidden_leak(
    wire: &[u8],
    authoritative: &[SeatZoneState],
    viewer_seat: Option<usize>,
    context: &str,
) {
    for seat in authoritative {
        for lib_card in &seat.library {
            assert!(
                !contains_bytes(wire, lib_card.as_bytes()),
                "{context}: library card '{lib_card}' leaked to viewer {viewer_seat:?}"
            );
        }
        for fd_card in &seat.exile_face_down {
            assert!(
                !contains_bytes(wire, fd_card.as_bytes()),
                "{context}: face-down exile card '{fd_card}' leaked to viewer {viewer_seat:?}"
            );
        }
        if viewer_seat != Some(seat.seat_index) {
            for hand_card in &seat.hand {
                assert!(
                    !contains_bytes(wire, hand_card.as_bytes()),
                    "{context}: seat {} hand card '{hand_card}' leaked to viewer {viewer_seat:?}",
                    seat.seat_index
                );
            }
        }
    }
}

fn build_fuzz_zone_states(seed: u64) -> Vec<SeatZoneState> {
    (0..POD_SEAT_COUNT)
        .map(|i| {
            let mut seat = SeatZoneState::new(i, SEAT_NAMES[i]);
            seat.command_zone = vec![SEAT_COMMANDERS[i].to_owned()];
            seat.hand = vec![
                format!("FUZZ_HAND_S{seed:06X}_P{i}_A"),
                format!("FUZZ_HAND_S{seed:06X}_P{i}_B"),
            ];
            seat.library = vec![
                format!("FUZZ_LIB_S{seed:06X}_P{i}_CANARY_0"),
                format!("FUZZ_LIB_S{seed:06X}_P{i}_CANARY_1"),
                format!("FUZZ_LIB_S{seed:06X}_P{i}_CANARY_2"),
            ];
            seat.exile_face_down = vec![format!("FUZZ_FD_S{seed:06X}_P{i}_CANARY")];
            seat
        })
        .collect()
}

fn apply_delta_local(seats: &mut [SeatZoneState], op: &DeltaOp) {
    match op {
        DeltaOp::DrawCard { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.library.retain(|c| c != card);
                s.hand.push(card.clone());
            }
        }
        DeltaOp::CastSpell { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.hand.retain(|c| c != card);
                s.stack.push(card.clone());
            }
        }
        DeltaOp::CastCommander { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.command_zone.retain(|c| c != card);
                s.stack.push(card.clone());
                s.commander_tax = s.commander_tax.saturating_add(2);
            }
        }
        DeltaOp::ResolvePermanent { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.stack.retain(|c| c != card);
                s.battlefield.push(card.clone());
            }
        }
        DeltaOp::DestroyToGraveyard { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.battlefield.retain(|c| c != card);
                s.graveyard.push(card.clone());
            }
        }
        DeltaOp::ExileFaceUp { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.battlefield.retain(|c| c != card);
                s.graveyard.retain(|c| c != card);
                s.exile_face_up.push(card.clone());
            }
        }
        DeltaOp::ExileFaceDown { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.library.retain(|c| c != card);
                s.exile_face_down.push(card.clone());
            }
        }
        DeltaOp::AdjustLife { seat, delta } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.life = s.life.saturating_add(*delta);
            }
        }
        DeltaOp::AdvanceTurn { .. } => {}
    }
}

#[test]
fn seeded_fuzz_128_turns_wire_redaction_fog_of_war_and_reconnects() {
    for seed in [0xF022_1783_0001_u64, 0xF022_1783_0002_u64] {
        let mut rng = SplitMix64::new(seed);
        let mut authoritative = build_fuzz_zone_states(seed);
        let mut coordinator = AuthoritativeSyncCoordinator::new(
            format!("fuzz-sync-{seed:x}"),
            authoritative.clone(),
            DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
            4,
        )
        .expect("coordinator");

        let mut disconnected = [false; POD_SEAT_COUNT];
        let mut seq = 1_u64;
        let mut next_card_id = 1_u64;

        // Initial full checkpoint scan across all 4 seats + spectator (`None`).
        let init_pkts = coordinator.emit_full_checkpoint().expect("checkpoint");
        for pkt in &init_pkts {
            let viewer = pkt.envelope.recipient_seat.expect("seat target");
            verify_commander_packet_redaction(&authoritative, viewer, pkt)
                .expect("init checkpoint redaction");
            let framed = FramedPacket::new(
                SERVER_SEAT_ID,
                seq,
                0,
                TransportPayload::SyncFrame(pkt.clone()),
            )
            .expect("frame");
            seq += 1;
            let wire = encode_frame(&framed).expect("encode");
            let _ = decode_frame(&wire).expect("decode");
            assert_wire_zero_hidden_leak(&wire, &authoritative, Some(viewer), "init-checkpoint");
        }
        let init_spec = redact_seats_for_viewer(&authoritative, None);
        verify_redaction(&authoritative, None, &init_spec, false).expect("init spectator");
        let spec_wire = serde_json::to_vec(&init_spec).expect("spec json");
        assert_wire_zero_hidden_leak(&spec_wire, &authoritative, None, "init-spectator");

        // 128 randomized turns with Fog-of-War perspective switches & reconnect resyncs.
        for turn in 0..128_u64 {
            let seat_idx = (rng.next_u64() as usize) % POD_SEAT_COUNT;
            let action_kind = (rng.next_u64() as usize) % 7;

            match action_kind {
                0 => {
                    // Add a hidden draw op using a unique card token (simulating library -> hand).
                    let card = format!("FUZZ_DRAW_S{seed:06X}_T{turn}_P{seat_idx}_{next_card_id}");
                    next_card_id += 1;
                    let ops = vec![DeltaOp::DrawCard {
                        seat: seat_idx,
                        card,
                    }];
                    for op in &ops {
                        apply_delta_local(&mut authoritative, op);
                    }
                    let pkts = coordinator.apply_delta(1, ops.clone()).expect("draw delta");
                    for pkt in &pkts {
                        let viewer = pkt.envelope.recipient_seat.expect("seat");
                        verify_commander_packet_redaction(&authoritative, viewer, pkt)
                            .expect("draw delta redaction");
                        let framed = FramedPacket::new(
                            SERVER_SEAT_ID,
                            seq,
                            0,
                            TransportPayload::SyncFrame(pkt.clone()),
                        )
                        .expect("frame");
                        seq += 1;
                        let wire = encode_frame(&framed).expect("encode");
                        assert_wire_zero_hidden_leak(&wire, &authoritative, Some(viewer), "draw");
                    }
                    let redacted_ops: Vec<_> =
                        ops.iter().map(|op| op.redact_for_viewer(None)).collect();
                    verify_delta_redaction(None, &redacted_ops).expect("spec draw delta");
                }
                1 => {
                    // Face-down exile secret card must never leak to ANY seat or spectator.
                    let card = format!("FUZZ_FD_S{seed:06X}_T{turn}_P{seat_idx}_{next_card_id}");
                    next_card_id += 1;
                    let ops = vec![DeltaOp::ExileFaceDown {
                        seat: seat_idx,
                        card,
                    }];
                    for op in &ops {
                        apply_delta_local(&mut authoritative, op);
                    }
                    let pkts = coordinator
                        .apply_delta(1, ops.clone())
                        .expect("exile fd delta");
                    for pkt in &pkts {
                        let viewer = pkt.envelope.recipient_seat.expect("seat");
                        verify_commander_packet_redaction(&authoritative, viewer, pkt)
                            .expect("fd delta redaction");
                        let framed = FramedPacket::new(
                            SERVER_SEAT_ID,
                            seq,
                            0,
                            TransportPayload::SyncFrame(pkt.clone()),
                        )
                        .expect("frame");
                        seq += 1;
                        let wire = encode_frame(&framed).expect("encode");
                        assert_wire_zero_hidden_leak(&wire, &authoritative, Some(viewer), "fd");
                    }
                    let spec_ops: Vec<_> =
                        ops.iter().map(|op| op.redact_for_viewer(None)).collect();
                    let spec_wire = serde_json::to_vec(&spec_ops).expect("spec ops");
                    assert_wire_zero_hidden_leak(&spec_wire, &authoritative, None, "fd-spectator");
                }
                2 | 3 => {
                    // Public life / turn progression delta.
                    let life_delta = if turn % 2 == 0 { -2 } else { 1 };
                    let ops = vec![
                        DeltaOp::AdjustLife {
                            seat: seat_idx,
                            delta: life_delta,
                        },
                        DeltaOp::AdvanceTurn {
                            turn_number: turn as u32 + 1,
                            active_seat: seat_idx,
                        },
                    ];
                    for op in &ops {
                        apply_delta_local(&mut authoritative, op);
                    }
                    let pkts = coordinator.apply_delta(1, ops).expect("life delta");
                    for pkt in &pkts {
                        let viewer = pkt.envelope.recipient_seat.expect("seat");
                        verify_commander_packet_redaction(&authoritative, viewer, pkt)
                            .expect("life delta redaction");
                        let framed = FramedPacket::new(
                            SERVER_SEAT_ID,
                            seq,
                            0,
                            TransportPayload::SyncFrame(pkt.clone()),
                        )
                        .expect("frame");
                        seq += 1;
                        let wire = encode_frame(&framed).expect("encode");
                        assert_wire_zero_hidden_leak(&wire, &authoritative, Some(viewer), "life");
                    }
                }
                4 => {
                    // Disconnect or reconnect seat (testing full post-reconnect resync wire bytes).
                    if disconnected[seat_idx] {
                        let catchup = coordinator.reconnect_seat(seat_idx).expect("reconnect");
                        assert_eq!(catchup.envelope.kind, SyncEnvelopeKind::ReconnectCatchUp);
                        disconnected[seat_idx] = false;
                        verify_commander_packet_redaction(&authoritative, seat_idx, &catchup)
                            .expect("reconnect redaction");
                        let framed = FramedPacket::new(
                            SERVER_SEAT_ID,
                            seq,
                            0,
                            TransportPayload::SyncFrame(catchup),
                        )
                        .expect("frame");
                        seq += 1;
                        let wire = encode_frame(&framed).expect("encode");
                        let _ = decode_frame(&wire).expect("decode");
                        assert_wire_zero_hidden_leak(
                            &wire,
                            &authoritative,
                            Some(seat_idx),
                            "post-reconnect-resync",
                        );
                    } else {
                        coordinator.disconnect_seat(seat_idx).expect("disconnect");
                        disconnected[seat_idx] = true;
                    }
                }
                _ => {
                    // Fog-of-War perspective switch across all 4 seats + spectator (`None`).
                    let perspective = match (rng.next_u64() as usize) % 5 {
                        0 => Some(0),
                        1 => Some(1),
                        2 => Some(2),
                        3 => Some(3),
                        _ => None,
                    };
                    let views = redact_seats_for_viewer(&authoritative, perspective);
                    verify_redaction(&authoritative, perspective, &views, false)
                        .expect("fog perspective redaction");
                    let wire = serde_json::to_vec(&views).expect("views json");
                    assert_wire_zero_hidden_leak(&wire, &authoritative, perspective, "fog-switch");
                }
            }
        }

        // Reconnect all remaining disconnected seats and verify final resync wire bytes.
        for (seat_idx, is_disc) in disconnected.iter_mut().enumerate() {
            if *is_disc {
                let catchup = coordinator
                    .reconnect_seat(seat_idx)
                    .expect("final reconnect");
                assert_eq!(catchup.envelope.kind, SyncEnvelopeKind::ReconnectCatchUp);
                *is_disc = false;
                verify_commander_packet_redaction(&authoritative, seat_idx, &catchup)
                    .expect("final reconnect redaction");
                let framed =
                    FramedPacket::new(SERVER_SEAT_ID, seq, 0, TransportPayload::SyncFrame(catchup))
                        .expect("frame");
                seq += 1;
                let wire = encode_frame(&framed).expect("encode");
                assert_wire_zero_hidden_leak(
                    &wire,
                    &authoritative,
                    Some(seat_idx),
                    "final-reconnect",
                );
            }
        }
    }
}

#[test]
fn seeded_fuzz_commander_pod_chaos_reconnect_converges_with_zero_leaks() {
    let mut pod =
        CommanderPodTransport::new("fuzz-pod-chaos", 0xBEEF_1783, FaultConfig::moderate())
            .expect("pod");
    let _ = pod.broadcast_checkpoint().expect("checkpoint");
    let _ = pod.recover_all_seats().expect("recover");

    let mut rng = SplitMix64::new(0xCAFE_1783);
    let mut disconnected = [false; POD_SEAT_COUNT];
    let mut saved_acks = [0_u64; POD_SEAT_COUNT];

    for turn in 0..40_u64 {
        let seat = (rng.next_u64() as usize) % POD_SEAT_COUNT;
        if turn % 7 == 3 {
            if disconnected[seat] {
                // Forged token must always fail closed before valid reconnect succeeds.
                let err = pod
                    .reconnect_seat(seat, saved_acks[seat], "forged-fuzz-token")
                    .expect_err("forged token must be rejected");
                assert!(matches!(err, TransportError::ReconnectRejected { .. }));

                let tok = pod.clients[seat].resume_token.clone().expect("token");
                let _ = pod
                    .reconnect_seat(seat, saved_acks[seat], &tok)
                    .expect("valid reconnect");
                disconnected[seat] = false;
            } else {
                saved_acks[seat] = pod.disconnect_seat(seat).expect("disconnect");
                disconnected[seat] = true;
            }
        } else {
            let ops = vec![
                DeltaOp::AdjustLife {
                    seat,
                    delta: if turn % 2 == 0 { -1 } else { 1 },
                },
                DeltaOp::ExileFaceDown {
                    seat,
                    card: format!("POD_FD_CANARY_T{turn}_S{seat}"),
                },
            ];
            let _ = pod.apply_and_broadcast_delta(1, ops).expect("delta");
        }
    }

    // Reconnect any disconnected seats and verify exact checksum parity + own-hand isolation.
    for (seat, is_disc) in disconnected.iter_mut().enumerate() {
        if *is_disc {
            let tok = pod.clients[seat].resume_token.clone().expect("token");
            let _ = pod
                .reconnect_seat(seat, saved_acks[seat], &tok)
                .expect("final reconnect");
            *is_disc = false;
        }
    }
    let _ = pod.recover_all_seats().expect("recover all");
    let _ = pod.verify_convergence().expect("convergence");

    let reference = build_four_seat_zone_states();
    for seat in 0..POD_SEAT_COUNT {
        let own_hand = &pod.clients[seat].own_hand;
        for (other, ref_seat) in reference.iter().enumerate().take(POD_SEAT_COUNT) {
            if other != seat {
                for card in &ref_seat.hand {
                    assert!(
                        !own_hand.contains(card),
                        "seat {seat} retained opponent {other} card '{card}'"
                    );
                }
            }
            for lib_card in &ref_seat.library {
                assert!(
                    !own_hand.contains(lib_card),
                    "seat {seat} retained library card '{lib_card}'"
                );
            }
            for fd_card in &ref_seat.exile_face_down {
                assert!(
                    !own_hand.contains(fd_card),
                    "seat {seat} retained face-down card '{fd_card}'"
                );
            }
        }
    }
}

#[test]
fn seeded_fuzz_pvpve_covert_redaction_and_overt_reveal_100_rounds() {
    for seed in [0x9911_1783_u64, 0x9922_1783_u64] {
        let mut pod = PvPvEPodTransport::new(seed).expect("pvpve pod");
        let mut rng = SplitMix64::new(seed ^ 0x55AA_55AA);
        let secret_probe = "raccoon-secret-canary";

        for round in 0..55_u64 {
            let actor = (rng.next_u64() as usize) % POD_SEAT_COUNT;
            if round < 40 {
                if round % 5 == 0 {
                    let _ = pod.covert_skim(1);
                } else {
                    let _ = pod.coop_attack_boss(actor, 1);
                }
                let _ = pod.broadcast_redacted_frames().expect("covert frame");
                for (seat_idx, &viewer_id) in FOUR_SEATS.iter().enumerate() {
                    let frame = pod.clients[seat_idx]
                        .observed_raid_frame
                        .as_ref()
                        .expect("frame");
                    let wire = serde_json::to_vec(frame).expect("json");
                    verify_pvpve_frame_redaction(
                        seat_idx,
                        pod.betrayer_seat,
                        false,
                        secret_probe,
                        &wire,
                        frame,
                    )
                    .expect("covert redaction");
                    if viewer_id != pod.betrayer_seat {
                        assert!(matches!(
                            frame.pvpve_view.seats.get(&pod.betrayer_seat),
                            Some(RedactedAllegianceView::LoyalistOrUnproven { .. })
                        ));
                    }
                }
            } else {
                if !pod.is_overt {
                    let _ = pod.reveal_overt_betrayal().expect("overt betrayal");
                }
                let _ = pod.broadcast_redacted_frames().expect("overt frame");
                for seat_idx in 0..POD_SEAT_COUNT {
                    let frame = pod.clients[seat_idx]
                        .observed_raid_frame
                        .as_ref()
                        .expect("overt frame");
                    let wire = serde_json::to_vec(frame).expect("json");
                    verify_pvpve_frame_redaction(
                        seat_idx,
                        pod.betrayer_seat,
                        true,
                        secret_probe,
                        &wire,
                        frame,
                    )
                    .expect("overt redaction");
                }
            }
        }
    }
}

#[test]
fn ef_net_transport_labels_and_errors_are_ascii_safe() {
    for name in SEAT_NAMES {
        assert!(name.is_ascii(), "non-ASCII seat name: {name}");
    }
    for cmdr in SEAT_COMMANDERS {
        assert!(cmdr.is_ascii(), "non-ASCII commander name: {cmdr}");
    }
    let samples = [
        TransportError::InvalidSeatId { got: 9 },
        TransportError::RedactionLeak {
            viewer_seat: 1,
            detail: "hidden card leak".to_owned(),
        },
        TransportError::ReconnectRejected {
            seat_index: 2,
            reason: "resume token mismatch".to_owned(),
        },
        TransportError::StateDesync {
            seat_index: 0,
            expected: 11,
            actual: 22,
        },
    ];
    for err in samples {
        let msg = err.to_string();
        assert!(msg.is_ascii(), "non-ASCII error message: {msg}");
    }
}
