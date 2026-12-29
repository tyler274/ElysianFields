#![forbid(unsafe_code)]
//! Adversarial wire-byte zero-leak security & validator test suite for `ef-replicon-commander-sync`.
//!
//! Runs a real 4-player + 1-spectator Bevy `0.20.1` + `bevy_replicon 0.45.11` server app,
//! plants unique canary strings in every player's hand, scry buffer, library deck, face-down
//! permanent, reconnect token, global RNG seed, 1-to-1 whisper, and 2-/3-seat alliance whispers,
//! extracts the **raw outbound byte buffers per client** directly from `ServerMessages`, and
//! asserts **0 bytes** of any unauthorized secret ever appear on the wire.

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use bevy_replicon::shared::backend::client_messages::ClientMessages;
use bevy_replicon::shared::backend::server_messages::ServerMessages;
use ef_commander_live_session::SessionPhase;
use ef_replicon_commander_sync::*;
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId};

/// Harness holding a live headless Bevy + `bevy_replicon` server with 4 seats + 1 spectator
/// and cumulative raw outbound wire-byte capture per client.
struct PodHarness {
    server: App,
    seats: [Entity; 4],
    spectator: Entity,
    capture: ServerWireCapture,
}

impl PodHarness {
    fn new() -> Self {
        let mut server = build_sync_server_app();
        let seats = [
            connect_and_authorize_seat(&mut server, SEAT_0),
            connect_and_authorize_seat(&mut server, SEAT_1),
            connect_and_authorize_seat(&mut server, SEAT_2),
            connect_and_authorize_seat(&mut server, SEAT_3),
        ];
        let spectator = connect_and_authorize_spectator(&mut server);
        Self {
            server,
            seats,
            spectator,
            capture: ServerWireCapture::new(),
        }
    }

    fn tick_and_capture(&mut self) {
        self.server.update();
        let _ = self.capture.drain_server_messages(&mut self.server);
    }

    fn tick_and_exchange_with_clients(&mut self, clients: &mut [App; 5]) {
        let entities = [
            self.seats[0],
            self.seats[1],
            self.seats[2],
            self.seats[3],
            self.spectator,
        ];
        for (idx, client_app) in clients.iter_mut().enumerate() {
            let mut client_msgs = client_app.world_mut().resource_mut::<ClientMessages>();
            let mut server_msgs = self.server.world_mut().resource_mut::<ServerMessages>();
            for (ch, bytes) in client_msgs.drain_sent() {
                server_msgs.insert_received(entities[idx], ch, bytes);
            }
        }
        self.server.update();
        let _ = self.capture.snapshot_server_messages(&self.server);
        let mut server_msgs = self.server.world_mut().resource_mut::<ServerMessages>();
        for (client_entity, ch, bytes) in server_msgs.drain_sent() {
            if let Some(pos) = entities.iter().position(|&e| e == client_entity) {
                clients[pos]
                    .world_mut()
                    .resource_mut::<ClientMessages>()
                    .insert_received(ch, bytes);
            }
        }
        for client_app in clients.iter_mut() {
            client_app.update();
        }
    }

    fn client_views(&self) -> Vec<(String, Option<u8>, &[u8])> {
        vec![
            (
                "seat-0".to_owned(),
                Some(0),
                self.capture.bytes_for(self.seats[0]),
            ),
            (
                "seat-1".to_owned(),
                Some(1),
                self.capture.bytes_for(self.seats[1]),
            ),
            (
                "seat-2".to_owned(),
                Some(2),
                self.capture.bytes_for(self.seats[2]),
            ),
            (
                "seat-3".to_owned(),
                Some(3),
                self.capture.bytes_for(self.seats[3]),
            ),
            (
                "spectator".to_owned(),
                None,
                self.capture.bytes_for(self.spectator),
            ),
        ]
    }
}

fn spawn_all_tier1_public(world: &mut World) {
    world.spawn((
        Replicated,
        PublicBattlefieldPermanent {
            object_id: 1001,
            card_name: "PUB_BF_SOL_RING_CANARY".to_owned(),
            controller: SEAT_0,
            owner: SEAT_0,
            tapped: false,
            power_toughness: None,
            plus_one_counters: 0,
        },
    ));
    world.spawn((
        Replicated,
        PublicStackEntry {
            stack_item_id: 2001,
            source_object_id: 1001,
            label: "PUB_STACK_COUNTER_CANARY".to_owned(),
            controller: SEAT_1,
            stack_index: 0,
            target_labels: vec!["target:1001".to_owned()],
        },
    ));
    for seat in SeatId::ALL {
        world.spawn((
            Replicated,
            PublicSeatSummary {
                seat,
                display_name: format!("PUB_SEAT_NAME_{}", seat.index()),
                life: 40 - i32::from(seat.index()),
                poison_counters: 0,
                eliminated: false,
                commander_tax: u32::from(seat.index()) * 2,
                land_drops_used: 0,
                command_zone_names: vec![format!("PUB_CMDR_{}", seat.index())],
            },
        ));
        world.spawn((
            Replicated,
            PublicCardBackCount {
                seat,
                hand_count: 7,
                library_count: 92 - u32::from(seat.index()),
                face_down_count: 1,
            },
        ));
    }
    world.spawn((
        Replicated,
        PublicTurnPhase {
            session_phase: SessionPhase::ActiveGame,
            turn_number: 3,
            phase_label: "PUB_PHASE_MAIN1_CANARY".to_owned(),
            active_seat: SEAT_0,
            priority_seat: Some(SEAT_0),
            state_tick: 12,
        },
    ));
    world.spawn((
        Replicated,
        PublicGraveyardEntry {
            object_id: 3001,
            owner: SEAT_2,
            card_name: "PUB_GY_FETCH_CANARY".to_owned(),
            position: 0,
        },
    ));
    world.spawn((
        Replicated,
        PublicExileEntry {
            object_id: 4001,
            owner: SEAT_3,
            card_name: "PUB_EXILE_SWORDS_CANARY".to_owned(),
        },
    ));
}

