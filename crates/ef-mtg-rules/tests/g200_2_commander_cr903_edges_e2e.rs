//! Wave G200.2 clean-room CR 903 Commander & CR 603/613/614/800 cross-interaction suite.
//!
//! Exercises 28 deterministic scenarios across 4 clusters:
//! 1. CR 903.3-903.5 / 702.124 / 702.139 Pairing, Self-Pair & Duplicate-ObjectId Guards,
//!    Color Identity, Singleton/Basic Exception, and Companion Legality.
//! 2. CR 903.8 Independent Tax, CR 903.9a/b/c Zone Moves, CR 903.10a Combat Damage
//!    Lethality (per-commander 21, simultaneous SBA losses, snapshot round-trip).
//! 3. CR 613 Layers + CR 614/615/616 Replacements (incl. CR 120.8 zero-damage guard)
//!    + CR 603 Intervening-If / Delayed / Reflexive / Doubler Triggers.
//! 4. CR 800.4a Elimination Cleanup, CR 704.5j Clone Legend Rule & Copy Chains.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::commander::{
    COMMANDER_DECK_SIZE, CardDef, CommanderDeckSpec, CommanderLegality, CommanderPairingKind,
    CommanderTracker, DeckValidationError, LETHAL_COMMANDER_DAMAGE, combined_commander_identity,
    validate_commander_deck, validate_commander_pair_rule, validate_companion_deck,
};
use ef_mtg_rules::g159_mutate_copy_mana_combat::{CopiableObject, CopyException};
use ef_mtg_rules::g162_battles_storm_evasion_turns::{PreventionShieldLedger, ShieldTarget};
use ef_mtg_rules::g163_monarch_emblems_companion_kicker::{
    CompanionError, CompanionSideboardState, PairedCommanderSession,
};
use ef_mtg_rules::g171_counters_exile_saga_commander::{
    CommanderMoveKind, CommanderMoveOutcome, identity_from_colors, record_single_commander_hit,
    resolve_commander_move,
};
use ef_mtg_rules::g173_triggers_copies_casting_sba::{
    DelayedTrigger, InterveningIfVerdict, ReflexiveTriggerVerdict, apply_trigger_doublers,
    evaluate_intervening_if as eval_cr603_if, fire_delayed_triggers, resolve_reflexive_trigger,
};
use ef_mtg_rules::g174_replacement_copy_mana_multiplayer::{
    CloneLegendVerdict, DamageModifierEffect, DamageModifierError, DamageModifierKind,
    apply_shielded_replaced_damage, clone_of_clone_preserves_chain, evaluate_clone_legend_rule,
    resolve_damage_replacements_cr616,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, PtSublayer, evaluate_layers,
    evaluate_layers_with_dependencies,
};
use ef_mtg_rules::mana::{Color, ColorIdentity, ManaPool, ManaUnit};
use ef_mtg_rules::stack::{StackItem, StackItemKind};
use ef_mtg_rules::state::{
    CounterKind, FormatRules, GameState, LossReason, PermanentState, PlayerStatus, SbaAction,
    TapState,
};
use ef_mtg_rules::triggers::{InterveningIfCondition, TurnWatchers, evaluate_intervening_if};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn card_def(name: &str, colors: &[Color], legality: CommanderLegality) -> CardDef {
    CardDef {
        id: CardDefId::new(name.to_ascii_lowercase().replace(' ', "_")),
        name: name.to_owned(),
        color_identity: identity_from_colors(colors),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: legality != CommanderLegality::NotEligible,
        commander_legality: legality,
        power_toughness: Some((3, 3)),
    }
}

fn basic_land(name: &str, color: Color) -> CardDef {
    CardDef {
        id: CardDefId::new(name.to_ascii_lowercase()),
        name: name.to_owned(),
        color_identity: ColorIdentity::from_color(color),
        is_legendary: false,
        is_basic_land: true,
        can_be_commander: false,
        commander_legality: CommanderLegality::NotEligible,
        power_toughness: None,
    }
}

fn mod_eff(
    id: u64,
    kind: DamageModifierKind,
    is_self_replacement: bool,
    label: &str,
) -> DamageModifierEffect {
    DamageModifierEffect {
        id,
        kind,
        is_self_replacement,
        label: label.to_owned(),
    }
}

