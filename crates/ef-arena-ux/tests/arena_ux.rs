//! Integration tests for the headless Arena UX brain.

use std::collections::BTreeMap;

use ef_arena_ux::{
    AutoTapError, CombatPreviewCreature, ControlMode, ManaSourceSpec, PauseDecision,
    PriorityStopConfig, RewindOffer, SourcePriority, StackStopPolicy, TooltipTone,
    auto_tap_for_cost, build_action_tooltip, preview_combat_outcome, preview_stack,
    should_pause_for_player,
};
use ef_mtg_rules::{
    AbilityId, ActionLegality, BeginningStep, CardDefId, Color, CommanderStatus, FormatRules,
    GameState, IllegalityReason, KeywordAbility, ManaCost, ManaSymbol, ObjectId, Phase, PlayerId,
    Stack, StackItem, StackItemKind, TapState,
};
use ef_mtg_tutorial::GuidanceLevel;

fn source(
    id: u64,
    produces: Vec<Color>,
    produces_colorless: bool,
    priority: SourcePriority,
    tapped: TapState,
) -> ManaSourceSpec {
    ManaSourceSpec {
        object_id: ObjectId(id),
        produces,
        produces_colorless,
        priority,
        tapped,
    }
}

fn creature(
    id: u64,
    power: i32,
    toughness: i32,
    keywords: Vec<KeywordAbility>,
    commander_status: CommanderStatus,
) -> CombatPreviewCreature {
    CombatPreviewCreature {
        object_id: ObjectId(id),
        power,
        toughness,
        marked_damage: 0,
        keywords,
        commander_status,
    }
}

#[test]
fn auto_tap_prefers_basic_before_dual_before_utility() {
    let sources = vec![
        source(
            1,
            vec![Color::Blue],
            true,
            SourcePriority::Utility,
            TapState::Untapped,
        ),
        source(
            2,
            vec![Color::Blue, Color::Red],
            false,
            SourcePriority::Dual,
            TapState::Untapped,
        ),
        source(
            3,
            vec![Color::Blue],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
        source(
            4,
            vec![Color::Red],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
    ];

    let one_blue = ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]);
    let plan = auto_tap_for_cost(&sources, &one_blue, &[]).expect("basic blue pays {U}");
    assert_eq!(plan.tapped_sources, vec![ObjectId(3)]);
    assert!(plan.leftover_pool.is_empty());

    let two_blue = ManaCost::new(vec![
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Colored(Color::Blue),
    ]);
    let plan2 = auto_tap_for_cost(&sources, &two_blue, &[]).expect("basic + dual pay {U}{U}");
    assert_eq!(plan2.tapped_sources, vec![ObjectId(3), ObjectId(2)]);

    let three_blue = ManaCost::new(vec![
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Colored(Color::Blue),
    ]);
    let plan3 = auto_tap_for_cost(&sources, &three_blue, &[]).expect("all three pay {U}{U}{U}");
    assert_eq!(
        plan3.tapped_sources,
        vec![ObjectId(3), ObjectId(2), ObjectId(1)]
    );
}

#[test]
fn auto_tap_respects_manual_locks_and_reports_shortfall() {
    let sources = vec![
        source(
            10,
            vec![Color::Green],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
        source(
            11,
            vec![Color::Green, Color::White],
            false,
            SourcePriority::Dual,
            TapState::Untapped,
        ),
        source(
            12,
            vec![Color::White],
            false,
            SourcePriority::Basic,
            TapState::Tapped,
        ),
    ];

    let one_green = ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]);
    let plan =
        auto_tap_for_cost(&sources, &one_green, &[ObjectId(10)]).expect("fallback to dual land");
    assert_eq!(plan.tapped_sources, vec![ObjectId(11)]);

    let two_green = ManaCost::new(vec![
        ManaSymbol::Colored(Color::Green),
        ManaSymbol::Colored(Color::Green),
    ]);
    let err = auto_tap_for_cost(&sources, &two_green, &[ObjectId(10)]).unwrap_err();
    let mut expected_missing = BTreeMap::new();
    expected_missing.insert(Color::Green, 1);
    assert_eq!(
        err,
        AutoTapError::InsufficientMana {
            missing_generic: 0,
            missing_colored: expected_missing,
        }
    );

    let all_locked = auto_tap_for_cost(&sources, &one_green, &[ObjectId(10), ObjectId(11)]);
    assert_eq!(all_locked, Err(AutoTapError::NoUnlockedSources));
}