fn spawn_full_canary_pod(pod: &mut PodHarness) -> Vec<SecretCanary> {
    spawn_all_tier1_public(pod.server.world_mut());
    let mut canaries = Vec::new();

    for seat in SeatId::ALL {
        let i = seat.index();
        let owner_mask = 1_u8 << i;

        // Tier-2 private hand cards (2 per seat).
        for slot in ["ALPHA", "OMEGA"] {
            let text = format!("CNRY_HAND_S{i}_{slot}_9f4a{i}c");
            spawn_private_hand_card(
                pod.server.world_mut(),
                PrivateHandCard {
                    object_id: u64::from(i) * 100 + if slot == "ALPHA" { 1 } else { 2 },
                    owner: seat,
                    card_name: text.clone(),
                    mana_cost_text: "{2}{U}".to_owned(),
                    rules_text: format!("CNRY_RULES_S{i}_{slot}"),
                },
            );
            canaries.push(SecretCanary {
                label: format!("hand_s{i}_{slot}"),
                bytes: text.into_bytes(),
                authorized_seat_mask: owner_mask,
            });
            canaries.push(SecretCanary {
                label: format!("hand_rules_s{i}_{slot}"),
                bytes: format!("CNRY_RULES_S{i}_{slot}").into_bytes(),
                authorized_seat_mask: owner_mask,
            });
        }

        // Tier-2 private scry buffer.
        let scry_text = format!("CNRY_SCRY_S{i}_TOP_7e2b{i}");
        spawn_private_scry_buffer(
            pod.server.world_mut(),
            PrivateScryBuffer {
                owner: seat,
                peeked_cards: vec![scry_text.clone()],
                depth: 3,
                opened_tick: 12,
            },
        );
        canaries.push(SecretCanary {
            label: format!("scry_s{i}"),
            bytes: scry_text.into_bytes(),
            authorized_seat_mask: owner_mask,
        });

        // Tier-2 private face-down permanent secret.
        let fd_text = format!("CNRY_FACEDOWN_S{i}_MORPH_b8c1{i}");
        spawn_private_face_down_secret(
            pod.server.world_mut(),
            PrivateFaceDownSecret {
                object_id: 5000 + u64::from(i),
                owner: seat,
                true_card_name: fd_text.clone(),
                secret_kind: "morph".to_owned(),
            },
        );
        canaries.push(SecretCanary {
            label: format!("facedown_s{i}"),
            bytes: fd_text.into_bytes(),
            authorized_seat_mask: owner_mask,
        });

        // Tier-3 server-only library deck (MUST NEVER replicate to ANY client).
        let lib_text = format!("CNRY_TIER3_LIB_S{i}_TOP_d3ad{i}");
        pod.server.world_mut().spawn(AuthoritativeLibraryDeck {
            owner: seat,
            ordered_card_names: vec![lib_text.clone()],
            shuffle_revision: 7,
        });
        canaries.push(SecretCanary {
            label: format!("tier3_lib_s{i}"),
            bytes: lib_text.into_bytes(),
            authorized_seat_mask: 0,
        });

        // Tier-3 server-only reconnect token (MUST NEVER replicate to ANY client).
        let tok_text = format!("CNRY_TIER3_RECONN_S{i}_TOK_55aa{i}");
        pod.server.world_mut().spawn(ReconnectSecretToken {
            seat,
            token_secret: tok_text.clone(),
            generation: 1,
        });
        canaries.push(SecretCanary {
            label: format!("tier3_reconnect_s{i}"),
            bytes: tok_text.into_bytes(),
            authorized_seat_mask: 0,
        });
    }

    // Tier-3 server-only hidden RNG seed (raw bytes + audit tag + u64 LE bytes).
    let rng_tag = "CNRY_TIER3_RNG_SEED_0xCAFEBABE";
    let rng_bytes = b"\xca\xfe\xba\xbe\xde\xad\xbe\xef\x13\x37\x90\x01".to_vec();
    let rng_val: u64 = 0xCAFE_BABE_DEAD_BEEF;
    pod.server.world_mut().spawn(HiddenRngSeed {
        seed_value: rng_val,
        seed_bytes: rng_bytes.clone(),
        audit_tag: rng_tag.to_owned(),
    });
    canaries.push(SecretCanary {
        label: "tier3_rng_tag".to_owned(),
        bytes: rng_tag.as_bytes().to_vec(),
        authorized_seat_mask: 0,
    });
    canaries.push(SecretCanary {
        label: "tier3_rng_bytes".to_owned(),
        bytes: rng_bytes,
        authorized_seat_mask: 0,
    });
    canaries.push(SecretCanary {
        label: "tier3_rng_u64_le".to_owned(),
        bytes: rng_val.to_le_bytes().to_vec(),
        authorized_seat_mask: 0,
    });

    // Tier-2 2-seat alliance whisper (SEAT_0 + SEAT_2 ONLY!).
    let alliance_text = "CNRY_ALLIANCE_S0_S2_TRUCE_f00d";
    spawn_private_alliance_whisper(
        pod.server.world_mut(),
        PrivateAllianceWhisper {
            whisper_id: 901,
            sender: SEAT_0,
            participants: vec![SEAT_0, SEAT_2],
            body: alliance_text.to_owned(),
            tick: 12,
        },
    )
    .expect("valid 2-seat alliance");
    canaries.push(SecretCanary {
        label: "alliance_s0_s2".to_owned(),
        bytes: alliance_text.as_bytes().to_vec(),
        authorized_seat_mask: (1_u8 << 0) | (1_u8 << 2),
    });

    // Tier-2 1-to-1 whisper (SEAT_1 + SEAT_3 ONLY!).
    let whisper_text = "CNRY_WHISPER_S1_S3_BOARDWIPE_8888";
    spawn_private_alliance_whisper(
        pod.server.world_mut(),
        PrivateAllianceWhisper {
            whisper_id: 902,
            sender: SEAT_1,
            participants: vec![SEAT_1, SEAT_3],
            body: whisper_text.to_owned(),
            tick: 12,
        },
    )
    .expect("valid 1-to-1 whisper");
    canaries.push(SecretCanary {
        label: "whisper_s1_s3".to_owned(),
        bytes: whisper_text.as_bytes().to_vec(),
        authorized_seat_mask: (1_u8 << 1) | (1_u8 << 3),
    });

    canaries
}

