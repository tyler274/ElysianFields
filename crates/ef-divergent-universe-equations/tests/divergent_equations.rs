use std::collections::{BTreeMap, BTreeSet};

use ef_divergent_universe_equations::{
    AscensionLevel, Blessing, BlessingEnhancement, BlessingId, BlessingRarity, BossPhaseMode,
    ChoiceCost, Curio, CurioBreakPenalty, CurioId, CurioPolarity, CurioState, CurioUseOutcome,
    DEFAULT_STARTING_FRAGMENTS, DivergentEquation, DivergentError, DivergentRunState,
    EquationActivation, EquationBonus, EquationTier, MAX_ASCENSION, OccurrenceChoice,
    OccurrenceEvent, OccurrenceId, OccurrenceOutcome, OutcomeTableEntry, PathId, ReplayCommand,
    ResonanceStage, RunStatus, SHOWCASE_SEED, SplitMix64, SpoilerTier, aggregate_curio_modifiers,
    compute_path_counts, evaluate_equation, evaluate_path_resonances,
    run_divergent_universe_showcase, run_divergent_universe_showcase_json, select_weighted_outcome,
    starter_blessing_catalog, starter_curio_catalog, starter_equation_catalog,
    starter_occurrence_catalog, trigger_curio_use,
};
use ef_roguelike_core::{
    CurioKind as CoreCurioKind, EquationStatus as CoreEquationStatus, HsrPath,
};

#[test]
fn twelve_paths_are_unique_and_early_book_spoiler_safe() {
    assert_eq!(PathId::ALL.len(), 12);
    assert_eq!(PathId::COUNT, 12);

    let slugs: BTreeSet<&str> = PathId::ALL.into_iter().map(PathId::slug).collect();
    assert_eq!(slugs.len(), 12);

    let expected_early: BTreeSet<&str> = [
        "Preservation",
        "Remembrance",
        "Nihility",
        "Abundance",
        "Hunt",
        "Destruction",
        "Elation",
        "Propagation",
        "Erudition",
        "Harmony",
        "Trailblaze",
        "Voracity",
    ]
    .into_iter()
    .collect();

    for path in PathId::ALL {
        assert!(path.is_safe_for(SpoilerTier::EarlyBook));
        let early_label = path.display_name(SpoilerTier::EarlyBook);
        assert!(expected_early.contains(early_label));
        assert!(!early_label.contains("Finality"));
        assert!(!path.resonance_signature().is_empty());
    }

    assert_eq!(
        PathId::Voracity.display_name(SpoilerTier::EarlyBook),
        "Voracity"
    );
    assert_eq!(
        PathId::Voracity.display_name(SpoilerTier::Full),
        "Voracity / Finality"
    );
}

#[test]
fn core_roguelike_path_interop_round_trips_all_ten_core_paths() {
    for core_path in HsrPath::ALL {
        let path_id = PathId::from_core_hsr_path(core_path);
        assert_eq!(path_id.to_core_hsr_path(), Some(core_path));
        assert!(path_id.core_roguelike_path_name().is_some());
    }
    assert_eq!(PathId::Trailblaze.to_core_hsr_path(), None);
    assert_eq!(PathId::Voracity.to_core_hsr_path(), None);
}

#[test]
fn starter_equation_catalog_covers_all_twelve_paths_and_three_tiers() {
    let catalog = starter_equation_catalog();
    assert_eq!(catalog.len(), 12);

    let mut covered_paths = BTreeSet::new();
    let mut covered_tiers = BTreeSet::new();
    for eq in &catalog {
        covered_paths.insert(eq.primary_path);
        covered_paths.insert(eq.secondary_path);
        covered_tiers.insert(eq.tier);
    }

    assert_eq!(covered_paths.len(), 12);
    assert!(covered_tiers.contains(&EquationTier::Tier1));
    assert!(covered_tiers.contains(&EquationTier::Tier2));
    assert!(covered_tiers.contains(&EquationTier::Tier3));
    assert_eq!(EquationTier::Tier1.default_thresholds(), (2, 1));
    assert_eq!(EquationTier::Tier2.default_thresholds(), (4, 2));
    assert_eq!(EquationTier::Tier3.default_thresholds(), (6, 3));
}