#[test]
fn auto_tap_handles_colored_before_generic_and_colorless() {
    let sources = vec![
        source(1, vec![], true, SourcePriority::Utility, TapState::Untapped),
        source(
            2,
            vec![Color::Black],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
        source(
            3,
            vec![Color::Red],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
    ];

    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Black),
        ManaSymbol::Colorless,
    ]);
    let plan = auto_tap_for_cost(&sources, &cost, &[]).expect("cost is payable");
    assert_eq!(plan.tapped_sources.len(), 3);
    assert!(plan.tapped_sources.contains(&ObjectId(1)));
    assert!(plan.tapped_sources.contains(&ObjectId(2)));
    assert!(plan.tapped_sources.contains(&ObjectId(3)));
    assert!(plan.leftover_pool.is_empty());
}

#[test]
fn priority_stops_distinguish_smart_pass_full_control_stack_and_explicit_stops() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("new game");
    state.phase = Phase::PrecombatMain;

    let smart = PriorityStopConfig::default();
    assert_eq!(
        should_pause_for_player(&state, p1, 0, false, &smart),
        PauseDecision::AutoPass
    );

    let full = PriorityStopConfig {
        control_mode: ControlMode::FullControl,
        ..PriorityStopConfig::default()
    };
    assert!(matches!(
        should_pause_for_player(&state, p1, 0, false, &full),
        PauseDecision::Pause { .. }
    ));

    // Stack threat with PauseOnlyIfLegalResponse vs AlwaysPause.
    assert_eq!(
        should_pause_for_player(&state, p1, 0, true, &smart),
        PauseDecision::AutoPass
    );
    assert!(matches!(
        should_pause_for_player(&state, p1, 2, true, &smart),
        PauseDecision::Pause { .. }
    ));

    let always_stack = PriorityStopConfig {
        stack_stop_policy: StackStopPolicy::AlwaysPause,
        ..PriorityStopConfig::default()
    };
    assert!(matches!(
        should_pause_for_player(&state, p1, 0, true, &always_stack),
        PauseDecision::Pause { .. }
    ));

    // Explicit own-turn vs opponent-turn stops.
    let mut stops = PriorityStopConfig::default();
    let _ = stops
        .own_turn_stops
        .insert(Phase::Beginning(BeginningStep::Upkeep));
    let _ = stops.opponent_turn_stops.insert(Phase::PrecombatMain);
    state.phase = Phase::Beginning(BeginningStep::Upkeep);
    assert!(matches!(
        should_pause_for_player(&state, p1, 0, false, &stops),
        PauseDecision::Pause { .. }
    ));
    assert_eq!(
        should_pause_for_player(&state, p2, 0, false, &stops),
        PauseDecision::AutoPass
    );

    state.phase = Phase::PrecombatMain;
    assert_eq!(
        should_pause_for_player(&state, p1, 0, false, &stops),
        PauseDecision::AutoPass
    );
    assert!(matches!(
        should_pause_for_player(&state, p2, 0, false, &stops),
        PauseDecision::Pause { .. }
    ));
}

#[test]
fn preview_stack_orders_lifo_top_first() {
    let mut stack = Stack::new();
    stack.push(StackItem {
        id: ObjectId(100),
        kind: StackItemKind::Spell {
            object_id: ObjectId(100),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("hsr-trailblaze-strike"),
        },
    });
    stack.push(StackItem {
        id: ObjectId(101),
        kind: StackItemKind::ActivatedAbility {
            source: ObjectId(50),
            controller: PlayerId(2),
            ability_id: AbilityId(7),
        },
    });
    stack.push(StackItem {
        id: ObjectId(102),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(60),
            controller: PlayerId(1),
            ability_id: AbilityId(9),
        },
    });

    let entries = preview_stack(&stack);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].index, 2);
    assert_eq!(entries[0].resolves_order, 1);
    assert_eq!(entries[0].controller, PlayerId(1));
    assert!(entries[0].label.contains("Triggered ability"));

    assert_eq!(entries[1].index, 1);
    assert_eq!(entries[1].resolves_order, 2);
    assert_eq!(entries[1].controller, PlayerId(2));
    assert!(entries[1].label.contains("Activated ability"));

    assert_eq!(entries[2].index, 0);
    assert_eq!(entries[2].resolves_order, 3);
    assert_eq!(entries[2].controller, PlayerId(1));
    assert!(entries[2].label.contains("hsr-trailblaze-strike"));
}

