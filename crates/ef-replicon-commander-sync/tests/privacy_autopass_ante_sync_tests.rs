#![forbid(unsafe_code)]
//! End-to-end headless Bevy `0.20.1` + `bevy_replicon 0.45.11` wire-byte audit tests
//! for decklist privacy, Arena smart auto-pass priority rotation, and Ante escrow
//! hidden-deal per-seat redaction + `StarterDeckProtection` status sync.

use std::collections::BTreeMap;

use bevy::prelude::*;
use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, PriorityHoldReason, PriorityRoundOutcome,
    SeatLegalActionSummary,
};
use ef_mtg_politics::StarterDeckProtection;
use ef_replicon_commander_sync::*;
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3};

struct PrivacyPod {
    server: App,
    seats: [Entity; 4],
    spectator: Entity,
    capture: ServerWireCapture,
}

impl PrivacyPod {
    fn new() -> Self {
        let mut server = build_privacy_sync_server_app();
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

    fn tick(&mut self) {
        self.server.update();
        let _ = self.capture.drain_server_messages(&mut self.server);
    }

    fn views(&self) -> Vec<(String, Option<u8>, &[u8])> {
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

#[test]
fn host_validation_only_leaks_zero_decklist_or_commander_bytes_on_wire() {
    let mut pod = PrivacyPod::new();
    let seats = [SEAT_0, SEAT_1, SEAT_2, SEAT_3];
    let mut canaries = Vec::new();

    for (idx, &seat) in seats.iter().enumerate() {
        let cmd = format!("SECRET_CMD_SEAT_{idx}_CANARY");
        let card = format!("SECRET_DECK_CARD_{idx}_LOTUS_CANARY");
        let diag = format!("SECRET_DIAG_MSG_{idx}_BANNED_CANARY");
        spawn_projected_decklist_entities(
            pod.server.world_mut(),
            DecklistSyncInput {
                seat,
                privacy_mode: DecklistPrivacyMode::HostValidationOnly,
                is_validated_legal: false,
                validation_error_count: 1,
                total_card_count: 100,
                commander_names: vec![cmd.clone()],
                decklist_card_names: vec![card.clone()],
                validation_messages: vec![diag.clone()],
            },
        );
        let mask = 1_u8 << idx;
        for (label, s) in [("cmd", cmd), ("card", card), ("diag", diag)] {
            canaries.push(SecretCanary {
                label: format!("seat{idx}_{label}"),
                bytes: s.into_bytes(),
                authorized_seat_mask: mask,
            });
        }
    }

    pod.tick();
    let views = pod.views();
    let report = audit_wire_matrix(&views, &canaries, true).expect("zero-leak audit");
    println!(
        "[g119-deck-host-only] unauth_pairs={} auth_hits={} bytes_scanned={}",
        report.unauthorized_pairs_checked,
        report.authorized_hits_verified,
        report.total_bytes_scanned
    );
    assert_eq!(report.authorized_hits_verified, canaries.len());
    assert!(report.unauthorized_pairs_checked > 0);
}

#[test]
fn reveal_commanders_only_exposes_commanders_but_hides_decklist_cards() {
    let mut pod = PrivacyPod::new();
    let cmd = "PUBLIC_CMDR_SEAT0_CANARY".to_owned();
    let deck_card = "HIDDEN_99_CARD_SEAT0_CANARY".to_owned();
    spawn_projected_decklist_entities(
        pod.server.world_mut(),
        DecklistSyncInput {
            seat: SEAT_0,
            privacy_mode: DecklistPrivacyMode::RevealCommandersOnly,
            is_validated_legal: true,
            validation_error_count: 0,
            total_card_count: 100,
            commander_names: vec![cmd.clone()],
            decklist_card_names: vec![deck_card.clone()],
            validation_messages: Vec::new(),
        },
    );
    pod.tick();

    let views = pod.views();
    let deck_canary = [SecretCanary {
        label: "seat0_hidden_99".to_owned(),
        bytes: deck_card.into_bytes(),
        authorized_seat_mask: 1_u8 << 0,
    }];
    let report = audit_wire_matrix(&views, &deck_canary, true).expect("decklist hidden");
    assert_eq!(report.authorized_hits_verified, 1);

    // Commander canary must be delivered to all 4 seats AND spectator under RevealCommandersOnly.
    for (viewer, _seat, wire) in &views {
        assert!(
            find_canary_leak(wire, cmd.as_bytes()).is_some(),
            "expected revealed commander visible to {viewer}"
        );
    }
}

#[test]
fn full_open_decklists_exposes_decklist_to_all_viewers() {
    let mut pod = PrivacyPod::new();
    let open_card = "OPEN_DECK_CARD_SEAT2_CANARY".to_owned();
    spawn_projected_decklist_entities(
        pod.server.world_mut(),
        DecklistSyncInput {
            seat: SEAT_2,
            privacy_mode: DecklistPrivacyMode::FullOpenDecklists,
            is_validated_legal: true,
            validation_error_count: 0,
            total_card_count: 100,
            commander_names: vec!["OPEN_CMDR_SEAT2".to_owned()],
            decklist_card_names: vec![open_card.clone()],
            validation_messages: Vec::new(),
        },
    );
    pod.tick();

    for (viewer, _seat, wire) in pod.views() {
        assert!(
            find_canary_leak(wire, open_card.as_bytes()).is_some(),
            "expected open decklist visible to {viewer}"
        );
    }
}

#[test]
fn autopass_priority_replication_preserves_legal_windows_in_apnap_order() {
    let mut pod = PrivacyPod::new();
    let entities = init_autopass_status_entities(pod.server.world_mut());
    {
        let mut state = pod
            .server
            .world_mut()
            .resource_mut::<ReplicatedAutoPassState>();
        state.resolver.set_policy(
            seat_to_player_id(SEAT_0),
            AutoPassPolicy::SmartAutoPassNoLegalMoves,
        );
        state.resolver.set_policy(
            seat_to_player_id(SEAT_1),
            AutoPassPolicy::YieldUntilEndOfTurn,
        );
        state.resolver.set_policy(
            seat_to_player_id(SEAT_2),
            AutoPassPolicy::SmartAutoPassNoLegalMoves,
        );
        state
            .resolver
            .set_policy(seat_to_player_id(SEAT_3), AutoPassPolicy::HoldFullControl);
    }

    let mut legal = BTreeMap::new();
    legal.insert(SEAT_0, SeatLegalActionSummary::none());
    legal.insert(SEAT_1, SeatLegalActionSummary::new(2, 1));
    legal.insert(SEAT_2, SeatLegalActionSummary::new(1, 0));
    legal.insert(SEAT_3, SeatLegalActionSummary::none());

    let trace = advance_priority_and_sync(pod.server.world_mut(), SEAT_0, &legal);
    assert_eq!(
        trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: seat_to_player_id(SEAT_2),
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1
            },
        }
    );
    pod.tick();

    let s0 = pod
        .server
        .world()
        .get::<PublicAutoPassStatus>(entities[&SEAT_0])
        .expect("s0 status");
    let s1 = pod
        .server
        .world()
        .get::<PublicAutoPassStatus>(entities[&SEAT_1])
        .expect("s1 status");
    let s2 = pod
        .server
        .world()
        .get::<PublicAutoPassStatus>(entities[&SEAT_2])
        .expect("s2 status");
    assert!(s0.last_auto_passed);
    assert!(s1.last_auto_passed);
    assert!(!s2.last_auto_passed);

    // Pushing a new stack item interrupts SEAT_1's YieldUntilEndOfTurn on the next evaluation.
    let new_rev = pod
        .server
        .world_mut()
        .resource_mut::<ReplicatedAutoPassState>()
        .resolver
        .notify_new_stack_item();
    assert_eq!(new_rev, 1);
    let trace2 = advance_priority_and_sync(pod.server.world_mut(), SEAT_0, &legal);
    assert_eq!(
        trace2.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: seat_to_player_id(SEAT_1),
            reason: PriorityHoldReason::StackInterrupt,
        }
    );
}

