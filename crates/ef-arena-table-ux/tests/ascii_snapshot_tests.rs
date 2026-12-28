#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    ArenaTableLayoutFrame, ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget,
    CastZoneSource, CastabilityGlow, CombatRole, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
    FullControlMode, HandCardInput, HoverInspectorInput, ManaPoolSummary, PeripheralCastDock,
    PeripheralCastItem, PermanentVisualSnapshot, SeatSnapshotInput, StackVisualEntry,
    StaticAbilityBadge, TableArrow, TacticalClarityMode, build_arrow_set, build_battlefield_layout,
    build_hand_fan, build_hover_inspector, build_phase_strip, build_stack_overlay,
    cluster_permanents, format_arrow_label, format_count_badge, step_short_label,
};
use ef_mtg_rules::{
    AbilityId, BeginningStep, CardDefId, Color, CombatStep, EndingStep, ManaPool, ManaUnit,
    ObjectId, Phase, PlayerId, SummoningSickness, TapState,
};

fn assert_ascii(label: &str, value: &str) {
    assert!(
        value.is_ascii(),
        "{label} must be strictly ASCII to avoid Bevy default-font tofu glyphs: {value:?}"
    );
}

fn sample_frame() -> ArenaTableLayoutFrame {
    let budget = Board3dBudget::default();
    let p1 = PlayerId(1);
    let mut perms = Vec::new();
    for id in 1..=12u64 {
        perms.push(PermanentVisualSnapshot {
            object_id: ObjectId(id),
            owner: p1,
            controller: p1,
            card_def_id: CardDefId::new("scute_swarm_tok"),
            name: "Scute Insect".to_owned(),
            is_token: true,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(1),
            base_toughness: Some(1),
            effective_power: Some(1),
            effective_toughness: Some(1),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::AttackingPlayer(PlayerId(2)),
            path_aura_id: Some("propagation".to_owned()),
        });
    }
    let clusters = cluster_permanents(&perms, &budget, TacticalClarityMode::Cinematic3d);

    let stack_entries: Vec<StackVisualEntry> = (1..=6u64)
        .rev()
        .map(|stack_id| StackVisualEntry {
            stack_id,
            source_card_def: CardDefId::new("scute_trigger_source"),
            controller: p1,
            ability_id: Some(AbilityId(42)),
            target_signature: "seat_2".to_owned(),
            label: "Scute Trigger".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#4488cc".to_owned(),
        })
        .collect();
    let stack_overlay = build_stack_overlay(&stack_entries);

    let mut pool = ManaPool::default();
    pool.add(ManaUnit::Colored(Color::Green), 2);
    pool.add(ManaUnit::Colorless, 1);
    let make_seat = |id: u32, name: &str, life: i32, active: bool| SeatSnapshotInput {
        player_id: PlayerId(id),
        display_name: name.to_owned(),
        life,
        commander_damage_received: BTreeMap::new(),
        hand_count: 5,
        library_count: 70,
        graveyard_count: 4,
        mana_pool: ManaPoolSummary::from_mana_pool(&pool),
        static_badges: vec![StaticAbilityBadge::Tax],
        seat_color_hex: "#4488cc".to_owned(),
        is_active_turn: active,
        has_priority: active,
    };
    let battlefield = build_battlefield_layout(
        p1,
        &[
            make_seat(1, "You", 40, true),
            make_seat(2, "Seat 2", 34, false),
            make_seat(3, "Seat 3", 40, false),
            make_seat(4, "Seat 4", 29, false),
        ],
        &clusters,
        CameraFocusTarget::CombatLane,
    );

    let hand_fan = build_hand_fan(&[HandCardInput {
        object_id: ObjectId(900),
        card_def_id: CardDefId::new("instant_bolt"),
        title: "Bolt".to_owned(),
        mana_cost_label: "{R}".to_owned(),
        glow: CastabilityGlow::CastableNowBlue,
        is_hovered: false,
    }]);

    let phase_strip = build_phase_strip(
        Phase::Combat(CombatStep::DeclareAttackers),
        p1,
        &[],
        FullControlMode::Off,
        vec![],
        vec![],
    );

    let arrows = vec![TableArrow {
        arrow_id: 1,
        kind: ArrowKind::AttackRed,
        source_cluster_id: Some(clusters[0].cluster_id),
        source_object_id: clusters[0].representative_id,
        target_player_id: Some(PlayerId(2)),
        target_object_id: None,
        count: 12,
        total_damage: 36,
        is_lethal: true,
        label: format_arrow_label(12, "Seat 2", 36, true),
        is_highlighted: true,
    }];
    let arrow_set = build_arrow_set(
        &arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );

    let inspector = build_hover_inspector(HoverInspectorInput {
        object_id: clusters[0].representative_id,
        card_def_id: CardDefId::new("scute_swarm_tok"),
        name: "Scute Insect".to_owned(),
        base_power: Some(1),
        base_toughness: Some(1),
        effective_power: Some(3),
        effective_toughness: Some(3),
        base_keywords: BTreeSet::new(),
        effective_keywords: BTreeSet::from(["trample".to_owned()]),
        counters: BTreeMap::from([("+1/+1".to_owned(), 2)]),
        commander_tax: 0,
        active_sfx_cue: None,
        active_model_state: clusters[0].champion_3d_model.clone(),
    });

    ArenaTableLayoutFrame {
        clarity_mode: TacticalClarityMode::Cinematic3d,
        budget,
        clusters,
        stack_overlay,
        battlefield,
        hand_fan,
        peripheral_dock: PeripheralCastDock {
            items: vec![PeripheralCastItem {
                object_id: ObjectId(950),
                card_def_id: CardDefId::new("cmd_hero"),
                title: "Commander".to_owned(),
                source: CastZoneSource::CommandZone,
                glow: CastabilityGlow::CastableWithAutoTapCyan,
                commander_tax: 2,
            }],
            ..PeripheralCastDock::default()
        },
        phase_strip,
        arrows: arrow_set,
        hover_inspector: Some(inspector),
        active_sfx_cues: Vec::new(),
    }
}

