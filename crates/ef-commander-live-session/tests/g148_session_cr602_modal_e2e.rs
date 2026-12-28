#![forbid(unsafe_code)]
//! 4-player live-session E2E tests for CR 602/601 playable-ability facade,
//! CR 700.2 modal selection, and bounded CR 601.2f mana-option enumeration.

use ef_commander_live_session::{
    enumerate_live_mana_options, enumerate_live_maximal_mana_options,
    evaluate_live_ability_playable, execute_live_modal_choice, validate_modal_choice_with_sources,
};
use ef_mtg_rules::PlayerId;
use ef_mtg_rules::actions::{
    AbilityEffectKind, AbilityTimingKind, ActivatedAbilityRequirements, ModalChoiceError,
    ModalChoiceSelection, ModalSpellSpec, PlayableAbilityContext, SourceControlStatus,
    SpellModeDef, SpellTiming, TapCostKind, TargetRequirement,
};
use ef_mtg_rules::combat::SummoningSickness;
use ef_mtg_rules::mana::{
    Color, ManaCost, ManaPool, ManaSourceOption, ManaSourceSpec, ManaSpendFilter, ManaSymbol,
    ManaUnit,
};
use ef_mtg_rules::state::TapState;

fn entwine_modal_spec() -> ModalSpellSpec {
    ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: Some(ManaCost::new(vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
        ])),
        escalate_per_extra_mode: None,
        modes: vec![
            SpellModeDef {
                index: 0,
                label: "Gain 4 life".to_owned(),
                target_requirement: TargetRequirement::None,
                effect: AbilityEffectKind::GainLife(4),
            },
            SpellModeDef {
                index: 1,
                label: "Draw 2 cards".to_owned(),
                target_requirement: TargetRequirement::None,
                effect: AbilityEffectKind::DrawCards(2),
            },
        ],
    }
}

#[test]
fn live_session_cr602_modal_and_mana_options_e2e() {
    let seat = PlayerId(3);
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::White), 1);

    // Dual land provides the missing Blue pip needed for Entwine.
    let sources = vec![ManaSourceSpec {
        name: "Hallowed Fountain".to_owned(),
        available: true,
        options: vec![ManaSourceOption::Choice(vec![
            ManaUnit::Colored(Color::White),
            ManaUnit::Colored(Color::Blue),
        ])],
    }];
    let enumerated = enumerate_live_mana_options(pool, &sources);
    let maximal = enumerate_live_maximal_mana_options(pool, &sources);
    assert!(!enumerated.truncated);
    assert_eq!(enumerated.max_total_mana, 2);
    assert_eq!(maximal.options.len(), 2);

    let spec = entwine_modal_spec();
    let exec = validate_modal_choice_with_sources(
        pool,
        &sources,
        &spec,
        vec![1, 0],
        true,
        0,
        ManaSpendFilter::Strict,
    )
    .expect("dual land funds entwine deterministically");
    assert_eq!(exec.remaining_mana.total(), 0);
    assert_eq!(
        exec.selected_modes
            .iter()
            .map(|m| m.index)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );

    // Summary facade reports ordered modes and exact extra mana spent.
    let mut funded = pool;
    funded.add(ManaUnit::Colored(Color::Blue), 1);
    let summary = execute_live_modal_choice(
        seat,
        &spec,
        &ModalChoiceSelection {
            chosen_indices: vec![1, 0],
            entwine_paid: true,
            escalate_count: 0,
            available_mana: funded,
            spend_filter: ManaSpendFilter::Strict,
        },
    )
    .expect("summary facade succeeds");
    assert_eq!(summary.player, seat);
    assert_eq!(summary.ordered_mode_indices, vec![0, 1]);
    assert_eq!(summary.extra_mana_value, 2);
    assert_eq!(summary.remaining_mana_total, 0);

    // Entwine without selecting every mode fails closed.
    assert_eq!(
        execute_live_modal_choice(
            seat,
            &spec,
            &ModalChoiceSelection {
                chosen_indices: vec![0],
                entwine_paid: true,
                escalate_count: 0,
                available_mana: funded,
                spend_filter: ManaSpendFilter::Strict,
            },
        ),
        Err(ModalChoiceError::EntwineMustChooseAll {
            chosen: 1,
            total: 2,
        })
    );

    // Live-session playable-ability check allows instant-speed mana ability outside main phase.
    let report = evaluate_live_ability_playable(
        &PlayableAbilityContext {
            game_over: false,
            source_status: SourceControlStatus::ControlledOnBattlefield,
            ability_exists: true,
            timing_window: SpellTiming::Instant,
            targets_valid: true,
            mana_pool: funded,
            spend_filter: ManaSpendFilter::Strict,
        },
        &ActivatedAbilityRequirements {
            timing: AbilityTimingKind::ManaAbility,
            tap_cost: TapCostKind::Tap,
            mana_cost: ManaCost::default(),
            target_requirement: TargetRequirement::None,
            activations_used_this_turn: 0,
            activation_limit_per_turn: None,
            is_creature: false,
            tap_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Sick,
            has_haste: false,
        },
    );
    assert!(report.playable);
    assert!(report.blockers.is_empty());
}
