#![forbid(unsafe_code)]
//! G95.6 comprehensive 4-player Commander Replicon QA suite.
//!
//! Covers:
//! 1. Full hidden-info separation across all 4 seats + spectator with injected sentinels
//!    for hands, ordered libraries, face-down morph permanents, face-down exile secrets,
//!    scry buffers, RNG seeds, and reconnect tokens (wire-byte AND client ECS world checks).
//! 2. Mid-turn disconnect & reconnect resync determinism for Seat 2 with exact public state
//!    digest equality, zero duplicate/dropped replicated entities, intact hidden-info
//!    boundaries, and mid-disconnect drawn card delivery.
//! 3. Spectator view isolation (public board/stack/life/commander-tax + opaque counts only;
//!    zero private hands, library order, or mutating actions).
//! 4. Multiplayer priority & Smart Auto-Pass action validation matrix with instant/ability
//!    retention, sorcery-timing rejection, hidden-target rejection, and deterministic audit digest.
//! 5. Revoked alliance whisper isolation across disconnect/reconnect.
//! 6. Accidental `Replicated` Tier-3 strip under concurrent Seat 2 reconnect catchup.

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use bevy_replicon::shared::backend::client_messages::ClientMessages;
use bevy_replicon::shared::backend::server_messages::ServerMessages;
use ef_commander_live_session::{
    CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_replicon_commander_sync::*;
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId, fnv1a_64};

struct QaPod {
    server: App,
    seat_entities: [Entity; 4],
    seat_clients: [Option<App>; 4],
    spectator_entity: Entity,
    spectator_client: App,
    capture: ServerWireCapture,
}

impl QaPod {
    fn new() -> Self {
        let mut server = build_sync_server_app();
        let seat_entities = [
            connect_and_authorize_seat(&mut server, SEAT_0),
            connect_and_authorize_seat(&mut server, SEAT_1),
            connect_and_authorize_seat(&mut server, SEAT_2),
            connect_and_authorize_seat(&mut server, SEAT_3),
        ];
        let mut seat_clients = [
            Some(Self::connected_client()),
            Some(Self::connected_client()),
            Some(Self::connected_client()),
            Some(Self::connected_client()),
        ];
        let spectator_entity = connect_and_authorize_spectator(&mut server);
        let mut spectator_client = Self::connected_client();

        // Establish initial Running / Connected state handshake across all 5 apps.
        Self::exchange_once(
            &mut server,
            seat_entities,
            &mut seat_clients,
            spectator_entity,
            &mut spectator_client,
            &mut ServerWireCapture::new(),
        );

        Self {
            server,
            seat_entities,
            seat_clients,
            spectator_entity,
            spectator_client,
            capture: ServerWireCapture::new(),
        }
    }

    fn connected_client() -> App {
        let mut app = build_sync_client_app();
        app.world_mut()
            .resource_mut::<NextState<ClientState>>()
            .as_mut()
            .set_if_different(ClientState::Connected);
        app.update();
        app
    }

    fn exchange_once(
        server: &mut App,
        seat_entities: [Entity; 4],
        seat_clients: &mut [Option<App>; 4],
        spectator_entity: Entity,
        spectator_client: &mut App,
        capture: &mut ServerWireCapture,
    ) {
        // Push client -> server messages for connected seats + spectator.
        for (idx, client_opt) in seat_clients.iter_mut().enumerate() {
            if let Some(client_app) = client_opt.as_mut() {
                let drained: Vec<_> = client_app
                    .world_mut()
                    .resource_mut::<ClientMessages>()
                    .drain_sent()
                    .collect();
                let mut sm = server.world_mut().resource_mut::<ServerMessages>();
                for (ch, bytes) in drained {
                    sm.insert_received(seat_entities[idx], ch, bytes);
                }
            }
        }
        {
            let drained: Vec<_> = spectator_client
                .world_mut()
                .resource_mut::<ClientMessages>()
                .drain_sent()
                .collect();
            let mut sm = server.world_mut().resource_mut::<ServerMessages>();
            for (ch, bytes) in drained {
                sm.insert_received(spectator_entity, ch, bytes);
            }
        }

        server.update();
        let _ = capture.snapshot_server_messages(server);

        let outbound: Vec<_> = server
            .world_mut()
            .resource_mut::<ServerMessages>()
            .drain_sent()
            .collect();

        for (client_entity, ch, bytes) in outbound {
            if client_entity == spectator_entity {
                spectator_client
                    .world_mut()
                    .resource_mut::<ClientMessages>()
                    .insert_received(ch, bytes);
            } else if let Some(pos) = seat_entities.iter().position(|&e| e == client_entity)
                && let Some(client_app) = seat_clients[pos].as_mut()
            {
                client_app
                    .world_mut()
                    .resource_mut::<ClientMessages>()
                    .insert_received(ch, bytes);
            }
        }

        for client_app in seat_clients.iter_mut().flatten() {
            client_app.update();
        }
        spectator_client.update();
    }

    fn sync(&mut self) {
        Self::exchange_once(
            &mut self.server,
            self.seat_entities,
            &mut self.seat_clients,
            self.spectator_entity,
            &mut self.spectator_client,
            &mut self.capture,
        );
    }

    fn disconnect_seat(&mut self, seat_idx: usize) {
        let old_entity = self.seat_entities[seat_idx];
        let _ = self.server.world_mut().despawn(old_entity);
        self.seat_clients[seat_idx] = None;
    }