#[test]
fn tier1_equation_transitions_dormant_active_expanded_and_deactivates() {
    let eq = DivergentEquation::from_tier(
        "test-t1",
        "Test Tier 1",
        EquationTier::Tier1,
        PathId::Preservation,
        PathId::Abundance,
        EquationBonus::new(800, 1_400),
        "2/1 threshold test",
    );

    let mut counts = BTreeMap::new();
    counts.insert(PathId::Preservation, 1);
    counts.insert(PathId::Abundance, 1);
    assert_eq!(
        evaluate_equation(&eq, &counts),
        EquationActivation::Dormant {
            primary_have: 1,
            primary_need: 2,
            secondary_have: 1,
            secondary_need: 1,
        }
    );

    counts.insert(PathId::Preservation, 2);
    assert_eq!(
        evaluate_equation(&eq, &counts),
        EquationActivation::Active { bonus_bps: 800 }
    );
    assert_eq!(
        evaluate_equation(&eq, &counts).to_core_status(),
        CoreEquationStatus::Active
    );

    counts.insert(PathId::Preservation, 3);
    counts.insert(PathId::Abundance, 2);
    assert_eq!(
        evaluate_equation(&eq, &counts),
        EquationActivation::Expanded {
            bonus_bps: 1_400,
            extra_stacks: 0,
        }
    );

    counts.insert(PathId::Preservation, 5);
    counts.insert(PathId::Abundance, 3);
    assert_eq!(
        evaluate_equation(&eq, &counts),
        EquationActivation::Expanded {
            bonus_bps: 1_400,
            extra_stacks: 1,
        }
    );

    counts.insert(PathId::Abundance, 0);
    assert!(!evaluate_equation(&eq, &counts).is_active());
}

#[test]
fn tier2_and_tier3_equation_thresholds_enforce_4_2_and_6_3() {
    let t2 = DivergentEquation::from_tier(
        "test-t2",
        "Test Tier 2",
        EquationTier::Tier2,
        PathId::Hunt,
        PathId::Destruction,
        EquationBonus::new(1_400, 2_200),
        "4/2 threshold",
    );
    let t3 = DivergentEquation::from_tier(
        "test-t3",
        "Test Tier 3",
        EquationTier::Tier3,
        PathId::Nihility,
        PathId::Voracity,
        EquationBonus::new(2_400, 3_600),
        "6/3 threshold",
    );

    let mut counts = BTreeMap::new();
    counts.insert(PathId::Hunt, 3);
    counts.insert(PathId::Destruction, 2);
    assert!(!evaluate_equation(&t2, &counts).is_active());

    counts.insert(PathId::Hunt, 4);
    assert!(matches!(
        evaluate_equation(&t2, &counts),
        EquationActivation::Active { bonus_bps: 1_400 }
    ));

    counts.insert(PathId::Nihility, 6);
    counts.insert(PathId::Voracity, 2);
    assert!(!evaluate_equation(&t3, &counts).is_active());

    counts.insert(PathId::Voracity, 3);
    assert!(matches!(
        evaluate_equation(&t3, &counts),
        EquationActivation::Active { bonus_bps: 2_400 }
    ));

    counts.insert(PathId::Nihility, 7);
    counts.insert(PathId::Voracity, 4);
    assert!(matches!(
        evaluate_equation(&t3, &counts),
        EquationActivation::Expanded {
            bonus_bps: 3_600,
            extra_stacks: 0
        }
    ));
}

#[test]
fn same_path_equation_sums_combined_thresholds() {
    let eq = DivergentEquation::from_tier(
        "test-same",
        "Mono Path Axiom",
        EquationTier::Tier1,
        PathId::Elation,
        PathId::Elation,
        EquationBonus::new(900, 1_500),
        "Needs 3 total Elation, 5 to expand",
    );

    let mut counts = BTreeMap::new();
    counts.insert(PathId::Elation, 2);
    assert!(!evaluate_equation(&eq, &counts).is_active());

    counts.insert(PathId::Elation, 3);
    assert!(matches!(
        evaluate_equation(&eq, &counts),
        EquationActivation::Active { bonus_bps: 900 }
    ));

    counts.insert(PathId::Elation, 5);
    assert!(matches!(
        evaluate_equation(&eq, &counts),
        EquationActivation::Expanded {
            bonus_bps: 1_500,
            extra_stacks: 0
        }
    ));
}