fn base_char(id: u64, power: i32, toughness: i32, types: &[&str]) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: format!("cmdr_{id}"),
        controller: PlayerId(1),
        types: types.iter().map(|s| (*s).to_owned()).collect(),
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power,
        toughness,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: CR 903.3-903.5 / 702.124 / 702.139 Pairing & Deck Legality
// ---------------------------------------------------------------------------

fn cr01_partner_any_self_pair_and_empty_names_rejected() -> String {
    assert_eq!(
        validate_commander_pair_rule(
            "Alpha",
            &CommanderPairingKind::PartnerAny,
            "alpha",
            &CommanderPairingKind::PartnerAny
        )
        .unwrap_err(),
        DeckValidationError::IncompatibleCommanders
    );
    assert_eq!(
        validate_commander_pair_rule(
            "  ",
            &CommanderPairingKind::PartnerAny,
            "Beta",
            &CommanderPairingKind::PartnerAny
        )
        .unwrap_err(),
        DeckValidationError::IncompatibleCommanders
    );
    validate_commander_pair_rule(
        "Alpha",
        &CommanderPairingKind::PartnerAny,
        "Beta",
        &CommanderPairingKind::PartnerAny,
    )
    .unwrap();
    "pair:self_empty_rejected".to_owned()
}

fn cr02_partner_with_trims_whitespace_and_rejects_self_or_mismatch() -> String {
    validate_commander_pair_rule(
        "  Pir, Rascal ",
        &CommanderPairingKind::PartnerWith("  Toothy, Friend ".to_owned()),
        "toothy, friend",
        &CommanderPairingKind::PartnerWith("pir, rascal".to_owned()),
    )
    .unwrap();
    assert_eq!(
        validate_commander_pair_rule(
            "Mirror",
            &CommanderPairingKind::PartnerWith("Mirror".to_owned()),
            "mirror",
            &CommanderPairingKind::PartnerWith("mirror".to_owned()),
        )
        .unwrap_err(),
        DeckValidationError::IncompatibleCommanders
    );
    assert_eq!(
        validate_commander_pair_rule(
            "Pir",
            &CommanderPairingKind::PartnerWith("Other".to_owned()),
            "Toothy",
            &CommanderPairingKind::PartnerWith("Pir".to_owned()),
        )
        .unwrap_err(),
        DeckValidationError::IncompatibleCommanders
    );
    "partner_with:trim_self_ok".to_owned()
}

fn cr03_background_and_doctor_pairings_strict() -> String {
    validate_commander_pair_rule(
        "Traveler",
        &CommanderPairingKind::ChooseABackground,
        "Candlekeep Sage",
        &CommanderPairingKind::Background,
    )
    .unwrap();
    validate_commander_pair_rule(
        "The Fourth Doctor",
        &CommanderPairingKind::Doctor,
        "Sarah Jane",
        &CommanderPairingKind::DoctorsCompanion,
    )
    .unwrap();
    assert!(
        validate_commander_pair_rule(
            "Traveler",
            &CommanderPairingKind::ChooseABackground,
            "Sarah Jane",
            &CommanderPairingKind::DoctorsCompanion,
        )
        .is_err()
    );
    "bg_doc:strict_ok".to_owned()
}

fn cr04_paired_session_rejects_duplicate_object_id() -> String {
    let a = card_def("Alpha", &[Color::Blue], CommanderLegality::Partner);
    let b = card_def("Beta", &[Color::Green], CommanderLegality::Partner);
    let err = PairedCommanderSession::try_new(
        ObjectId(7),
        &a,
        &CommanderPairingKind::PartnerAny,
        ObjectId(7),
        &b,
        &CommanderPairingKind::PartnerAny,
    )
    .unwrap_err();
    assert_eq!(err, DeckValidationError::IncompatibleCommanders);
    let ok = PairedCommanderSession::try_new(
        ObjectId(7),
        &a,
        &CommanderPairingKind::PartnerAny,
        ObjectId(8),
        &b,
        &CommanderPairingKind::PartnerAny,
    )
    .unwrap();
    assert_eq!(
        ok.combined_identity,
        identity_from_colors(&[Color::Blue, Color::Green])
    );
    "session:dup_oid_rejected".to_owned()
}