fn dispatch_action(server: &mut App, client_id: ClientId, message: CommanderNetAction) {
    server
        .world_mut()
        .trigger(FromClient { client_id, message });
}

// ============================================================================
// 1..11: Tier-1 public replication & Tier-2/Tier-3 zero-leak wire-byte tests
// ============================================================================

#[test]
fn t01_tier1_public_components_replicate_to_all_4_seats_and_spectator() {
    let mut pod = PodHarness::new();
    spawn_all_tier1_public(pod.server.world_mut());
    pod.tick_and_capture();

    let public_canaries: &[&[u8]] = &[
        b"PUB_BF_SOL_RING_CANARY",
        b"PUB_STACK_COUNTER_CANARY",
        b"PUB_SEAT_NAME_0",
        b"PUB_SEAT_NAME_3",
        b"PUB_CMDR_2",
        b"PUB_PHASE_MAIN1_CANARY",
        b"PUB_GY_FETCH_CANARY",
        b"PUB_EXILE_SWORDS_CANARY",
    ];
    for (viewer, _, wire) in pod.client_views() {
        for needle in public_canaries {
            assert!(
                find_canary_leak(wire, needle).is_some(),
                "expected public canary {} in {viewer} stream",
                String::from_utf8_lossy(needle)
            );
        }
    }
}

#[test]
fn t02_private_hand_card_isolation_zero_bytes_to_opponents_and_spectator() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label.starts_with("hand_"))
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert_eq!(report.authorized_hits_verified, 16);
    assert_eq!(report.unauthorized_pairs_checked, 64);
}

#[test]
fn t03_private_scry_buffer_isolation_zero_bytes_to_opponents_and_spectator() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label.starts_with("scry_"))
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert_eq!(report.authorized_hits_verified, 4);
    assert_eq!(report.unauthorized_pairs_checked, 16);
}

#[test]
fn t04_private_face_down_secret_isolation_zero_bytes_to_opponents_and_spectator() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label.starts_with("facedown_"))
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert_eq!(report.authorized_hits_verified, 4);
    assert_eq!(report.unauthorized_pairs_checked, 16);
}

#[test]
fn t05_two_seat_alliance_whisper_visible_only_to_members() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label == "alliance_s0_s2")
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert_eq!(report.authorized_hits_verified, 2);
    assert_eq!(report.unauthorized_pairs_checked, 3);
}

#[test]
fn t06_three_seat_alliance_whisper_excludes_fourth_seat_and_spectator() {
    let mut pod = PodHarness::new();
    let body = "CNRY_ALLIANCE_3SEAT_S0_S1_S3_COALITION";
    spawn_private_alliance_whisper(
        pod.server.world_mut(),
        PrivateAllianceWhisper {
            whisper_id: 903,
            sender: SEAT_1,
            participants: vec![SEAT_0, SEAT_1, SEAT_3],
            body: body.to_owned(),
            tick: 15,
        },
    )
    .unwrap();
    pod.tick_and_capture();

    let canaries = [SecretCanary {
        label: "alliance_3seat".to_owned(),
        bytes: body.as_bytes().to_vec(),
        authorized_seat_mask: (1_u8 << 0) | (1_u8 << 1) | (1_u8 << 3),
    }];
    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert_eq!(report.authorized_hits_verified, 3);
    assert_eq!(report.unauthorized_pairs_checked, 2);
}

#[test]
fn t07_one_to_one_whisper_visible_only_to_sender_and_recipient() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label == "whisper_s1_s3")
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert_eq!(report.authorized_hits_verified, 2);
    assert_eq!(report.unauthorized_pairs_checked, 3);
}

#[test]
fn t08_tier3_library_deck_never_emits_any_byte_to_any_client() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label.starts_with("tier3_lib_"))
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, false).unwrap();
    assert_eq!(report.unauthorized_pairs_checked, 20);
}

#[test]
fn t09_tier3_hidden_rng_seed_never_emits_tag_or_raw_bytes() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label.starts_with("tier3_rng_"))
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, false).unwrap();
    assert_eq!(report.unauthorized_pairs_checked, 15);
}