#[test]
fn blessing_enhancement_and_removal_drive_live_equation_state() {
    let eq = DivergentEquation::from_tier(
        "eq-live",
        "Live Rampart",
        EquationTier::Tier1,
        PathId::Preservation,
        PathId::Abundance,
        EquationBonus::new(800, 1_400),
        "Live enhancement check",
    );
    let mut state =
        DivergentRunState::new(7, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![eq]);

    let b1 = Blessing::new(
        "p1",
        "Shield 1",
        PathId::Preservation,
        BlessingRarity::OneStar,
        "s",
    );
    let b2 = Blessing::new(
        "a1",
        "Heal 1",
        PathId::Abundance,
        BlessingRarity::OneStar,
        "h",
    );
    state.acquire_blessing(b1).expect("acquire p1");
    state.acquire_blessing(b2).expect("acquire a1");

    assert!(!state.equation_evaluations()[0].activation.is_active());

    state
        .enhance_blessing(&BlessingId::new("p1"))
        .expect("enhance p1");
    assert_eq!(
        state.blessings[0].enhancement,
        BlessingEnhancement::Enhanced
    );
    assert!(matches!(
        state.equation_evaluations()[0].activation,
        EquationActivation::Active { bonus_bps: 800 }
    ));

    state
        .remove_blessing(&BlessingId::new("p1"))
        .expect("remove p1");
    assert!(!state.equation_evaluations()[0].activation.is_active());
}

#[test]
fn path_resonance_stages_progress_at_3_6_9_weights() {
    let mut counts = BTreeMap::new();
    counts.insert(PathId::Hunt, 2);
    counts.insert(PathId::Harmony, 3);
    counts.insert(PathId::Erudition, 6);
    counts.insert(PathId::Trailblaze, 9);

    let statuses = evaluate_path_resonances(&counts, SpoilerTier::EarlyBook);
    assert_eq!(statuses.len(), 12);

    let stage_of = |target: PathId| {
        statuses
            .iter()
            .find(|status| status.path == target)
            .expect("path must exist")
            .stage
    };

    assert_eq!(stage_of(PathId::Hunt), ResonanceStage::Unawakened);
    assert_eq!(stage_of(PathId::Harmony), ResonanceStage::Awakened);
    assert_eq!(stage_of(PathId::Erudition), ResonanceStage::Formed);
    assert_eq!(stage_of(PathId::Trailblaze), ResonanceStage::Overdrive);
}

#[test]
fn curio_aggregate_combines_standard_weighted_fragile_and_negative_and_ignores_broken() {
    let standard = Curio::new(
        "c-std",
        "Standard",
        CurioPolarity::Standard {
            damage_bonus_bps: 500,
            fragment_bonus_bps: 300,
            max_hp_delta: 10,
        },
        "std",
    );
    let weighted = Curio::new(
        "c-wt",
        "Weighted",
        CurioPolarity::Weighted {
            target_path: PathId::Trailblaze,
            offer_weight_bps: 2_000,
            path_count_bonus: 2,
        },
        "wt",
    );
    let mut fragile = Curio::new(
        "c-frag",
        "Fragile",
        CurioPolarity::Fragile {
            remaining_uses: 2,
            damage_bonus_bps: 1_500,
            break_chance_bps: 0,
            break_penalty: CurioBreakPenalty::None,
        },
        "frag",
    );
    let negative = Curio::new(
        "c-neg",
        "Negative",
        CurioPolarity::Negative {
            damage_penalty_bps: -400,
            enemy_hp_bonus_bps: 600,
            max_hp_delta: -5,
        },
        "neg",
    );

    assert_eq!(weighted.to_core_curio().kind, CoreCurioKind::Standard);
    assert_eq!(negative.to_core_curio().kind, CoreCurioKind::Negative);

    let intact_agg = aggregate_curio_modifiers(&[
        standard.clone(),
        weighted.clone(),
        fragile.clone(),
        negative.clone(),
    ]);
    assert_eq!(intact_agg.damage_bonus_bps, 1_600);
    assert_eq!(intact_agg.fragment_bonus_bps, 300);
    assert_eq!(intact_agg.enemy_hp_bonus_bps, 600);
    assert_eq!(intact_agg.max_hp_delta, 5);
    assert_eq!(
        intact_agg.path_count_bonuses.get(&PathId::Trailblaze),
        Some(&2)
    );
    assert_eq!(intact_agg.intact_count, 4);
    assert_eq!(intact_agg.broken_count, 0);

    fragile.state = CurioState::Broken { broken_on_floor: 2 };
    let broken_agg = aggregate_curio_modifiers(&[standard, weighted, fragile, negative]);
    assert_eq!(broken_agg.damage_bonus_bps, 100);
    assert_eq!(broken_agg.intact_count, 3);
    assert_eq!(broken_agg.broken_count, 1);
}

