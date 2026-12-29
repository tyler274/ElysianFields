//! G143.7 regression test verifying lethal arrows stay visible while hovering
//! non-lethal objects under `ArrowFilterMode::HoveredOrActiveOnly`.

#![forbid(unsafe_code)]

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, TableArrow, build_arrow_set, format_arrow_label,
};
use ef_mtg_rules::{ObjectId, PlayerId};

fn make_arrow(
    arrow_id: u64,
    src: u64,
    target_seat: u32,
    kind: ArrowKind,
    damage: i32,
    is_lethal: bool,
    is_highlighted: bool,
) -> TableArrow {
    TableArrow {
        arrow_id,
        kind,
        source_cluster_id: Some(src),
        source_object_id: ObjectId(src),
        target_player_id: Some(PlayerId(target_seat)),
        target_object_id: None,
        count: 1,
        total_damage: damage,
        is_lethal,
        label: format_arrow_label(1, &format!("Seat {target_seat}"), damage, is_lethal),
        is_highlighted,
    }
}

#[test]
fn hovering_non_lethal_object_keeps_unhighlighted_lethal_arrow_visible() {
    let arrows = vec![
        make_arrow(1, 100, 1, ArrowKind::AttackRed, 40, true, false),
        make_arrow(2, 200, 2, ArrowKind::SpellTargetGold, 2, false, false),
        make_arrow(3, 300, 3, ArrowKind::TriggerLinkPurple, 0, false, false),
        make_arrow(4, 400, 4, ArrowKind::BlockCyan, 0, false, true),
    ];

    // Auto-switches from AllActive to HoveredOrActiveOnly because 4 > 2.
    let set = build_arrow_set(&arrows, ArrowFilterMode::AllActive, 2, Some(200));
    assert_eq!(
        set.effective_filter_mode,
        ArrowFilterMode::HoveredOrActiveOnly
    );

    let visible_ids: Vec<u64> = set.visible_arrows.iter().map(|a| a.arrow_id).collect();
    assert_eq!(visible_ids, vec![1, 2, 4]);
    assert_eq!(set.hidden_count, 1);
    assert!(
        set.visible_arrows
            .iter()
            .any(|a| a.arrow_id == 1 && a.is_lethal)
    );
    assert!(
        set.visible_arrows
            .iter()
            .any(|a| a.source_object_id == ObjectId(200))
    );
    assert!(
        set.visible_arrows
            .iter()
            .any(|a| a.arrow_id == 4 && a.is_highlighted)
    );
}
