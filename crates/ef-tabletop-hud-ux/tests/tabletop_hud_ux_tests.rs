//! Integration tests for `ef-tabletop-hud-ux`.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    CombatRole, FullControlMode, PermanentVisualSnapshot, StackVisualEntry, TacticalClarityMode,
    build_phase_strip,
};
use ef_interactive_duel::{DEFAULT_SESSION_SEED, InteractiveSession, PlayMode};
use ef_mtg_rules::{
    CardDefId, Color, ManaCost, ManaSymbol, ObjectId, PlayerId, StepOrPhase, SummoningSickness,
    TapState,
};
use ef_tabletop_hud_ux::{
    AutoTapPlanner, HintGuidanceMode, ManaSourceKind, ManaSourceState, PriorityHudRequest,
    SHOWCASE_TOKEN_COUNT, TabletopHudError, TabletopHudUxReport,
    build_hud_from_interactive_session, build_stack_and_priority_hud, format_mana_cost,
    group_board_permanents, run_tabletop_hud_ux_showcase, run_tabletop_hud_ux_showcase_json,
};

fn make_token(
    id: u64,
    controller: PlayerId,
    tapped_state: TapState,
    summoning_sickness: SummoningSickness,
    counters: BTreeMap<String, u32>,
    is_token: bool,
    combat_role: CombatRole,
) -> PermanentVisualSnapshot {
    let bonus = i32::try_from(counters.get("+1/+1").copied().unwrap_or(0)).unwrap_or(0);
    PermanentVisualSnapshot {
        object_id: ObjectId(id),
        owner: controller,
        controller,
        card_def_id: CardDefId("soldier_token".to_owned()),
        name: "Soldier Token".to_owned(),
        is_token,
        is_commander: false,
        is_mythic: false,
        is_land: false,
        is_creature: true,
        tapped_state,
        summoning_sickness,
        base_power: Some(1),
        base_toughness: Some(1),
        effective_power: Some(1 + bonus),
        effective_toughness: Some(1 + bonus),
        marked_damage: 0,
        counters,
        keywords: BTreeSet::new(),
        attachment_signature: Vec::new(),
        combat_role,
        path_aura_id: None,
    }
}

fn make_stack_entry(stack_id: u64, def: &str, label: &str, controller: u32) -> StackVisualEntry {
    StackVisualEntry {
        stack_id,
        source_card_def: CardDefId(def.to_owned()),
        controller: PlayerId(controller),
        ability_id: None,
        target_signature: "player:2".to_owned(),
        label: label.to_owned(),
        estimated_damage: 1,
        estimated_life_gain: 0,
        estimated_cards_drawn: 0,
        seat_color_hex: "#E5534B".to_owned(),
    }
}

#[test]
fn grouping_collapses_1024_tokens_losslessly_into_state_sub_buckets() {
    let mut snapshots = Vec::with_capacity(1_024);
    for idx in 0..1_024u64 {
        let (tap, sick, mut counters) = match idx % 4 {
            0 => (
                TapState::Untapped,
                SummoningSickness::Ready,
                BTreeMap::new(),
            ),
            1 => (TapState::Tapped, SummoningSickness::Ready, BTreeMap::new()),
            2 => (TapState::Untapped, SummoningSickness::Sick, BTreeMap::new()),
            _ => (
                TapState::Untapped,
                SummoningSickness::Ready,
                BTreeMap::new(),
            ),
        };
        if idx % 4 == 3 {
            let _ = counters.insert("+1/+1".to_owned(), 2);
        }
        snapshots.push(make_token(
            idx + 1,
            PlayerId(1),
            tap,
            sick,
            counters,
            true,
            CombatRole::Idle,
        ));
    }

    let grouped = group_board_permanents(&snapshots).expect("group 1024 tokens");
    assert_eq!(grouped.input_permanent_count, 1_024);
    assert_eq!(grouped.grouped_stack_count, 1);
    assert_eq!(grouped.sub_bucket_count, 4);
    assert_eq!(
        grouped.clarity_mode,
        TacticalClarityMode::TacticalFlatOverlay
    );
    assert_eq!(grouped.compression_ratio_x100, 25_600);
    assert!(grouped.all_member_ids_preserved);

    let stack = &grouped.stacks[0];
    assert_eq!(stack.total_count, 1_024);
    assert_eq!(stack.total_badge, "x1k");
    assert_eq!(stack.sub_buckets.len(), 4);
    for bucket in &stack.sub_buckets {
        assert_eq!(bucket.count, 256);
        assert_eq!(bucket.member_ids.len(), 256);
        assert_eq!(bucket.badge_label, "x256");
    }

    let expected_ids: Vec<ObjectId> = (1..=1_024).map(ObjectId).collect();
    assert_eq!(grouped.all_member_ids(), expected_ids);
}