#[test]
fn weighted_curio_contributes_virtual_path_weight_toward_equations() {
    let curio = Curio::new(
        "c-rem",
        "Memory Prism",
        CurioPolarity::Weighted {
            target_path: PathId::Remembrance,
            offer_weight_bps: 2_000,
            path_count_bonus: 1,
        },
        "plus one",
    );
    let blessings = vec![
        Blessing::new(
            "b1",
            "Mem 1",
            PathId::Remembrance,
            BlessingRarity::OneStar,
            "m",
        ),
        Blessing::new(
            "b2",
            "Nih 1",
            PathId::Nihility,
            BlessingRarity::OneStar,
            "n",
        ),
    ];
    let eq = DivergentEquation::from_tier(
        "eq-frost",
        "Frost Archive",
        EquationTier::Tier1,
        PathId::Remembrance,
        PathId::Nihility,
        EquationBonus::new(850, 1_500),
        "2/1",
    );

    let agg = aggregate_curio_modifiers(&[curio]);
    let counts = compute_path_counts(&blessings, &agg.path_count_bonuses);
    assert_eq!(counts.get(&PathId::Remembrance), Some(&2));
    assert!(evaluate_equation(&eq, &counts).is_active());
}

#[test]
fn fragile_curio_breaks_on_depletion_and_applies_penalties() {
    let mut rng = SplitMix64::new(42);
    let mut curio = Curio::new(
        "c-dep",
        "Glass Charm",
        CurioPolarity::Fragile {
            remaining_uses: 2,
            damage_bonus_bps: 1_200,
            break_chance_bps: 0,
            break_penalty: CurioBreakPenalty::LoseFragments(25),
        },
        "breaks on second use",
    );

    assert_eq!(
        trigger_curio_use(&mut curio, 1, 0, &mut rng),
        CurioUseOutcome::Survived {
            remaining_uses: Some(1)
        }
    );
    assert_eq!(
        trigger_curio_use(&mut curio, 2, 0, &mut rng),
        CurioUseOutcome::Broken {
            floor: 2,
            penalty: CurioBreakPenalty::LoseFragments(25),
        }
    );
    assert_eq!(
        trigger_curio_use(&mut curio, 3, 0, &mut rng),
        CurioUseOutcome::AlreadyBroken
    );

    let mut state =
        DivergentRunState::new(99, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![]);
    let frag_hp = Curio::new(
        "c-hp-frag",
        "Brittle Crown",
        CurioPolarity::Fragile {
            remaining_uses: 1,
            damage_bonus_bps: 2_000,
            break_chance_bps: 10_000,
            break_penalty: CurioBreakPenalty::LoseHp(35),
        },
        "loses hp on break",
    );
    state.acquire_curio(frag_hp).expect("acquire fragile");
    let before_hp = state.hp;
    let outcome = state
        .trigger_curio(&CurioId::new("c-hp-frag"))
        .expect("trigger");
    assert!(matches!(outcome, CurioUseOutcome::Broken { .. }));
    assert_eq!(state.hp, before_hp - 35);
}

#[test]
fn fragile_curio_negative_curio_penalty_injects_curse() {
    let mut state =
        DivergentRunState::new(55, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![]);
    let curio = Curio::new(
        "c-curse-box",
        "Sealed Curse Box",
        CurioPolarity::Fragile {
            remaining_uses: 1,
            damage_bonus_bps: 1_800,
            break_chance_bps: 10_000,
            break_penalty: CurioBreakPenalty::ApplyNegativeCurio(CurioId::new(
                "curio-cuckoo-clock",
            )),
        },
        "injects cuckoo clock when broken",
    );
    state.acquire_curio(curio).expect("acquire box");
    let _ = state
        .trigger_curio(&CurioId::new("c-curse-box"))
        .expect("trigger");
    assert!(
        state
            .curios
            .iter()
            .any(|entry| entry.id.as_str() == "curio-cuckoo-clock" && entry.is_negative())
    );
}