fn cr05_companion_color_identity_and_deck_size_enforced() -> String {
    let cmdr = card_def(
        "Leader",
        &[Color::White, Color::Blue],
        CommanderLegality::Single,
    );
    let id = combined_commander_identity(&[cmdr]);
    let legal_comp = card_def(
        "Lurrus-Like",
        &[Color::White],
        CommanderLegality::NotEligible,
    );
    let bad_comp = card_def(
        "OffColor",
        &[Color::White, Color::Red],
        CommanderLegality::NotEligible,
    );
    validate_companion_deck(&legal_comp, id, COMMANDER_DECK_SIZE).unwrap();
    assert!(matches!(
        validate_companion_deck(&bad_comp, id, COMMANDER_DECK_SIZE),
        Err(DeckValidationError::ColorIdentityViolation { .. })
    ));
    assert!(matches!(
        validate_companion_deck(&legal_comp, id, COMMANDER_DECK_SIZE - 1),
        Err(DeckValidationError::InvalidDeckSize { .. })
    ));
    "companion:deck_ok".to_owned()
}

fn cr06_companion_sideboard_special_action_once_at_sorcery_speed() -> String {
    let mut comp = CompanionSideboardState::new_in_sideboard(ObjectId(99));
    assert_eq!(
        comp.check_cast_allowed().unwrap_err(),
        CompanionError::CannotCastDirectlyFromSideboard {
            object_id: ObjectId(99)
        }
    );
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 3);
    assert_eq!(
        comp.pay_to_put_into_hand(&mut pool, true, false)
            .unwrap_err(),
        CompanionError::RequiresSorcerySpeed
    );
    assert_eq!(
        comp.pay_to_put_into_hand(&mut pool, true, true).unwrap(),
        ZoneKind::Hand
    );
    comp.check_cast_allowed().unwrap();
    assert_eq!(
        comp.pay_to_put_into_hand(&mut pool, true, true)
            .unwrap_err(),
        CompanionError::AlreadyMovedToHand {
            object_id: ObjectId(99)
        }
    );
    "companion:action_ok".to_owned()
}

fn cr07_full_100_card_partner_deck_basic_exemption_and_singleton() -> String {
    let a = card_def("Partner A", &[Color::Red], CommanderLegality::Partner);
    let b = card_def("Partner B", &[Color::Green], CommanderLegality::Partner);
    let mut main_deck: Vec<CardDef> = (0..98)
        .map(|i| {
            if i % 2 == 0 {
                basic_land("Mountain", Color::Red)
            } else {
                basic_land("Forest", Color::Green)
            }
        })
        .collect();
    let spec = CommanderDeckSpec {
        commanders: vec![a.clone(), b.clone()],
        main_deck: main_deck.clone(),
    };
    validate_commander_deck(&spec).unwrap();

    // Replacing one basic with a duplicate non-basic violates singleton rule.
    let dup = card_def("Sol-Like", &[], CommanderLegality::NotEligible);
    main_deck[0] = dup.clone();
    main_deck[1] = dup;
    let bad = CommanderDeckSpec {
        commanders: vec![a, b],
        main_deck,
    };
    assert!(matches!(
        validate_commander_deck(&bad),
        Err(DeckValidationError::DuplicateCard { .. })
    ));
    "deck:100_singleton_ok".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: CR 903.8 Tax, CR 903.9 Zone Moves, CR 903.10a Combat Damage
// ---------------------------------------------------------------------------

fn cr08_independent_partner_commander_tax() -> String {
    let a = card_def("A", &[Color::Blue], CommanderLegality::Partner);
    let b = card_def("B", &[Color::White], CommanderLegality::Partner);
    let mut sess = PairedCommanderSession::try_new(
        ObjectId(1),
        &a,
        &CommanderPairingKind::PartnerAny,
        ObjectId(2),
        &b,
        &CommanderPairingKind::PartnerAny,
    )
    .unwrap();
    assert_eq!(sess.current_tax(ObjectId(1)), 0);
    assert_eq!(sess.record_independent_cast(ObjectId(1)), 2);
    assert_eq!(sess.record_independent_cast(ObjectId(1)), 4);
    assert_eq!(sess.current_tax(ObjectId(2)), 0);
    assert_eq!(sess.record_independent_cast(ObjectId(2)), 2);
    "tax:4_vs_2".to_owned()
}

fn cr09_commander_zone_move_sba_vs_replacement_vs_blink() -> String {
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Dies, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Command)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Dies, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Graveyard)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Exiled, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Exile)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::BouncedToHand, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Command)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::BouncedToHand, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Hand)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::TuckedToLibrary, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Command)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::FlickerImmediate, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Battlefield)
    );
    "zones:903_9abc_ok".to_owned()
}