#[test]
fn grouping_handles_empty_board_and_single_permanent() {
    let empty = group_board_permanents(&[]).expect("empty board");
    assert_eq!(empty.input_permanent_count, 0);
    assert_eq!(empty.grouped_stack_count, 0);
    assert_eq!(empty.sub_bucket_count, 0);
    assert!(empty.all_member_ids_preserved);

    let single = vec![make_token(
        77,
        PlayerId(1),
        TapState::Untapped,
        SummoningSickness::Ready,
        BTreeMap::new(),
        true,
        CombatRole::Idle,
    )];
    let res = group_board_permanents(&single).expect("single token");
    assert_eq!(res.grouped_stack_count, 1);
    assert_eq!(res.sub_bucket_count, 1);
    assert_eq!(res.all_member_ids(), vec![ObjectId(77)]);
}

#[test]
fn grouping_rejects_duplicate_object_ids() {
    let dup = vec![
        make_token(
            5,
            PlayerId(1),
            TapState::Untapped,
            SummoningSickness::Ready,
            BTreeMap::new(),
            true,
            CombatRole::Idle,
        ),
        make_token(
            5,
            PlayerId(1),
            TapState::Tapped,
            SummoningSickness::Ready,
            BTreeMap::new(),
            true,
            CombatRole::Idle,
        ),
    ];
    assert_eq!(
        group_board_permanents(&dup),
        Err(TabletopHudError::DuplicatePermanentId { object_id: 5 })
    );
}

#[test]
fn grouping_partitions_controllers_token_flag_and_combat_roles() {
    let items = vec![
        make_token(
            1,
            PlayerId(1),
            TapState::Untapped,
            SummoningSickness::Ready,
            BTreeMap::new(),
            true,
            CombatRole::Idle,
        ),
        make_token(
            2,
            PlayerId(1),
            TapState::Untapped,
            SummoningSickness::Ready,
            BTreeMap::new(),
            true,
            CombatRole::AttackingPlayer(PlayerId(2)),
        ),
        make_token(
            3,
            PlayerId(1),
            TapState::Untapped,
            SummoningSickness::Ready,
            BTreeMap::new(),
            false,
            CombatRole::Idle,
        ),
        make_token(
            4,
            PlayerId(2),
            TapState::Untapped,
            SummoningSickness::Ready,
            BTreeMap::new(),
            true,
            CombatRole::Idle,
        ),
    ];
    let grouped = group_board_permanents(&items).expect("grouped");
    // Three distinct top-level stacks (p1 token, p1 non-token, p2 token), four sub-buckets.
    assert_eq!(grouped.grouped_stack_count, 3);
    assert_eq!(grouped.sub_bucket_count, 4);
    assert!(grouped.all_member_ids_preserved);
    assert!(
        grouped
            .stacks
            .iter()
            .flat_map(|s| s.sub_buckets.iter())
            .any(|b| b.compact_state_tag.contains("atk_p2"))
    );
}

#[test]
fn grouping_is_order_independent_and_find_permanent_locates_member() {
    let mut forward = Vec::new();
    for id in 1..=20u64 {
        let tap = if id % 2 == 0 {
            TapState::Tapped
        } else {
            TapState::Untapped
        };
        forward.push(make_token(
            id,
            PlayerId(1),
            tap,
            SummoningSickness::Ready,
            BTreeMap::new(),
            true,
            CombatRole::Idle,
        ));
    }
    let mut reversed = forward.clone();
    reversed.reverse();

    let g1 = group_board_permanents(&forward).expect("forward");
    let g2 = group_board_permanents(&reversed).expect("reversed");
    assert_eq!(g1.digest, g2.digest);
    assert_eq!(g1, g2);

    let (stack, bucket) = g1.find_permanent(ObjectId(14)).expect("find 14");
    assert_eq!(stack.card_def_id.0, "soldier_token");
    assert_eq!(bucket.state.tapped_state, TapState::Tapped);
    assert!(g1.find_permanent(ObjectId(999)).is_none());
}