#[test]
fn occurrence_weighted_sampling_is_deterministic_and_handles_zero_weights() {
    let entries = vec![
        OutcomeTableEntry {
            weight: 0,
            outcome: OccurrenceOutcome::Nothing,
        },
        OutcomeTableEntry {
            weight: 50,
            outcome: OccurrenceOutcome::GrantFragments(10),
        },
        OutcomeTableEntry {
            weight: 50,
            outcome: OccurrenceOutcome::GrantFragments(99),
        },
    ];

    let mut rng_a = SplitMix64::new(0xABCD_1234);
    let mut rng_b = SplitMix64::new(0xABCD_1234);
    for _ in 0..20 {
        let pick_a = select_weighted_outcome(&entries, &mut rng_a);
        let pick_b = select_weighted_outcome(&entries, &mut rng_b);
        assert_eq!(pick_a, pick_b);
        assert_ne!(pick_a.map(|(idx, _)| idx), Some(0));
    }

    let zero_only = vec![OutcomeTableEntry {
        weight: 0,
        outcome: OccurrenceOutcome::Nothing,
    }];
    assert_eq!(select_weighted_outcome(&zero_only, &mut rng_a), None);
}

#[test]
fn occurrence_branching_varies_across_seeds_and_chains_follow_up() {
    let catalog = starter_occurrence_catalog();
    let mut seen_outcomes = BTreeSet::new();

    for seed in 1u64..=32 {
        let mut state =
            DivergentRunState::new(seed, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![]);
        let applied = state
            .resolve_occurrence_choice(&catalog, &OccurrenceId::new("occ-mirror-bazaar"), 0)
            .expect("resolve mirror bazaar");
        assert!(applied.is_some());
        assert_eq!(
            state.pending_occurrence,
            Some(OccurrenceId::new("occ-backroom-ledger"))
        );
        let tag = format!("{applied:?}");
        seen_outcomes.insert(tag);
    }

    assert!(
        seen_outcomes.len() >= 2,
        "expected multiple seeded branches"
    );
}

#[test]
fn occurrence_resolves_errors_for_invalid_choice_and_insufficient_resources() {
    let catalog = vec![OccurrenceEvent {
        id: OccurrenceId::new("occ-costly"),
        title: "Costly Toll".to_owned(),
        spoiler_tier: SpoilerTier::EarlyBook,
        prompt: "Steep price".to_owned(),
        choices: vec![
            OccurrenceChoice {
                label: "Pay 500 fragments".to_owned(),
                cost: ChoiceCost::Fragments(500),
                outcomes: vec![OutcomeTableEntry {
                    weight: 100,
                    outcome: OccurrenceOutcome::Nothing,
                }],
            },
            OccurrenceChoice {
                label: "Pay 500 HP".to_owned(),
                cost: ChoiceCost::Hp(500),
                outcomes: vec![OutcomeTableEntry {
                    weight: 100,
                    outcome: OccurrenceOutcome::Nothing,
                }],
            },
        ],
    }];

    let mut state = DivergentRunState::new(1, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![]);
    assert!(matches!(
        state.resolve_occurrence_choice(&catalog, &OccurrenceId::new("occ-missing"), 0),
        Err(DivergentError::UnknownOccurrence(_))
    ));
    assert!(matches!(
        state.resolve_occurrence_choice(&catalog, &OccurrenceId::new("occ-costly"), 9),
        Err(DivergentError::InvalidChoiceIndex { .. })
    ));
    assert!(matches!(
        state.resolve_occurrence_choice(&catalog, &OccurrenceId::new("occ-costly"), 0),
        Err(DivergentError::InsufficientFragments { .. })
    ));
    assert!(matches!(
        state.resolve_occurrence_choice(&catalog, &OccurrenceId::new("occ-costly"), 1),
        Err(DivergentError::InsufficientHp { .. })
    ));
}

#[test]
fn occurrence_spoiler_guard_blocks_future_tier_events() {
    let catalog = vec![OccurrenceEvent {
        id: OccurrenceId::new("occ-late"),
        title: "Late Horizon".to_owned(),
        spoiler_tier: SpoilerTier::Full,
        prompt: "Restricted".to_owned(),
        choices: vec![OccurrenceChoice {
            label: "Observe".to_owned(),
            cost: ChoiceCost::Free,
            outcomes: vec![OutcomeTableEntry {
                weight: 100,
                outcome: OccurrenceOutcome::Nothing,
            }],
        }],
    }];

    let mut state = DivergentRunState::new(1, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![]);
    assert!(matches!(
        state.resolve_occurrence_choice(&catalog, &OccurrenceId::new("occ-late"), 0),
        Err(DivergentError::OccurrenceSpoilerBlocked { .. })
    ));
}