#[test]
fn combat_preview_first_strike_deathtouch_trample_lifelink_and_commander() {
    // First-strike deathtouch trample lifelink commander vs 5/5 vanilla blocker.
    let attacker = creature(
        1,
        3,
        3,
        vec![
            KeywordAbility::FirstStrike,
            KeywordAbility::Deathtouch,
            KeywordAbility::Trample,
            KeywordAbility::Lifelink,
        ],
        CommanderStatus::Commander,
    );
    let blocker = creature(2, 5, 5, vec![], CommanderStatus::Standard);

    let summary = preview_combat_outcome(&attacker, &[blocker]);
    assert_eq!(summary.first_strike_kills, vec![ObjectId(2)]);
    assert_eq!(summary.creatures_dying, vec![ObjectId(2)]);
    assert_eq!(summary.attacker_damage_to_defending_player, 2);
    assert_eq!(summary.commander_damage_delta, 2);
    assert_eq!(summary.lifelink_gain, 3);

    // Without first strike or trample, both die in simultaneous regular combat.
    let plain_attacker = creature(10, 4, 4, vec![], CommanderStatus::Standard);
    let dt_blocker = creature(
        11,
        1,
        1,
        vec![KeywordAbility::Deathtouch],
        CommanderStatus::Standard,
    );
    let trade = preview_combat_outcome(&plain_attacker, &[dt_blocker]);
    assert!(trade.first_strike_kills.is_empty());
    assert_eq!(trade.creatures_dying, vec![ObjectId(10), ObjectId(11)]);
    assert_eq!(trade.attacker_damage_to_defending_player, 0);
    assert_eq!(trade.commander_damage_delta, 0);
}

#[test]
fn combat_preview_unblocked_commander_lifelink_and_first_strike_blocker() {
    let commander = creature(
        20,
        6,
        4,
        vec![KeywordAbility::Lifelink],
        CommanderStatus::Commander,
    );
    let unblocked = preview_combat_outcome(&commander, &[]);
    assert_eq!(unblocked.attacker_damage_to_defending_player, 6);
    assert_eq!(unblocked.commander_damage_delta, 6);
    assert_eq!(unblocked.lifelink_gain, 6);
    assert!(unblocked.creatures_dying.is_empty());

    // Blocker with first strike kills attacker before attacker deals damage.
    let attacker = creature(21, 5, 2, vec![], CommanderStatus::Standard);
    let fs_blocker = creature(
        22,
        2,
        2,
        vec![KeywordAbility::FirstStrike],
        CommanderStatus::Standard,
    );
    let fs_defense = preview_combat_outcome(&attacker, &[fs_blocker]);
    assert_eq!(fs_defense.first_strike_kills, vec![ObjectId(21)]);
    assert_eq!(fs_defense.creatures_dying, vec![ObjectId(21)]);
}