#[test]
fn autotapper_pays_color_requirements_and_syncs_phase_strip() {
    let sources = vec![
        ManaSourceState::basic_land(ObjectId(1), "Plains", Color::White),
        ManaSourceState::basic_land(ObjectId(2), "Island", Color::Blue),
        ManaSourceState::basic_land(ObjectId(3), "Forest", Color::Green),
    ];
    let mut planner = AutoTapPlanner::new(sources);
    let cost = ManaCost::new(vec![
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Colored(Color::Blue),
    ]);

    let preview = planner.preview_cost(&cost).expect("preview");
    assert_eq!(preview.tapped_ids, vec![ObjectId(1), ObjectId(2)]);
    assert_eq!(preview.total_life_cost, 0);
    assert_eq!(preview.floating_surplus, 0);
    assert_eq!(format_mana_cost(&cost), "{W}{U}");

    let mut strip = build_phase_strip(
        StepOrPhase::PrecombatMain,
        PlayerId(1),
        &[],
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );
    preview.apply_to_phase_strip(&mut strip);
    assert_eq!(strip.auto_tap_preview_ids, vec![ObjectId(1), ObjectId(2)]);
}

#[test]
fn autotapper_avoids_pain_land_life_cost_when_painless_sources_exist() {
    let sources = vec![
        ManaSourceState::pain_land(ObjectId(1), "Adarkar Wastes", Color::White, Color::Blue),
        ManaSourceState::basic_land(ObjectId(2), "Plains", Color::White),
        ManaSourceState::dual_land(ObjectId(3), "Tundra", Color::White, Color::Blue),
    ];
    let mut planner = AutoTapPlanner::new(sources);
    let cost = ManaCost::new(vec![
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Colored(Color::Blue),
    ]);

    let preview = planner.preview_cost(&cost).expect("preview");
    assert_eq!(preview.total_life_cost, 0);
    assert!(!preview.tapped_ids.contains(&ObjectId(1)));
    assert_eq!(preview.tapped_ids, vec![ObjectId(2), ObjectId(3)]);
}

#[test]
fn autotapper_uses_pain_land_colorless_for_generic_cost_at_zero_life() {
    let sources = vec![
        ManaSourceState::pain_land(ObjectId(1), "Yavimaya Coast", Color::Green, Color::Blue),
        ManaSourceState::basic_land(ObjectId(2), "Forest", Color::Green),
    ];
    let mut planner = AutoTapPlanner::new(sources);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Green),
    ]);

    let preview = planner.preview_cost(&cost).expect("preview");
    assert_eq!(preview.total_life_cost, 0);
    let pain_tap = preview
        .assignments
        .iter()
        .find(|a| a.object_id == ObjectId(1))
        .expect("pain tapped");
    assert_eq!(pain_tap.chosen_mana, None);
    assert_eq!(pain_tap.life_cost, 0);
}

#[test]
fn autotapper_preserves_utility_lands_and_honors_explicit_preserve() {
    let sources = vec![
        ManaSourceState::utility_land(ObjectId(1), "Reliquary Tower", vec![None]),
        ManaSourceState::basic_land(ObjectId(2), "Island", Color::Blue),
        ManaSourceState::basic_land(ObjectId(3), "Plains", Color::White),
    ];
    let mut planner = AutoTapPlanner::new(sources);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Blue),
    ]);

    let preview = planner.preview_cost(&cost).expect("preview");
    assert!(!preview.tapped_ids.contains(&ObjectId(1)));
    assert_eq!(preview.tapped_ids, vec![ObjectId(2), ObjectId(3)]);

    // Explicit preserve on Plains forces Reliquary Tower instead.
    planner
        .preserve_source(ObjectId(3))
        .expect("preserve plains");
    let after_preserve = planner.preview_cost(&cost).expect("preview after preserve");
    assert!(after_preserve.tapped_ids.contains(&ObjectId(1)));
    assert!(!after_preserve.tapped_ids.contains(&ObjectId(3)));
}