#[test]
fn ante_escrow_hidden_deal_never_leaks_to_non_parties_and_syncs_starter_protection() {
    let mut pod = PrivacyPod::new();
    let mut prot = StarterDeckProtection::default();
    prot.register_starter_deck(
        seat_to_player_id(SEAT_0),
        "STARTER_DECK_0_SECRET_ID",
        [101, 102],
    )
    .expect("register starter deck");
    let prot_entity = spawn_starter_deck_protection_status(pod.server.world_mut(), SEAT_0, &prot);
    let status = pod
        .server
        .world()
        .get::<PublicStarterDeckProtection>(prot_entity)
        .expect("starter protection component");
    assert!(status.starter_protected);
    assert_eq!(status.protected_card_count, 2);

    let secret_summary = "SECRET_TREATY_SEAT0_SEAT2_SPARE_COMMANDER".to_owned();
    spawn_hidden_deal_redacted(
        pod.server.world_mut(),
        HiddenDealSyncInput {
            deal_id: 42,
            participants: vec![SEAT_0, SEAT_2],
            enforcement_label: "binding_treaty".to_owned(),
            summary: secret_summary.clone(),
            promised_card_ids: vec![9001, 9002],
            promised_gem_lot_ids: vec![77],
            revealed: false,
        },
    )
    .expect("spawn hidden deal");

    pod.tick();
    let views = pod.views();
    let canaries = [
        SecretCanary {
            label: "ante_secret_treaty".to_owned(),
            bytes: secret_summary.into_bytes(),
            authorized_seat_mask: (1_u8 << 0) | (1_u8 << 2),
        },
        SecretCanary {
            label: "starter_deck_id_must_never_wire".to_owned(),
            bytes: b"STARTER_DECK_0_SECRET_ID".to_vec(),
            authorized_seat_mask: 0,
        },
    ];
    let report = audit_wire_matrix(&views, &canaries, true).expect("zero-leak treaty audit");
    println!(
        "[g119-ante-escrow] unauth_pairs={} auth_hits={} bytes_scanned={}",
        report.unauthorized_pairs_checked,
        report.authorized_hits_verified,
        report.total_bytes_scanned
    );
    assert_eq!(report.authorized_hits_verified, 2);
}

#[test]
fn formal_wire_privacy_models_hold_exhaustively() {
    assert_eq!(PRIVACY_AUTOPASS_ANTE_KANI_HARNESS_COUNT, 2);
    let modes = [
        DecklistPrivacyMode::HostValidationOnly,
        DecklistPrivacyMode::RevealCommandersOnly,
        DecklistPrivacyMode::FullOpenDecklists,
    ];
    for mode in modes {
        for owner in 0..4_u8 {
            for viewer in [Some(0), Some(1), Some(2), Some(3), None] {
                assert!(model_decklist_wire_projection_holds(mode, owner, viewer));
            }
        }
    }
    for mask in 0..=0xFF_u8 {
        for revealed in [false, true] {
            for viewer in [Some(0), Some(1), Some(2), Some(3), Some(4), None] {
                assert!(model_hidden_deal_wire_projection_holds(
                    mask, revealed, viewer
                ));
            }
        }
    }
}