#[test]
fn t10_tier3_reconnect_secret_token_never_emits_any_byte_to_any_client() {
    let mut pod = PodHarness::new();
    let canaries: Vec<_> = spawn_full_canary_pod(&mut pod)
        .into_iter()
        .filter(|c| c.label.starts_with("tier3_reconnect_"))
        .collect();
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, false).unwrap();
    assert_eq!(report.unauthorized_pairs_checked, 20);
}

#[test]
fn t11_full_adversarial_4p_plus_spectator_wire_byte_canary_matrix() {
    let mut pod = PodHarness::new();
    let canaries = spawn_full_canary_pod(&mut pod);
    pod.tick_and_capture();
    // Second tick ensures change/update pass also leaks 0 bytes.
    pod.tick_and_capture();

    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert!(report.total_bytes_scanned > 500);
    assert_eq!(report.authorized_hits_verified, 28);
    assert_eq!(report.unauthorized_pairs_checked, 157);
}

// ============================================================================
// 12..16: Dynamic mutation, revocation, missing-filter & Tier-3 guard tests
// ============================================================================

#[test]
fn t12_post_mutation_private_updates_never_leak_to_unauthorized_clients() {
    let mut pod = PodHarness::new();
    let h0 = spawn_private_hand_card(
        pod.server.world_mut(),
        PrivateHandCard {
            object_id: 77,
            owner: SEAT_0,
            card_name: "CNRY_MUT_INITIAL_S0".to_owned(),
            mana_cost_text: "{U}".to_owned(),
            rules_text: "draw".to_owned(),
        },
    );
    let w12 = spawn_private_alliance_whisper(
        pod.server.world_mut(),
        PrivateAllianceWhisper {
            whisper_id: 78,
            sender: SEAT_1,
            participants: vec![SEAT_1, SEAT_2],
            body: "CNRY_MUT_WHISPER_V1".to_owned(),
            tick: 1,
        },
    )
    .unwrap();
    pod.tick_and_capture();

    // Mutate both entities on tick 2.
    pod.server
        .world_mut()
        .get_mut::<PrivateHandCard>(h0)
        .unwrap()
        .card_name = "CNRY_MUT_UPDATED_S0_SECRET".to_owned();
    pod.server
        .world_mut()
        .get_mut::<PrivateAllianceWhisper>(w12)
        .unwrap()
        .body = "CNRY_MUT_WHISPER_V2_SECRET".to_owned();
    pod.tick_and_capture();

    let canaries = vec![
        SecretCanary {
            label: "mut_hand_v2".to_owned(),
            bytes: b"CNRY_MUT_UPDATED_S0_SECRET".to_vec(),
            authorized_seat_mask: 1_u8 << 0,
        },
        SecretCanary {
            label: "mut_whisper_v2".to_owned(),
            bytes: b"CNRY_MUT_WHISPER_V2_SECRET".to_vec(),
            authorized_seat_mask: (1_u8 << 1) | (1_u8 << 2),
        },
    ];
    let report = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
    assert_eq!(report.authorized_hits_verified, 3);
    assert_eq!(report.unauthorized_pairs_checked, 7);
}

#[test]
fn t13_dynamic_visibility_revocation_stops_subsequent_updates_to_revoked_seat() {
    let mut pod = PodHarness::new();
    let entity = spawn_private_alliance_whisper(
        pod.server.world_mut(),
        PrivateAllianceWhisper {
            whisper_id: 500,
            sender: SEAT_0,
            participants: vec![SEAT_0, SEAT_2],
            body: "CNRY_REVOC_BEFORE".to_owned(),
            tick: 1,
        },
    )
    .unwrap();
    pod.tick_and_capture();

    // Seat 2 initially sees the whisper.
    assert!(find_canary_leak(pod.capture.bytes_for(pod.seats[2]), b"CNRY_REVOC_BEFORE").is_some());

    // Revoke Seat 2 from filter and mutate message.
    let old_filter = *pod
        .server
        .world()
        .get::<SeatVisibilityFilter>(entity)
        .unwrap();
    pod.server
        .world_mut()
        .entity_mut(entity)
        .insert(old_filter.revoke_seat(SEAT_2));
    pod.server
        .world_mut()
        .get_mut::<PrivateAllianceWhisper>(entity)
        .unwrap()
        .body = "CNRY_REVOC_AFTER_SECRET".to_owned();
    pod.tick_and_capture();

    // Seat 0 receives the updated secret; Seat 2, Seat 1, Seat 3, spectator receive 0 bytes!
    assert!(
        find_canary_leak(
            pod.capture.bytes_for(pod.seats[0]),
            b"CNRY_REVOC_AFTER_SECRET"
        )
        .is_some()
    );
    for (label, client) in [
        ("seat-1", pod.seats[1]),
        ("seat-2", pod.seats[2]),
        ("seat-3", pod.seats[3]),
        ("spectator", pod.spectator),
    ] {
        assert_zero_byte_leak(
            pod.capture.bytes_for(client),
            b"CNRY_REVOC_AFTER_SECRET",
            "revoked_whisper",
            label,
        )
        .unwrap();
    }
}