fn cr10_commander_damage_21_per_commander_not_summed() -> String {
    let mut t = CommanderTracker::new();
    let (d1, l1) = record_single_commander_hit(&mut t, PlayerId(2), ObjectId(10), 20);
    let (d2, l2) = record_single_commander_hit(&mut t, PlayerId(2), ObjectId(11), 20);
    assert_eq!((d1, l1, d2, l2), (20, false, 20, false));
    assert!(t.lethal_commander_damage(PlayerId(2)).is_none());
    let (d3, l3) = record_single_commander_hit(&mut t, PlayerId(2), ObjectId(10), 1);
    assert_eq!((d3, l3), (LETHAL_COMMANDER_DAMAGE, true));
    assert_eq!(
        t.lethal_commander_damage(PlayerId(2)),
        Some((ObjectId(10), 21))
    );
    "cmdr_dmg:per_obj_ok".to_owned()
}

fn cr11_all_player_loss_sbas_reports_life_and_commander_simultaneously() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    gs.players.get_mut(&PlayerId(2)).unwrap().life = 0;
    let _ = gs
        .commander_tracker
        .record_commander_combat_damage(PlayerId(2), ObjectId(10), 21);
    let all = gs.check_all_player_loss_sbas();
    assert!(all.contains(&SbaAction::PlayerLoses {
        player: PlayerId(2),
        reason: LossReason::ZeroOrLessLife,
    }));
    assert!(all.contains(&SbaAction::PlayerLoses {
        player: PlayerId(2),
        reason: LossReason::LethalCommanderDamage(ObjectId(10)),
    }));
    "sba:simultaneous_ok".to_owned()
}

fn cr12_commander_tracker_json_snapshot_round_trip() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs
        .commander_tracker
        .record_cast_from_command_zone(ObjectId(10));
    let _ = gs
        .commander_tracker
        .record_cast_from_command_zone(ObjectId(10));
    let _ = gs
        .commander_tracker
        .record_commander_combat_damage(PlayerId(2), ObjectId(10), 14);
    let json = gs.to_snapshot_json().unwrap();
    let restored = GameState::from_snapshot_json(&json).unwrap();
    assert_eq!(restored.commander_tracker.commander_tax(ObjectId(10)), 4);
    assert_eq!(
        restored
            .commander_tracker
            .combat_damage_dealt(PlayerId(2), ObjectId(10)),
        14
    );
    "snapshot:rt_ok".to_owned()
}

fn cr13_partner_cast_tax_stays_independent_across_damage_tracking() -> String {
    let mut t = CommanderTracker::new();
    let _ = t.record_cast_from_command_zone(ObjectId(10));
    let _ = t.record_commander_combat_damage(PlayerId(2), ObjectId(10), 7);
    let _ = t.record_commander_combat_damage(PlayerId(2), ObjectId(11), 21);
    assert_eq!(t.commander_tax(ObjectId(10)), 2);
    assert_eq!(t.commander_tax(ObjectId(11)), 0);
    assert_eq!(
        t.lethal_commander_damage(PlayerId(2)),
        Some((ObjectId(11), 21))
    );
    "partner:tax_dmg_ok".to_owned()
}

fn cr14_standard_format_ignores_commander_damage_sba() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs
        .commander_tracker
        .record_commander_combat_damage(PlayerId(2), ObjectId(10), 21);
    assert!(gs.check_state_based_actions().is_empty());
    "std:no_cmdr_sba".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: CR 613 Layers + CR 614 Replacements + CR 603 Triggers
// ---------------------------------------------------------------------------