#[test]
fn ascension_a0_through_a20_scales_monotonically_and_rejects_above_max() {
    assert!(matches!(
        AscensionLevel::new(MAX_ASCENSION + 1),
        Err(DivergentError::InvalidAscension(21))
    ));

    let mut prev = AscensionLevel::new(0).expect("A0").modifiers();
    assert_eq!(prev.enemy_hp_bps, 10_000);
    assert_eq!(prev.boss_phase_mode, BossPhaseMode::Standard);
    assert_eq!(prev.forced_negative_curios, 0);

    for level in 1..=MAX_ASCENSION {
        let asc = AscensionLevel::new(level).expect("valid ascension");
        let cur = asc.modifiers();
        assert!(cur.enemy_hp_bps > prev.enemy_hp_bps);
        assert!(cur.enemy_atk_bps > prev.enemy_atk_bps);
        assert!(cur.enemy_toughness_bonus > prev.enemy_toughness_bonus);
        assert!(cur.elite_spawn_bonus_bps > prev.elite_spawn_bonus_bps);
        assert!(cur.shop_price_bps > prev.shop_price_bps);
        assert!(cur.starting_fragments_delta < prev.starting_fragments_delta);
        assert!(cur.forced_negative_curios >= prev.forced_negative_curios);
        assert!(cur.curio_break_chance_bonus_bps > prev.curio_break_chance_bonus_bps);
        assert!(cur.threshold_protocol_equiv <= 8);
        assert_eq!(
            asc.to_threshold_protocol().level(),
            cur.threshold_protocol_equiv
        );
        prev = cur;
    }

    let a20 = AscensionLevel::MAX.modifiers();
    assert_eq!(a20.boss_phase_mode, BossPhaseMode::Overdriven);
    assert_eq!(a20.forced_negative_curios, 3);
    assert_eq!(a20.threshold_protocol_equiv, 8);
}

#[test]
fn ascension_a20_run_forces_negative_curios_and_reduces_starting_fragments() {
    let a0 = DivergentRunState::new(100, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![]);
    let a20 = DivergentRunState::new(100, AscensionLevel::MAX, SpoilerTier::EarlyBook, vec![]);

    assert_eq!(a0.fragments, DEFAULT_STARTING_FRAGMENTS);
    assert_eq!(a0.curios.len(), 0);
    assert!(a20.fragments < a0.fragments);
    assert_eq!(a20.curios.iter().filter(|c| c.is_negative()).count(), 3);
    assert!(a20.effective_modifiers().net_enemy_hp_bps > a0.effective_modifiers().net_enemy_hp_bps);
}

#[test]
fn full_run_replay_digest_matches_identically_and_detects_mutations() {
    let equations = starter_equation_catalog();
    let occurrences = starter_occurrence_catalog();
    let blessings = starter_blessing_catalog();
    let curios = starter_curio_catalog();

    let commands = vec![
        ReplayCommand::AcquireBlessing(blessings[0].clone()),
        ReplayCommand::AcquireBlessing(blessings[1].clone()),
        ReplayCommand::AcquireBlessing(blessings[4].clone()),
        ReplayCommand::EnhanceBlessing(blessings[0].id.clone()),
        ReplayCommand::AcquireCurio(curios[1].clone()),
        ReplayCommand::AcquireCurio(curios[3].clone()),
        ReplayCommand::ResolveOccurrence {
            occurrence_id: OccurrenceId::new("occ-mirror-bazaar"),
            choice_index: 0,
        },
        ReplayCommand::AdvanceFloor,
        ReplayCommand::TriggerCurio(curios[3].id.clone()),
        ReplayCommand::CompleteRun(RunStatus::Victory),
    ];

    let run_a = DivergentRunState::replay_commands(
        0x2026_1226,
        AscensionLevel::new(10).expect("A10"),
        SpoilerTier::EarlyBook,
        equations.clone(),
        &occurrences,
        &commands,
    )
    .expect("run_a");

    let run_b = DivergentRunState::replay_commands(
        0x2026_1226,
        AscensionLevel::new(10).expect("A10"),
        SpoilerTier::EarlyBook,
        equations.clone(),
        &occurrences,
        &commands,
    )
    .expect("run_b");

    assert_eq!(run_a.replay_digest(), run_b.replay_digest());
    assert_eq!(run_a.snapshot(), run_b.snapshot());

    let diff_seed = DivergentRunState::replay_commands(
        0x2026_1227,
        AscensionLevel::new(10).expect("A10"),
        SpoilerTier::EarlyBook,
        equations.clone(),
        &occurrences,
        &commands,
    )
    .expect("diff_seed");
    assert_ne!(run_a.replay_digest(), diff_seed.replay_digest());

    let diff_asc = DivergentRunState::replay_commands(
        0x2026_1226,
        AscensionLevel::new(11).expect("A11"),
        SpoilerTier::EarlyBook,
        equations,
        &occurrences,
        &commands,
    )
    .expect("diff_asc");
    assert_ne!(run_a.replay_digest(), diff_asc.replay_digest());
}

