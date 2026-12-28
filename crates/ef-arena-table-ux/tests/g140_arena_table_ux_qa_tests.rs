//! Integration QA tests for `ef-arena-table-ux` covering phase/combat flow,
//! hand fan bounds, zone inspection (hand/graveyard/exile/command zone),
//! targeting arrow lane bounds, pure-ASCII labels, and deterministic snapshots.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    ARROW_LANES_PER_SEAT, AnimClipState, ArrowFilterMode, ArrowKind,
    COMPLEX_BOARD_CLARITY_KANI_HARNESS_COUNT, Card3dModelState, CastZoneSource, CastabilityGlow,
    DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, FullControlMode, HandCardInput, HoverInspectorInput,
    MAX_ARROW_LANES, ModelLodTier, PeripheralCastDock, PeripheralCastItem, STACK_FOLD_THRESHOLD,
    STACK_VISIBLE_BOTTOM_ITEMS, STACK_VISIBLE_TOP_ITEMS, TOKEN_COLLAPSE_THRESHOLD, TableArrow,
    TargetingArrowSpec, TokenGroupInput, assign_arrow_lanes, build_arrow_set, build_hand_fan,
    build_hover_inspector, build_phase_strip, collapse_token_groups, compute_stack_fold_summary,
    fold_stack_entries, format_arrow_label, step_short_label, verify_cross_seat_lanes_disjoint,
};
use ef_arena_ux::ControlMode;
use ef_mtg_rules::{BeginningStep, CardDefId, CombatStep, EndingStep, ObjectId, Phase, PlayerId};

#[test]
fn phase_strip_combat_stops_and_hand_fan_geometry_bounds() {
    const {
        assert!(COMPLEX_BOARD_CLARITY_KANI_HARNESS_COUNT == 2);
        assert!(MAX_ARROW_LANES == 16);
        assert!(ARROW_LANES_PER_SEAT == 4);
    }

    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut strip = build_phase_strip(
        Phase::Combat(CombatStep::DeclareAttackers),
        p0,
        &[(p0, Phase::Combat(CombatStep::DeclareAttackers))],
        FullControlMode::Off,
        vec![ObjectId(10)],
        vec![ObjectId(20)],
    );

    assert_eq!(strip.steps.len(), Phase::ALL_IN_ORDER.len());
    assert_eq!(strip.steps.iter().filter(|s| s.is_active).count(), 1);
    for slot in &strip.steps {
        let label = step_short_label(slot.step);
        assert_eq!(slot.short_label, label);
        assert!(label.is_ascii() && label.len() == 2);
    }
    assert!(!strip.steps[0].grants_normal_priority);
    assert!(
        !strip
            .steps
            .iter()
            .find(|s| s.step == Phase::Ending(EndingStep::Cleanup))
            .expect("cleanup step")
            .grants_normal_priority
    );

    assert!(strip.is_stop_enabled(p0, Phase::Combat(CombatStep::DeclareAttackers)));
    strip.toggle_stop(p0, Phase::Combat(CombatStep::DeclareAttackers));
    assert!(!strip.is_stop_enabled(p0, Phase::Combat(CombatStep::DeclareAttackers)));
    strip.toggle_stop(p1, Phase::Beginning(BeginningStep::Upkeep));
    let stop_cfg = strip.to_priority_stop_config(p0);
    assert_eq!(stop_cfg.control_mode, ControlMode::SmartPass);
    assert!(
        stop_cfg
            .opponent_turn_stops
            .contains(&Phase::Beginning(BeginningStep::Upkeep))
    );

    assert_eq!(
        FullControlMode::from_hotkeys(false, false),
        FullControlMode::Off
    );
    assert_eq!(
        FullControlMode::from_hotkeys(true, false),
        FullControlMode::SingleTurnCtrl
    );
    assert_eq!(
        FullControlMode::from_hotkeys(true, true),
        FullControlMode::PermanentCtrlShift
    );
    strip.set_full_control(FullControlMode::PermanentCtrlShift);
    assert_eq!(
        strip.to_priority_stop_config(p0).control_mode,
        ControlMode::FullControl
    );

    strip.queue_manual_pre_tap(ObjectId(20));
    strip.queue_manual_pre_tap(ObjectId(21));
    assert_eq!(strip.manual_pre_tap_queue, vec![ObjectId(20), ObjectId(21)]);
    strip.clear_manual_pre_tap();
    assert!(strip.manual_pre_tap_queue.is_empty());

    assert!(build_hand_fan(&[]).slots.is_empty());
    let single = build_hand_fan(&[HandCardInput {
        object_id: ObjectId(1),
        card_def_id: CardDefId("card.1".to_owned()),
        title: "Solo".to_owned(),
        mana_cost_label: "{1}".to_owned(),
        glow: CastabilityGlow::CastableNowBlue,
        is_hovered: false,
    }]);
    assert_eq!(single.slots.len(), 1);
    assert!((single.slots[0].x - 0.5).abs() < 1.0e-5);
    assert_eq!(single.slots[0].rotation_deg, 0.0);

    let hand: Vec<HandCardInput> = (0u64..10)
        .map(|i| HandCardInput {
            object_id: ObjectId(100 + i),
            card_def_id: CardDefId(format!("card.{i}")),
            title: format!("Card {i}"),
            mana_cost_label: "{2}".to_owned(),
            glow: if i == 4 {
                CastabilityGlow::CastableWithAutoTapCyan
            } else {
                CastabilityGlow::TimingBlockedNone
            },
            is_hovered: i == 4,
        })
        .collect();
    let fan = build_hand_fan(&hand);
    assert_eq!(fan.slots.len(), 10);
    assert_eq!(fan.hovered_object_id, Some(ObjectId(104)));
    let hovered = &fan.slots[4];
    assert!(hovered.is_hovered_detached);
    assert_eq!(hovered.rotation_deg, 0.0);
    assert_eq!(hovered.scale, 1.28);
    for (idx, slot) in fan.slots.iter().enumerate() {
        assert!((0.0..=1.0).contains(&slot.x));
        assert!(slot.rotation_deg.is_finite());
        assert!(slot.title.is_ascii());
        if idx != 4 {
            assert!(hovered.z_order > slot.z_order);
        }
    }
}