fn cr15_layers_commander_counters_survive_set_base_pt_before_switch() -> String {
    let mut base = base_char(10, 2, 2, &["Legendary", "Creature"]);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 3);
    let effects = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(20),
            timestamp: 1,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(10),
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 4,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(21),
            timestamp: 2,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target: ObjectId(10),
            effect: EffectModification::SwitchPt,
        },
    ];
    // 7b(1/4) + counters(+3/+3 => 4/7) -> 7d(switch => 7/4)
    let eff = evaluate_layers(&base, &effects);
    assert_eq!((eff.power, eff.toughness), (7, 4));
    "layers:7b_cnt_7d".to_owned()
}

fn cr16_layers_blood_moon_strips_urborg_dependency() -> String {
    let land = base_char(50, 0, 0, &["Land"]);
    let urborg = ObjectId(60);
    let moon = ObjectId(70);
    let effects = vec![
        ContinuousEffect {
            id: 1,
            source: urborg,
            timestamp: 1,
            layer: Layer::Type,
            target: ObjectId(50),
            effect: EffectModification::AddType("Swamp".to_owned()),
        },
        ContinuousEffect {
            id: 2,
            source: moon,
            timestamp: 2,
            layer: Layer::Type,
            target: urborg,
            effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        },
        ContinuousEffect {
            id: 3,
            source: moon,
            timestamp: 2,
            layer: Layer::Type,
            target: ObjectId(50),
            effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        },
    ];
    let (eff, plan) = evaluate_layers_with_dependencies(&land, &effects, &[], true);
    assert_eq!(eff.types, vec!["Land", "Mountain"]);
    assert!(plan.skipped_effect_ids.contains(&1));
    "layers:moon_strip".to_owned()
}

fn cr17_cr120_8_zero_damage_skips_additive_and_override_modifiers() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::PreventAll, false, "fog"),
        mod_eff(2, DamageModifierKind::FlatAdd(2), false, "torbran"),
        mod_eff(3, DamageModifierKind::SetTo(9), false, "override"),
    ];
    let res = resolve_damage_replacements_cr616(4, false, &effects, &[1, 2, 3]).unwrap();
    assert_eq!(res.final_damage, 0);
    assert_eq!(res.prevented_damage, 4);
    assert_eq!(res.applied_order, vec![1]);
    let zero_in = resolve_damage_replacements_cr616(0, false, &effects[1..], &[2, 3]).unwrap();
    assert_eq!(zero_in.final_damage, 0);
    assert!(zero_in.applied_order.is_empty());
    "cr120_8:no_phantom".to_owned()
}

fn cr18_cr614_15_self_replacement_before_doubler_and_unpreventable_shield() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::PreventAll, false, "fog"),
        mod_eff(2, DamageModifierKind::Multiply(2), false, "doubler"),
        mod_eff(3, DamageModifierKind::FlatAdd(1), true, "self_boost"),
    ];
    assert_eq!(
        resolve_damage_replacements_cr616(3, true, &effects, &[2, 3]).unwrap_err(),
        DamageModifierError::SelfReplacementOutOfOrder { id: 3 }
    );
    let mut ledger = PreventionShieldLedger::new();
    let _ = ledger.add_prevention_shield(ShieldTarget::Player(PlayerId(2)), 5, true);
    let (rep, sh) = apply_shielded_replaced_damage(
        3,
        true,
        &effects,
        &[3, 1, 2],
        &mut ledger,
        ShieldTarget::Player(PlayerId(2)),
    )
    .unwrap();
    assert_eq!(rep.final_damage, 8);
    assert!(sh.is_none());
    assert_eq!(ledger.active_count(), 1);
    "cr614_15:unprev_8".to_owned()
}

fn cr19_cr603_4_intervening_if_and_composite_watchers() -> String {
    let gs = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let mut w = TurnWatchers::new();
    let cond = InterveningIfCondition::All(vec![
        InterveningIfCondition::Raid {
            player: PlayerId(1),
        },
        InterveningIfCondition::Morbid,
    ]);
    assert!(!evaluate_intervening_if(&cond, &gs, &w));
    w.record_player_attacked(PlayerId(1));
    assert!(!evaluate_intervening_if(&cond, &gs, &w));
    w.record_creature_died();
    assert!(evaluate_intervening_if(&cond, &gs, &w));

    assert_eq!(
        eval_cr603_if(false, true),
        InterveningIfVerdict::DidNotTrigger
    );
    assert_eq!(
        eval_cr603_if(true, false),
        InterveningIfVerdict::FizzledOnResolution
    );
    assert_eq!(eval_cr603_if(true, true), InterveningIfVerdict::Resolved);
    "cr603_4:ok".to_owned()
}

