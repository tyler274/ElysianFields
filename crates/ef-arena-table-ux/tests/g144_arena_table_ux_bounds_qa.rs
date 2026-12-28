#![forbid(unsafe_code)]

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, CastabilityGlow, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
    HandCardInput, TableArrow, build_arrow_set, build_hand_fan, fold_reminder_clauses,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};

fn sample_hand_card(id: u64, is_hovered: bool) -> HandCardInput {
    HandCardInput {
        object_id: ObjectId(id),
        card_def_id: CardDefId(id.to_string()),
        title: format!("Card {id}"),
        mana_cost_label: "{1}{U}".to_owned(),
        glow: CastabilityGlow::CastableNowBlue,
        is_hovered,
    }
}

#[test]
fn g144_hand_fan_geometry_stays_finite_and_bounded_at_extremes() {
    assert!(build_hand_fan(&[]).slots.is_empty());

    let single = build_hand_fan(&[sample_hand_card(1, false)]);
    assert_eq!(single.slots.len(), 1);
    assert_eq!(single.slots[0].x, 0.50);
    assert_eq!(single.slots[0].rotation_deg, 0.0);

    let many: Vec<HandCardInput> = (0..30u64).map(|i| sample_hand_card(i, i == 12)).collect();
    let layout = build_hand_fan(&many);
    assert_eq!(layout.slots.len(), 30);
    assert_eq!(layout.hovered_object_id, Some(ObjectId(12)));
    for slot in &layout.slots {
        assert!(slot.x.is_finite() && (0.0..=1.0).contains(&slot.x));
        assert!(slot.y.is_finite() && (0.0..=1.0).contains(&slot.y));
        assert!(slot.rotation_deg.is_finite() && slot.rotation_deg.abs() <= 18.0);
        assert!(slot.scale.is_finite() && slot.scale >= 1.0);
    }
}

#[test]
fn g144_arrow_auto_filter_keeps_lethal_and_reminder_fold_preserves_unbalanced() {
    let arrows: Vec<TableArrow> = (0..10u64)
        .map(|i| TableArrow {
            arrow_id: i,
            kind: ArrowKind::AttackRed,
            source_cluster_id: None,
            source_object_id: ObjectId(100 + i),
            target_player_id: Some(PlayerId(1)),
            target_object_id: None,
            count: 1,
            total_damage: if i == 9 { 40 } else { 1 },
            is_lethal: i == 9,
            label: format!("a{i}"),
            is_highlighted: false,
        })
        .collect();
    let filtered = build_arrow_set(
        &arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        Some(100),
    );
    assert_eq!(
        filtered.effective_filter_mode,
        ArrowFilterMode::HoveredOrActiveOnly
    );
    assert!(filtered.visible_arrows.iter().any(|a| a.is_lethal));
    assert!(
        filtered
            .visible_arrows
            .iter()
            .any(|a| a.source_object_id == ObjectId(100))
    );
    assert_eq!(
        filtered.visible_arrows.len() + filtered.hidden_count,
        filtered.total_unfiltered_count
    );

    let folded = fold_reminder_clauses(
        "Flying (it cannot be blocked except by flying). Broken (",
        true,
    );
    assert_eq!(folded.folded_count, 1);
    assert_eq!(folded.unbalanced_paren_count, 1);
    assert!(folded.display_text.contains("Broken ("));
}