#[test]
fn table_ux_labels_and_serialized_frame_are_ascii_safe() {
    let badges = [
        (1, "x1"),
        (12, "x12"),
        (1_500, "x1.5k"),
        (2_500_000, "x2.5M"),
        (1_200_000_000, "x1.2B"),
    ];
    for (count, expected) in badges {
        let actual = format_count_badge(count);
        assert_eq!(actual, expected);
        assert_ascii("format_count_badge", &actual);
    }

    let arrow_dmg = format_arrow_label(12, "Seat 2", 36, true);
    assert_eq!(arrow_dmg, "x12 -> Seat 2 | 36 dmg [LETHAL]");
    assert_ascii("format_arrow_label(dmg)", &arrow_dmg);

    let arrow_non_dmg = format_arrow_label(4, "Seat 3", 0, false);
    assert_eq!(arrow_non_dmg, "x4 -> Seat 3");
    assert_ascii("format_arrow_label(non-dmg)", &arrow_non_dmg);

    for phase in [
        Phase::Beginning(BeginningStep::Untap),
        Phase::Beginning(BeginningStep::Upkeep),
        Phase::Beginning(BeginningStep::Draw),
        Phase::PrecombatMain,
        Phase::Combat(CombatStep::BeginningOfCombat),
        Phase::Combat(CombatStep::DeclareAttackers),
        Phase::Combat(CombatStep::DeclareBlockers),
        Phase::Combat(CombatStep::CombatDamage),
        Phase::Combat(CombatStep::EndOfCombat),
        Phase::PostcombatMain,
        Phase::Ending(EndingStep::End),
        Phase::Ending(EndingStep::Cleanup),
    ] {
        assert_ascii("step_short_label", step_short_label(phase));
    }

    let frame = sample_frame();
    assert_eq!(frame.clusters[0].badge_label, "x12");
    assert_eq!(
        frame.stack_overlay.clusters[0].cumulative_summary,
        "x6 -> 6 dmg"
    );
    assert_eq!(
        frame.stack_overlay.loop_banners[0].cumulative_summary,
        "x6 -> 6 dmg"
    );
    assert_eq!(
        frame.arrows.visible_arrows[0].label,
        "x12 -> Seat 2 | 36 dmg [LETHAL]"
    );

    let json = serde_json::to_string_pretty(&frame).expect("serialize frame");
    assert_ascii("ArenaTableLayoutFrame JSON", &json);
}

#[test]
fn table_ux_frame_snapshot_is_byte_deterministic() {
    let first = serde_json::to_string(&sample_frame()).expect("serialize first frame");
    let second = serde_json::to_string(&sample_frame()).expect("serialize second frame");
    assert_eq!(
        first, second,
        "table UX frame serialization must be deterministic"
    );
}
