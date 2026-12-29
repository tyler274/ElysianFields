#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_arena_bevy_gui::{G76UxResource, g76_ux::TargetingArrowMode};
use ef_arena_gui_state::{TargetMode, TargetOrigin, TargetSelectionContext};
use ef_commander_live_session::{CombatView, RedactedTableSnapshot, SessionPhase, StackItemView};
use ef_mtg_rules::{
    ActionTarget, AttackerDeclaration, BlockerDeclaration, ObjectId, Phase, PlayerId,
};
use ef_targeting_arrow_ux::ArrowKind;

fn empty_live_snapshot() -> RedactedTableSnapshot {
    RedactedTableSnapshot {
        viewer: PlayerId(0),
        session_phase: SessionPhase::ActiveGame,
        turn_number: 2,
        phase: Phase::PrecombatMain,
        active_player: PlayerId(0),
        priority_player: Some(PlayerId(0)),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 92,
        seats: Vec::new(),
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

#[test]
fn live_tabletop_empty_state_emits_zero_2d_overlay_arrows_even_when_enabled() {
    let mut g76 = G76UxResource {
        arrow_mode: TargetingArrowMode::LiveTabletop,
        ..G76UxResource::default()
    };
    let snap = empty_live_snapshot();
    g76.toggle_targeting_arrows();
    assert!(g76.arrows_enabled);
    assert!(g76.targeting_overlay.arrows.is_empty());

    g76.sync_live_targeting_overlay(&snap, &TargetMode::Inactive, None);
    assert!(g76.targeting_overlay.arrows.is_empty());
}

#[test]
fn live_tabletop_overlay_emits_real_attack_block_spell_and_single_target_arrows() {
    let mut g76 = G76UxResource {
        arrow_mode: TargetingArrowMode::LiveTabletop,
        ..G76UxResource::default()
    };
    g76.toggle_targeting_arrows();

    let mut snap = empty_live_snapshot();
    snap.combat.attackers.push(AttackerDeclaration {
        attacker: ObjectId(11),
        defender: PlayerId(1),
    });
    snap.combat.blockers.push(BlockerDeclaration {
        blocker: ObjectId(22),
        attacker: ObjectId(11),
    });
    snap.stack_top_to_bottom.push(StackItemView {
        stack_item_id: ObjectId(33),
        source_object_id: ObjectId(33),
        name: "Shock".to_owned(),
        controller: PlayerId(0),
        is_spell: true,
        targets: vec![ActionTarget::Player(PlayerId(1))],
        effect_label: "Deal 2".to_owned(),
    });
    let selecting = TargetMode::Selecting(TargetSelectionContext {
        source_object_id: 44,
        source_name: "Ping".to_owned(),
        prompt: "Select target".to_owned(),
        valid_target_ids: vec![55, 66],
        required_targets: 1,
        selected_target_ids: Vec::new(),
        origin: TargetOrigin::HandSpell,
    });

    // Without hover/selection, no aiming SpellTarget arrow is sprayed for Selecting.
    g76.sync_live_targeting_overlay(&snap, &selecting, None);
    assert_eq!(g76.targeting_overlay.arrows.len(), 3);
    assert_eq!(
        g76.targeting_overlay
            .arrows
            .iter()
            .filter(|a| a.kind == ArrowKind::Attack)
            .count(),
        1
    );
    assert_eq!(
        g76.targeting_overlay
            .arrows
            .iter()
            .filter(|a| a.kind == ArrowKind::Block)
            .count(),
        1
    );
    assert_eq!(
        g76.targeting_overlay
            .arrows
            .iter()
            .filter(|a| a.kind == ArrowKind::SpellTarget)
            .count(),
        1
    );

    // With hovered legal target, exactly 1 aiming arrow is added.
    g76.sync_live_targeting_overlay(&snap, &selecting, Some(66));
    assert_eq!(g76.targeting_overlay.arrows.len(), 4);
    assert!(
        g76.targeting_overlay
            .arrows
            .iter()
            .any(|a| a.source_id == 44 && a.target_id == 66)
    );

    // Toggling OFF clears all arrows.
    g76.toggle_targeting_arrows();
    assert!(!g76.arrows_enabled);
    assert!(g76.targeting_overlay.arrows.is_empty());
}