#[test]
fn autotapper_handles_hybrid_and_phyrexian_costs() {
    let sources = vec![
        ManaSourceState::basic_land(ObjectId(1), "Swamp", Color::Black),
        ManaSourceState::basic_land(ObjectId(2), "Mountain", Color::Red),
    ];
    let mut planner = AutoTapPlanner::new(sources);
    let cost = ManaCost::new(vec![
        ManaSymbol::Hybrid(Color::Black, Color::Blue),
        ManaSymbol::Phyrexian(Color::Red),
    ]);
    let preview = planner.preview_cost(&cost).expect("hybrid+phyrexian");
    assert_eq!(preview.tapped_ids, vec![ObjectId(1), ObjectId(2)]);
    assert_eq!(preview.total_life_cost, 0);
}

#[test]
fn autotapper_override_and_unlimited_undo_restore_exact_state() {
    let sources = vec![
        ManaSourceState::basic_land(ObjectId(1), "Plains", Color::White),
        ManaSourceState::basic_land(ObjectId(2), "Island", Color::Blue),
        ManaSourceState::utility_land(ObjectId(3), "Boseiju", vec![Some(Color::Green), None]),
    ];
    let mut planner = AutoTapPlanner::new(sources);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::White),
    ]);

    assert_eq!(planner.undo(), Err(TabletopHudError::UndoStackEmpty));

    let base = planner.preview_cost(&cost).expect("base preview");
    assert!(!base.is_override);
    assert!(!base.tapped_ids.contains(&ObjectId(3)));

    let ovr = planner
        .override_tap(ObjectId(3), Some(Color::Green), &cost)
        .expect("override boseiju");
    assert!(ovr.is_override);
    assert!(ovr.tapped_ids.contains(&ObjectId(3)));

    let restored = planner
        .undo()
        .expect("undo override")
        .expect("base restored");
    assert_eq!(restored, base);

    let cleared = planner.undo().expect("undo base");
    assert!(cleared.is_none());
    assert_eq!(planner.undo(), Err(TabletopHudError::UndoStackEmpty));
}

#[test]
fn autotapper_rejects_unavailable_sources_color_mismatch_and_rolls_back_failed_override() {
    let dork = ManaSourceState {
        object_id: ObjectId(2),
        name: "Llanowar Elves".to_owned(),
        kind: ManaSourceKind::CreatureDork,
        produces: vec![Some(Color::Green)],
        life_cost_for_color: 0,
        utility_weight: ManaSourceKind::CreatureDork.default_utility_penalty(),
        is_tapped: false,
        summoning_sick: true,
    };
    let mut planner = AutoTapPlanner::new(vec![
        ManaSourceState::basic_land(ObjectId(1), "Forest", Color::Green),
        dork,
    ]);

    let two_green = ManaCost::new(vec![
        ManaSymbol::Colored(Color::Green),
        ManaSymbol::Colored(Color::Green),
    ]);
    assert!(matches!(
        planner.preview_cost(&two_green),
        Err(TabletopHudError::InsufficientMana { .. })
    ));

    let one_green = ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]);
    let base = planner.preview_cost(&one_green).expect("one green");
    assert!(matches!(
        planner.override_tap(ObjectId(2), Some(Color::Green), &one_green),
        Err(TabletopHudError::ManaSourceUnavailable { object_id: 2, .. })
    ));
    assert!(matches!(
        planner.override_tap(ObjectId(1), Some(Color::Blue), &one_green),
        Err(TabletopHudError::ManaSourceColorMismatch {
            object_id: 1,
            color_code: 'U'
        })
    ));
    assert_eq!(planner.current_preview(), Some(&base));
}