fn cr20_cr603_7_delayed_cr603_12_reflexive_and_doublers() -> String {
    let mut delayed = vec![
        DelayedTrigger {
            id: 1,
            fires_on_turn: 3,
            consumed: false,
        },
        DelayedTrigger {
            id: 2,
            fires_on_turn: 4,
            consumed: false,
        },
    ];
    assert_eq!(fire_delayed_triggers(&mut delayed, 3), vec![1]);
    assert!(fire_delayed_triggers(&mut delayed, 3).is_empty());
    assert_eq!(fire_delayed_triggers(&mut delayed, 4), vec![2]);
    assert_eq!(
        resolve_reflexive_trigger(false),
        ReflexiveTriggerVerdict::DeclinedCost
    );
    assert_eq!(
        resolve_reflexive_trigger(true),
        ReflexiveTriggerVerdict::TriggeredOnStack
    );
    assert_eq!(apply_trigger_doublers(2, 2), 6);
    "cr603:del_refl_dbl".to_owned()
}

fn cr21_cr603_intervening_if_any_and_life_thresholds() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let w = TurnWatchers::new();
    let cond = InterveningIfCondition::Any(vec![
        InterveningIfCondition::PlayerLifeAtLeast {
            player: PlayerId(1),
            min_life: 50,
        },
        InterveningIfCondition::PlayerLifeAtMost {
            player: PlayerId(2),
            max_life: 10,
        },
    ]);
    assert!(!evaluate_intervening_if(&cond, &gs, &w));
    gs.players.get_mut(&PlayerId(2)).unwrap().life = 10;
    assert!(evaluate_intervening_if(&cond, &gs, &w));
    "cr603:any_life_ok".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: CR 800.4a Elimination Cleanup & CR 704.5j Clone Legend Rule
// ---------------------------------------------------------------------------

