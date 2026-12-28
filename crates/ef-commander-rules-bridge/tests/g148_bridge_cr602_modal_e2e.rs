#![forbid(unsafe_code)]
//! 4-player Commander E2E tests verifying CR 602/601 playable-ability queries,
//! CR 700.2 modal spell selection, and bounded mana-option enumeration on `CommanderRulesBridge`.

use ef_commander_rules_bridge::{
    BridgeAbilityQuery, CombatKeyword, CommanderRulesBridge, PermanentRecord,
};
use ef_mtg_mechanics::HostKind;
use ef_mtg_rules::actions::{
    AbilityEffectKind, AbilityPlayableBlocker, AbilityTimingKind, ModalChoiceError, ModalSpellSpec,
    SpellModeDef, TapCostKind, TargetRequirement,
};
use ef_mtg_rules::mana::{
    Color, ManaCost, ManaSourceOption, ManaSourceSpec, ManaSpendFilter, ManaSymbol, ManaUnit,
};
use ef_mtg_rules::{Phase, PlayerId, TapState};

fn four_player_bridge() -> CommanderRulesBridge {
    CommanderRulesBridge::new(vec![
        (PlayerId(1), "Seat 1".to_owned()),
        (PlayerId(2), "Seat 2".to_owned()),
        (PlayerId(3), "Seat 3".to_owned()),
        (PlayerId(4), "Seat 4".to_owned()),
    ])
    .expect("4-player bridge initializes cleanly")
}

#[test]
fn bridge_evaluates_cr602_playable_modal_and_mana_options_for_4p_pod() {
    let mut bridge = four_player_bridge();
    bridge.phase = Phase::PrecombatMain;

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let src_id = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: src_id,
        name: "Arcane Conduit".to_owned(),
        owner: p1,
        controller: p1,
        kind: HostKind::Creature,
        base_power: 2,
        base_toughness: 2,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: true,
        is_commander: false,
        keywords: Default::default(),
    });

    // Summoning-sick creature cannot activate a {T} ability without haste.
    let tap_query = BridgeAbilityQuery {
        player: p1,
        source: src_id,
        timing: AbilityTimingKind::Sorcery,
        tap_cost: TapCostKind::Tap,
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        targets_valid: true,
        activations_used_this_turn: 0,
        activation_limit_per_turn: Some(1),
        spend_filter: ManaSpendFilter::Strict,
    };
    let sick_report = bridge.evaluate_bridge_playable_ability(&tap_query);
    assert!(!sick_report.playable);
    assert!(
        sick_report
            .blockers
            .contains(&AbilityPlayableBlocker::SummoningSickness)
    );
    assert!(
        sick_report
            .blockers
            .iter()
            .any(|b| matches!(b, AbilityPlayableBlocker::InsufficientMana { .. }))
    );

    // Opponent cannot activate Seat 1's permanent.
    let opp_report = bridge.evaluate_bridge_playable_ability(&BridgeAbilityQuery {
        player: p2,
        ..tap_query.clone()
    });
    assert!(
        opp_report
            .blockers
            .contains(&AbilityPlayableBlocker::NotController)
    );

    // Grant haste + fund blue mana -> becomes playable immediately.
    if let Some(perm) = bridge.permanents.get_mut(&src_id) {
        let _ = perm.keywords.insert(CombatKeyword::Haste);
    }
    if let Some(player) = bridge.players.get_mut(&p1) {
        player.mana_pool.add(ManaUnit::Colored(Color::Blue), 2);
        player.mana_pool.add(ManaUnit::Colored(Color::Red), 1);
    }
    assert!(bridge.evaluate_bridge_playable_ability(&tap_query).playable);

    // Modal Escalate validation atomically deducts extra mana from Seat 1.
    let spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: None,
        escalate_per_extra_mode: Some(ManaCost::new(vec![ManaSymbol::Colored(Color::Red)])),
        modes: vec![
            SpellModeDef {
                index: 0,
                label: "Draw".to_owned(),
                target_requirement: TargetRequirement::None,
                effect: AbilityEffectKind::DrawCards(1),
            },
            SpellModeDef {
                index: 1,
                label: "Damage".to_owned(),
                target_requirement: TargetRequirement::AnyPlayer,
                effect: AbilityEffectKind::DealDamage(2),
            },
        ],
    };
    assert_eq!(
        bridge.validate_modal_spell_for_player(
            p1,
            &spec,
            vec![0, 1],
            false,
            0,
            ManaSpendFilter::Strict,
        ),
        Err(ModalChoiceError::EscalateMismatch {
            paid: 0,
            extra_modes: 1,
        })
    );
    let exec = bridge
        .validate_modal_spell_for_player(p1, &spec, vec![1, 0], false, 1, ManaSpendFilter::Strict)
        .expect("funded escalate succeeds on bridge");
    assert_eq!(
        exec.selected_modes
            .iter()
            .map(|m| m.index)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(bridge.players[&p1].mana_pool.red, 0);
    assert_eq!(bridge.players[&p1].mana_pool.blue, 2);

    // Mana options include existing UU pool + dual source choices.
    let sources = vec![ManaSourceSpec {
        name: "Steam Vents".to_owned(),
        available: true,
        options: vec![ManaSourceOption::Choice(vec![
            ManaUnit::Colored(Color::Blue),
            ManaUnit::Colored(Color::Red),
        ])],
    }];
    let all_opts = bridge.enumerate_player_mana_options(p1, &sources);
    let max_opts = bridge.enumerate_player_maximal_mana_options(p1, &sources);
    assert!(!all_opts.truncated);
    assert_eq!(all_opts.max_total_mana, 3);
    assert!(all_opts.can_pay(
        &ManaCost::new(vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Red),
        ]),
        ManaSpendFilter::Strict,
    ));
    assert_eq!(max_opts.options.len(), 2);
}
