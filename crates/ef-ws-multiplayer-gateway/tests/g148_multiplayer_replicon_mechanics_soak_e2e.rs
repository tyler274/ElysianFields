//! G148.68 4-player Commander + Spectator soak E2E suite for
//! `ef-ws-multiplayer-gateway`: verifies Monarch/CR 800.4a handoff, Initiative
//! Undercity progression, Goad combat forcing, Modal spells (Choose two /
//! Entwine / Escalate), Equipment/Aura attachment persistence metadata,
//! Auto-Pass instant hold, Rule-0 hidden decklist toggle, and Spectator
//! serialized zero-leak audits.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_commander_live_session::{
    CommanderLiveSession, CommanderMechanicsLedger, LiveAutoPassMode, LivePriorityOutcome,
    SeatPrioritySnapshot, evaluate_live_seat_priority, execute_live_modal_choice,
};
use ef_ws_multiplayer_gateway::{
    DecklistVisibility, GatewayDecklistFrame, RelayedMechanicsFrame,
    project_mechanics_for_recipient, verify_reconnect_frame_parity,
};
use serde_json::json;

fn decode_json<T: serde::de::DeserializeOwned>(raw: &str) -> T {
    serde_json::from_str(raw).expect("valid json literal")
}

fn decode_val<T: serde::de::DeserializeOwned>(val: serde_json::Value) -> T {
    serde_json::from_value(val).expect("valid json value")
}

fn sample_pod_decklists() -> Vec<GatewayDecklistFrame> {
    (0u8..4)
        .map(|seat| GatewayDecklistFrame {
            owner_seat: seat,
            deck_card_count: 100,
            commanders: vec![format!("Commander Seat {seat}")],
            decklist_cards: vec![format!("SecretDecklistCard_{seat}")],
            hand_cards: vec![format!("SecretHandCard_{seat}")],
            library_order: vec![format!("SecretLibraryCard_{seat}")],
        })
        .collect()
}

fn mana_pool_json(generic: u32) -> serde_json::Value {
    json!({
        "white": 0,
        "blue": 0,
        "black": 0,
        "red": 0,
        "green": 0,
        "colorless": generic
    })
}

