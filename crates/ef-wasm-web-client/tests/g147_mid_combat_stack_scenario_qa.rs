#![forbid(unsafe_code)]
//! Deterministic QA tests for the WASM `load_combat_stack_showcase` dispatch action
//! and live rules-backed targeting arrows.

use std::collections::BTreeSet;

use ef_commander_live_session::SessionPhase;
use ef_mtg_rules::{ActionTarget, CombatStep, Phase, PlayerId};
use ef_wasm_web_client::{WasmArenaController, WasmCommand, WasmScreen};

#[test]
fn turn_one_match_emits_zero_arrows_even_when_enabled() {
    let mut ctrl = WasmArenaController::new();
    let _ = ctrl.handle_command(WasmCommand::ToggleTargetingArrows);
    let snap = ctrl.handle_command(WasmCommand::StartSoloCommander {
        player_name: "Trailblazer".to_owned(),
        deck_id: "astral_express".to_owned(),
        bot_count: 3,
        seed: 202_614_702,
    });

    assert_eq!(snap.screen, WasmScreen::Tabletop);
    assert!(snap.targeting_overlay.enabled);
    assert_eq!(snap.targeting_overlay.arrow_count, 0);
    assert!(snap.targeting_overlay.badges.is_empty());
    let tabletop = snap.tabletop.expect("tabletop present");
    assert!(tabletop.snapshot.combat.attackers.is_empty());
    assert!(tabletop.snapshot.combat.blockers.is_empty());
    assert!(tabletop.snapshot.stack_top_to_bottom.is_empty());
}

#[test]
fn load_combat_stack_showcase_emits_exact_arena_arrows_and_preserves_privacy() {
    let payload = r#"{"cmd":"load_combat_stack_showcase","payload":{"seed":2026147}}"#;
    let mut ctrl = WasmArenaController::new();

    // Load showcase with arrows initially OFF -> 0 rendered arrows.
    let _ = ctrl.handle_command_json(payload);
    let snap_off = ctrl.snapshot();
    assert_eq!(snap_off.screen, WasmScreen::Tabletop);
    assert!(!snap_off.targeting_overlay.enabled);
    assert_eq!(snap_off.targeting_overlay.arrow_count, 0);

    // Enable arrows -> immediate live Attack (#f97316), Block (#f59e0b), Spell (#38bdf8).
    let snap = ctrl.handle_command(WasmCommand::ToggleTargetingArrows);
    assert!(snap.targeting_overlay.enabled);
    let tabletop = snap.tabletop.expect("tabletop must be loaded");
    let ts = &tabletop.snapshot;
    assert_eq!(ts.session_phase, SessionPhase::ActiveGame);
    assert_eq!(ts.phase, Phase::Combat(CombatStep::DeclareBlockers));
    assert_eq!(ts.priority_player, Some(PlayerId(0)));
    assert!(!ts.combat.attackers.is_empty());
    assert!(!ts.combat.blockers.is_empty());
    assert!(!ts.stack_top_to_bottom.is_empty());
    assert_eq!(ts.combat.attackers.len(), 2);
    assert_eq!(ts.combat.blockers.len(), 2);
    assert_eq!(ts.stack_top_to_bottom.len(), 4);

    let has_perm = ts
        .stack_top_to_bottom
        .iter()
        .flat_map(|i| &i.targets)
        .any(|t| matches!(t, ActionTarget::Permanent(_)));
    let has_player = ts
        .stack_top_to_bottom
        .iter()
        .flat_map(|i| &i.targets)
        .any(|t| matches!(t, ActionTarget::Player(_)));
    assert!(has_perm);
    assert!(has_player);

    let stack_target_count: usize = ts.stack_top_to_bottom.iter().map(|i| i.targets.len()).sum();
    let expected_arrows = ts.combat.attackers.len() + ts.combat.blockers.len() + stack_target_count;
    assert_eq!(snap.targeting_overlay.arrow_count, expected_arrows);
    assert_eq!(snap.targeting_overlay.badges.len(), expected_arrows);
    assert_eq!(snap.targeting_overlay.duplicate_count, 0);
    assert!(snap.targeting_overlay.missing_refs.is_empty());

    let attack_badges: Vec<_> = snap
        .targeting_overlay
        .badges
        .iter()
        .filter(|b| b.kind_label == "Attack")
        .collect();
    let block_badges: Vec<_> = snap
        .targeting_overlay
        .badges
        .iter()
        .filter(|b| b.kind_label == "Block")
        .collect();
    let spell_badges: Vec<_> = snap
        .targeting_overlay
        .badges
        .iter()
        .filter(|b| b.kind_label != "Attack" && b.kind_label != "Block")
        .collect();

    assert_eq!(attack_badges.len(), ts.combat.attackers.len());
    assert_eq!(block_badges.len(), ts.combat.blockers.len());
    assert_eq!(spell_badges.len(), stack_target_count);

    for b in &attack_badges {
        assert_eq!(b.stroke_hex, "#f97316");
    }
    for b in &block_badges {
        assert_eq!(b.stroke_hex, "#f59e0b");
    }
    for b in &spell_badges {
        assert_eq!(b.stroke_hex, "#38bdf8");
    }

    assert!(snap.targeting_overlay.svg_markup.contains("#f97316"));
    assert!(snap.targeting_overlay.svg_markup.contains("#f59e0b"));
    assert!(snap.targeting_overlay.svg_markup.contains("#38bdf8"));

    // Seat 0 hidden hand must not appear in any public zone.
    let viewer_hand_ids: BTreeSet<u64> = ts.viewer_hand.iter().map(|c| c.object_id.0).collect();
    assert!(!viewer_hand_ids.is_empty());
    let mut public_ids = BTreeSet::new();
    for card in &ts.exile_zone {
        public_ids.insert(card.object_id.0);
    }
    for seat in &ts.seats {
        for card in seat
            .battlefield
            .iter()
            .chain(seat.graveyard.iter())
            .chain(seat.command_zone.iter())
        {
            public_ids.insert(card.object_id.0);
        }
    }
    assert!(viewer_hand_ids.is_disjoint(&public_ids));

    // Repeat with same seed -> identical replay digest and overlay digest.
    let mut ctrl2 = WasmArenaController::new();
    let _ = ctrl2.handle_command_json(payload);
    let snap2 = ctrl2.handle_command(WasmCommand::ToggleTargetingArrows);
    assert_eq!(
        snap.targeting_overlay.digest_hex,
        snap2.targeting_overlay.digest_hex
    );
    assert_eq!(
        ts.replay_digest,
        snap2
            .tabletop
            .expect("repeat tabletop")
            .snapshot
            .replay_digest
    );
}
