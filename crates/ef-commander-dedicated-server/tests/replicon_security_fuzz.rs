#![forbid(unsafe_code)]
#![cfg(feature = "bevy-replicon-plugin")]
//! Deterministic seeded multi-seat `bevy_replicon 0.45.11` 3-Tier Information Security,
//! Fog-of-War perspective switching, and reconnect resync redaction fuzz suite.

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_commander_dedicated_server::{
    DedicatedRoomSummary, DedicatedServerAdminSecret, DedicatedServerRepliconConfig,
    DedicatedServerRepliconState, build_dedicated_server_replicon_app, deny_all_visibility_filter,
};
use ef_commander_live_session::SessionPhase;
use ef_core::prng::SplitMix64;
use ef_replicon_commander_sync::{
    AuthoritativeLibraryDeck, ClientSeat, CommanderNetAction, HiddenRngSeed,
    PrivateAllianceWhisper, PrivateFaceDownSecret, PrivateHandCard, PrivateScryBuffer,
    PublicBattlefieldPermanent, PublicCardBackCount, PublicTurnPhase, ReconnectSecretToken,
    SeatVisibilityFilter, SecretCanary, SecurityAuditLog, SecurityViolationKind, ServerWireCapture,
    SpectatorClient, audit_wire_matrix, find_canary_leak, spawn_private_alliance_whisper,
    spawn_private_face_down_secret, spawn_private_hand_card, spawn_private_scry_buffer,
};
use ef_replicon_transport::ServerTransportEvent;
use ef_table_chat_whispers::{COMMANDER_SEAT_COUNT, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId};

fn next_usize_mod(rng: &mut SplitMix64, bound: usize) -> usize {
    if bound == 0 {
        return 0;
    }
    (rng.next_u64() as usize) % bound
}

const ALL_SEATS: [SeatId; COMMANDER_SEAT_COUNT as usize] = [SEAT_0, SEAT_1, SEAT_2, SEAT_3];

