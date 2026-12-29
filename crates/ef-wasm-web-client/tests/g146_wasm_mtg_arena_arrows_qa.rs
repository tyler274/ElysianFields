#![forbid(unsafe_code)]
//! Deterministic QA tests for MTG Arena targeting arrow semantics in the Web WASM client:
//! - Live tabletop with empty combat/stack emits 0 arrows even when enabled.
//! - Live attackers, blockers, and stack targets emit matching Attack (red-orange),
//!   Block (orange-amber), and Spell Target (blue-cyan) arrows with exact IDs/labels,
//!   unique SVG IDs, and zero missing `url(#...)` refs.
//! - Disabling the overlay clears all arrows to 0.
//! - Non-live preview (`snapshot = None`) keeps showcase fixture behavior.

use ef_commander_live_session::StackItemView;
use ef_mtg_rules::{ActionTarget, AttackerDeclaration, BlockerDeclaration, ObjectId, PlayerId};
use ef_wasm_web_client::{
    WasmArenaController, WasmCommand, arena_features::build_live_targeting_overlay_view,
};

fn start_live_tabletop(ctrl: &mut WasmArenaController) {
    let _ = ctrl.handle_command(WasmCommand::StartSoloCommander {
        player_name: "Trailblazer".to_owned(),
        deck_id: "astral_express".to_owned(),
        bot_count: 3,
        seed: 202677,
    });
}

#[test]
fn live_tabletop_empty_combat_and_stack_emits_zero_arrows_even_when_enabled() {
    let mut ctrl = WasmArenaController::new();
    start_live_tabletop(&mut ctrl);

    let on = ctrl.handle_command(WasmCommand::ToggleTargetingArrows);
    assert!(on.targeting_overlay.enabled);
    assert_eq!(on.targeting_overlay.arrow_count, 0);
    assert!(on.targeting_overlay.badges.is_empty());
    assert_eq!(on.targeting_overlay.duplicate_count, 0);
    assert!(on.targeting_overlay.missing_refs.is_empty());

    let off = ctrl.handle_command(WasmCommand::ToggleTargetingArrows);
    assert!(!off.targeting_overlay.enabled);
    assert_eq!(off.targeting_overlay.arrow_count, 0);
}

#[test]
fn live_combat_and_stack_targets_emit_exact_arena_arrows_and_colors() {
    let mut ctrl = WasmArenaController::new();
    start_live_tabletop(&mut ctrl);
    let mut snap = ctrl
        .snapshot()
        .tabletop
        .expect("live tabletop view present")
        .snapshot;

    snap.combat.attackers.push(AttackerDeclaration {
        attacker: ObjectId(101),
        defender: PlayerId(2),
    });
    snap.combat.blockers.push(BlockerDeclaration {
        blocker: ObjectId(205),
        attacker: ObjectId(101),
    });
    snap.stack_top_to_bottom.push(StackItemView {
        stack_item_id: ObjectId(309),
        source_object_id: ObjectId(301),
        name: "Lightning Strike".to_owned(),
        controller: PlayerId(0),
        is_spell: true,
        targets: vec![ActionTarget::Permanent(ObjectId(101))],
        effect_label: "Deal 3 damage".to_owned(),
    });

    let view = build_live_targeting_overlay_view(true, "wasm-live-test", Some(&snap));
    assert!(view.enabled);
    assert_eq!(view.arrow_count, 3);
    assert_eq!(view.badges.len(), 3);
    assert_eq!(view.duplicate_count, 0);
    assert!(view.missing_refs.is_empty());

    // Attack: red-orange (#f97316) with exact attacker/defender labels.
    assert_eq!(view.badges[0].kind_label, "Attack");
    assert_eq!(view.badges[0].stroke_hex, "#f97316");
    assert_eq!(view.badges[0].target_label, "Player 2");
    assert!(view.badges[0].tooltip.contains("101"));
    assert!(view.badges[0].tooltip.contains("Player 2"));

    // Block: orange-amber (#f59e0b) with exact blocker/attacker labels.
    assert_eq!(view.badges[1].kind_label, "Block");
    assert_eq!(view.badges[1].stroke_hex, "#f59e0b");
    assert_eq!(view.badges[1].target_label, "Attacker 101");
    assert!(view.badges[1].tooltip.contains("205"));
    assert!(view.badges[1].tooltip.contains("101"));

    // Spell Target: blue-cyan (#38bdf8) with exact spell/target labels.
    assert_eq!(view.badges[2].kind_label, "Spell Target");
    assert_eq!(view.badges[2].stroke_hex, "#38bdf8");
    assert_eq!(view.badges[2].target_label, "Obj #101");
    assert!(view.badges[2].tooltip.contains("Lightning Strike"));

    assert!(view.svg_markup.contains("#f97316"));
    assert!(view.svg_markup.contains("#f59e0b"));
    assert!(view.svg_markup.contains("#38bdf8"));

    // Disabling clears all live arrows.
    let cleared = build_live_targeting_overlay_view(false, "wasm-live-test", Some(&snap));
    assert!(!cleared.enabled);
    assert_eq!(cleared.arrow_count, 0);
    assert!(cleared.badges.is_empty());
}

#[test]
fn non_live_preview_retains_showcase_fixture() {
    let preview_on = build_live_targeting_overlay_view(true, "wasm-preview", None);
    assert!(preview_on.enabled);
    assert!(preview_on.arrow_count > 0);
    assert_eq!(preview_on.duplicate_count, 0);
    assert!(preview_on.missing_refs.is_empty());

    let preview_off = build_live_targeting_overlay_view(false, "wasm-preview", None);
    assert!(!preview_off.enabled);
    assert_eq!(preview_off.arrow_count, 0);
}