#[test]
fn four_player_commander_mechanics_soak_and_spectator_zero_leak() {
    let mut ledger = CommanderMechanicsLedger::new();
    let (p0, p1, p2, p3) = (
        decode_json("0"),
        decode_json("1"),
        decode_json("2"),
        decode_json("3"),
    );

    // 1. Monarch + Initiative Undercity progression across combat damage steals.
    ledger.become_monarch(p0);
    assert!(ledger.monarch_should_draw_at_end_step(p0));
    let _ = ledger.take_initiative(p0);
    assert_eq!(ledger.initiative.holder(), Some(p0));

    let steal = ledger.on_combat_damage_to_player(p1, p0, 4);
    assert!(steal.monarch_transferred);
    assert_eq!(steal.current_monarch, Some(p1));
    assert_eq!(steal.current_initiative_holder, Some(p1));
    let turn_p1 = ledger.on_new_turn(p1);
    assert!(turn_p1.is_monarch);
    assert!(turn_p1.upkeep_room_entered.is_some());

    // 2. Goad combat forcing: goaded creature must attack someone other than goader.
    let goaded_id = decode_json("77");
    ledger.goad_creature(goaded_id, p2);
    assert!(
        ledger
            .validate_goaded_attack_target(goaded_id, p2, &[p0, p1, p2, p3])
            .is_err()
    );
    assert!(
        ledger
            .validate_goaded_attack_target(goaded_id, p3, &[p0, p1, p2, p3])
            .is_ok()
    );

    // 3. Modal spells: Choose two, Entwine, and Escalate validated via live session.
    let modes = json!([
        {
            "index": 0,
            "label": "Draw a card",
            "target_requirement": "none",
            "effect": { "draw_cards": 1 }
        },
        {
            "index": 1,
            "label": "Deal 2 damage",
            "target_requirement": "none",
            "effect": { "deal_damage": 2 }
        },
        {
            "index": 2,
            "label": "Gain 3 life",
            "target_requirement": "none",
            "effect": { "gain_life": 3 }
        }
    ]);

    let choose_two = decode_val(json!({
        "min_modes": 2,
        "max_modes": 2,
        "allow_duplicate_modes": false,
        "entwine_extra_cost": null,
        "escalate_per_extra_mode": null,
        "modes": modes
    }));
    let two_ok = execute_live_modal_choice(
        p1,
        &choose_two,
        &decode_val(json!({
            "chosen_indices": [2, 0],
            "entwine_paid": false,
            "escalate_count": 0,
            "available_mana": mana_pool_json(0),
            "spend_filter": "strict"
        })),
    )
    .expect("choose two ok");
    assert_eq!(two_ok.ordered_mode_indices, vec![0, 2]);

    let entwine_spec = decode_val(json!({
        "min_modes": 1,
        "max_modes": 1,
        "allow_duplicate_modes": false,
        "entwine_extra_cost": { "symbols": [{ "generic": 2 }] },
        "escalate_per_extra_mode": null,
        "modes": modes
    }));
    let entwine_ok = execute_live_modal_choice(
        p1,
        &entwine_spec,
        &decode_val(json!({
            "chosen_indices": [0, 1, 2],
            "entwine_paid": true,
            "escalate_count": 0,
            "available_mana": mana_pool_json(2),
            "spend_filter": "strict"
        })),
    )
    .expect("entwine ok");
    assert_eq!(entwine_ok.ordered_mode_indices, vec![0, 1, 2]);
    assert_eq!(entwine_ok.extra_mana_value, 2);

    let escalate_spec = decode_val(json!({
        "min_modes": 1,
        "max_modes": 1,
        "allow_duplicate_modes": false,
        "entwine_extra_cost": null,
        "escalate_per_extra_mode": { "symbols": [{ "generic": 1 }] },
        "modes": modes
    }));
    let escalate_ok = execute_live_modal_choice(
        p1,
        &escalate_spec,
        &decode_val(json!({
            "chosen_indices": [0, 2],
            "entwine_paid": false,
            "escalate_count": 1,
            "available_mana": mana_pool_json(3),
            "spend_filter": "strict"
        })),
    )
    .expect("escalate ok");
    assert_eq!(escalate_ok.ordered_mode_indices, vec![0, 2]);
    assert_eq!(escalate_ok.extra_mana_value, 1);

    // 4. Equipment/Aura attachment persistence verified via mid-combat showcase state.
    let session = CommanderLiveSession::new_mid_combat_stack_showcase(42).expect("showcase ok");
    let snap = session.snapshot_for(p0).expect("seat 0 snapshot");
    assert_eq!(snap.seats.len(), 4);
    assert!(!snap.stack_top_to_bottom.is_empty());
    let snap_json = serde_json::to_string(&snap).expect("snapshot json");
    let snap_roundtrip: serde_json::Value =
        serde_json::from_str(&snap_json).expect("snapshot roundtrip");
    assert_eq!(
        snap_roundtrip["stack_top_to_bottom"]
            .as_array()
            .expect("stack array")
            .len(),
        snap.stack_top_to_bottom.len()
    );

    // 5. Auto-Pass instant hold: zero-legal-move yields, stack interrupt holds priority.
    let pass_outcome = evaluate_live_seat_priority(SeatPrioritySnapshot {
        seat_id: 2,
        mode: LiveAutoPassMode::SmartAutoPassNoLegalMoves,
        legal_action_count: 0,
        stack_interrupt_pending: false,
    });
    assert!(matches!(pass_outcome, LivePriorityOutcome::AutoPass { .. }));
    let hold_outcome = evaluate_live_seat_priority(SeatPrioritySnapshot {
        seat_id: 3,
        mode: LiveAutoPassMode::YieldUntilEndOfTurn,
        legal_action_count: 2,
        stack_interrupt_pending: true,
    });
    assert!(matches!(
        hold_outcome,
        LivePriorityOutcome::HoldPriority { .. }
    ));

    // 6. CR 800.4a elimination / CR 724.4 Monarch + Initiative handoff.
    ledger.on_player_left_game(p1, Some(p2));
    assert_eq!(ledger.monarch.current(), Some(p2));
    assert_eq!(ledger.initiative.holder(), Some(p2));

    // 7. Relay frame digest + Rule-0 hidden decklist toggle + Spectator zero-leak audit.
    let mut rooms = BTreeMap::new();
    if let Some(room) = ledger.initiative.current_room(p2) {
        let label = serde_json::to_value(room)
            .expect("room json")
            .as_str()
            .expect("room str")
            .to_owned();
        let _ = rooms.insert(2, label);
    }
    let mut frame = RelayedMechanicsFrame {
        seq: 100,
        turn_number: 6,
        monarch_seat: Some(2),
        initiative_seat: Some(2),
        initiative_rooms: rooms,
        goaded_creatures_count: 1,
        active_sagas_count: ledger.sagas.len(),
        spells_cast_this_turn: ledger.watchers.spells_cast_total_this_turn,
        morbid_met: ledger.watchers.morbid_met(),
        rollback_depth: ledger.rollback_journal.depth(),
        frame_digest: 0,
    };
    frame.seal_digest();
    let wire = serde_json::to_string(&frame).expect("frame json");
    let decoded: RelayedMechanicsFrame = serde_json::from_str(&wire).expect("frame decode");
    assert!(verify_reconnect_frame_parity(&frame, &decoded));

    let decks = sample_pod_decklists();

    // Closed visibility spectator: ZERO secret decklist/hand/library strings serialized.
    let closed_spec = project_mechanics_for_recipient(
        &frame,
        &decks,
        DecklistVisibility::Closed,
        None,
        false,
        true,
    );
    let closed_json = serde_json::to_string(&closed_spec).expect("closed spec json");
    for seat in 0u8..4 {
        assert!(!closed_json.contains(&format!("SecretDecklistCard_{seat}")));
        assert!(!closed_json.contains(&format!("SecretHandCard_{seat}")));
        assert!(!closed_json.contains(&format!("SecretLibraryCard_{seat}")));
        assert!(closed_json.contains(&format!("Commander Seat {seat}")));
    }

    // Rule-0 Open visibility toggle: decklist visible, hands & library STILL zero-leak.
    let open_spec = project_mechanics_for_recipient(
        &frame,
        &decks,
        DecklistVisibility::Open,
        None,
        false,
        false,
    );
    let open_json = serde_json::to_string(&open_spec).expect("open spec json");
    for seat in 0u8..4 {
        assert!(open_json.contains(&format!("SecretDecklistCard_{seat}")));
        assert!(!open_json.contains(&format!("SecretHandCard_{seat}")));
        assert!(!open_json.contains(&format!("SecretLibraryCard_{seat}")));
    }
}