#[test]
fn stack_visualizer_preserves_lifo_order_and_emits_combo_loop_banners() {
    let entries = vec![
        make_stack_entry(105, "lightning_bolt", "Lightning Bolt", 2),
        make_stack_entry(104, "impact_tremors", "Impact Tremors", 1),
        make_stack_entry(103, "impact_tremors", "Impact Tremors", 1),
        make_stack_entry(102, "impact_tremors", "Impact Tremors", 1),
        make_stack_entry(101, "impact_tremors", "Impact Tremors", 1),
    ];

    let req = PriorityHudRequest {
        active_step: StepOrPhase::PrecombatMain,
        active_player: PlayerId(1),
        priority_player: PlayerId(2),
        seat_ids: vec![PlayerId(1), PlayerId(2)],
        full_control: FullControlMode::SingleTurnCtrl,
        hold_priority_players: BTreeSet::from([PlayerId(2)]),
        enabled_stops: vec![(PlayerId(2), StepOrPhase::PrecombatMain)],
        auto_tap_preview_ids: vec![],
        hint_mode: HintGuidanceMode::NewPlayerHandHeld,
    };

    let hud = build_stack_and_priority_hud(&req, &entries, &[]).expect("stack hud");
    assert_eq!(hud.stack_overlay.total_raw_entries, 5);
    assert_eq!(hud.visualizer_entries.len(), 2);
    assert_eq!(hud.loop_banner_count, 1);

    let first = &hud.visualizer_entries[0];
    assert_eq!(first.rank, 1);
    assert_eq!(first.stack_id, 105);
    assert!(first.resolves_next);

    let second = &hud.visualizer_entries[1];
    assert_eq!(second.rank, 2);
    assert_eq!(second.compressed_count, 4);
    assert!(!second.resolves_next);
}

#[test]
fn priority_markers_validate_seats_and_flag_active_hold_states() {
    let empty_req = PriorityHudRequest {
        active_step: StepOrPhase::PrecombatMain,
        active_player: PlayerId(1),
        priority_player: PlayerId(1),
        seat_ids: vec![],
        full_control: FullControlMode::Off,
        hold_priority_players: BTreeSet::new(),
        enabled_stops: vec![],
        auto_tap_preview_ids: vec![],
        hint_mode: HintGuidanceMode::ExperiencedMinimal,
    };
    assert_eq!(
        build_stack_and_priority_hud(&empty_req, &[], &[]),
        Err(TabletopHudError::EmptySeatList)
    );

    let bad_prio = PriorityHudRequest {
        seat_ids: vec![PlayerId(1), PlayerId(2)],
        priority_player: PlayerId(9),
        ..empty_req.clone()
    };
    assert_eq!(
        build_stack_and_priority_hud(&bad_prio, &[], &[]),
        Err(TabletopHudError::UnknownPriorityPlayer { player_id: 9 })
    );

    let valid_req = PriorityHudRequest {
        seat_ids: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
        active_player: PlayerId(1),
        priority_player: PlayerId(2),
        hold_priority_players: BTreeSet::from([PlayerId(2)]),
        full_control: FullControlMode::PermanentCtrlShift,
        ..empty_req
    };
    let hud = build_stack_and_priority_hud(&valid_req, &[], &[]).expect("priority hud");
    assert_eq!(hud.priority_markers[0].badge_text, "ACTIVE");
    assert_eq!(hud.priority_markers[1].badge_text, "PRIORITY | HOLD");
    assert_eq!(hud.priority_markers[2].badge_text, "WAITING");
}

#[test]
fn contextual_hints_respect_guidance_mode_and_bridge_interactive_duel() {
    let session = InteractiveSession::new(PlayMode::Tutorial, DEFAULT_SESSION_SEED).expect("tut");
    let legal = session.legal_actions();

    let hand_held_req = PriorityHudRequest {
        active_step: StepOrPhase::PrecombatMain,
        active_player: PlayerId(1),
        priority_player: PlayerId(1),
        seat_ids: vec![PlayerId(1), PlayerId(2)],
        full_control: FullControlMode::Off,
        hold_priority_players: BTreeSet::new(),
        enabled_stops: vec![],
        auto_tap_preview_ids: vec![],
        hint_mode: HintGuidanceMode::NewPlayerHandHeld,
    };
    let minimal_req = PriorityHudRequest {
        hint_mode: HintGuidanceMode::ExperiencedMinimal,
        ..hand_held_req.clone()
    };

    let hh = build_stack_and_priority_hud(&hand_held_req, &[], &legal).expect("hand held");
    let min = build_stack_and_priority_hud(&minimal_req, &[], &legal).expect("minimal");
    assert!(hh.contextual_hints.len() >= legal.len());
    assert!(min.contextual_hints.is_empty());

    let bridged = build_hud_from_interactive_session(
        PlayMode::Tutorial,
        DEFAULT_SESSION_SEED,
        StepOrPhase::PrecombatMain,
        &[make_stack_entry(1, "shock", "Shock", 2)],
    )
    .expect("bridged hud");
    assert!(bridged.contextual_hints.len() > legal.len());
    assert_eq!(bridged.contextual_hints[0].priority_rank, 1);
    assert_eq!(bridged.contextual_hints[0].action_id, "hud.stack.respond");
}