    fn reconnect_seat(&mut self, seat: SeatId) -> (Entity, Vec<u8>) {
        let idx = seat.index() as usize;
        let new_entity = connect_and_authorize_seat(&mut self.server, seat);
        self.seat_entities[idx] = new_entity;
        self.seat_clients[idx] = Some(Self::connected_client());
        self.sync();
        // Second sync ensures any deferred update/delta pass is also captured for the new entity.
        self.sync();
        let fresh_wire = self.capture.bytes_for(new_entity).to_vec();
        (new_entity, fresh_wire)
    }

    fn client_views(&self) -> Vec<(String, Option<u8>, &[u8])> {
        vec![
            (
                "seat-0".to_owned(),
                Some(0),
                self.capture.bytes_for(self.seat_entities[0]),
            ),
            (
                "seat-1".to_owned(),
                Some(1),
                self.capture.bytes_for(self.seat_entities[1]),
            ),
            (
                "seat-2".to_owned(),
                Some(2),
                self.capture.bytes_for(self.seat_entities[2]),
            ),
            (
                "seat-3".to_owned(),
                Some(3),
                self.capture.bytes_for(self.seat_entities[3]),
            ),
            (
                "spectator".to_owned(),
                None,
                self.capture.bytes_for(self.spectator_entity),
            ),
        ]
    }
}

fn dispatch_action(server: &mut App, client_id: ClientId, message: CommanderNetAction) {
    server
        .world_mut()
        .trigger(FromClient { client_id, message });
}