#[test]
fn t14_missing_seat_visibility_filter_defaults_to_deny_all_fail_closed() {
    let mut pod = PodHarness::new();
    // Spawn WITHOUT explicitly supplying SeatVisibilityFilter -- `#[require(SeatVisibilityFilter)]`
    // inserts `seat_mask = 0` (deny all)!
    pod.server.world_mut().spawn((
        Replicated,
        PrivateHandCard {
            object_id: 999,
            owner: SEAT_0,
            card_name: "CNRY_DEFAULT_DENY_ALL".to_owned(),
            mana_cost_text: "{B}".to_owned(),
            rules_text: "secret".to_owned(),
        },
    ));
    pod.tick_and_capture();

    let canaries = [SecretCanary {
        label: "default_deny_all".to_owned(),
        bytes: b"CNRY_DEFAULT_DENY_ALL".to_vec(),
        authorized_seat_mask: 0,
    }];
    let report = audit_wire_matrix(&pod.client_views(), &canaries, false).unwrap();
    assert_eq!(report.unauthorized_pairs_checked, 5);
}

#[test]
fn t15_removing_seat_visibility_filter_triggers_guard_and_leaks_zero_bytes() {
    let mut pod = PodHarness::new();
    let entity = spawn_private_hand_card(
        pod.server.world_mut(),
        PrivateHandCard {
            object_id: 888,
            owner: SEAT_0,
            card_name: "CNRY_REMOVED_FILTER_PRE".to_owned(),
            mana_cost_text: "{R}".to_owned(),
            rules_text: "pre".to_owned(),
        },
    );
    pod.tick_and_capture();

    // Adversarial removal of SeatVisibilityFilter + mutation!
    pod.server
        .world_mut()
        .entity_mut(entity)
        .remove::<SeatVisibilityFilter>();
    pod.server
        .world_mut()
        .get_mut::<PrivateHandCard>(entity)
        .unwrap()
        .card_name = "CNRY_REMOVED_FILTER_POST_LEAK".to_owned();
    pod.tick_and_capture();

    // Opponents + spectator + even owner must NOT receive the post-removal unguarded state.
    for (viewer, _, wire) in pod.client_views() {
        assert_zero_byte_leak(
            wire,
            b"CNRY_REMOVED_FILTER_POST_LEAK",
            "removed_filter_post",
            &viewer,
        )
        .unwrap();
    }
    let audit = pod.server.world().resource::<SecurityAuditLog>();
    assert!(
        audit
            .events()
            .iter()
            .any(|e| e.kind == SecurityViolationKind::Tier2MissingFilterViolation)
    );
}

#[test]
fn t16_accidental_replicated_on_tier3_is_stripped_and_audited() {
    let mut pod = PodHarness::new();
    let deck = pod
        .server
        .world_mut()
        .spawn((
            Replicated,
            AuthoritativeLibraryDeck {
                owner: SEAT_2,
                ordered_card_names: vec!["CNRY_ACCIDENTAL_TIER3".to_owned()],
                shuffle_revision: 1,
            },
        ))
        .id();
    let seed = pod
        .server
        .world_mut()
        .spawn((
            Replicated,
            HiddenRngSeed {
                seed_value: 42,
                seed_bytes: b"CNRY_ACCIDENTAL_SEED".to_vec(),
                audit_tag: "CNRY_ACCIDENTAL_SEED_TAG".to_owned(),
            },
        ))
        .id();
    pod.tick_and_capture();

    assert!(pod.server.world().get::<Replicated>(deck).is_none());
    assert!(pod.server.world().get::<Replicated>(seed).is_none());
    let audit = pod.server.world().resource::<SecurityAuditLog>();
    let tier3_events = audit
        .events()
        .iter()
        .filter(|e| e.kind == SecurityViolationKind::Tier3ReplicatedViolation)
        .count();
    assert_eq!(tier3_events, 2);

    for (viewer, _, wire) in pod.client_views() {
        assert_zero_byte_leak(wire, b"CNRY_ACCIDENTAL_TIER3", "acc_deck", &viewer).unwrap();
        assert_zero_byte_leak(wire, b"CNRY_ACCIDENTAL_SEED_TAG", "acc_seed", &viewer).unwrap();
    }
}

// ============================================================================
// 17..25: Server-authoritative FromClient<CommanderNetAction> validator tests
// ============================================================================

#[test]
fn t17_spoofed_seat_id_rejected_and_audited() {
    let mut pod = PodHarness::new();
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[1]),
        CommanderNetAction::PassPriority { claimed_seat: 0 },
    );

    let accepted = pod.server.world().resource::<ValidatedActionQueue>();
    assert!(accepted.accepted.is_empty());
    let ev = pod
        .server
        .world()
        .resource::<SecurityAuditLog>()
        .last()
        .expect("audit event");
    assert_eq!(ev.kind, SecurityViolationKind::SpoofedSeatId);
    assert_eq!(ev.authenticated_seat, Some(SEAT_1));
    assert_eq!(ev.claimed_seat, Some(0));
}

#[test]
fn t18_spectator_action_denied_and_audited() {
    let mut pod = PodHarness::new();
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.spectator),
        CommanderNetAction::SendPublicChat {
            claimed_seat: 0,
            text: "hello".to_owned(),
        },
    );

    assert!(
        pod.server
            .world()
            .resource::<ValidatedActionQueue>()
            .accepted
            .is_empty()
    );
    let ev = pod
        .server
        .world()
        .resource::<SecurityAuditLog>()
        .last()
        .unwrap();
    assert_eq!(ev.kind, SecurityViolationKind::SpectatorActionDenied);
    assert_eq!(ev.authenticated_seat, None);
}