#[test]
fn arrow_auto_filter_targeting_lanes_and_hover_inspector_diff() {
    let label_lethal = format_arrow_label(12, "Seat 2", 36, true);
    assert!(label_lethal.is_ascii());
    assert!(label_lethal.contains("[LETHAL]"));
    assert!(label_lethal.contains("36 dmg"));
    let label_no_dmg = format_arrow_label(1, "Stack 3", 0, false);
    assert!(label_no_dmg.is_ascii());
    assert!(!label_no_dmg.contains("dmg"));

    let arrows: Vec<TableArrow> = (0u64..=DEFAULT_ARROW_AUTO_FILTER_THRESHOLD as u64)
        .map(|i| TableArrow {
            arrow_id: i,
            kind: match i % 4 {
                0 => ArrowKind::AttackRed,
                1 => ArrowKind::BlockCyan,
                2 => ArrowKind::SpellTargetGold,
                _ => ArrowKind::TriggerLinkPurple,
            },
            source_cluster_id: None,
            source_object_id: ObjectId(200 + i),
            target_player_id: Some(PlayerId(1)),
            target_object_id: None,
            count: 1,
            total_damage: if i == 0 { 40 } else { 2 },
            is_lethal: i == 0,
            label: format_arrow_label(1, "Seat 1", 2, i == 0),
            is_highlighted: i == 3,
        })
        .collect();

    let filtered = build_arrow_set(
        &arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    assert_eq!(
        filtered.effective_filter_mode,
        ArrowFilterMode::HoveredOrActiveOnly
    );
    assert_eq!(
        filtered.visible_arrows.len() + filtered.hidden_count,
        filtered.total_unfiltered_count
    );
    assert_eq!(filtered.visible_arrows.len(), 2);

    let combat = build_arrow_set(&arrows, ArrowFilterMode::CombatOnly, 100, None);
    assert_eq!(combat.effective_filter_mode, ArrowFilterMode::CombatOnly);
    assert!(
        combat
            .visible_arrows
            .iter()
            .all(|a| matches!(a.kind, ArrowKind::AttackRed | ArrowKind::BlockCyan))
    );

    let mut specs = Vec::new();
    for seat in 0u8..4 {
        for k in 0u8..6 {
            specs.push(TargetingArrowSpec {
                arrow_id: u32::from(seat) * 10 + u32::from(k),
                source_seat: seat,
                target_seat: (seat + 1 + (k % 3)) % 4,
            });
        }
    }
    let lanes_a = assign_arrow_lanes(&specs);
    let lanes_b = assign_arrow_lanes(&specs);
    assert_eq!(lanes_a, lanes_b);
    assert!(verify_cross_seat_lanes_disjoint(&lanes_a));
    assert_eq!(lanes_a.iter().filter(|a| a.wrapped).count(), 8);

    let base_kw = BTreeSet::from(["flying".to_owned(), "vigilance".to_owned()]);
    let eff_kw = BTreeSet::from(["vigilance".to_owned(), "lifelink".to_owned()]);
    let counters = BTreeMap::from([("+1/+1".to_owned(), 2)]);
    let inspector = build_hover_inspector(HoverInspectorInput {
        object_id: ObjectId(99),
        card_def_id: CardDefId("card.angel".to_owned()),
        name: "Archangel".to_owned(),
        base_power: Some(3),
        base_toughness: Some(4),
        effective_power: Some(5),
        effective_toughness: Some(6),
        base_keywords: base_kw,
        effective_keywords: eff_kw,
        counters,
        commander_tax: 4,
        active_sfx_cue: None,
        active_model_state: Card3dModelState {
            object_id: ObjectId(99),
            card_def_id: CardDefId("card.angel".to_owned()),
            lod_tier: ModelLodTier::Hero3dFull,
            anim_clip: AnimClipState::Idle,
            mesh_opacity: 1.0,
            elevation_scale: 1.0,
            cloth_hair_lod_active: true,
            path_aura_id: None,
            priority_score: 100,
        },
    });
    assert_eq!(
        inspector.added_keywords,
        BTreeSet::from(["lifelink".to_owned()])
    );
    assert_eq!(
        inspector.removed_keywords,
        BTreeSet::from(["flying".to_owned()])
    );
    assert_eq!(inspector.commander_tax, 4);
    assert!(inspector.name.is_ascii());
}

#[test]
fn zone_inspection_peripheral_dock_token_collapse_and_stack_fold_determinism() {
    let mut dock = PeripheralCastDock::default();
    assert!(dock.bounds.x >= 0.0 && dock.bounds.x + dock.bounds.width <= 1.0);
    assert!(dock.bounds.y >= 0.0 && dock.bounds.y + dock.bounds.height <= 1.0);
    for (idx, source) in [
        CastZoneSource::Graveyard,
        CastZoneSource::Exile,
        CastZoneSource::Adventure,
        CastZoneSource::Foretell,
        CastZoneSource::CommandZone,
    ]
    .into_iter()
    .enumerate()
    {
        dock.items.push(PeripheralCastItem {
            object_id: ObjectId(500 + idx as u64),
            card_def_id: CardDefId(format!("zone.{idx}")),
            title: format!("Zone Card {idx}"),
            source,
            glow: CastabilityGlow::ManaShortAmber,
            commander_tax: if source == CastZoneSource::CommandZone {
                2
            } else {
                0
            },
        });
    }
    let dock_json_a = serde_json::to_string(&dock).expect("serialize dock A");
    let dock_json_b = serde_json::to_string(&dock).expect("serialize dock B");
    assert_eq!(dock_json_a, dock_json_b);
    assert!(dock_json_a.is_ascii());

    let collapsed = collapse_token_groups(&[
        TokenGroupInput {
            group_id: 10,
            count: TOKEN_COLLAPSE_THRESHOLD - 1,
        },
        TokenGroupInput {
            group_id: 20,
            count: 4,
        },
        TokenGroupInput {
            group_id: 20,
            count: 6,
        },
        TokenGroupInput {
            group_id: 30,
            count: 0,
        },
    ]);
    assert_eq!(collapsed.len(), 2);
    assert!(!collapsed[0].collapsed);
    assert_eq!(collapsed[0].visual_slots, TOKEN_COLLAPSE_THRESHOLD - 1);
    assert!(collapsed[1].collapsed);
    assert_eq!(collapsed[1].total_tokens, 10);
    assert_eq!(collapsed[1].visual_slots, 1);
    assert!(collapsed.iter().all(|g| g.badge_label.is_ascii()));

    for depth in [0usize, STACK_FOLD_THRESHOLD - 1, STACK_FOLD_THRESHOLD, 20] {
        let ids: Vec<u32> = (1..=depth as u32).collect();
        let summary = compute_stack_fold_summary(depth);
        assert_eq!(
            summary.visible_bottom + summary.hidden_middle + summary.visible_top,
            depth
        );
        let view = fold_stack_entries(&ids);
        if depth >= STACK_FOLD_THRESHOLD {
            assert!(view.folded);
            assert_eq!(view.bottom_origin_ids.len(), STACK_VISIBLE_BOTTOM_ITEMS);
            assert_eq!(view.top_resolving_ids.len(), STACK_VISIBLE_TOP_ITEMS);
            assert_eq!(view.bottom_origin_ids[0], 1);
            assert_eq!(
                view.top_resolving_ids,
                vec![depth as u32 - 2, depth as u32 - 1, depth as u32]
            );
        } else {
            assert!(!view.folded);
            assert_eq!(view.hidden_middle_count, 0);
        }
    }
}