fn cr22_cr800_4a_elimination_cleans_owned_returns_stolen_keeps_cmdr_dmg() -> String {
    let mut gs = GameState::new_game(
        FormatRules::Commander,
        vec![PlayerId(1), PlayerId(2), PlayerId(3)],
    )
    .unwrap();
    let _ = gs.permanents.insert(
        ObjectId(1),
        PermanentState {
            object_id: ObjectId(1),
            card_def_id: CardDefId::new("owned_by_p1"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 2,
            toughness: 2,
            marked_damage: 0,
            is_creature: true,
        },
    );
    let _ = gs.permanents.insert(
        ObjectId(2),
        PermanentState {
            object_id: ObjectId(2),
            card_def_id: CardDefId::new("stolen_from_p2"),
            controller: PlayerId(1),
            owner: PlayerId(2),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 3,
            toughness: 3,
            marked_damage: 0,
            is_creature: true,
        },
    );
    gs.stack.push(StackItem {
        id: ObjectId(30),
        kind: StackItemKind::Spell {
            object_id: ObjectId(30),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("p1_spell"),
        },
    });
    gs.stack.push(StackItem {
        id: ObjectId(31),
        kind: StackItemKind::Spell {
            object_id: ObjectId(31),
            controller: PlayerId(2),
            card_def_id: CardDefId::new("p2_spell"),
        },
    });
    let _ = gs
        .commander_tracker
        .record_commander_combat_damage(PlayerId(3), ObjectId(1), 21);

    gs.apply_sba(&[SbaAction::PlayerLoses {
        player: PlayerId(1),
        reason: LossReason::ZeroOrLessLife,
    }]);
    assert_eq!(
        gs.players[&PlayerId(1)].status,
        PlayerStatus::Lost(LossReason::ZeroOrLessLife)
    );
    assert!(!gs.permanents.contains_key(&ObjectId(1)));
    assert_eq!(gs.permanents[&ObjectId(2)].controller, PlayerId(2));
    assert_eq!(gs.stack.len(), 1);
    assert_eq!(gs.stack.peek().unwrap().id, ObjectId(31));
    assert_eq!(
        gs.commander_tracker.lethal_commander_damage(PlayerId(3)),
        Some((ObjectId(1), 21))
    );
    "cr800_4a:cleanup_ok".to_owned()
}

fn cr23_clone_legend_rule_respects_not_legendary_and_rename() -> String {
    let legendary = CopiableObject {
        name: "Captain Rex".to_owned(),
        types: vec!["Legendary".to_owned(), "Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::White),
        keywords: BTreeSet::new(),
        power: 3,
        toughness: 3,
        is_legendary: true,
        is_token: false,
    };
    let plain = CopyException::default();
    assert_eq!(
        evaluate_clone_legend_rule(&legendary, &plain, true),
        CloneLegendVerdict::LegendRuleApplies {
            owner_keeps_one: true
        }
    );
    assert_eq!(
        evaluate_clone_legend_rule(&legendary, &plain, false),
        CloneLegendVerdict::BothSurvive
    );
    let non_leg = CopyException {
        not_legendary: true,
        ..CopyException::default()
    };
    assert_eq!(
        evaluate_clone_legend_rule(&legendary, &non_leg, true),
        CloneLegendVerdict::BothSurvive
    );
    let renamed = CopyException {
        override_name: Some("Clone Rex".to_owned()),
        ..CopyException::default()
    };
    assert_eq!(
        evaluate_clone_legend_rule(&legendary, &renamed, true),
        CloneLegendVerdict::BothSurvive
    );
    "clone:legend_ok".to_owned()
}

fn cr24_clone_of_clone_preserves_modified_copiable_values() -> String {
    let base = CopiableObject {
        name: "Commander".to_owned(),
        types: vec!["Legendary".to_owned(), "Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::Blue),
        keywords: BTreeSet::new(),
        power: 2,
        toughness: 2,
        is_legendary: true,
        is_token: false,
    };
    let first_exc = CopyException {
        not_legendary: true,
        override_name: Some("Spark Double".to_owned()),
        ..CopyException::default()
    };
    let second = clone_of_clone_preserves_chain(
        ObjectId(2),
        ObjectId(3),
        PlayerId(1),
        &base,
        &first_exc,
        &CopyException::default(),
    );
    assert!(!second.is_legendary);
    assert_eq!(second.characteristics.name, "Spark Double");
    "clone:chain_ok".to_owned()
}

fn cr25_multi_commander_partner_identity_union_is_commutative() -> String {
    let a = card_def(
        "A",
        &[Color::Blue, Color::Black],
        CommanderLegality::Partner,
    );
    let b = card_def("B", &[Color::Red, Color::Green], CommanderLegality::Partner);
    assert_eq!(
        combined_commander_identity(&[a.clone(), b.clone()]),
        combined_commander_identity(&[b, a])
    );
    "id:commutative".to_owned()
}

fn cr26_non_creature_commander_ignores_zero_toughness_sba() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.permanents.insert(
        ObjectId(40),
        PermanentState {
            object_id: ObjectId(40),
            card_def_id: CardDefId::new("pw_cmdr"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 0,
            toughness: 0,
            marked_damage: 10,
            is_creature: false,
        },
    );
    assert!(gs.check_state_based_actions().is_empty());
    "sba:non_creature_safe".to_owned()
}

fn cr27_commander_zero_toughness_destroyed_even_when_damaged() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.permanents.insert(
        ObjectId(41),
        PermanentState {
            object_id: ObjectId(41),
            card_def_id: CardDefId::new("shrunk_cmdr"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 0,
            toughness: 0,
            marked_damage: 3,
            is_creature: true,
        },
    );
    let sbas = gs.check_state_based_actions();
    assert_eq!(sbas.len(), 1);
    assert!(matches!(
        sbas[0],
        SbaAction::DestroyPermanent {
            object_id: ObjectId(41),
            ..
        }
    ));
    "sba:zero_t_cmdr".to_owned()
}

fn cr28_elimination_clears_stack_and_leaves_surviving_player_active() -> String {
    let mut gs = GameState::new_game(
        FormatRules::Commander,
        vec![PlayerId(1), PlayerId(2), PlayerId(3)],
    )
    .unwrap();
    gs.apply_sba(&[SbaAction::PlayerLoses {
        player: PlayerId(2),
        reason: LossReason::LethalPoison,
    }]);
    assert_eq!(
        gs.players[&PlayerId(2)].status,
        PlayerStatus::Lost(LossReason::LethalPoison)
    );
    assert_eq!(gs.players[&PlayerId(1)].status, PlayerStatus::Active);
    assert_eq!(gs.players[&PlayerId(3)].status, PlayerStatus::Active);
    "elim:survivors_ok".to_owned()
}

#[test]
fn wave_g200_2_commander_cr903_and_cross_cr_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        ("cr01", cr01_partner_any_self_pair_and_empty_names_rejected),
        (
            "cr02",
            cr02_partner_with_trims_whitespace_and_rejects_self_or_mismatch,
        ),
        ("cr03", cr03_background_and_doctor_pairings_strict),
        ("cr04", cr04_paired_session_rejects_duplicate_object_id),
        ("cr05", cr05_companion_color_identity_and_deck_size_enforced),
        (
            "cr06",
            cr06_companion_sideboard_special_action_once_at_sorcery_speed,
        ),
        (
            "cr07",
            cr07_full_100_card_partner_deck_basic_exemption_and_singleton,
        ),
        ("cr08", cr08_independent_partner_commander_tax),
        ("cr09", cr09_commander_zone_move_sba_vs_replacement_vs_blink),
        ("cr10", cr10_commander_damage_21_per_commander_not_summed),
        (
            "cr11",
            cr11_all_player_loss_sbas_reports_life_and_commander_simultaneously,
        ),
        ("cr12", cr12_commander_tracker_json_snapshot_round_trip),
        (
            "cr13",
            cr13_partner_cast_tax_stays_independent_across_damage_tracking,
        ),
        ("cr14", cr14_standard_format_ignores_commander_damage_sba),
        (
            "cr15",
            cr15_layers_commander_counters_survive_set_base_pt_before_switch,
        ),
        ("cr16", cr16_layers_blood_moon_strips_urborg_dependency),
        (
            "cr17",
            cr17_cr120_8_zero_damage_skips_additive_and_override_modifiers,
        ),
        (
            "cr18",
            cr18_cr614_15_self_replacement_before_doubler_and_unpreventable_shield,
        ),
        ("cr19", cr19_cr603_4_intervening_if_and_composite_watchers),
        ("cr20", cr20_cr603_7_delayed_cr603_12_reflexive_and_doublers),
        ("cr21", cr21_cr603_intervening_if_any_and_life_thresholds),
        (
            "cr22",
            cr22_cr800_4a_elimination_cleans_owned_returns_stolen_keeps_cmdr_dmg,
        ),
        (
            "cr23",
            cr23_clone_legend_rule_respects_not_legendary_and_rename,
        ),
        (
            "cr24",
            cr24_clone_of_clone_preserves_modified_copiable_values,
        ),
        (
            "cr25",
            cr25_multi_commander_partner_identity_union_is_commutative,
        ),
        (
            "cr26",
            cr26_non_creature_commander_ignores_zero_toughness_sba,
        ),
        (
            "cr27",
            cr27_commander_zero_toughness_destroyed_even_when_damaged,
        ),
        (
            "cr28",
            cr28_elimination_clears_stack_and_leaves_surviving_player_active,
        ),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };
    let mut digest_a = FNV_OFFSET;
    let mut digest_b = FNV_OFFSET;
    for (id, func) in scenarios {
        let out_a = func();
        let out_b = func();
        assert_eq!(out_a, out_b, "non-deterministic scenario {id}");
        fold(&mut digest_a, id.as_bytes());
        fold(&mut digest_a, b"=");
        fold(&mut digest_a, out_a.as_bytes());
        fold(&mut digest_a, b"\n");
        fold(&mut digest_b, id.as_bytes());
        fold(&mut digest_b, b"=");
        fold(&mut digest_b, out_b.as_bytes());
        fold(&mut digest_b, b"\n");
    }
    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, FNV_OFFSET);
    assert_eq!(scenarios.len(), 28);
}