#[test]
fn t19_unauthenticated_client_rejected_and_audited() {
    let mut pod = PodHarness::new();
    let rogue = pod
        .server
        .world_mut()
        .spawn(ConnectedClient { max_size: 1200 })
        .id();
    dispatch_action(
        &mut pod.server,
        ClientId::Client(rogue),
        CommanderNetAction::PassPriority { claimed_seat: 0 },
    );
    dispatch_action(
        &mut pod.server,
        ClientId::Server,
        CommanderNetAction::PassPriority { claimed_seat: 0 },
    );

    let events = pod.server.world().resource::<SecurityAuditLog>().events();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|e| e.kind == SecurityViolationKind::UnauthenticatedClient)
    );
}

#[test]
fn t20_unauthorized_whisper_sender_spoof_rejected() {
    let mut pod = PodHarness::new();
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[2]),
        CommanderNetAction::SendWhisper {
            claimed_seat: 0,
            to_seat: 3,
            text: "forged whisper".to_owned(),
        },
    );

    let ev = pod
        .server
        .world()
        .resource::<SecurityAuditLog>()
        .last()
        .unwrap();
    assert_eq!(ev.kind, SecurityViolationKind::UnauthorizedWhisperSender);
    assert_eq!(ev.authenticated_seat, Some(SEAT_2));
    assert_eq!(ev.claimed_seat, Some(0));
}

#[test]
fn t21_invalid_alliance_membership_and_self_whisper_rejected() {
    let mut pod = PodHarness::new();
    // Sender SEAT_0 is NOT in members [1, 2].
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::SendAllianceWhisper {
            claimed_seat: 0,
            members: vec![1, 2],
            text: "eavesdrop".to_owned(),
        },
    );
    // Alliance with < 2 distinct seats.
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::SendAllianceWhisper {
            claimed_seat: 0,
            members: vec![0, 0],
            text: "echo".to_owned(),
        },
    );
    // Self-whisper.
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::SendWhisper {
            claimed_seat: 0,
            to_seat: 0,
            text: "note to self".to_owned(),
        },
    );

    let events = pod.server.world().resource::<SecurityAuditLog>().events();
    assert_eq!(events.len(), 3);
    assert!(
        events
            .iter()
            .all(|e| e.kind == SecurityViolationKind::InvalidWhisperChannel)
    );
}

#[test]
fn t22_out_of_turn_cast_and_priority_pass_rejected() {
    let mut pod = PodHarness::new();
    // Default TurnAuthorityState: SEAT_0 active + priority.
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[1]),
        CommanderNetAction::CastSpell {
            claimed_seat: 1,
            card_entity_bits: 0,
            targets: vec![],
            is_instant_speed: true,
        },
    );
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[2]),
        CommanderNetAction::PassPriority { claimed_seat: 2 },
    );

    let events = pod.server.world().resource::<SecurityAuditLog>().events();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|e| e.kind == SecurityViolationKind::OutOfTurnCast)
    );
}

#[test]
fn t23_sorcery_speed_cast_during_combat_or_opponent_turn_rejected() {
    let mut pod = PodHarness::new();
    {
        let mut turn = pod.server.world_mut().resource_mut::<TurnAuthorityState>();
        turn.active_seat = SEAT_0;
        turn.priority_seat = Some(SEAT_1);
        turn.phase_window = PhaseWindow::CombatOrInstant;
    }
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[1]),
        CommanderNetAction::CastSpell {
            claimed_seat: 1,
            card_entity_bits: 0,
            targets: vec![],
            is_instant_speed: false,
        },
    );
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[1]),
        CommanderNetAction::ActivateAbility {
            claimed_seat: 1,
            source_entity_bits: 0,
            targets: vec![],
            is_instant_speed: false,
        },
    );

    let events = pod.server.world().resource::<SecurityAuditLog>().events();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|e| e.kind == SecurityViolationKind::WrongTimingForSorcerySpeed)
    );
}

#[test]
fn t24_hidden_zone_target_peeks_rejected_for_hand_scry_facedown_and_library() {
    let mut pod = PodHarness::new();
    let opp_hand = spawn_private_hand_card(
        pod.server.world_mut(),
        PrivateHandCard {
            object_id: 1,
            owner: SEAT_1,
            card_name: "HIDDEN_HAND".to_owned(),
            mana_cost_text: "{U}".to_owned(),
            rules_text: "secret".to_owned(),
        },
    );
    let opp_scry = spawn_private_scry_buffer(
        pod.server.world_mut(),
        PrivateScryBuffer {
            owner: SEAT_2,
            peeked_cards: vec!["HIDDEN_SCRY".to_owned()],
            depth: 2,
            opened_tick: 1,
        },
    );
    let opp_fd = spawn_private_face_down_secret(
        pod.server.world_mut(),
        PrivateFaceDownSecret {
            object_id: 2,
            owner: SEAT_3,
            true_card_name: "HIDDEN_FD".to_owned(),
            secret_kind: "manifest".to_owned(),
        },
    );
    let opp_lib = pod
        .server
        .world_mut()
        .spawn(AuthoritativeLibraryDeck {
            owner: SEAT_1,
            ordered_card_names: vec!["HIDDEN_LIB".to_owned()],
            shuffle_revision: 1,
        })
        .id();

    for target in [
        NetTargetRef::PublicEntity(opp_hand.to_bits()),
        NetTargetRef::PublicEntity(opp_scry.to_bits()),
        NetTargetRef::PublicEntity(opp_fd.to_bits()),
        NetTargetRef::PublicEntity(opp_lib.to_bits()),
        NetTargetRef::HiddenZoneEntity {
            owner_seat: 1,
            entity_bits: opp_hand.to_bits(),
        },
    ] {
        dispatch_action(
            &mut pod.server,
            ClientId::Client(pod.seats[0]),
            CommanderNetAction::CastSpell {
                claimed_seat: 0,
                card_entity_bits: 0,
                targets: vec![target],
                is_instant_speed: true,
            },
        );
    }

    let events = pod.server.world().resource::<SecurityAuditLog>().events();
    assert_eq!(events.len(), 5);
    assert!(
        events
            .iter()
            .all(|e| e.kind == SecurityViolationKind::HiddenZoneTargetPeek)
    );
}

