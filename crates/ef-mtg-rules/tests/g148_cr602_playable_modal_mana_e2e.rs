#![forbid(unsafe_code)]
//! E2E tests for CR 602/601 playable-ability queries, CR 700.2 modal spell selection,
//! and bounded CR 601.2f mana-option enumeration.

use ef_mtg_rules::actions::{
    AbilityEffectKind, AbilityPlayableBlocker, AbilityTimingKind, ActivatedAbilityRequirements,
    ModalChoiceError, ModalChoiceSelection, ModalSpellSpec, PlayableAbilityContext,
    SourceControlStatus, SpellModeDef, SpellTiming, TapCostKind, TargetRequirement,
    evaluate_playable_ability, validate_and_execute_modal_choice,
};
use ef_mtg_rules::combat::SummoningSickness;
use ef_mtg_rules::mana::{
    Color, MAX_MANA_OPTIONS_ENUM, ManaCost, ManaPool, ManaSourceOption, ManaSourceSpec,
    ManaSpendFilter, ManaSymbol, ManaUnit, enumerate_mana_options, enumerate_maximal_mana_options,
    mana_pool_sort_key,
};
use ef_mtg_rules::state::TapState;

fn mode(index: usize, label: &str, effect: AbilityEffectKind) -> SpellModeDef {
    SpellModeDef {
        index,
        label: label.to_owned(),
        target_requirement: TargetRequirement::None,
        effect,
    }
}

#[test]
fn cr602_playable_ability_checks_timing_tap_sickness_limits_and_mana() {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Blue), 1);

    let req = ActivatedAbilityRequirements {
        timing: AbilityTimingKind::Sorcery,
        tap_cost: TapCostKind::Tap,
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Generic(1),
        ]),
        target_requirement: TargetRequirement::None,
        activations_used_this_turn: 1,
        activation_limit_per_turn: Some(1),
        is_creature: true,
        tap_state: TapState::Tapped,
        summoning_sickness: SummoningSickness::Sick,
        has_haste: false,
    };
    let ctx = PlayableAbilityContext {
        game_over: false,
        source_status: SourceControlStatus::ControlledOnBattlefield,
        ability_exists: true,
        timing_window: SpellTiming::Instant,
        targets_valid: false,
        mana_pool: pool,
        spend_filter: ManaSpendFilter::Strict,
    };

    let report = evaluate_playable_ability(&ctx, &req);
    assert!(!report.playable);
    assert!(
        report
            .blockers
            .contains(&AbilityPlayableBlocker::WrongTimingForSorcerySpeed)
    );
    assert!(
        report
            .blockers
            .contains(&AbilityPlayableBlocker::AlreadyTapped)
    );
    assert!(
        report
            .blockers
            .contains(&AbilityPlayableBlocker::SummoningSickness)
    );
    assert!(
        report
            .blockers
            .contains(&AbilityPlayableBlocker::ActivationLimitReached { used: 1, limit: 1 })
    );
    assert!(
        report
            .blockers
            .contains(&AbilityPlayableBlocker::InvalidTargets)
    );
    assert!(report.blockers.iter().any(|b| matches!(
        b,
        AbilityPlayableBlocker::InsufficientMana {
            missing_generic: 1,
            ..
        }
    )));

    // Haste mana ability ignores sorcery timing and summoning sickness when untapped & funded.
    let mut ready_pool = pool;
    ready_pool.add(ManaUnit::Colorless, 1);
    let mana_req = ActivatedAbilityRequirements {
        timing: AbilityTimingKind::ManaAbility,
        tap_state: TapState::Untapped,
        has_haste: true,
        activations_used_this_turn: 0,
        ..req
    };
    let ready_ctx = PlayableAbilityContext {
        targets_valid: true,
        mana_pool: ready_pool,
        ..ctx
    };
    let ok = evaluate_playable_ability(&ready_ctx, &mana_req);
    assert!(ok.playable);
    assert!(ok.blockers.is_empty());

    // Untap cost fails on an already-untapped permanent.
    let untap_req = ActivatedAbilityRequirements {
        tap_cost: TapCostKind::Untap,
        tap_state: TapState::Untapped,
        ..mana_req
    };
    assert!(
        evaluate_playable_ability(&ready_ctx, &untap_req)
            .blockers
            .contains(&AbilityPlayableBlocker::AlreadyUntapped)
    );
}