fn run_three_tier_fuzz(seed: u64, turns: usize) {
    let mut rng = SplitMix64::new(seed);
    let mut app = build_dedicated_server_replicon_app(DedicatedServerRepliconConfig::headless());
    app.world_mut()
        .resource_mut::<NextState<ServerState>>()
        .as_mut()
        .set_if_different(ServerState::Running);

    let mut seat_entities = [Entity::PLACEHOLDER; 4];
    let mut seat_conn_gen = [0_u64; 4];
    let mut seat_history: Vec<(String, Option<u8>, Entity)> = Vec::new();
    let mut next_net_id = 1_000_u64;

    for (idx, slot) in seat_entities.iter_mut().enumerate() {
        let entity = app
            .world_mut()
            .spawn(ConnectedClient { max_size: 1200 })
            .id();
        *slot = entity;
        seat_history.push((format!("seat-{idx}-conn-0"), Some(idx as u8), entity));
        let mut events = app
            .world_mut()
            .resource_mut::<Messages<ServerTransportEvent>>();
        events.write(ServerTransportEvent::ClientAuthenticated {
            seat: idx as u8,
            network_id: next_net_id,
            entity,
        });
        next_net_id += 1;
    }

    // Two spectators (AuthorizedClient + SpectatorClient, NO ClientSeat).
    let spectator_a = app
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            SpectatorClient,
        ))
        .id();
    let spectator_b = app
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            SpectatorClient,
        ))
        .id();

    // Unauthorized out-of-range seat probe (MUST fail closed with 0 bytes).
    let invalid_probe = app
        .world_mut()
        .spawn(ConnectedClient { max_size: 1200 })
        .id();
    {
        let mut events = app
            .world_mut()
            .resource_mut::<Messages<ServerTransportEvent>>();
        events.write(ServerTransportEvent::ClientAuthenticated {
            seat: 7,
            network_id: 99_997,
            entity: invalid_probe,
        });
    }

    let mut canaries: Vec<SecretCanary> = Vec::new();
    let mut pub_canaries: Vec<Vec<u8>> = Vec::new();
    let mut expected_invalid_bindings = 1_u64;
    let mut expected_admin_stripped = 0_u64;
    let mut expected_reconnects = 0_u64;

    // Seed Tier-3 secrets that must NEVER appear on any wire across all turns and resyncs.
    let admin_secret_text = format!("T3_ADMIN_S{seed:08X}_MASTER");
    let admin_entity = app
        .world_mut()
        .spawn((
            Replicated,
            DedicatedServerAdminSecret {
                room_id: "FUZZ_ROOM_MAIN".to_owned(),
                admin_token_secret: admin_secret_text.clone(),
            },
        ))
        .id();
    expected_admin_stripped += 1;
    canaries.push(SecretCanary {
        label: "t3_admin_master".to_owned(),
        bytes: admin_secret_text.into_bytes(),
        authorized_seat_mask: 0,
    });

    let rng_tag = format!("T3_RNGSEED_S{seed:08X}_ENTROPY");
    let rng_entity = app
        .world_mut()
        .spawn((
            Replicated,
            HiddenRngSeed {
                seed_value: seed ^ 0xA5A5_5A5A_1234_5678,
                seed_bytes: rng_tag.clone().into_bytes(),
                audit_tag: rng_tag.clone(),
            },
        ))
        .id();
    canaries.push(SecretCanary {
        label: "t3_hidden_rng_seed".to_owned(),
        bytes: rng_tag.into_bytes(),
        authorized_seat_mask: 0,
    });

    let mut lib_entities = Vec::new();
    let mut token_entities = Vec::new();
    for (idx, seat) in ALL_SEATS.into_iter().enumerate() {
        let lib_card = format!("T3_LIBORDER_S{seed:08X}_SEAT{idx}_TOP");
        let lib_ent = app
            .world_mut()
            .spawn((
                Replicated,
                AuthoritativeLibraryDeck {
                    owner: seat,
                    ordered_card_names: vec![lib_card.clone()],
                    shuffle_revision: idx as u64 + 1,
                },
            ))
            .id();
        lib_entities.push(lib_ent);
        canaries.push(SecretCanary {
            label: format!("t3_library_seat{idx}"),
            bytes: lib_card.into_bytes(),
            authorized_seat_mask: 0,
        });

        let tok = format!("T3_RECONTOK_S{seed:08X}_SEAT{idx}_GEN0");
        let tok_ent = app
            .world_mut()
            .spawn((
                Replicated,
                ReconnectSecretToken {
                    seat,
                    token_secret: tok.clone(),
                    generation: 0,
                },
            ))
            .id();
        token_entities.push(tok_ent);
        canaries.push(SecretCanary {
            label: format!("t3_reconnect_seat{idx}"),
            bytes: tok.into_bytes(),
            authorized_seat_mask: 0,
        });
    }

    // Initial Tier-1 public summary.
    let room_pub_tag = format!("T1_ROOM_S{seed:08X}_INIT");
    let room_summary_entity = app
        .world_mut()
        .spawn((
            Replicated,
            DedicatedRoomSummary {
                room_id: room_pub_tag.clone(),
                status_label: "in_match".to_owned(),
                seated_count: 4,
                spectator_count: 2,
                max_seats: 4,
            },
        ))
        .id();
    pub_canaries.push(room_pub_tag.into_bytes());

    let turn_phase_entity = app
        .world_mut()
        .spawn((
            Replicated,
            PublicTurnPhase {
                session_phase: SessionPhase::ActiveGame,
                turn_number: 1,
                active_seat: SEAT_0,
                priority_seat: Some(SEAT_0),
                phase_label: "main_1".to_owned(),
                state_tick: 1,
            },
        ))
        .id();

    let mut capture = ServerWireCapture::new();
    let mut next_object_id = 10_000_u64;
    let mut next_whisper_id = 1_u64;
    let mut disconnected: [bool; 4] = [false; 4];

    // Prime initial auth bindings and initial replication frame.
    for _ in 0..3 {
        app.update();
        let _ = capture.drain_server_messages(&mut app);
    }

    // Verify all accidental Tier-3 Replicated markers were stripped immediately.
    assert!(app.world().get::<Replicated>(admin_entity).is_none());
    assert!(app.world().get::<Replicated>(rng_entity).is_none());
    for ent in lib_entities.iter().chain(token_entities.iter()) {
        assert!(app.world().get::<Replicated>(*ent).is_none());
    }
    assert!(app.world().get::<ClientSeat>(invalid_probe).is_none());
    assert!(app.world().get::<AuthorizedClient>(invalid_probe).is_none());

    // Simulate `turns` randomized ticks with Tier-1/2/3 mutations, reconnects, and perspective switches.
    for turn in 0..turns {
        let action = next_usize_mod(&mut rng, 10);
        let target_idx = next_usize_mod(&mut rng, 4);
        let target_seat = ALL_SEATS[target_idx];

        match action {
            // Spawn private hand card (Tier-2 owner-only).
            0 | 1 => {
                let name = format!("T2_HAND_S{seed:08X}_T{turn}_SEAT{target_idx}");
                let _ = spawn_private_hand_card(
                    app.world_mut(),
                    PrivateHandCard {
                        object_id: next_object_id,
                        owner: target_seat,
                        card_name: name.clone(),
                        mana_cost_text: "{2}{U}".to_owned(),
                        rules_text: "Hidden hand canary.".to_owned(),
                    },
                );
                next_object_id += 1;
                canaries.push(SecretCanary {
                    label: format!("hand_t{turn}_s{target_idx}"),
                    bytes: name.into_bytes(),
                    authorized_seat_mask: 1 << target_idx,
                });
            }
            // Spawn private scry buffer (Tier-2 owner-only).
            2 => {
                let name = format!("T2_SCRY_S{seed:08X}_T{turn}_SEAT{target_idx}");
                let _ = spawn_private_scry_buffer(
                    app.world_mut(),
                    PrivateScryBuffer {
                        owner: target_seat,
                        peeked_cards: vec![name.clone()],
                        depth: 2,
                        opened_tick: turn as u64,
                    },
                );
                canaries.push(SecretCanary {
                    label: format!("scry_t{turn}_s{target_idx}"),
                    bytes: name.into_bytes(),
                    authorized_seat_mask: 1 << target_idx,
                });
            }
            // Spawn private face-down permanent / manifest / morph secret (Tier-2 owner-only).
            3 | 4 => {
                let name = format!("T2_FACEDN_S{seed:08X}_T{turn}_SEAT{target_idx}");
                let kind = if turn % 2 == 0 {
                    "manifest"
                } else {
                    "exile_face_down"
                };
                let _ = spawn_private_face_down_secret(
                    app.world_mut(),
                    PrivateFaceDownSecret {
                        object_id: next_object_id,
                        owner: target_seat,
                        true_card_name: name.clone(),
                        secret_kind: kind.to_owned(),
                    },
                );
                let _ = app.world_mut().spawn((
                    Replicated,
                    PublicCardBackCount {
                        seat: target_seat,
                        hand_count: 7,
                        library_count: 85,
                        face_down_count: (turn as u32) + 1,
                    },
                ));
                next_object_id += 1;
                canaries.push(SecretCanary {
                    label: format!("facedown_t{turn}_s{target_idx}"),
                    bytes: name.into_bytes(),
                    authorized_seat_mask: 1 << target_idx,
                });
            }
            // Spawn private alliance whisper between 2 or 3 seats (Tier-2 subset mask).
            5 => {
                let partner_idx = (target_idx + 1 + next_usize_mod(&mut rng, 3)) % 4;
                let mut participants = vec![target_seat, ALL_SEATS[partner_idx]];
                let mut mask = (1_u8 << target_idx) | (1_u8 << partner_idx);
                if next_usize_mod(&mut rng, 3) == 0 {
                    let third_idx = (target_idx + 2) % 4;
                    if third_idx != partner_idx {
                        participants.push(ALL_SEATS[third_idx]);
                        mask |= 1_u8 << third_idx;
                    }
                }
                participants.sort_by_key(|s| s.index());
                let body = format!("T2_WHISPER_S{seed:08X}_T{turn}_M{mask:X}");
                let _ = spawn_private_alliance_whisper(
                    app.world_mut(),
                    PrivateAllianceWhisper {
                        whisper_id: next_whisper_id,
                        sender: target_seat,
                        participants,
                        body: body.clone(),
                        tick: turn as u64,
                    },
                )
                .expect("valid alliance whisper");
                next_whisper_id += 1;
                canaries.push(SecretCanary {
                    label: format!("whisper_t{turn}_m{mask:X}"),
                    bytes: body.into_bytes(),
                    authorized_seat_mask: mask,
                });
            }
            // Disconnect OR reconnect a random seat (exercises full post-reconnect resync!).
            6 | 7 => {
                if disconnected[target_idx] {
                    // Reconnect with a brand-new entity to force full initial replication resync.
                    seat_conn_gen[target_idx] += 1;
                    let conn_gen = seat_conn_gen[target_idx];
                    let new_entity = app
                        .world_mut()
                        .spawn(ConnectedClient { max_size: 1200 })
                        .id();
                    seat_entities[target_idx] = new_entity;
                    disconnected[target_idx] = false;
                    seat_history.push((
                        format!("seat-{target_idx}-conn-{conn_gen}"),
                        Some(target_idx as u8),
                        new_entity,
                    ));
                    expected_reconnects += 1;
                    let mut events = app
                        .world_mut()
                        .resource_mut::<Messages<ServerTransportEvent>>();
                    events.write(ServerTransportEvent::ClientReconnected {
                        seat: target_idx as u8,
                        network_id: next_net_id,
                        entity: new_entity,
                    });
                    next_net_id += 1;
                } else {
                    let old_entity = seat_entities[target_idx];
                    disconnected[target_idx] = true;
                    app.world_mut().despawn(old_entity);
                    let mut events = app
                        .world_mut()
                        .resource_mut::<Messages<ServerTransportEvent>>();
                    events.write(ServerTransportEvent::ClientDisconnected {
                        seat: target_idx as u8,
                        entity: old_entity,
                        reason: "simulated disconnect".to_owned(),
                    });
                    next_net_id += 1;
                }
            }
            // Deliberately re-attach accidental Replicated marker on Tier-3 admin secret + update Tier-1.
            8 => {
                app.world_mut().entity_mut(admin_entity).insert(Replicated);
                expected_admin_stripped += 1;
                let pub_tag = format!("T1_ROOM_S{seed:08X}_T{turn}");
                if let Some(mut summary) = app
                    .world_mut()
                    .get_mut::<DedicatedRoomSummary>(room_summary_entity)
                {
                    summary.room_id = pub_tag.clone();
                }
                pub_canaries.push(pub_tag.into_bytes());
                // Also inject invalid-seat reconnect probe occasionally (must fail closed).
                if next_usize_mod(&mut rng, 4) == 0 {
                    let bad_seat = 4 + (next_usize_mod(&mut rng, 4) as u8);
                    let mut events = app
                        .world_mut()
                        .resource_mut::<Messages<ServerTransportEvent>>();
                    events.write(ServerTransportEvent::ClientReconnected {
                        seat: bad_seat,
                        network_id: next_net_id,
                        entity: invalid_probe,
                    });
                    next_net_id += 1;
                    expected_invalid_bindings += 1;
                }
            }
            // Public battlefield permanent + Fog-of-War perspective switch + spoofed action check.
            _ => {
                let perm_name = format!("T1_PERM_S{seed:08X}_T{turn}");
                let _ = app.world_mut().spawn((
                    Replicated,
                    PublicBattlefieldPermanent {
                        object_id: next_object_id,
                        controller: target_seat,
                        owner: target_seat,
                        card_name: perm_name.clone(),
                        tapped: (turn % 2) == 1,
                        power_toughness: Some((2, 3)),
                        plus_one_counters: 0,
                    },
                ));
                next_object_id += 1;
                pub_canaries.push(perm_name.into_bytes());

                // Rotate Fog-of-War perspective across all 4 seats + spectator (`None`).
                let fog_perspective = match next_usize_mod(&mut rng, 5) {
                    0 => Some(SEAT_0),
                    1 => Some(SEAT_1),
                    2 => Some(SEAT_2),
                    3 => Some(SEAT_3),
                    _ => None,
                };
                if let Some(mut phase) = app
                    .world_mut()
                    .get_mut::<PublicTurnPhase>(turn_phase_entity)
                {
                    phase.turn_number = turn as u32 + 2;
                    phase.active_seat = fog_perspective.unwrap_or(SEAT_0);
                    phase.priority_seat = Some(target_seat);
                    phase.state_tick = turn as u64 + 2;
                }

                // Trigger spoofed seat action from a connected seat claiming a different seat.
                if !disconnected[target_idx] {
                    let spoofed_seat = ((target_idx + 1) % 4) as u8;
                    app.world_mut().trigger(FromClient {
                        client_id: ClientId::Client(seat_entities[target_idx]),
                        message: CommanderNetAction::PassPriority {
                            claimed_seat: spoofed_seat,
                        },
                    });
                }
            }
        }

        // Advance server tick and capture every single outbound byte.
        app.update();
        let _ = capture.drain_server_messages(&mut app);

        // Verify Tier-3 Replicated marker was stripped before ServerSystems::Send.
        assert!(
            app.world().get::<Replicated>(admin_entity).is_none(),
            "turn {turn}: Tier-3 admin secret must never retain Replicated"
        );
    }

    // Reconnect any seats still disconnected so every seat receives a full final resync wave.
    for idx in 0..4 {
        if disconnected[idx] {
            seat_conn_gen[idx] += 1;
            let conn_gen = seat_conn_gen[idx];
            let new_entity = app
                .world_mut()
                .spawn(ConnectedClient { max_size: 1200 })
                .id();
            seat_entities[idx] = new_entity;
            disconnected[idx] = false;
            seat_history.push((
                format!("seat-{idx}-conn-{conn_gen}"),
                Some(idx as u8),
                new_entity,
            ));
            expected_reconnects += 1;
            let mut events = app
                .world_mut()
                .resource_mut::<Messages<ServerTransportEvent>>();
            events.write(ServerTransportEvent::ClientReconnected {
                seat: idx as u8,
                network_id: next_net_id,
                entity: new_entity,
            });
            next_net_id += 1;
        }
    }
    for _ in 0..3 {
        app.update();
        let _ = capture.drain_server_messages(&mut app);
    }

    // Verify dedicated server counters.
    let state = app.world().resource::<DedicatedServerRepliconState>();
    assert_eq!(state.seats_authorized, 4);
    assert_eq!(
        state.invalid_seat_bindings_rejected,
        expected_invalid_bindings
    );
    assert_eq!(state.reconnects_observed, expected_reconnects);
    assert!(
        state.tier3_admin_secrets_stripped >= expected_admin_stripped,
        "expected >= {expected_admin_stripped} admin strips, got {}",
        state.tier3_admin_secrets_stripped
    );

    // Ensure unauthorized probe client received strictly ZERO bytes.
    assert_eq!(capture.bytes_for(invalid_probe).len(), 0);
    assert!(app.world().get::<ClientSeat>(invalid_probe).is_none());

    // Build full audit matrix over:
    // - ALL connection generations of all 4 seats (both normal deltas AND post-reconnect resyncs)
    // - Both spectators
    // - Unauthorized invalid-seat probe
    let mut views: Vec<(String, Option<u8>, &[u8])> = seat_history
        .iter()
        .map(|(label, seat, entity)| (label.clone(), *seat, capture.bytes_for(*entity)))
        .collect();
    views.push((
        "spectator-a".to_owned(),
        None,
        capture.bytes_for(spectator_a),
    ));
    views.push((
        "spectator-b".to_owned(),
        None,
        capture.bytes_for(spectator_b),
    ));
    views.push((
        "invalid-probe".to_owned(),
        None,
        capture.bytes_for(invalid_probe),
    ));

    // Use `require_authorized_hits = false` because some seats were offline when a card spawned
    // and only the final reconnect generation is guaranteed to hold every live entity.
    let report = audit_wire_matrix(&views, &canaries, false)
        .expect("ZERO leaked bytes required across all 4 seats, reconnects, and spectators");
    assert!(report.total_bytes_scanned > 0);
    assert!(report.unauthorized_pairs_checked > 0);

    // Explicitly verify final connected entity for every seat received ALL of its authorized Tier-2 canaries
    // (proving both live replication AND post-reconnect resync delivered authorized state while withholding unauthorized state).
    let mut final_views: Vec<(String, Option<u8>, &[u8])> = (0..4)
        .map(|i| {
            (
                format!("final-seat-{i}"),
                Some(i as u8),
                capture.bytes_for(seat_entities[i]),
            )
        })
        .collect();
    final_views.push((
        "final-spectator-a".to_owned(),
        None,
        capture.bytes_for(spectator_a),
    ));
    final_views.push((
        "final-spectator-b".to_owned(),
        None,
        capture.bytes_for(spectator_b),
    ));
    let final_report = audit_wire_matrix(&final_views, &canaries, true)
        .expect("final post-reconnect views must have zero leaks and all authorized hits");
    assert!(final_report.authorized_hits_verified >= 4);

    // Double-check Tier-1 public canaries reached BOTH spectators (confirming spectators weren't silenced).
    for (spec_label, spec_entity) in [("spectator-a", spectator_a), ("spectator-b", spectator_b)] {
        let spec_bytes = capture.bytes_for(spec_entity);
        assert!(
            !spec_bytes.is_empty(),
            "{spec_label} must receive Tier-1 public updates"
        );
        // Spot-check the initial room summary and last public permanent/room tag.
        assert!(
            find_canary_leak(spec_bytes, &pub_canaries[0]).is_some(),
            "{spec_label} missed initial Tier-1 room summary"
        );
        let last_pub = pub_canaries.last().expect("at least one public canary");
        assert!(
            find_canary_leak(spec_bytes, last_pub).is_some(),
            "{spec_label} missed latest Tier-1 public update"
        );
    }

    // Confirm spoofed seat actions and deliberate Tier-3 violations were caught by the security firewall.
    let audit = app.world().resource::<SecurityAuditLog>();
    assert!(
        !audit.is_empty(),
        "expected security audit log to record spoofed/Tier-3 violations"
    );
    assert!(audit.events().iter().all(|ev| matches!(
        ev.kind,
        SecurityViolationKind::SpoofedSeatId
            | SecurityViolationKind::Tier3ReplicatedViolation
            | SecurityViolationKind::SpectatorActionDenied
    )));
}

#[test]
fn seeded_fuzz_120_turns_three_tier_reconnect_and_fog_of_war_zero_leak() {
    run_three_tier_fuzz(0xDABE_1783_0000_0001, 120);
}

#[test]
fn seeded_fuzz_multi_seed_spectator_and_reconnect_matrix() {
    for seed in [
        0xDABE_1783_1000_0002_u64,
        0xDABE_1783_2000_0003_u64,
        0xDABE_1783_3000_0004_u64,
    ] {
        run_three_tier_fuzz(seed, 45);
    }
}

#[test]
fn dedicated_server_protocol_labels_and_defaults_are_ascii_safe() {
    let cfg = DedicatedServerRepliconConfig::default();
    assert!(cfg.server_label.is_ascii());
    assert_eq!(deny_all_visibility_filter().raw_mask(), 0);
    assert_eq!(SeatVisibilityFilter::server_only().raw_mask(), 0);

    let summary = DedicatedRoomSummary {
        room_id: "room-ascii-check".to_owned(),
        status_label: "in_match".to_owned(),
        seated_count: 4,
        spectator_count: 2,
        max_seats: 4,
    };
    assert!(summary.room_id.is_ascii());
    assert!(summary.status_label.is_ascii());
}