#[test]
fn showcase_report_is_deterministic_and_passes_all_invariants() {
    let r1 = run_tabletop_hud_ux_showcase();
    let r2 = run_tabletop_hud_ux_showcase();

    assert_eq!(r1, r2);
    assert_eq!(r1.digest, r2.digest);
    assert_ne!(r1.digest, 0);
    assert_eq!(r1.token_count_tested, SHOWCASE_TOKEN_COUNT);
    assert_eq!(r1.grouping_stack_count, 1);
    assert_eq!(r1.grouping_sub_bucket_count, 4);
    assert!(r1.all_member_ids_preserved);
    assert_eq!(r1.autotap_life_cost, 0);
    assert!(r1.autotap_utility_preserved);
    assert!(r1.autotap_override_and_undo_verified);
    assert!(r1.stack_top_resolves_first);
    assert!(r1.priority_holder_marked);
    assert!(r1.contextual_hint_count > 0);
    assert!(r1.telemetry_hud_budget_ok);
    assert!(r1.all_passed);
}

#[test]
fn showcase_json_round_trips_cleanly() {
    let json = run_tabletop_hud_ux_showcase_json().expect("showcase json");
    let decoded: TabletopHudUxReport = serde_json::from_str(&json).expect("decode json");
    let direct = run_tabletop_hud_ux_showcase();
    assert_eq!(decoded, direct);
}

#[test]
fn autotapper_determinism_holds_across_identical_planners() {
    let build = || {
        AutoTapPlanner::new(vec![
            ManaSourceState::basic_land(ObjectId(1), "Plains", Color::White),
            ManaSourceState::basic_land(ObjectId(2), "Island", Color::Blue),
            ManaSourceState::pain_land(ObjectId(3), "Adarkar Wastes", Color::White, Color::Blue),
            ManaSourceState::dual_land(ObjectId(4), "Hallowed Fountain", Color::White, Color::Blue),
        ])
    };
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Colored(Color::Blue),
    ]);
    let p1 = build().preview_cost(&cost).expect("p1");
    let p2 = build().preview_cost(&cost).expect("p2");
    assert_eq!(p1, p2);
    assert_eq!(p1.digest, p2.digest);
}