#[test]
fn cr700_modal_spell_validates_distinct_entwine_and_escalate_modes() {
    let base_modes = vec![
        mode(0, "Draw a card", AbilityEffectKind::DrawCards(1)),
        mode(1, "Deal 2 damage", AbilityEffectKind::DealDamage(2)),
        mode(2, "Gain 3 life", AbilityEffectKind::GainLife(3)),
    ];

    // Standard "Choose two" enforces distinct, in-range modes and canonical printed order.
    let choose_two = ModalSpellSpec {
        min_modes: 2,
        max_modes: 2,
        allow_duplicate_modes: false,
        entwine_extra_cost: None,
        escalate_per_extra_mode: None,
        modes: base_modes.clone(),
    };
    let ok_two = validate_and_execute_modal_choice(
        &choose_two,
        &ModalChoiceSelection {
            chosen_indices: vec![2, 0],
            entwine_paid: false,
            escalate_count: 0,
            available_mana: ManaPool::new(),
            spend_filter: ManaSpendFilter::Strict,
        },
    )
    .expect("choose two distinct modes must succeed");
    assert_eq!(
        ok_two
            .selected_modes
            .iter()
            .map(|m| m.index)
            .collect::<Vec<_>>(),
        vec![0, 2]
    );
    assert_eq!(
        validate_and_execute_modal_choice(
            &choose_two,
            &ModalChoiceSelection {
                chosen_indices: vec![1, 1],
                entwine_paid: false,
                escalate_count: 0,
                available_mana: ManaPool::new(),
                spend_filter: ManaSpendFilter::Strict,
            },
        ),
        Err(ModalChoiceError::DuplicateMode { mode_index: 1 })
    );
    assert_eq!(
        validate_and_execute_modal_choice(
            &choose_two,
            &ModalChoiceSelection {
                chosen_indices: vec![0, 9],
                entwine_paid: false,
                escalate_count: 0,
                available_mana: ManaPool::new(),
                spend_filter: ManaSpendFilter::Strict,
            },
        ),
        Err(ModalChoiceError::ModeOutOfRange {
            mode_index: 9,
            mode_count: 3,
        })
    );
    assert_eq!(
        validate_and_execute_modal_choice(
            &choose_two,
            &ModalChoiceSelection {
                chosen_indices: vec![0],
                entwine_paid: false,
                escalate_count: 0,
                available_mana: ManaPool::new(),
                spend_filter: ManaSpendFilter::Strict,
            },
        ),
        Err(ModalChoiceError::TooFewModes {
            chosen: 1,
            min_required: 2,
        })
    );

    // Entwine requires selecting all modes and atomically spends the extra cost.
    let entwine_spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
        escalate_per_extra_mode: None,
        modes: base_modes.clone(),
    };
    assert_eq!(
        validate_and_execute_modal_choice(
            &entwine_spec,
            &ModalChoiceSelection {
                chosen_indices: vec![0, 1],
                entwine_paid: true,
                escalate_count: 0,
                available_mana: ManaPool::new(),
                spend_filter: ManaSpendFilter::Strict,
            },
        ),
        Err(ModalChoiceError::EntwineMustChooseAll {
            chosen: 2,
            total: 3,
        })
    );
    let mut entwine_pool = ManaPool::new();
    entwine_pool.add(ManaUnit::Colorless, 3);
    let entwined = validate_and_execute_modal_choice(
        &entwine_spec,
        &ModalChoiceSelection {
            chosen_indices: vec![2, 0, 1],
            entwine_paid: true,
            escalate_count: 0,
            available_mana: entwine_pool,
            spend_filter: ManaSpendFilter::Strict,
        },
    )
    .expect("funded entwine must select all modes");
    assert_eq!(entwined.selected_modes.len(), 3);
    assert_eq!(entwined.remaining_mana.total(), 1);

    // Escalate charges per mode beyond min_modes and rejects mismatched payment counts.
    let escalate_spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: None,
        escalate_per_extra_mode: Some(ManaCost::new(vec![ManaSymbol::Colored(Color::Red)])),
        modes: base_modes,
    };
    assert_eq!(
        validate_and_execute_modal_choice(
            &escalate_spec,
            &ModalChoiceSelection {
                chosen_indices: vec![0, 1, 2],
                entwine_paid: false,
                escalate_count: 1,
                available_mana: ManaPool::new(),
                spend_filter: ManaSpendFilter::Strict,
            },
        ),
        Err(ModalChoiceError::EscalateMismatch {
            paid: 1,
            extra_modes: 2,
        })
    );
    let mut red_pool = ManaPool::new();
    red_pool.add(ManaUnit::Colored(Color::Red), 2);
    let escalated = validate_and_execute_modal_choice(
        &escalate_spec,
        &ModalChoiceSelection {
            chosen_indices: vec![2, 0, 1],
            entwine_paid: false,
            escalate_count: 2,
            available_mana: red_pool,
            spend_filter: ManaSpendFilter::Strict,
        },
    )
    .expect("funded escalate must succeed");
    assert_eq!(escalated.selected_modes.len(), 3);
    assert_eq!(escalated.remaining_mana.total(), 0);
}

