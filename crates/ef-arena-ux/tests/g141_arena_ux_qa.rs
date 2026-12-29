//! QA tests covering `ef-arena-ux` auto-tapper priority and locking,
//! combat preview keyword interactions, London Mulligan / Bo3 rollback,
//! and adaptive illegal tooltip generation with stack stop policies.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_arena_ux::{
    AutoTapError, Bo3DecklistPool, CombatPreviewCreature, ControlMode, ManaSourceSpec,
    MulliganSideboardError, PauseDecision, PriorityStopConfig, RewindOffer, SourcePriority,
    StackStopPolicy, TooltipTone, apply_london_mulligan_partition, auto_tap_for_cost,
    build_action_tooltip, compute_london_mulligan_pure, preview_combat_outcome,
    should_pause_for_player,
};
use ef_mtg_rules::{
    ActionLegality, Color, CommanderStatus, FormatRules, GameState, IllegalityReason,
    KeywordAbility, ManaCost, ManaSymbol, ObjectId, PlayerId, TapState,
};
use ef_mtg_tutorial::GuidanceLevel;

fn mana_source(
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
fn auto_tap_respects_manual_locks_priority_tiers_hybrid_and_empty_cost() {
    // Empty cost returns an empty plan even with zero mana sources.
    let empty_cost = ManaCost {
        symbols: Vec::new(),
    };
    let empty_plan = auto_tap_for_cost(&[], &empty_cost, &[]).expect("empty cost");
    assert!(empty_plan.tapped_sources.is_empty());

    // All sources locked or tapped fails closed with NoUnlockedSources.
    let sources = vec![
        mana_source(
            1,
            vec![Color::Blue],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
        mana_source(
            2,
            vec![Color::Red],
            false,
            SourcePriority::Basic,
            TapState::Tapped,
        ),
    ];
    let one_blue = ManaCost {
        symbols: vec![ManaSymbol::Colored(Color::Blue)],
    };
    assert_eq!(
        auto_tap_for_cost(&sources, &one_blue, &[ObjectId(1)]),
        Err(AutoTapError::NoUnlockedSources)
    );

    // Priority order selects Basic before Dual before Utility, never tapping locked sources.
    let pool = vec![
        mana_source(
            10,
            vec![Color::Blue, Color::Red],
            false,
            SourcePriority::Utility,
            TapState::Untapped,
        ),
        mana_source(
            11,
            vec![Color::Blue, Color::Red],
            false,
            SourcePriority::Dual,
            TapState::Untapped,
        ),
        mana_source(
            12,
            vec![Color::Blue],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
        mana_source(
            13,
            vec![Color::White],
            false,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
        mana_source(
            14,
            Vec::new(),
            true,
            SourcePriority::Basic,
            TapState::Untapped,
        ),
    ];
    let complex_cost = ManaCost {
        symbols: vec![
            ManaSymbol::Phyrexian(Color::Blue),
            ManaSymbol::Hybrid(Color::Red, Color::Green),
            ManaSymbol::Colorless,
            ManaSymbol::Generic(1),
        ],
    };
    let plan = auto_tap_for_cost(&pool, &complex_cost, &[ObjectId(10)]).expect("complex tap");
    assert_eq!(
        plan.tapped_sources,
        vec![ObjectId(12), ObjectId(14), ObjectId(11), ObjectId(13)]
    );
    assert!(!plan.tapped_sources.contains(&ObjectId(10)));

    // Missing colored pip reports exact deficit.
    let double_green = ManaCost {
        symbols: vec![
            ManaSymbol::Colored(Color::Green),
            ManaSymbol::Colored(Color::Green),
        ],
    };
    match auto_tap_for_cost(&pool, &double_green, &[]) {
        Err(AutoTapError::InsufficientMana {
            missing_generic,
            missing_colored,
        }) => {
            assert_eq!(missing_generic, 0);
            assert_eq!(missing_colored.get(&Color::Green), Some(&2));
        }
        other => panic!("expected InsufficientMana, got {other:?}"),
    }
}

#[test]
fn combat_preview_models_keywords_commander_damage_and_degenerate_stats() {
    // Unblocked commander with Lifelink deals exact player + commander damage and gains life.
    let cmdr = creature(
        1,
        5,
        4,
        vec![KeywordAbility::Lifelink],
        CommanderStatus::Commander,
    );
    let unblocked = preview_combat_outcome(&cmdr, &[]);
    assert_eq!(unblocked.attacker_damage_to_defending_player, 5);
    assert_eq!(unblocked.commander_damage_delta, 5);
    assert_eq!(unblocked.lifelink_gain, 5);
    assert!(unblocked.creatures_dying.is_empty());

    // FirstStrike + Deathtouch kills two blockers before regular damage hits back.
    let fs_dt = creature(
        2,
        2,
        1,
        vec![KeywordAbility::FirstStrike, KeywordAbility::Deathtouch],
        CommanderStatus::Standard,
    );
    let blockers = vec![
        creature(3, 5, 5, Vec::new(), CommanderStatus::Standard),
        creature(4, 5, 5, Vec::new(), CommanderStatus::Standard),
    ];
    let fs_summary = preview_combat_outcome(&fs_dt, &blockers);
    assert_eq!(
        fs_summary.first_strike_kills,
        vec![ObjectId(3), ObjectId(4)]
    );
    assert_eq!(fs_summary.creatures_dying, vec![ObjectId(3), ObjectId(4)]);
    assert_eq!(fs_summary.attacker_damage_to_defending_player, 0);

    // Deathtouch + Trample + Lifelink assigns 1 to each blocker and tramples rest.
    let dt_trample = creature(
        5,
        6,
        6,
        vec![
            KeywordAbility::Deathtouch,
            KeywordAbility::Trample,
            KeywordAbility::Lifelink,
        ],
        CommanderStatus::Commander,
    );
    let trample_summary = preview_combat_outcome(&dt_trample, &blockers);
    assert_eq!(trample_summary.attacker_damage_to_defending_player, 4);
    assert_eq!(trample_summary.commander_damage_delta, 4);
    assert_eq!(trample_summary.lifelink_gain, 6);
    // Two 5/5 blockers deal 10 damage simultaneously, so attacker (5) also dies.
    assert_eq!(
        trample_summary.creatures_dying,
        vec![ObjectId(5), ObjectId(3), ObjectId(4)]
    );

    // Negative power and zero toughness stay safe (no panic, zero damage).
    let weak = creature(
        6,
        -3,
        0,
        vec![KeywordAbility::Trample],
        CommanderStatus::Standard,
    );
    let weak_summary = preview_combat_outcome(&weak, &blockers);
    assert_eq!(weak_summary.attacker_damage_to_defending_player, 0);
    assert!(weak_summary.creatures_dying.contains(&ObjectId(6)));
}

#[test]
fn london_mulligan_short_deck_duplicates_and_bo3_atomic_rollback() {
    // Short deck with 4 cards caps drawn hand and required bottoms at 4.
    let short_ok = compute_london_mulligan_pure(4, 5, 4);
    assert!(short_ok.valid);
    assert_eq!(short_ok.drawn_hand, 4);
    assert_eq!(short_ok.kept_hand, 0);
    assert_eq!(short_ok.remaining_library, 4);

    // Duplicate IDs across library/hand and within bottom_ids fail closed.
    assert_eq!(
        apply_london_mulligan_partition(&[1, 2, 3], &[3, 4, 5], &[4], 1),
        Err(MulliganSideboardError::DuplicateCardId { card_id: 3 })
    );
    assert_eq!(
        apply_london_mulligan_partition(&[10, 11], &[1, 2, 3], &[1, 1], 2),
        Err(MulliganSideboardError::DuplicateCardId { card_id: 1 })
    );

    // Bo3 swap rejects missing card without mutating maindeck or sideboard.
    let mut pool = Bo3DecklistPool {
        maindeck_cards: (0..60).collect(),
        sideboard_cards: (60..75).collect(),
    };
    let snapshot = pool.clone();
    assert_eq!(
        pool.swap_cards(&[1], &[999]),
        Err(MulliganSideboardError::MissingSwapCard { card_id: 999 })
    );
    assert_eq!(pool, snapshot);

    // Removing cards below 60 maindeck or pushing sideboard above 15 fails closed.
    assert!(matches!(
        pool.swap_cards(&[1, 2], &[60]),
        Err(MulliganSideboardError::InvalidBo3Swap { main: 60, side: 15 })
    ));
    assert_eq!(pool, snapshot);
}

#[test]
fn stack_stop_policy_and_illegal_tooltips_honor_guidance_tiers() {
    let state = GameState::new_game(FormatRules::Standard, vec![PlayerId(0), PlayerId(1)])
        .expect("new game");
    let always = PriorityStopConfig {
        control_mode: ControlMode::SmartPass,
        stack_stop_policy: StackStopPolicy::AlwaysPause,
        ..PriorityStopConfig::default()
    };
    assert!(matches!(
        should_pause_for_player(&state, PlayerId(0), 0, true, &always),
        PauseDecision::Pause { .. }
    ));

    let only_legal = PriorityStopConfig {
        control_mode: ControlMode::SmartPass,
        stack_stop_policy: StackStopPolicy::PauseOnlyIfLegalResponse,
        ..PriorityStopConfig::default()
    };
    assert_eq!(
        should_pause_for_player(&state, PlayerId(0), 0, true, &only_legal),
        PauseDecision::AutoPass
    );
    assert!(matches!(
        should_pause_for_player(&state, PlayerId(0), 2, true, &only_legal),
        PauseDecision::Pause { .. }
    ));

    let cases = [
        (
            IllegalityReason::InsufficientMana {
                missing_generic: 0,
                missing_colored: BTreeMap::from([(Color::Red, 1)]),
            },
            "mana_pool",
        ),
        (IllegalityReason::NotYourPriority, "phase_badge"),
        (IllegalityReason::EmptyStack, "stack_rail"),
        (IllegalityReason::SummoningSickness, "permanent"),
    ];
    for (reason, expected_highlight) in cases {
        let legality = ActionLegality::Illegal(reason);
        for guidance in [
            GuidanceLevel::HandHeld,
            GuidanceLevel::ContextualHints,
            GuidanceLevel::CoachOnDemand,
            GuidanceLevel::Experienced,
        ] {
            let tip = build_action_tooltip("Cast Bolt", &legality, guidance);
            assert!(tip.headline.is_ascii());
            assert!(tip.body.is_ascii());
            assert!(!tip.cr_citation.is_empty());
            let expected_rewind = if guidance.allows_safe_rewind_by_default() {
                RewindOffer::Show
            } else {
                RewindOffer::Hide
            };
            assert_eq!(tip.offer_rewind, expected_rewind);
            if guidance == GuidanceLevel::HandHeld {
                assert_eq!(tip.tone, TooltipTone::Encouraging);
                assert_eq!(tip.highlight_kind.as_deref(), Some(expected_highlight));
            } else {
                assert_eq!(tip.tone, TooltipTone::Warning);
            }
        }
    }
}