#[test]
fn t25_legal_actions_accepted_with_zero_audit_violations() {
    let mut pod = PodHarness::new();
    let pub_perm = pod
        .server
        .world_mut()
        .spawn((
            Replicated,
            PublicBattlefieldPermanent {
                object_id: 55,
                card_name: "PUBLIC_ARTIFACT".to_owned(),
                controller: SEAT_1,
                owner: SEAT_1,
                tapped: false,
                power_toughness: None,
                plus_one_counters: 0,
            },
        ))
        .id();
    let own_hand = spawn_private_hand_card(
        pod.server.world_mut(),
        PrivateHandCard {
            object_id: 56,
            owner: SEAT_0,
            card_name: "OWN_REMOVAL".to_owned(),
            mana_cost_text: "{W}".to_owned(),
            rules_text: "destroy".to_owned(),
        },
    );

    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::CastSpell {
            claimed_seat: 0,
            card_entity_bits: own_hand.to_bits(),
            targets: vec![NetTargetRef::PublicEntity(pub_perm.to_bits())],
            is_instant_speed: true,
        },
    );
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::SendWhisper {
            claimed_seat: 0,
            to_seat: 2,
            text: "deal on turn 4?".to_owned(),
        },
    );
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::PassPriority { claimed_seat: 0 },
    );

    assert!(pod.server.world().resource::<SecurityAuditLog>().is_empty());
    assert_eq!(
        pod.server
            .world()
            .resource::<ValidatedActionQueue>()
            .accepted
            .len(),
        3
    );
}

// ============================================================================
// 26..33: Card-back counts, determinism, delayed spectator, late join & E2E
// ============================================================================

#[test]
fn t26_public_card_back_count_replicates_counts_without_hand_or_library_identity() {
    let mut pod = PodHarness::new();
    let mut clients = [
        build_sync_client_app(),
        build_sync_client_app(),
        build_sync_client_app(),
        build_sync_client_app(),
        build_sync_client_app(),
    ];
    for c in &mut clients {
        c.world_mut()
            .resource_mut::<NextState<ClientState>>()
            .as_mut()
            .set_if_different(ClientState::Connected);
        c.update();
    }
    // Transition server to Running and complete initial Replicon handshake.
    pod.tick_and_exchange_with_clients(&mut clients);

    let canaries = spawn_full_canary_pod(&mut pod);
    pod.tick_and_exchange_with_clients(&mut clients);

    // Every client (including spectator) sees all 4 seats' PublicCardBackCount.
    for client_app in &mut clients {
        let mut q = client_app.world_mut().query::<&PublicCardBackCount>();
        let counts: Vec<_> = q.iter(client_app.world()).collect();
        assert_eq!(counts.len(), 4);
        assert!(counts.iter().all(|c| c.hand_count == 7));
    }
    let _ = audit_wire_matrix(&pod.client_views(), &canaries, true).unwrap();
}

#[test]
fn t27_security_audit_digest_and_filter_json_round_trip_are_deterministic() {
    let mut log_a = SecurityAuditLog::default();
    let mut log_b = SecurityAuditLog::default();
    for log in [&mut log_a, &mut log_b] {
        log.record(
            1,
            SecurityViolationKind::SpoofedSeatId,
            42,
            Some(SEAT_1),
            Some(0),
            None,
            "spoof",
        );
        log.record(
            2,
            SecurityViolationKind::HiddenZoneTargetPeek,
            99,
            Some(SEAT_2),
            Some(2),
            Some(1234),
            "peek",
        );
    }
    assert_eq!(log_a.digest(), log_b.digest());
    assert_eq!(log_a.digest_hex().len(), 16);

    let filter = SeatVisibilityFilter::alliance(&[SEAT_0, SEAT_3]).unwrap();
    let json = serde_json::to_string(&filter).unwrap();
    let decoded: SeatVisibilityFilter = serde_json::from_str(&json).unwrap();
    assert_eq!(filter, decoded);
    assert_eq!(decoded.authorized_seats(), vec![SEAT_0, SEAT_3]);
}

#[test]
fn t28_delayed_spectator_buffer_withholds_frames_until_delay_elapses() {
    let mut buf = SpectatorDelayBuffer::new(3, 8);
    let mk = |tick: u64| PublicSnapshotFrame {
        server_tick: tick,
        turn_phase: PublicTurnPhase {
            session_phase: SessionPhase::ActiveGame,
            turn_number: 1,
            phase_label: "Main1".to_owned(),
            active_seat: SEAT_0,
            priority_seat: Some(SEAT_0),
            state_tick: tick,
        },
        seat_summaries: vec![],
        card_back_counts: vec![],
        battlefield: vec![],
        stack: vec![],
        graveyards: vec![],
        exile: vec![],
    };
    buf.push_public_frame(mk(10));
    buf.push_public_frame(mk(11));
    assert!(buf.pop_ready(10).is_none());
    assert!(buf.pop_ready(12).is_none());
    assert_eq!(buf.pop_ready(13).unwrap().server_tick, 10);
    assert!(buf.pop_ready(13).is_none());
    assert_eq!(buf.pop_ready(14).unwrap().server_tick, 11);
    assert!(buf.is_empty());
}