#[test]
fn tooltips_adapt_tone_verbosity_and_rewind_across_guidance_levels() {
    let legal = ActionLegality::Legal;
    let legal_hh = build_action_tooltip("Play Land", &legal, GuidanceLevel::HandHeld);
    let legal_ctx = build_action_tooltip("Play Land", &legal, GuidanceLevel::ContextualHints);
    let legal_coach = build_action_tooltip("Play Land", &legal, GuidanceLevel::CoachOnDemand);
    let legal_exp = build_action_tooltip("Play Land", &legal, GuidanceLevel::Experienced);

    assert_eq!(legal_hh.tone, TooltipTone::Encouraging);
    assert_eq!(legal_ctx.tone, TooltipTone::Neutral);
    assert_eq!(legal_coach.tone, TooltipTone::Neutral);
    assert_eq!(legal_exp.tone, TooltipTone::Neutral);
    assert!(legal_hh.body.len() > legal_ctx.body.len());
    assert!(legal_ctx.body.len() > legal_coach.body.len());
    assert!(legal_exp.body.is_empty());
    assert_eq!(legal_hh.offer_rewind, RewindOffer::Hide);

    let mut missing_colored = BTreeMap::new();
    missing_colored.insert(Color::Blue, 1);
    let reason = IllegalityReason::InsufficientMana {
        missing_generic: 1,
        missing_colored,
    };
    let illegal = ActionLegality::Illegal(reason.clone());

    let ill_hh = build_action_tooltip("Cast Spell", &illegal, GuidanceLevel::HandHeld);
    let ill_ctx = build_action_tooltip("Cast Spell", &illegal, GuidanceLevel::ContextualHints);
    let ill_coach = build_action_tooltip("Cast Spell", &illegal, GuidanceLevel::CoachOnDemand);
    let ill_exp = build_action_tooltip("Cast Spell", &illegal, GuidanceLevel::Experienced);

    for card in [&ill_hh, &ill_ctx, &ill_coach, &ill_exp] {
        assert_eq!(card.cr_citation, reason.cr_rule_ref());
        assert!(card.body.contains(&reason.plain_language_hint()));
    }
    assert_eq!(ill_hh.tone, TooltipTone::Encouraging);
    assert_eq!(ill_hh.offer_rewind, RewindOffer::Show);
    assert_eq!(ill_ctx.tone, TooltipTone::Warning);
    assert_eq!(ill_ctx.offer_rewind, RewindOffer::Show);
    assert_eq!(ill_coach.offer_rewind, RewindOffer::Hide);
    assert_eq!(ill_exp.offer_rewind, RewindOffer::Hide);
    assert!(ill_hh.body.len() > ill_exp.body.len());
    assert_eq!(ill_hh.highlight_kind.as_deref(), Some("mana_pool"));
    assert_eq!(ill_exp.highlight_kind, None);
}

#[test]
fn serde_json_roundtrip_is_deterministic() {
    let mut stops = PriorityStopConfig::default();
    let _ = stops.own_turn_stops.insert(Phase::PrecombatMain);
    let _ = stops.opponent_turn_stops.insert(Phase::PostcombatMain);
    let stop_json_1 = serde_json::to_string(&stops).expect("serialize stops");
    let decoded_stops: PriorityStopConfig =
        serde_json::from_str(&stop_json_1).expect("deserialize stops");
    let stop_json_2 = serde_json::to_string(&decoded_stops).expect("reserialize stops");
    assert_eq!(stop_json_1, stop_json_2);
    assert_eq!(stops, decoded_stops);

    let card = build_action_tooltip(
        "Declare Blockers",
        &ActionLegality::Illegal(IllegalityReason::MenaceRequiresTwoBlockers),
        GuidanceLevel::HandHeld,
    );
    let card_json_1 = serde_json::to_string(&card).expect("serialize card");
    let decoded_card: ef_arena_ux::UiTooltipCard =
        serde_json::from_str(&card_json_1).expect("deserialize card");
    let card_json_2 = serde_json::to_string(&decoded_card).expect("reserialize card");
    assert_eq!(card_json_1, card_json_2);
    assert_eq!(card, decoded_card);

    let summary = preview_combat_outcome(
        &creature(
            1,
            4,
            4,
            vec![KeywordAbility::Trample, KeywordAbility::Lifelink],
            CommanderStatus::Commander,
        ),
        &[creature(2, 2, 2, vec![], CommanderStatus::Standard)],
    );
    let sum_json = serde_json::to_string(&summary).expect("serialize summary");
    let decoded_sum: ef_arena_ux::CombatPreviewSummary =
        serde_json::from_str(&sum_json).expect("deserialize summary");
    assert_eq!(summary, decoded_sum);
}