#[test]
fn hud_labels_errors_and_showcase_json_are_ascii_only_and_deterministic() {
    let tokens: Vec<PermanentVisualSnapshot> = (1..=1_024u64)
        .map(|id| {
            let (tap, sick, counters) = match id % 4 {
                0 => (
                    TapState::Untapped,
                    SummoningSickness::Ready,
                    BTreeMap::new(),
                ),
                1 => (TapState::Tapped, SummoningSickness::Ready, BTreeMap::new()),
                2 => (TapState::Untapped, SummoningSickness::Sick, BTreeMap::new()),
                _ => (
                    TapState::Untapped,
                    SummoningSickness::Ready,
                    BTreeMap::from([("+1/+1".to_owned(), 2)]),
                ),
            };
            make_token(id, PlayerId(1), tap, sick, counters, true, CombatRole::Idle)
        })
        .collect();
    let g1 = group_board_permanents(&tokens).expect("group 1");
    let g2 = group_board_permanents(&tokens).expect("group 2");
    assert_eq!(g1, g2);
    assert_eq!(g1.digest, g2.digest);
    for stack in &g1.stacks {
        assert!(
            stack.display_name.is_ascii(),
            "non-ASCII: {}",
            stack.display_name
        );
        assert!(
            stack.total_badge.is_ascii(),
            "non-ASCII: {}",
            stack.total_badge
        );
        assert!(stack.stack_key.is_ascii(), "non-ASCII: {}", stack.stack_key);
        for bucket in &stack.sub_buckets {
            assert!(
                bucket.badge_label.is_ascii(),
                "non-ASCII: {}",
                bucket.badge_label
            );
            assert!(
                bucket.compact_state_tag.is_ascii(),
                "non-ASCII: {}",
                bucket.compact_state_tag
            );
        }
    }

    let entries = vec![
        make_stack_entry(105, "lightning_bolt", "Lightning Bolt", 2),
        make_stack_entry(104, "impact_tremors", "Impact Tremors", 1),
        make_stack_entry(103, "impact_tremors", "Impact Tremors", 1),
    ];
    let req = PriorityHudRequest {
        active_step: StepOrPhase::PrecombatMain,
        active_player: PlayerId(1),
        priority_player: PlayerId(2),
        seat_ids: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
        full_control: FullControlMode::PermanentCtrlShift,
        hold_priority_players: BTreeSet::from([PlayerId(2)]),
        enabled_stops: vec![(PlayerId(2), StepOrPhase::PrecombatMain)],
        auto_tap_preview_ids: vec![],
        hint_mode: HintGuidanceMode::NewPlayerHandHeld,
    };
    let h1 = build_stack_and_priority_hud(&req, &entries, &[]).expect("hud 1");
    let h2 = build_stack_and_priority_hud(&req, &entries, &[]).expect("hud 2");
    assert_eq!(h1, h2);
    assert_eq!(h1.digest, h2.digest);
    for marker in &h1.priority_markers {
        assert!(
            marker.badge_text.is_ascii(),
            "non-ASCII: {}",
            marker.badge_text
        );
    }
    for entry in &h1.visualizer_entries {
        assert!(entry.label.is_ascii(), "non-ASCII: {}", entry.label);
        assert!(
            entry.cumulative_summary.is_ascii(),
            "non-ASCII: {}",
            entry.cumulative_summary
        );
        assert!(
            entry.target_signature.is_ascii(),
            "non-ASCII: {}",
            entry.target_signature
        );
    }
    for hint in &h1.contextual_hints {
        assert!(hint.headline.is_ascii(), "non-ASCII: {}", hint.headline);
        assert!(
            hint.explanation.is_ascii(),
            "non-ASCII: {}",
            hint.explanation
        );
        assert!(
            hint.cr_rule_ref.is_ascii(),
            "non-ASCII: {}",
            hint.cr_rule_ref
        );
    }

    let errors = [
        TabletopHudError::DuplicatePermanentId { object_id: 1 },
        TabletopHudError::LosslessGroupingViolation {
            expected: 2,
            actual: 1,
        },
        TabletopHudError::InsufficientMana {
            required_desc: "{W}{U}".to_owned(),
            reason: "short".to_owned(),
        },
        TabletopHudError::UnknownManaSource { object_id: 7 },
        TabletopHudError::ManaSourceUnavailable {
            object_id: 8,
            reason: "tapped".to_owned(),
        },
        TabletopHudError::ManaSourceColorMismatch {
            object_id: 9,
            color_code: 'R',
        },
        TabletopHudError::UndoStackEmpty,
        TabletopHudError::EmptySeatList,
        TabletopHudError::UnknownPriorityPlayer { player_id: 3 },
        TabletopHudError::Telemetry("err".to_owned()),
        TabletopHudError::Interactive("err".to_owned()),
        TabletopHudError::Serialization("err".to_owned()),
    ];
    for err in errors {
        let msg = err.to_string();
        assert!(msg.is_ascii(), "non-ASCII error: {msg}");
    }

    let j1 = run_tabletop_hud_ux_showcase_json().expect("json 1");
    let j2 = run_tabletop_hud_ux_showcase_json().expect("json 2");
    assert!(j1.is_ascii(), "showcase JSON contains non-ASCII");
    assert_eq!(j1, j2);
}