#[test]
fn cr601_mana_options_enumeration_supports_dual_filter_and_bounds_blowup() {
    // Filter land listed BEFORE dual land still sees the dual's mana deterministically.
    let sources = vec![
        ManaSourceSpec {
            name: "Mystic Gate".to_owned(),
            available: true,
            options: vec![
                ManaSourceOption::Single(ManaUnit::Colorless),
                ManaSourceOption::Filter {
                    input_cost: ManaCost::new(vec![ManaSymbol::Hybrid(Color::White, Color::Blue)]),
                    outputs: vec![
                        vec![(ManaUnit::Colored(Color::White), 2)],
                        vec![
                            (ManaUnit::Colored(Color::White), 1),
                            (ManaUnit::Colored(Color::Blue), 1),
                        ],
                        vec![(ManaUnit::Colored(Color::Blue), 2)],
                    ],
                },
            ],
        },
        ManaSourceSpec {
            name: "Hallowed Fountain".to_owned(),
            available: true,
            options: vec![ManaSourceOption::Choice(vec![
                ManaUnit::Colored(Color::White),
                ManaUnit::Colored(Color::Blue),
            ])],
        },
        ManaSourceSpec {
            name: "Tapped Land".to_owned(),
            available: false,
            options: vec![ManaSourceOption::Single(ManaUnit::Colored(Color::Black))],
        },
    ];

    let report_a = enumerate_mana_options(ManaPool::new(), &sources);
    let mut rev_sources = sources;
    rev_sources.reverse();
    let report_b = enumerate_mana_options(ManaPool::new(), &rev_sources);
    assert_eq!(report_a, report_b);
    assert!(!report_a.truncated);
    assert_eq!(report_a.max_total_mana, 2);
    assert!(report_a.can_pay(
        &ManaCost::new(vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::White),
        ]),
        ManaSpendFilter::Strict
    ));
    assert!(report_a.can_pay(
        &ManaCost::new(vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ]),
        ManaSpendFilter::Strict
    ));
    assert!(!report_a.can_pay(
        &ManaCost::new(vec![ManaSymbol::Colored(Color::Black)]),
        ManaSpendFilter::Strict
    ));

    // Verified strictly sorted by canonical (W, U, B, R, G, C) key.
    let keys: Vec<_> = report_a.options.iter().map(mana_pool_sort_key).collect();
    let mut sorted_keys = keys.clone();
    sorted_keys.sort();
    assert_eq!(keys, sorted_keys);

    // Maximal view removes strictly dominated sub-pools (such as empty pool).
    let maximal = enumerate_maximal_mana_options(ManaPool::new(), &sources_copy_for_max());
    assert!(!maximal.options.contains(&ManaPool::new()));
    assert_eq!(maximal.max_total_mana, 2);

    // Many 5-color sources stay strictly capped at MAX_MANA_OPTIONS_ENUM.
    let many_sources: Vec<ManaSourceSpec> = (0..10)
        .map(|i| ManaSourceSpec {
            name: format!("Tower {i}"),
            available: true,
            options: vec![ManaSourceOption::Choice(
                Color::ALL.into_iter().map(ManaUnit::Colored).collect(),
            )],
        })
        .collect();
    let capped = enumerate_mana_options(ManaPool::new(), &many_sources);
    assert!(capped.truncated);
    assert_eq!(capped.options.len(), MAX_MANA_OPTIONS_ENUM);
}

fn sources_copy_for_max() -> Vec<ManaSourceSpec> {
    vec![
        ManaSourceSpec {
            name: "Sol Ring".to_owned(),
            available: true,
            options: vec![ManaSourceOption::Bundle(vec![(ManaUnit::Colorless, 2)])],
        },
        ManaSourceSpec {
            name: "Inactive".to_owned(),
            available: false,
            options: vec![ManaSourceOption::Single(ManaUnit::Colored(Color::Green))],
        },
    ]
}