#[test]
fn snapshot_json_round_trip_preserves_state_and_digest() {
    let equations = starter_equation_catalog();
    let mut state = DivergentRunState::new(
        SHOWCASE_SEED,
        AscensionLevel::new(5).expect("A5"),
        SpoilerTier::EarlyBook,
        equations,
    );
    state
        .acquire_blessing(Blessing::new(
            "rt-1",
            "Roundtrip Bulwark",
            PathId::Preservation,
            BlessingRarity::OneStar,
            "rt",
        ))
        .expect("acquire");

    let snap = state.snapshot();
    let json = serde_json::to_string(&snap).expect("serialize");
    let decoded: ef_divergent_universe_equations::RunSnapshot =
        serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, snap);
    assert_eq!(decoded.replay_digest, state.replay_digest());
}

#[test]
fn duplicate_entities_and_post_end_mutations_fail_loudly() {
    let mut state =
        DivergentRunState::new(11, AscensionLevel::ZERO, SpoilerTier::EarlyBook, vec![]);
    let blessing = Blessing::new("dup-b", "Dup", PathId::Hunt, BlessingRarity::OneStar, "s");
    state.acquire_blessing(blessing.clone()).expect("first");
    assert!(matches!(
        state.acquire_blessing(blessing),
        Err(DivergentError::DuplicateBlessing(_))
    ));

    let curio = Curio::new(
        "dup-c",
        "Dup Curio",
        CurioPolarity::Standard {
            damage_bonus_bps: 100,
            fragment_bonus_bps: 0,
            max_hp_delta: 0,
        },
        "s",
    );
    state.acquire_curio(curio.clone()).expect("first curio");
    assert!(matches!(
        state.acquire_curio(curio),
        Err(DivergentError::DuplicateCurio(_))
    ));

    let eq = starter_equation_catalog().remove(0);
    state.acquire_equation(eq.clone()).expect("first eq");
    assert!(matches!(
        state.acquire_equation(eq),
        Err(DivergentError::DuplicateEquation(_))
    ));

    state.complete_run(RunStatus::Victory).expect("complete");
    assert!(matches!(
        state.advance_floor(),
        Err(DivergentError::RunAlreadyEnded)
    ));
}

#[test]
fn showcase_api_and_json_verify_parity_and_cover_mechanics() {
    let showcase = run_divergent_universe_showcase();
    assert_eq!(showcase.path_count, 12);
    assert_eq!(showcase.early_book_path_labels.len(), 12);
    assert_eq!(showcase.equation_catalog_count, 12);
    assert!(showcase.peak_active_equations >= 1);
    assert!(showcase.peak_expanded_equations >= 1);
    assert_eq!(showcase.final_broken_curios, 1);
    assert!(showcase.replay_parity_verified);
    assert_eq!(showcase.primary_digest_hex, showcase.replay_digest_hex);
    assert!(
        showcase.ascension_comparison.a20.enemy_hp_bps
            > showcase.ascension_comparison.a0.enemy_hp_bps
    );

    let json = run_divergent_universe_showcase_json().expect("showcase json");
    let decoded: ef_divergent_universe_equations::DivergentUniverseShowcase =
        serde_json::from_str(&json).expect("decode showcase");
    assert_eq!(decoded, showcase);
    assert!(
        !decoded
            .early_book_path_labels
            .iter()
            .any(|label| label.contains("Finality"))
    );
}