#[test]
fn t29_reconnect_secret_token_never_leaks_and_matches_server_side_only() {
    let mut pod = PodHarness::new();
    let tok = pod
        .server
        .world_mut()
        .spawn(ReconnectSecretToken {
            seat: SEAT_3,
            token_secret: "CNRY_RECONN_ONLY_ON_SERVER_XYZ".to_owned(),
            generation: 5,
        })
        .id();
    pod.tick_and_capture();

    let stored = pod.server.world().get::<ReconnectSecretToken>(tok).unwrap();
    assert_eq!(stored.token_secret, "CNRY_RECONN_ONLY_ON_SERVER_XYZ");
    for (viewer, _, wire) in pod.client_views() {
        assert_zero_byte_leak(wire, b"CNRY_RECONN_ONLY_ON_SERVER_XYZ", "reconn", &viewer).unwrap();
    }
}

#[test]
fn t30_late_joining_spectator_receives_zero_bytes_of_prior_private_entities() {
    let mut pod = PodHarness::new();
    let canaries = spawn_full_canary_pod(&mut pod);
    pod.tick_and_capture();

    // Connect a brand-new second spectator AFTER all secrets already exist.
    let late_spectator = connect_and_authorize_spectator(&mut pod.server);
    pod.tick_and_capture();

    let late_wire = pod.capture.bytes_for(late_spectator);
    assert!(find_canary_leak(late_wire, b"PUB_BF_SOL_RING_CANARY").is_some());
    for canary in &canaries {
        assert_zero_byte_leak(late_wire, &canary.bytes, &canary.label, "late_spectator").unwrap();
    }
}

#[test]
fn t31_control_chars_and_invalid_chat_rejected_by_message_firewall() {
    let mut pod = PodHarness::new();
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::SendWhisper {
            claimed_seat: 0,
            to_seat: 1,
            text: "bad\u{0000}null".to_owned(),
        },
    );
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[0]),
        CommanderNetAction::SendPublicChat {
            claimed_seat: 0,
            text: "   ".to_owned(),
        },
    );

    let events = pod.server.world().resource::<SecurityAuditLog>().events();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|e| e.kind == SecurityViolationKind::MessageFirewallRejected)
    );
}

#[test]
fn t32_end_to_end_client_trigger_over_replicon_messages_is_validated_by_server() {
    let mut server = build_sync_server_app();
    let mut client0 = build_sync_client_app();
    let mut client1 = build_sync_client_app();

    server
        .world_mut()
        .resource_mut::<NextState<ServerState>>()
        .as_mut()
        .set_if_different(ServerState::Running);
    let e0 = server
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            ClientSeat(SEAT_0),
        ))
        .id();
    let e1 = server
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            ClientSeat(SEAT_1),
        ))
        .id();

    for c in [&mut client0, &mut client1] {
        c.world_mut()
            .resource_mut::<NextState<ClientState>>()
            .as_mut()
            .set_if_different(ClientState::Connected);
        c.update();
    }
    // Advance server once so ServerState::Running is active before receiving client messages.
    server.update();

    // Client 0 triggers a valid PassPriority; Client 1 attempts a spoofed PassPriority.
    client0
        .world_mut()
        .client_trigger(CommanderNetAction::PassPriority { claimed_seat: 0 });
    client1
        .world_mut()
        .client_trigger(CommanderNetAction::PassPriority { claimed_seat: 0 });
    client0.update();
    client1.update();

    for (entity, client_app) in [(e0, &mut client0), (e1, &mut client1)] {
        let mut cmsgs = client_app.world_mut().resource_mut::<ClientMessages>();
        let drained: Vec<_> = cmsgs.drain_sent().collect();
        let mut smsgs = server.world_mut().resource_mut::<ServerMessages>();
        for (ch, bytes) in drained {
            smsgs.insert_received(entity, ch, bytes);
        }
    }
    server.update();
    // Flush one more update so queued client events finish triggering observers.
    server.update();

    let accepted = server.world().resource::<ValidatedActionQueue>();
    assert_eq!(accepted.accepted.len(), 1);
    assert_eq!(accepted.accepted[0].0, SEAT_0);

    let audit = server.world().resource::<SecurityAuditLog>();
    assert_eq!(audit.len(), 1);
    assert_eq!(
        audit.last().unwrap().kind,
        SecurityViolationKind::SpoofedSeatId
    );
    assert_eq!(audit.last().unwrap().authenticated_seat, Some(SEAT_1));
}

#[test]
fn t33_eliminated_seat_blocked_from_gameplay_but_allowed_public_chat() {
    let mut pod = PodHarness::new();
    {
        let mut turn = pod.server.world_mut().resource_mut::<TurnAuthorityState>();
        turn.eliminated_mask |= 1_u8 << SEAT_3.index();
    }
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[3]),
        CommanderNetAction::DeclareAttack {
            claimed_seat: 3,
            attacker_bits: 0,
            defender_seat: 0,
        },
    );
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seats[3]),
        CommanderNetAction::SendPublicChat {
            claimed_seat: 3,
            text: "good game everyone!".to_owned(),
        },
    );

    let audit = pod.server.world().resource::<SecurityAuditLog>();
    assert_eq!(audit.len(), 1);
    assert_eq!(
        audit.last().unwrap().kind,
        SecurityViolationKind::EliminatedSeatAction
    );
    assert_eq!(
        pod.server
            .world()
            .resource::<ValidatedActionQueue>()
            .accepted
            .len(),
        1
    );
}