fn public_state_digest(app: &mut App) -> (u64, PublicCounts) {
    let world = app.world_mut();

    let mut phases: Vec<PublicTurnPhase> = world
        .query::<&PublicTurnPhase>()
        .iter(world)
        .cloned()
        .collect();
    phases.sort_by_key(|p| (p.turn_number, p.state_tick, p.phase_label.clone()));

    let mut seats: Vec<PublicSeatSummary> = world
        .query::<&PublicSeatSummary>()
        .iter(world)
        .cloned()
        .collect();
    seats.sort_by_key(|s| s.seat.index());

    let mut card_backs: Vec<PublicCardBackCount> = world
        .query::<&PublicCardBackCount>()
        .iter(world)
        .copied()
        .collect();
    card_backs.sort_by_key(|c| c.seat.index());

    let mut bf: Vec<PublicBattlefieldPermanent> = world
        .query::<&PublicBattlefieldPermanent>()
        .iter(world)
        .cloned()
        .collect();
    bf.sort_by_key(|p| p.object_id);

    let mut stack: Vec<PublicStackEntry> = world
        .query::<&PublicStackEntry>()
        .iter(world)
        .cloned()
        .collect();
    stack.sort_by_key(|s| (s.stack_index, s.stack_item_id));

    let mut gy: Vec<PublicGraveyardEntry> = world
        .query::<&PublicGraveyardEntry>()
        .iter(world)
        .cloned()
        .collect();
    gy.sort_by_key(|g| (g.owner.index(), g.position, g.object_id));

    let mut exile: Vec<PublicExileEntry> = world
        .query::<&PublicExileEntry>()
        .iter(world)
        .cloned()
        .collect();
    exile.sort_by_key(|e| e.object_id);

    let counts = PublicCounts {
        phases: phases.len(),
        seats: seats.len(),
        card_backs: card_backs.len(),
        battlefield: bf.len(),
        stack: stack.len(),
        graveyards: gy.len(),
        exile: exile.len(),
    };

    let payload = serde_json::to_vec(&(phases, seats, card_backs, bf, stack, gy, exile))
        .expect("serialize public view");
    (fnv1a_64(&payload), counts)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PublicCounts {
    phases: usize,
    seats: usize,
    card_backs: usize,
    battlefield: usize,
    stack: usize,
    graveyards: usize,
    exile: usize,
}

fn spawn_public_board(world: &mut World) -> (Entity, Entity, Vec<Entity>) {
    let turn_ent = world
        .spawn((
            Replicated,
            PublicTurnPhase {
                session_phase: SessionPhase::ActiveGame,
                turn_number: 4,
                phase_label: "G95_PUB_PHASE_MAIN1".to_owned(),
                active_seat: SEAT_0,
                priority_seat: Some(SEAT_0),
                state_tick: 20,
            },
        ))
        .id();

    let stack_ent = world
        .spawn((
            Replicated,
            PublicStackEntry {
                stack_item_id: 20_001,
                source_object_id: 10_001,
                label: "G95_PUB_STACK_SWORDS".to_owned(),
                controller: SEAT_0,
                stack_index: 0,
                target_labels: vec!["perm:10002".to_owned()],
            },
        ))
        .id();

    world.spawn((
        Replicated,
        PublicBattlefieldPermanent {
            object_id: 10_001,
            card_name: "G95_PUB_BF_ARCANE_SIGNET".to_owned(),
            controller: SEAT_0,
            owner: SEAT_0,
            tapped: false,
            power_toughness: None,
            plus_one_counters: 0,
        },
    ));
    world.spawn((
        Replicated,
        PublicBattlefieldPermanent {
            object_id: 10_002,
            card_name: "G95_PUB_BF_COMMAND_BEACON".to_owned(),
            controller: SEAT_3,
            owner: SEAT_3,
            tapped: true,
            power_toughness: Some((3, 4)),
            plus_one_counters: 1,
        },
    ));
    world.spawn((
        Replicated,
        PublicGraveyardEntry {
            object_id: 30_001,
            owner: SEAT_1,
            card_name: "G95_PUB_GY_PATH".to_owned(),
            position: 0,
        },
    ));
    world.spawn((
        Replicated,
        PublicExileEntry {
            object_id: 40_001,
            owner: SEAT_2,
            card_name: "G95_PUB_EXILE_FACE_UP_SOL_RING".to_owned(),
        },
    ));

    let mut seat_summary_ents = Vec::new();
    for seat in SeatId::ALL {
        let i = seat.index();
        let se = world
            .spawn((
                Replicated,
                PublicSeatSummary {
                    seat,
                    display_name: format!("G95_PLAYER_{i}"),
                    life: 40 - i32::from(i) * 3,
                    poison_counters: u32::from(i),
                    eliminated: false,
                    commander_tax: u32::from(i) * 2,
                    land_drops_used: 1,
                    command_zone_names: vec![format!("G95_PUB_CMDR_{i}")],
                },
            ))
            .id();
        seat_summary_ents.push(se);
        world.spawn((
            Replicated,
            PublicCardBackCount {
                seat,
                hand_count: 6,
                library_count: 88 - u32::from(i),
                face_down_count: 2,
            },
        ));
    }

    (turn_ent, stack_ent, seat_summary_ents)
}

fn spawn_all_seat_sentinels(world: &mut World) -> (Vec<SecretCanary>, [Entity; 4]) {
    let mut canaries = Vec::new();
    let mut hand_entities = [Entity::PLACEHOLDER; 4];

    for seat in SeatId::ALL {
        let i = seat.index();
        let owner_mask = 1_u8 << i;

        // Hand sentinel (name + card-ID sentinel + rules text).
        let hand_name = format!("SNT_G95_HAND_S{i}_ALPHA_7c41");
        let hand_rules = format!("SNT_G95_HAND_OBJID_950{i}_RULES_e81d");
        let hand_ent = spawn_private_hand_card(
            world,
            PrivateHandCard {
                object_id: 950_000 + u64::from(i) * 100 + 1,
                owner: seat,
                card_name: hand_name.clone(),
                mana_cost_text: "{1}{U}{B}".to_owned(),
                rules_text: hand_rules.clone(),
            },
        );
        hand_entities[i as usize] = hand_ent;
        canaries.push(SecretCanary {
            label: format!("hand_name_s{i}"),
            bytes: hand_name.into_bytes(),
            authorized_seat_mask: owner_mask,
        });
        canaries.push(SecretCanary {
            label: format!("hand_rules_s{i}"),
            bytes: hand_rules.into_bytes(),
            authorized_seat_mask: owner_mask,
        });

        // Scry sentinel.
        let scry_card = format!("SNT_G95_SCRY_S{i}_PEEK_3b92");
        spawn_private_scry_buffer(
            world,
            PrivateScryBuffer {
                owner: seat,
                peeked_cards: vec![scry_card.clone()],
                depth: 2,
                opened_tick: 20,
            },
        );
        canaries.push(SecretCanary {
            label: format!("scry_s{i}"),
            bytes: scry_card.into_bytes(),
            authorized_seat_mask: owner_mask,
        });

        // Face-down morph permanent sentinel.
        let morph_secret = format!("SNT_G95_MORPH_S{i}_WILLBENDER_a10f");
        spawn_private_face_down_secret(
            world,
            PrivateFaceDownSecret {
                object_id: 952_000 + u64::from(i),
                owner: seat,
                true_card_name: morph_secret.clone(),
                secret_kind: "morph".to_owned(),
            },
        );
        canaries.push(SecretCanary {
            label: format!("morph_s{i}"),
            bytes: morph_secret.into_bytes(),
            authorized_seat_mask: owner_mask,
        });

        // Face-down exile sentinel.
        let exile_fd_secret = format!("SNT_G95_EXILE_FD_S{i}_BOJUKA_6f55");
        spawn_private_face_down_secret(
            world,
            PrivateFaceDownSecret {
                object_id: 953_000 + u64::from(i),
                owner: seat,
                true_card_name: exile_fd_secret.clone(),
                secret_kind: "exile_face_down".to_owned(),
            },
        );
        canaries.push(SecretCanary {
            label: format!("exile_fd_s{i}"),
            bytes: exile_fd_secret.into_bytes(),
            authorized_seat_mask: owner_mask,
        });

        // Tier-3 server-only library order sentinels (top / mid / bot).
        let lib_top = format!("SNT_G95_LIB_S{i}_TOP_1111");
        let lib_mid = format!("SNT_G95_LIB_S{i}_MID_2222");
        let lib_bot = format!("SNT_G95_LIB_S{i}_BOT_3333");
        world.spawn(AuthoritativeLibraryDeck {
            owner: seat,
            ordered_card_names: vec![lib_top.clone(), lib_mid.clone(), lib_bot.clone()],
            shuffle_revision: 13,
        });
        for (slot, text) in [("top", lib_top), ("mid", lib_mid), ("bot", lib_bot)] {
            canaries.push(SecretCanary {
                label: format!("tier3_lib_{slot}_s{i}"),
                bytes: text.into_bytes(),
                authorized_seat_mask: 0,
            });
        }

        // Tier-3 reconnect secret token.
        let tok = format!("SNT_G95_RECONN_S{i}_SECRET_9999");
        world.spawn(ReconnectSecretToken {
            seat,
            token_secret: tok.clone(),
            generation: 2,
        });
        canaries.push(SecretCanary {
            label: format!("tier3_tok_s{i}"),
            bytes: tok.into_bytes(),
            authorized_seat_mask: 0,
        });
    }

    let rng_tag = "SNT_G95_RNG_SEED_DEADBEEF_77";
    let rng_val: u64 = 0xDEAD_BEEF_1337_C0DE;
    world.spawn(HiddenRngSeed {
        seed_value: rng_val,
        seed_bytes: b"\xde\xad\xbe\xef\x13\x37\xc0\xde".to_vec(),
        audit_tag: rng_tag.to_owned(),
    });
    canaries.push(SecretCanary {
        label: "tier3_rng_tag".to_owned(),
        bytes: rng_tag.as_bytes().to_vec(),
        authorized_seat_mask: 0,
    });
    canaries.push(SecretCanary {
        label: "tier3_rng_u64_le".to_owned(),
        bytes: rng_val.to_le_bytes().to_vec(),
        authorized_seat_mask: 0,
    });

    (canaries, hand_entities)
}

fn assert_client_ecs_private_ownership(client_app: &mut App, expected_owner: Option<SeatId>) {
    let world = client_app.world_mut();
    let hands: Vec<PrivateHandCard> = world
        .query::<&PrivateHandCard>()
        .iter(world)
        .cloned()
        .collect();
    let scries: Vec<PrivateScryBuffer> = world
        .query::<&PrivateScryBuffer>()
        .iter(world)
        .cloned()
        .collect();
    let fds: Vec<PrivateFaceDownSecret> = world
        .query::<&PrivateFaceDownSecret>()
        .iter(world)
        .cloned()
        .collect();
    let whispers: Vec<PrivateAllianceWhisper> = world
        .query::<&PrivateAllianceWhisper>()
        .iter(world)
        .cloned()
        .collect();

    match expected_owner {
        None => {
            assert!(hands.is_empty(), "spectator received PrivateHandCard");
            assert!(scries.is_empty(), "spectator received PrivateScryBuffer");
            assert!(fds.is_empty(), "spectator received PrivateFaceDownSecret");
            assert!(
                whispers.is_empty(),
                "spectator received PrivateAllianceWhisper"
            );
        }
        Some(owner) => {
            assert!(
                !hands.is_empty(),
                "seat {owner} must receive its own PrivateHandCard"
            );
            assert!(
                hands.iter().all(|h| h.owner == owner),
                "seat {owner} received opponent PrivateHandCard: {hands:?}"
            );
            assert!(
                scries.iter().all(|s| s.owner == owner),
                "seat {owner} received opponent PrivateScryBuffer: {scries:?}"
            );
            assert!(
                fds.iter().all(|f| f.owner == owner),
                "seat {owner} received opponent PrivateFaceDownSecret: {fds:?}"
            );
            assert!(
                fds.len() >= 2,
                "seat {owner} must receive both its morph and exile_face_down secrets"
            );
            assert!(
                whispers.iter().all(|w| w.participants.contains(&owner)),
                "seat {owner} received unauthorized PrivateAllianceWhisper: {whispers:?}"
            );
        }
    }
}

#[test]
fn hidden_info_sentinels_zero_leak_hand_library_morph_exile_across_all_seats_and_spectator() {
    let mut pod = QaPod::new();
    let _ = spawn_public_board(pod.server.world_mut());
    let (mut canaries, hand_ents) = spawn_all_seat_sentinels(pod.server.world_mut());

    // Initial replication tick.
    pod.sync();

    // Delta mutation tick: mutate every seat's private hand card with a V2 sentinel.
    for seat in SeatId::ALL {
        let i = seat.index();
        let v2 = format!("SNT_G95_HAND_DELTA_S{i}_V2_44aa");
        pod.server
            .world_mut()
            .get_mut::<PrivateHandCard>(hand_ents[i as usize])
            .expect("hand entity")
            .card_name = v2.clone();
        canaries.push(SecretCanary {
            label: format!("hand_delta_v2_s{i}"),
            bytes: v2.into_bytes(),
            authorized_seat_mask: 1_u8 << i,
        });
    }
    pod.sync();

    // 1. Raw outbound wire-byte canary matrix across all 4 seats + spectator.
    let report = audit_wire_matrix(&pod.client_views(), &canaries, true)
        .expect("zero unauthorized sentinel bytes allowed on any wire");
    // 4 seats * (hand_name, hand_rules, scry, morph, exile_fd, hand_delta_v2) = 24 authorized hits.
    assert_eq!(report.authorized_hits_verified, 24);
    assert!(report.total_bytes_scanned > 1000);

    // 2. Client ECS world ownership verification (catches deserialization/routing leaks).
    for (idx, seat) in SeatId::ALL.into_iter().enumerate() {
        let client_app = pod.seat_clients[idx].as_mut().expect("seat connected");
        assert_client_ecs_private_ownership(client_app, Some(seat));
    }
    assert_client_ecs_private_ownership(&mut pod.spectator_client, None);
}

#[test]
fn reconnect_resync_seat2_mid_turn_preserves_determinism_and_hidden_boundaries() {
    let mut pod = QaPod::new();
    let (turn_ent, _stack_ent, seat_summary_ents) = spawn_public_board(pod.server.world_mut());
    let (mut canaries, _hand_ents) = spawn_all_seat_sentinels(pod.server.world_mut());

    // Initial full pod sync.
    pod.sync();
    let (initial_digest, initial_counts) =
        public_state_digest(pod.seat_clients[2].as_mut().expect("s2 connected"));
    assert_eq!(initial_counts.phases, 1);
    assert_eq!(initial_counts.seats, 4);
    assert_eq!(initial_counts.card_backs, 4);

    // Disconnect Seat 2 mid-turn.
    let old_seat2_entity = pod.seat_entities[2];
    pod.disconnect_seat(2);

    // Advance turn/stack/priority/Smart Auto-Pass with Seats 0/1/3 while Seat 2 is offline.
    {
        let mut turn = pod.server.world_mut().resource_mut::<TurnAuthorityState>();
        turn.turn_number = 4;
        turn.active_seat = SEAT_0;
        turn.priority_seat = Some(SEAT_1);
        turn.phase_window = PhaseWindow::CombatOrInstant;
        turn.current_tick = 25;
    }
    dispatch_action(
        &mut pod.server,
        ClientId::Client(pod.seat_entities[1]),
        CommanderNetAction::PassPriority { claimed_seat: 1 },
    );
    // Reject any stale action claiming to come from the disconnected Seat 2 entity!
    dispatch_action(
        &mut pod.server,
        ClientId::Client(old_seat2_entity),
        CommanderNetAction::PassPriority { claimed_seat: 2 },
    );

    // Mutate public board, life, commander tax, turn phase, and add a new stack entry.
    {
        let world = pod.server.world_mut();
        let mut tp = world.get_mut::<PublicTurnPhase>(turn_ent).expect("turn");
        tp.priority_seat = Some(SEAT_3);
        tp.state_tick = 26;
        tp.phase_label = "G95_PUB_PHASE_RESPONSE_WINDOW".to_owned();

        let mut s0 = world
            .get_mut::<PublicSeatSummary>(seat_summary_ents[0])
            .expect("s0 summary");
        s0.life = 34;
        s0.commander_tax = 4;

        world.spawn((
            Replicated,
            PublicStackEntry {
                stack_item_id: 20_002,
                source_object_id: 10_002,
                label: "G95_PUB_STACK_NEGATE_WHILE_S2_OFFLINE".to_owned(),
                controller: SEAT_3,
                stack_index: 1,
                target_labels: vec!["stack:20001".to_owned()],
            },
        ));
    }

    // Spawn new mid-disconnect private secrets for Seats 1, 2 (drawn while offline!), and 3.
    let s1_mid = "SNT_G95_MID_DC_S1_FORCE_OF_WILL";
    let s2_mid = "SNT_G95_MID_DC_S2_DRAWN_CYCLONIC_RIFT";
    let s3_mid = "SNT_G95_MID_DC_S3_EXILE_FD_TRUTH";
    spawn_private_hand_card(
        pod.server.world_mut(),
        PrivateHandCard {
            object_id: 960_101,
            owner: SEAT_1,
            card_name: s1_mid.to_owned(),
            mana_cost_text: "{3}{U}{U}".to_owned(),
            rules_text: "counter".to_owned(),
        },
    );
    spawn_private_hand_card(
        pod.server.world_mut(),
        PrivateHandCard {
            object_id: 960_201,
            owner: SEAT_2,
            card_name: s2_mid.to_owned(),
            mana_cost_text: "{1}{U}".to_owned(),
            rules_text: "bounce".to_owned(),
        },
    );
    spawn_private_face_down_secret(
        pod.server.world_mut(),
        PrivateFaceDownSecret {
            object_id: 960_301,
            owner: SEAT_3,
            true_card_name: s3_mid.to_owned(),
            secret_kind: "exile_face_down".to_owned(),
        },
    );
    canaries.push(SecretCanary {
        label: "mid_dc_s1".to_owned(),
        bytes: s1_mid.as_bytes().to_vec(),
        authorized_seat_mask: 1 << 1,
    });
    canaries.push(SecretCanary {
        label: "mid_dc_s2".to_owned(),
        bytes: s2_mid.as_bytes().to_vec(),
        authorized_seat_mask: 1 << 2,
    });
    canaries.push(SecretCanary {
        label: "mid_dc_s3".to_owned(),
        bytes: s3_mid.as_bytes().to_vec(),
        authorized_seat_mask: 1 << 3,
    });

    // Advance Seats 0/1/3 + spectator while Seat 2 is offline.
    pod.sync();

    // Reconnect Seat 2 as a brand-new client entity & fresh App!
    let (_new_s2_entity, fresh_s2_wire) = pod.reconnect_seat(SEAT_2);

    // 1. Reconnected Seat 2 public digest AND entity counts MUST match Seats 0, 1, 3, and spectator!
    let (s0_digest, s0_counts) =
        public_state_digest(pod.seat_clients[0].as_mut().expect("s0 connected"));
    let (s1_digest, s1_counts) =
        public_state_digest(pod.seat_clients[1].as_mut().expect("s1 connected"));
    let (s2_digest, s2_counts) =
        public_state_digest(pod.seat_clients[2].as_mut().expect("s2 reconnected"));
    let (s3_digest, s3_counts) =
        public_state_digest(pod.seat_clients[3].as_mut().expect("s3 connected"));
    let (spec_digest, spec_counts) = public_state_digest(&mut pod.spectator_client);

    assert_ne!(s2_digest, initial_digest, "state must have advanced");
    assert_eq!(s2_digest, s0_digest, "seat 2 diverged from seat 0");
    assert_eq!(s2_digest, s1_digest, "seat 2 diverged from seat 1");
    assert_eq!(s2_digest, s3_digest, "seat 2 diverged from seat 3");
    assert_eq!(s2_digest, spec_digest, "seat 2 diverged from spectator");

    // Zero duplicate or dropped entities across all clients.
    assert_eq!(s2_counts.phases, 1);
    assert_eq!(s2_counts.seats, 4);
    assert_eq!(s2_counts.card_backs, 4);
    assert_eq!(s2_counts.stack, 2);
    assert_eq!(s2_counts.battlefield, 2);
    assert_eq!(s2_counts, s0_counts);
    assert_eq!(s2_counts, s1_counts);
    assert_eq!(s2_counts, s3_counts);
    assert_eq!(s2_counts, spec_counts);

    // 2. Reconnected Seat 2 receives its OWN mid-disconnect drawn card, and ZERO unauthorized secrets!
    assert!(
        find_canary_leak(&fresh_s2_wire, s2_mid.as_bytes()).is_some(),
        "reconnected Seat 2 must receive the card drawn while offline"
    );
    let fresh_views = [
        (
            "seat-0".to_owned(),
            Some(0),
            pod.capture.bytes_for(pod.seat_entities[0]),
        ),
        (
            "seat-1".to_owned(),
            Some(1),
            pod.capture.bytes_for(pod.seat_entities[1]),
        ),
        (
            "seat-2-reconnected".to_owned(),
            Some(2),
            fresh_s2_wire.as_slice(),
        ),
        (
            "seat-3".to_owned(),
            Some(3),
            pod.capture.bytes_for(pod.seat_entities[3]),
        ),
        (
            "spectator".to_owned(),
            None,
            pod.capture.bytes_for(pod.spectator_entity),
        ),
    ];
    let _report = audit_wire_matrix(&fresh_views, &canaries, true)
        .expect("reconnect resync must preserve zero-leak boundaries");
    assert_client_ecs_private_ownership(
        pod.seat_clients[2].as_mut().expect("s2 reconnected"),
        Some(SEAT_2),
    );

    // Verify stale disconnected Seat 2 action was rejected fail-closed.
    let audit = pod.server.world().resource::<SecurityAuditLog>();
    assert_eq!(audit.len(), 1);
    assert_eq!(
        audit.last().expect("audit").kind,
        SecurityViolationKind::UnauthenticatedClient
    );
}

#[test]
fn spectator_isolation_receives_only_public_board_stack_life_commander_tax_and_rejects_mutations() {
    let mut pod = QaPod::new();
    let _ = spawn_public_board(pod.server.world_mut());
    let (canaries, _hand_ents) = spawn_all_seat_sentinels(pod.server.world_mut());
    spawn_private_alliance_whisper(
        pod.server.world_mut(),
        PrivateAllianceWhisper {
            whisper_id: 777,
            sender: SEAT_0,
            participants: vec![SEAT_0, SEAT_2],
            body: "SNT_G95_SPECTATOR_FORBIDDEN_WHISPER".to_owned(),
            tick: 20,
        },
    )
    .expect("alliance whisper");
    pod.sync();

    // Spectator wire check: zero private or Tier-3 bytes, plus public board/stack/life/tax present.
    let spec_wire = pod.capture.bytes_for(pod.spectator_entity);
    for canary in &canaries {
        assert_zero_byte_leak(spec_wire, &canary.bytes, &canary.label, "spectator").unwrap();
    }
    assert_zero_byte_leak(
        spec_wire,
        b"SNT_G95_SPECTATOR_FORBIDDEN_WHISPER",
        "whisper",
        "spectator",
    )
    .unwrap();
    for pub_needle in [
        b"G95_PUB_BF_ARCANE_SIGNET".as_slice(),
        b"G95_PUB_STACK_SWORDS".as_slice(),
        b"G95_PUB_CMDR_2".as_slice(),
        b"G95_PUB_EXILE_FACE_UP_SOL_RING".as_slice(),
    ] {
        assert!(
            find_canary_leak(spec_wire, pub_needle).is_some(),
            "spectator missing public datum {}",
            String::from_utf8_lossy(pub_needle)
        );
    }

    // Spectator ECS world contains public summaries with exact life & commander tax, zero Tier-2.
    assert_client_ecs_private_ownership(&mut pod.spectator_client, None);
    let summaries: Vec<PublicSeatSummary> = pod
        .spectator_client
        .world_mut()
        .query::<&PublicSeatSummary>()
        .iter(pod.spectator_client.world())
        .cloned()
        .collect();
    assert_eq!(summaries.len(), 4);
    let s3 = summaries.iter().find(|s| s.seat == SEAT_3).expect("seat 3");
    assert_eq!(s3.life, 31);
    assert_eq!(s3.commander_tax, 6);

    // Also verify `project_redacted_snapshot_to_public` + `SpectatorDelayBuffer` drops hidden cards.
    let seat_cfgs: Vec<SeatConfig> = [
        (1u32, "P0", DeckId::AstralExpress),
        (2u32, "P1", DeckId::BelobogCitadel),
        (3u32, "P2", DeckId::XianzhouLuofu),
        (4u32, "P3", DeckId::PenaconyReverie),
    ]
    .into_iter()
    .map(|(seat, name, deck)| {
        serde_json::from_value(serde_json::json!({
            "seat": seat,
            "display_name": name,
            "role": SeatRole::Human,
            "deck": deck,
        }))
        .expect("SeatConfig json")
    })
    .collect();
    let session =
        CommanderLiveSession::new(SessionConfig::new(95_001, seat_cfgs)).expect("session");
    let viewer_pid = session.seat_ids()[0];
    let snap = session.snapshot_for(viewer_pid).expect("snap");
    let unique_hand_names: Vec<String> = snap
        .viewer_hand
        .iter()
        .filter(|c| {
            !matches!(
                c.name.as_str(),
                "Plains" | "Island" | "Mountain" | "Swamp" | "Forest"
            )
        })
        .map(|c| c.name.clone())
        .collect();
    let frame = project_redacted_snapshot_to_public(&snap, 50);
    let mut delay_buf = SpectatorDelayBuffer::new(3, 8);
    delay_buf.push_public_frame(frame);
    assert!(delay_buf.pop_ready(52).is_none());
    let released = delay_buf.pop_ready(53).expect("delayed public frame");
    let json = serde_json::to_string(&released).expect("serialize public frame");
    assert!(!json.contains("viewer_hand"));
    assert!(!json.contains("library_order"));
    assert!(!json.contains("legal_actions"));
    for name in unique_hand_names {
        let in_public = released.battlefield.iter().any(|c| c.card_name == name)
            || released.graveyards.iter().any(|c| c.card_name == name)
            || released.exile.iter().any(|c| c.card_name == name)
            || released
                .seat_summaries
                .iter()
                .any(|s| s.command_zone_names.contains(&name));
        if !in_public {
            assert!(
                !json.contains(&name),
                "projected public spectator frame leaked hand card `{name}`"
            );
        }
    }

    // Spectator mutations are all rejected with SpectatorActionDenied.
    for action in [
        CommanderNetAction::PassPriority { claimed_seat: 0 },
        CommanderNetAction::CastSpell {
            claimed_seat: 0,
            card_entity_bits: 0,
            targets: vec![],
            is_instant_speed: true,
        },
        CommanderNetAction::SendWhisper {
            claimed_seat: 0,
            to_seat: 1,
            text: "peek".to_owned(),
        },
        CommanderNetAction::DeclareAttack {
            claimed_seat: 0,
            attacker_bits: 0,
            defender_seat: 1,
        },
    ] {
        dispatch_action(
            &mut pod.server,
            ClientId::Client(pod.spectator_entity),
            action,
        );
    }
    let events = pod.server.world().resource::<SecurityAuditLog>().events();
    assert_eq!(events.len(), 4);
    assert!(
        events
            .iter()
            .all(|e| e.kind == SecurityViolationKind::SpectatorActionDenied)
    );
}

#[test]
fn multiplayer_priority_and_smart_autopass_action_validation_matrix() {
    let run_scenario = || {
        let mut pod = QaPod::new();
        let pub_perm = pod
            .server
            .world_mut()
            .spawn((
                Replicated,
                PublicBattlefieldPermanent {
                    object_id: 500,
                    card_name: "PUB_TARGET_ARTIFACT".to_owned(),
                    controller: SEAT_0,
                    owner: SEAT_0,
                    tapped: false,
                    power_toughness: None,
                    plus_one_counters: 0,
                },
            ))
            .id();
        let s2_instant = spawn_private_hand_card(
            pod.server.world_mut(),
            PrivateHandCard {
                object_id: 501,
                owner: SEAT_2,
                card_name: "SNT_INSTANT_DISENCHANT".to_owned(),
                mana_cost_text: "{1}{W}".to_owned(),
                rules_text: "destroy artifact".to_owned(),
            },
        );
        let s3_exile_fd = spawn_private_face_down_secret(
            pod.server.world_mut(),
            PrivateFaceDownSecret {
                object_id: 502,
                owner: SEAT_3,
                true_card_name: "SNT_HIDDEN_EXILE_TARGET".to_owned(),
                secret_kind: "exile_face_down".to_owned(),
            },
        );

        // Combat/instant stack window: Seat 1 has zero legal moves and auto-passes smoothly;
        // Seat 2 holds an instant and retains priority!
        {
            let mut turn = pod.server.world_mut().resource_mut::<TurnAuthorityState>();
            turn.session_phase = SessionPhase::ActiveGame;
            turn.active_seat = SEAT_0;
            turn.priority_seat = Some(SEAT_1);
            turn.phase_window = PhaseWindow::CombatOrInstant;
            turn.current_tick = 10;
        }
        // Seat 1 (no legal moves) auto-passes cleanly.
        dispatch_action(
            &mut pod.server,
            ClientId::Client(pod.seat_entities[1]),
            CommanderNetAction::PassPriority { claimed_seat: 1 },
        );

        // Priority advances to Seat 2 holding instant response.
        pod.server
            .world_mut()
            .resource_mut::<TurnAuthorityState>()
            .priority_seat = Some(SEAT_2);

        // Seat 3 tries acting out of turn -> rejected.
        dispatch_action(
            &mut pod.server,
            ClientId::Client(pod.seat_entities[3]),
            CommanderNetAction::PassPriority { claimed_seat: 3 },
        );
        // Seat 2 tries sorcery-speed cast during instant window -> rejected.
        dispatch_action(
            &mut pod.server,
            ClientId::Client(pod.seat_entities[2]),
            CommanderNetAction::CastSpell {
                claimed_seat: 2,
                card_entity_bits: s2_instant.to_bits(),
                targets: vec![NetTargetRef::PublicEntity(pub_perm.to_bits())],
                is_instant_speed: false,
            },
        );
        // Seat 2 tries targeting Seat 3's face-down exile secret -> rejected.
        dispatch_action(
            &mut pod.server,
            ClientId::Client(pod.seat_entities[2]),
            CommanderNetAction::CastSpell {
                claimed_seat: 2,
                card_entity_bits: s2_instant.to_bits(),
                targets: vec![NetTargetRef::PublicEntity(s3_exile_fd.to_bits())],
                is_instant_speed: true,
            },
        );
        // Seat 2 casts its instant legally against public permanent -> accepted!
        dispatch_action(
            &mut pod.server,
            ClientId::Client(pod.seat_entities[2]),
            CommanderNetAction::CastSpell {
                claimed_seat: 2,
                card_entity_bits: s2_instant.to_bits(),
                targets: vec![NetTargetRef::PublicEntity(pub_perm.to_bits())],
                is_instant_speed: true,
            },
        );

        let accepted_len = pod
            .server
            .world()
            .resource::<ValidatedActionQueue>()
            .accepted
            .len();
        let audit_kinds: Vec<SecurityViolationKind> = pod
            .server
            .world()
            .resource::<SecurityAuditLog>()
            .events()
            .into_iter()
            .map(|e| e.kind)
            .collect();
        (accepted_len, audit_kinds)
    };

    let (acc_a, kinds_a) = run_scenario();
    let (acc_b, kinds_b) = run_scenario();
    assert_eq!(acc_a, 2, "expected PassPriority + legal instant accepted");
    assert_eq!(
        kinds_a,
        vec![
            SecurityViolationKind::OutOfTurnCast,
            SecurityViolationKind::WrongTimingForSorcerySpeed,
            SecurityViolationKind::HiddenZoneTargetPeek,
        ]
    );
    assert_eq!(acc_a, acc_b);
    assert_eq!(kinds_a, kinds_b);
}

#[test]
fn seat_reconnect_does_not_leak_revoked_whisper_or_ex_participant_secrets() {
    let mut pod = QaPod::new();
    let w_ent = spawn_private_alliance_whisper(
        pod.server.world_mut(),
        PrivateAllianceWhisper {
            whisper_id: 808,
            sender: SEAT_0,
            participants: vec![SEAT_0, SEAT_2],
            body: "SNT_WHISPER_BEFORE_DC".to_owned(),
            tick: 1,
        },
    )
    .expect("whisper");
    pod.sync();
    assert!(
        find_canary_leak(
            pod.capture.bytes_for(pod.seat_entities[2]),
            b"SNT_WHISPER_BEFORE_DC"
        )
        .is_some()
    );

    // Disconnect Seat 2, revoke Seat 2 from whisper, mutate secret, reconnect Seat 2!
    pod.disconnect_seat(2);
    let old_filter = *pod
        .server
        .world()
        .get::<SeatVisibilityFilter>(w_ent)
        .expect("filter");
    pod.server
        .world_mut()
        .entity_mut(w_ent)
        .insert(old_filter.revoke_seat(SEAT_2));
    pod.server
        .world_mut()
        .get_mut::<PrivateAllianceWhisper>(w_ent)
        .expect("whisper mut")
        .body = "SNT_WHISPER_POST_REVOCATION_TOP_SECRET".to_owned();
    pod.sync();

    let (_new_s2, fresh_s2_wire) = pod.reconnect_seat(SEAT_2);
    assert!(
        find_canary_leak(
            pod.capture.bytes_for(pod.seat_entities[0]),
            b"SNT_WHISPER_POST_REVOCATION_TOP_SECRET"
        )
        .is_some(),
        "Seat 0 must still receive its own whisper update"
    );
    for (viewer, wire) in [
        ("seat-1", pod.capture.bytes_for(pod.seat_entities[1])),
        ("seat-2-reconnected", fresh_s2_wire.as_slice()),
        ("seat-3", pod.capture.bytes_for(pod.seat_entities[3])),
        ("spectator", pod.capture.bytes_for(pod.spectator_entity)),
    ] {
        assert_zero_byte_leak(
            wire,
            b"SNT_WHISPER_POST_REVOCATION_TOP_SECRET",
            "post_revocation_whisper",
            viewer,
        )
        .unwrap();
    }
}

#[test]
fn zero_leak_on_accidental_tier3_replicated_during_seat2_reconnect_catchup() {
    let mut pod = QaPod::new();
    let _ = spawn_public_board(pod.server.world_mut());
    pod.sync();

    pod.disconnect_seat(2);
    let leaked_deck = pod
        .server
        .world_mut()
        .spawn((
            Replicated,
            AuthoritativeLibraryDeck {
                owner: SEAT_0,
                ordered_card_names: vec!["SNT_RECONN_TIER3_LEAK_GUARD".to_owned()],
                shuffle_revision: 99,
            },
        ))
        .id();

    let (_new_s2, fresh_s2_wire) = pod.reconnect_seat(SEAT_2);
    assert!(
        pod.server.world().get::<Replicated>(leaked_deck).is_none(),
        "audit_tier3_isolation must strip Replicated before catchup send"
    );
    for (viewer, wire) in [
        ("seat-0", pod.capture.bytes_for(pod.seat_entities[0])),
        ("seat-1", pod.capture.bytes_for(pod.seat_entities[1])),
        ("seat-2-reconnected", fresh_s2_wire.as_slice()),
        ("seat-3", pod.capture.bytes_for(pod.seat_entities[3])),
        ("spectator", pod.capture.bytes_for(pod.spectator_entity)),
    ] {
        assert_zero_byte_leak(wire, b"SNT_RECONN_TIER3_LEAK_GUARD", "tier3_reconn", viewer)
            .unwrap();
    }
    assert!(
        pod.server
            .world()
            .resource::<SecurityAuditLog>()
            .events()
            .iter()
            .any(|e| e.kind == SecurityViolationKind::Tier3ReplicatedViolation)
    );
}
