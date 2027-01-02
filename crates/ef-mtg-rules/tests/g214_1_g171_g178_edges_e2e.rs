#![forbid(unsafe_code)]
//! Wave G214.1: Clean-room Comprehensive Rules audit suite covering:
//! - `g171_counters_exile_saga_commander`: CR 701.31/43/32/35, 702.112/107,
//!   702.75 Hideaway, 701.55 Discover, 702.160 Prototype, 310.10 Battle combat,
//!   and CR 903.9/903.10 Commander moves and pairing.
//! - `g172_vehicles_time_layers_split`: Station, Vanishing (CR 702.63),
//!   Fading (CR 702.32), Echo (CR 702.30), Cumulative Upkeep (CR 702.24),
//!   Layer 4/5 effects (CR 613.1d-e), modal/Escalate (CR 700.2), and Omen.
//! - `g173_triggers_copies_casting_sba`: Gravestorm/LIFO, intervening-if
//!   (CR 603.4), delayed/reflexive triggers, doublers, casting timing &
//!   Trinisphere (CR 601.2f), free-cast X (CR 107.3b), creature SBA &
//!   trample/deathtouch fix (CR 702.19b / 702.2c), and legend rule.
//! - `g176_targets_layers67_protection_planeswalker`: CR 608.2b fizzle/partial,
//!   CR 115.7 redirect, CR 700.2a modal targets, Layer 7c/7d, Shroud,
//!   Indestructible, planeswalker loyalty & Chain Veil, Urza's Saga + Blood Moon,
//!   and combat damage redirect.
//! - `g177_ring_counterspell_mutate_freeze`: CR 701.52 Ring tiers,
//!   CR 701.5 counterspell legality, CR 727.3c mutate LTB (Persist/Undying/
//!   Broodmoth/Mimic Vat/Symbiote/Conditional), and CR 611.2b/122.1d freeze+stun.
//! - `g178_incubate_offspring_clash_duel`: CR 701.53 Incubate, CR 702.175
//!   Offspring, CR 727.3c Nightmare Shepherd & God-Eternal tuck, CR 701.23d
//!   Clash zero-MV vs empty-library fix, Bello, control/supertypes, and Duel
//!   Commander / curve hints.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::commander::{CardDef, CommanderLegality, CommanderPairingKind, CommanderTracker};
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    DebtVerdict, HexproofFilter, ProtectionDomain, WardOutcome,
};
use ef_mtg_rules::g161_planeswalkers_triggers_mana_crew::CrewCandidate;
use ef_mtg_rules::g171_counters_exile_saga_commander::{
    BattleCombatOutcome, CommanderMoveKind, CommanderMoveOutcome, CounterCreatureState,
    CounterStatusFlag, DiscoverCardSpec, ExileCastGateError, HideawayState, ImpulsiveExileCard,
    OutlastError, PrototypeCastMode, PrototypeSpec, SupportError, activate_adapt,
    activate_monstrosity, activate_outlast, apply_bolster, apply_support,
    evaluate_battle_combat_status, identity_from_colors, prototype_off_battlefield_mv,
    record_single_commander_hit, resolve_commander_move, resolve_discover, resolve_prototype_cast,
    trigger_renown, validate_pair_and_identity,
};
use ef_mtg_rules::g172_vehicles_time_layers_split::{
    CumulativeUpkeepState, EchoState, FadingState, ModalCastError, ModalSpellSpec, OmenCastChoice,
    StationError, StationState, UpkeepSurvival, VanishingState, blood_moon_effect,
    dryad_all_basic_types_effects, evaluate_layer4_layer5, painters_servant_effect,
    resolve_omen_cast, urborg_swamp_effect, validate_modal_cast,
};
use ef_mtg_rules::g173_triggers_copies_casting_sba::{
    CastTimingKind, CastingRuleError, CreatureSbaVerdict, DelayedTrigger, InterveningIfVerdict,
    LegendRuleError, PlayerLossCheckInput, ReflexiveTriggerVerdict, apply_trigger_doublers,
    assign_trample_deathtouch_damage, compute_cr601_2f_total_generic, compute_gravestorm_copies,
    evaluate_creature_sba, evaluate_intervening_if, evaluate_simultaneous_losses,
    fire_delayed_triggers, lifo_spell_resolution_order, resolve_free_cast_x,
    resolve_legend_rule_multi_copy, resolve_reflexive_trigger, validate_alternative_cost_count,
    validate_cast_timing,
};
use ef_mtg_rules::g176_targets_layers67_protection_planeswalker::{
    CombatRedirectOutcome, EmblemInteractionVerdict, IndestructibleRemovalKind,
    IndestructibleVerdict, LoyaltyActivationOutcome, ModalTargetLegality, SagaBloodMoonVerdict,
    ShroudVerdict, TargetRedirectError, TargetResolutionVerdict, activate_pw_loyalty_ability,
    apply_layer7c_counters, apply_layer7d_switch, check_hexproof_wave_u,
    check_protection_debt_wave_u, check_ward_wave_u, emblem_survives_board_wipe,
    evaluate_indestructible_removal, evaluate_saga_under_blood_moon, redirect_combat_damage_to_pw,
    redirect_single_target_cr115_7, resolve_spell_targets_cr608_2b, shroud_blocks_targeting,
    validate_modal_targets,
};
use ef_mtg_rules::g177_ring_counterspell_mutate_freeze::{
    CounterspellOutcome, CounterspellTargetKind, FreezeAndStunState, MutateComponentRecord,
    MutateLtbContext, MutateLtbEffectKind, TriggeredAnimationState, WaveVRingTracker,
    evaluate_counterspell_cr701_5, resolve_mutate_ltb_cr727_3c, validate_choose_two_mode_cast,
    validate_multi_mode_cast, validate_single_mode_cast,
};
use ef_mtg_rules::g178_incubate_offspring_clash_duel::{
    BelloPermanentSpec, ClashChoice, ClashPlayerInput, ControlRecord, IncubateError,
    IncubatorTokenState, OffspringError, RainbowLandState, TopCardVisibility,
    check_exiled_card_subtype, check_top_card_revealed, compute_life_loss_hint,
    count_ability_instances_triggered, duel_commander_config, evaluate_bello_effect, has_supertype,
    is_under_control, resolve_clash_cr701_23, resolve_mutate_god_eternal_tuck,
    resolve_mutate_nightmare_shepherd, resolve_offspring_cast, select_one_random_mode,
    sort_hand_deterministic, suggest_land_count, transfer_control,
};
use ef_mtg_rules::layers::BaseCharacteristics;
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::zones::ZoneKind;
use ef_mtg_rules::{CardDefId, LossReason, ObjectId, PlayerId};

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn cdef(id: &str, name: &str, colors: &[Color]) -> CardDef {
    CardDef {
        id: CardDefId::new(id),
        name: name.to_owned(),
        color_identity: identity_from_colors(colors),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Partner,
        power_toughness: Some((2, 2)),
    }
}

fn s01_g171_monstrosity_and_adapt() -> String {
    let mut c = CounterCreatureState::new(ObjectId(1), PlayerId(1), 2, 2);
    assert!(activate_monstrosity(&mut c, 3));
    assert!(!activate_monstrosity(&mut c, 5));
    assert!(c.has_flag(CounterStatusFlag::Monstrous));
    assert!(!activate_adapt(&mut c, 2));
    let mut fresh = CounterCreatureState::new(ObjectId(2), PlayerId(1), 1, 1);
    assert!(activate_adapt(&mut fresh, 2));
    assert_eq!(fresh.effective_pt(), (3, 3));
    "s01:monstrous_adapt".to_owned()
}

fn s02_g171_renown_combat_gate() -> String {
    let mut c = CounterCreatureState::new(ObjectId(1), PlayerId(1), 2, 2);
    assert!(!trigger_renown(&mut c, 1, false));
    assert!(trigger_renown(&mut c, 1, true));
    assert!(!trigger_renown(&mut c, 1, true));
    assert_eq!(c.effective_pt(), (3, 3));
    "s02:renown".to_owned()
}

fn s03_g171_bolster_tie_break() -> String {
    let p1 = PlayerId(1);
    let mut cs = vec![
        CounterCreatureState::new(ObjectId(10), p1, 3, 3),
        CounterCreatureState::new(ObjectId(5), p1, 2, 2),
        CounterCreatureState::new(ObjectId(2), p1, 4, 2),
    ];
    assert_eq!(apply_bolster(&mut cs, p1, 2), Some(ObjectId(2)));
    assert_eq!(cs[2].effective_pt(), (6, 4));
    "s03:bolster".to_owned()
}

fn s04_g171_support_and_outlast_guards() -> String {
    let p1 = PlayerId(1);
    let mut cs = vec![
        CounterCreatureState::new(ObjectId(10), p1, 3, 3),
        CounterCreatureState::new(ObjectId(5), p1, 2, 2),
        CounterCreatureState::new(ObjectId(2), p1, 4, 2),
    ];
    assert_eq!(
        apply_support(&mut cs, ObjectId(10), 2, &[ObjectId(10)]),
        Err(SupportError::SelfTarget {
            source_id: ObjectId(10),
        })
    );
    assert_eq!(
        apply_support(&mut cs, ObjectId(10), 2, &[ObjectId(5), ObjectId(5)]),
        Err(SupportError::DuplicateTarget {
            target_id: ObjectId(5),
        })
    );
    assert_eq!(
        apply_support(&mut cs, ObjectId(10), 1, &[ObjectId(5), ObjectId(2)]),
        Err(SupportError::TooManyTargets {
            limit: 1,
            provided: 2,
        })
    );
    assert_eq!(
        apply_support(&mut cs, ObjectId(10), 2, &[ObjectId(5), ObjectId(2)]),
        Ok(2)
    );
    assert_eq!(
        activate_outlast(&mut cs[0], false),
        Err(OutlastError::NotSorcerySpeed)
    );
    assert_eq!(activate_outlast(&mut cs[0], true), Ok(1));
    assert_eq!(
        activate_outlast(&mut cs[0], true),
        Err(OutlastError::AlreadyTapped {
            object_id: ObjectId(10),
        })
    );
    "s04:support_outlast".to_owned()
}

fn s05_g171_hideaway_and_impulsive_exile() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut h = HideawayState::new(ObjectId(7), p1);
    assert!(matches!(
        h.cast_free(p2, true),
        Err(ExileCastGateError::NotOwner { .. })
    ));
    assert_eq!(
        h.cast_free(p1, false),
        Err(ExileCastGateError::ConditionUnmet)
    );
    assert_eq!(h.cast_free(p1, true), Ok(ObjectId(7)));
    assert!(matches!(
        h.cast_free(p1, true),
        Err(ExileCastGateError::AlreadyConsumed { .. })
    ));
    let mut imp = ImpulsiveExileCard::new(ObjectId(9), p1, 4);
    assert!(matches!(
        imp.play_or_cast(p1, 5),
        Err(ExileCastGateError::Expired { .. })
    ));
    assert_eq!(imp.play_or_cast(p1, 4), Ok(ObjectId(9)));
    "s05:hideaway_impulsive".to_owned()
}

fn s06_g171_discover_skips_lands_and_overcost() -> String {
    let lib = [
        DiscoverCardSpec {
            object_id: ObjectId(1),
            mana_value: 0,
            is_land: true,
        },
        DiscoverCardSpec {
            object_id: ObjectId(2),
            mana_value: 5,
            is_land: false,
        },
        DiscoverCardSpec {
            object_id: ObjectId(3),
            mana_value: 3,
            is_land: false,
        },
    ];
    let d_cast = resolve_discover(3, &lib, true);
    assert_eq!(d_cast.hit, Some(ObjectId(3)));
    assert_eq!(d_cast.hit_destination, Some(ZoneKind::Stack));
    assert_eq!(d_cast.bottomed_cards, vec![ObjectId(1), ObjectId(2)]);
    assert_eq!(
        resolve_discover(3, &lib, false).hit_destination,
        Some(ZoneKind::Hand)
    );
    assert_eq!(resolve_discover(2, &lib, true).hit, None);
    "s06:discover".to_owned()
}

fn s07_g171_prototype_and_battle_combat() -> String {
    let spec = PrototypeSpec {
        normal_mv: 7,
        normal_pt: (7, 5),
        proto_mv: 3,
        proto_pt: (3, 3),
        proto_colors: identity_from_colors(&[Color::White]),
    };
    assert_eq!(
        resolve_prototype_cast(spec, PrototypeCastMode::Normal).colors,
        ColorIdentity::EMPTY
    );
    assert_eq!(
        resolve_prototype_cast(spec, PrototypeCastMode::Prototyped).pt,
        (3, 3)
    );
    assert_eq!(prototype_off_battlefield_mv(spec), 7);
    assert_eq!(
        evaluate_battle_combat_status(true, false),
        BattleCombatOutcome::ContinuesAttackingBattle
    );
    assert_eq!(
        evaluate_battle_combat_status(true, true),
        BattleCombatOutcome::RemovedFromCombat
    );
    assert_eq!(
        evaluate_battle_combat_status(false, false),
        BattleCombatOutcome::RemovedFromCombat
    );
    "s07:proto_battle".to_owned()
}

fn s08_g171_commander_moves_pairing_and_damage() -> String {
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::FlickerImmediate, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Battlefield)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Dies, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Command)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Dies, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Graveyard)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::BouncedToHand, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Hand)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::TuckedToLibrary, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Command)
    );
    let id = validate_pair_and_identity(
        &cdef("a", "Partner A", &[Color::Blue]),
        &CommanderPairingKind::PartnerAny,
        &cdef("b", "Partner B", &[Color::Black]),
        &CommanderPairingKind::PartnerAny,
    )
    .expect("pair");
    assert_eq!(id.to_string(), "UB");
    let mut tr = CommanderTracker::new();
    assert_eq!(
        record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(1), 20),
        (20, false)
    );
    assert_eq!(
        record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(1), 1),
        (21, true)
    );
    "s08:cmdr_moves".to_owned()
}

fn s09_g172_station_guards_and_online() -> String {
    let mut st = StationState::new(ObjectId(1), 5);
    assert_eq!(
        st.activate_station(
            CrewCandidate {
                object_id: ObjectId(2),
                power: 3,
                is_creature: true,
                tapped: false,
                summoning_sick: false,
            },
            false,
            true,
        ),
        Err(StationError::NotSorcerySpeed)
    );
    assert_eq!(
        st.activate_station(
            CrewCandidate {
                object_id: ObjectId(1),
                power: 3,
                is_creature: true,
                tapped: false,
                summoning_sick: false,
            },
            true,
            true,
        ),
        Err(StationError::SelfTap {
            object_id: ObjectId(1),
        })
    );
    assert_eq!(
        st.activate_station(
            CrewCandidate {
                object_id: ObjectId(2),
                power: 3,
                is_creature: false,
                tapped: false,
                summoning_sick: false,
            },
            true,
            true,
        ),
        Err(StationError::NotCreature {
            object_id: ObjectId(2),
        })
    );
    assert_eq!(
        st.activate_station(
            CrewCandidate {
                object_id: ObjectId(2),
                power: 3,
                is_creature: true,
                tapped: true,
                summoning_sick: false,
            },
            true,
            true,
        ),
        Err(StationError::AlreadyTapped {
            object_id: ObjectId(2),
        })
    );
    assert_eq!(
        st.activate_station(
            CrewCandidate {
                object_id: ObjectId(2),
                power: 5,
                is_creature: true,
                tapped: false,
                summoning_sick: false,
            },
            true,
            true,
        ),
        Ok(5)
    );
    assert!(st.is_online());
    "s09:station".to_owned()
}

fn s10_g172_vanishing_vs_fading_upkeep() -> String {
    let mut v0 = VanishingState::new(0);
    assert_eq!(v0.tick_upkeep(), UpkeepSurvival::Stayed);
    let mut v1 = VanishingState::new(1);
    assert_eq!(v1.tick_upkeep(), UpkeepSurvival::Sacrificed);
    let mut f1 = FadingState::new(1);
    assert_eq!(f1.tick_upkeep(), UpkeepSurvival::Stayed);
    assert_eq!(f1.tick_upkeep(), UpkeepSurvival::Sacrificed);
    "s10:vanish_fade".to_owned()
}

fn s11_g172_echo_and_cumulative_upkeep() -> String {
    let mut echo = EchoState::entered();
    assert_eq!(echo.resolve_upkeep(true), UpkeepSurvival::Stayed);
    assert_eq!(echo.resolve_upkeep(false), UpkeepSurvival::Stayed);
    let mut cu = CumulativeUpkeepState::new(2);
    assert_eq!(cu.resolve_upkeep(5, true), (2, UpkeepSurvival::Stayed));
    assert_eq!(cu.resolve_upkeep(3, true), (4, UpkeepSurvival::Sacrificed));
    "s11:echo_cum".to_owned()
}

fn s12_g172_layer4_layer5_continuous_effects() -> String {
    let base = BaseCharacteristics {
        object_id: ObjectId(1),
        name: "Dual Land".to_owned(),
        controller: PlayerId(1),
        types: vec!["Land".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let mut effs = vec![
        blood_moon_effect(1, ObjectId(10), ObjectId(1), 1),
        urborg_swamp_effect(2, ObjectId(11), ObjectId(1), 2),
        painters_servant_effect(3, ObjectId(12), ObjectId(1), 3, Color::Blue),
    ];
    effs.extend(dryad_all_basic_types_effects(
        10,
        ObjectId(13),
        ObjectId(1),
        4,
    ));
    let (eff, _plan) = evaluate_layer4_layer5(&base, &effs, &[]);
    assert!(eff.types.iter().any(|t| t == "Mountain") && eff.types.iter().any(|t| t == "Swamp"));
    assert!(eff.colors.contains(Color::Blue));
    "s12:layer45".to_owned()
}

fn s13_g172_modal_escalate_and_omen() -> String {
    let mspec = ModalSpellSpec {
        total_modes: 3,
        min_choices: 1,
        max_choices: 3,
        allow_repeats: false,
        escalate_extra_per_mode: 2,
    };
    assert!(matches!(
        validate_modal_cast(mspec, &[], &[true, true, true]),
        Err(ModalCastError::InvalidModeCount { .. })
    ));
    assert!(matches!(
        validate_modal_cast(mspec, &[5], &[true, true, true]),
        Err(ModalCastError::ModeOutOfBounds { .. })
    ));
    assert!(matches!(
        validate_modal_cast(mspec, &[0, 0], &[true, true, true]),
        Err(ModalCastError::DuplicateModeNotAllowed { .. })
    ));
    assert!(matches!(
        validate_modal_cast(mspec, &[1], &[true, false, true]),
        Err(ModalCastError::IllegalModeTarget { index: 1 })
    ));
    assert_eq!(
        validate_modal_cast(mspec, &[0, 2], &[true, false, true])
            .expect("modal")
            .escalate_generic_due,
        2
    );
    let omen = resolve_omen_cast(5, 2, OmenCastChoice::Omen);
    assert_eq!(omen.zone_after_resolution, ZoneKind::Library);
    assert!(omen.shuffles_library);
    "s13:modal_omen".to_owned()
}

fn s14_g173_trample_deathtouch_zero_toughness_fix_cr702_19b() -> String {
    assert_eq!(assign_trample_deathtouch_damage(5, 0, true, true), (0, 5));
    assert_eq!(assign_trample_deathtouch_damage(5, 4, true, true), (1, 4));
    assert_eq!(assign_trample_deathtouch_damage(5, 4, false, true), (4, 1));
    assert_eq!(assign_trample_deathtouch_damage(5, 4, true, false), (5, 0));
    assert_eq!(assign_trample_deathtouch_damage(2, 5, false, true), (2, 0));
    assert_eq!(assign_trample_deathtouch_damage(0, 0, true, true), (0, 0));
    "s14:trample_dt_fix".to_owned()
}

fn s15_g173_gravestorm_lifo_and_triggers() -> String {
    assert_eq!(compute_gravestorm_copies(4), 4);
    assert_eq!(
        lifo_spell_resolution_order(ObjectId(1), &[ObjectId(2), ObjectId(3)]),
        vec![ObjectId(3), ObjectId(2), ObjectId(1)]
    );
    assert_eq!(
        evaluate_intervening_if(false, true),
        InterveningIfVerdict::DidNotTrigger
    );
    assert_eq!(
        evaluate_intervening_if(true, false),
        InterveningIfVerdict::FizzledOnResolution
    );
    assert_eq!(
        evaluate_intervening_if(true, true),
        InterveningIfVerdict::Resolved
    );
    let mut delayed = [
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
    assert_eq!(
        resolve_reflexive_trigger(false),
        ReflexiveTriggerVerdict::DeclinedCost
    );
    assert_eq!(
        resolve_reflexive_trigger(true),
        ReflexiveTriggerVerdict::TriggeredOnStack
    );
    assert_eq!(apply_trigger_doublers(2, 2), 6);
    "s15:triggers_lifo".to_owned()
}

fn s16_g173_casting_timing_trinisphere_and_x() -> String {
    assert_eq!(
        validate_cast_timing(CastTimingKind::Sorcery, false, false, false),
        Err(CastingRuleError::RequiresSorcerySpeed)
    );
    assert_eq!(
        validate_cast_timing(CastTimingKind::Sorcery, false, true, false),
        Ok(())
    );
    assert_eq!(
        validate_cast_timing(CastTimingKind::Instant, true, true, true),
        Err(CastingRuleError::CastingProhibited)
    );
    assert_eq!(
        validate_alternative_cost_count(2),
        Err(CastingRuleError::MultipleAlternativeCosts { count: 2 })
    );
    assert_eq!(resolve_free_cast_x(true, 7), 0);
    assert_eq!(resolve_free_cast_x(false, 7), 7);
    assert_eq!(compute_cr601_2f_total_generic(1, 1, 5, 1, true), 2);
    "s16:cast_cost".to_owned()
}

fn s17_g173_creature_sba_legend_and_losses() -> String {
    assert_eq!(
        evaluate_creature_sba(0, 0, true, false),
        CreatureSbaVerdict::ZeroToughnessGraveyard
    );
    assert_eq!(
        evaluate_creature_sba(5, 1, false, true),
        CreatureSbaVerdict::DestroyedByDamage
    );
    assert_eq!(
        resolve_legend_rule_multi_copy(&[ObjectId(1), ObjectId(2)], ObjectId(9)),
        Err(LegendRuleError::InvalidSurvivor {
            survivor: ObjectId(9),
        })
    );
    assert_eq!(
        resolve_legend_rule_multi_copy(&[ObjectId(1), ObjectId(2)], ObjectId(1)),
        Ok(vec![ObjectId(2)])
    );
    let losses = evaluate_simultaneous_losses(&[PlayerLossCheckInput {
        player: PlayerId(1),
        life: 5,
        poison_counters: 10,
        drew_from_empty_library: false,
    }]);
    assert_eq!(losses, vec![(PlayerId(1), LossReason::LethalPoison)]);
    "s17:sba_legend".to_owned()
}

fn s18_g176_fizzle_partial_and_redirect() -> String {
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[]),
        TargetResolutionVerdict::ResolvedTargetless
    );
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[true, true]),
        TargetResolutionVerdict::ResolvedAll
    );
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[true, false]),
        TargetResolutionVerdict::ResolvedPartially
    );
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[false, false]),
        TargetResolutionVerdict::FizzledAllIllegal
    );
    assert_eq!(
        redirect_single_target_cr115_7(2, ObjectId(1), ObjectId(2), true),
        Err(TargetRedirectError::NotSingleTarget { target_count: 2 })
    );
    assert_eq!(
        redirect_single_target_cr115_7(1, ObjectId(1), ObjectId(1), true),
        Err(TargetRedirectError::SameTargetNoChange {
            target_id: ObjectId(1),
        })
    );
    assert_eq!(
        redirect_single_target_cr115_7(1, ObjectId(1), ObjectId(2), false),
        Err(TargetRedirectError::IllegalNewTarget {
            target_id: ObjectId(2),
        })
    );
    assert_eq!(
        redirect_single_target_cr115_7(1, ObjectId(1), ObjectId(2), true),
        Ok(ObjectId(2))
    );
    "s18:fizzle_redirect".to_owned()
}

fn s19_g176_modal_targets_and_layer7cd() -> String {
    assert_eq!(
        validate_modal_targets(&[false, false], 1),
        ModalTargetLegality::IllegalNoTargets
    );
    assert_eq!(
        validate_modal_targets(&[true, false], 2),
        ModalTargetLegality::InsufficientLegalModes {
            required: 2,
            available: 1,
        }
    );
    assert_eq!(
        apply_layer7d_switch(apply_layer7c_counters((2, 4), 3, 1)),
        (6, 4)
    );
    "s19:modal_l7cd".to_owned()
}

fn s20_g176_shroud_prot_hexproof_ward_indestructible() -> String {
    assert_eq!(
        shroud_blocks_targeting(true),
        ShroudVerdict::BlockedByShroud
    );
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::Destroy),
        IndestructibleVerdict::Survives
    );
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::Exile),
        IndestructibleVerdict::LeavesBattlefield
    );
    assert_eq!(
        check_protection_debt_wave_u(true, ProtectionDomain::Damage),
        DebtVerdict::DamagePrevented
    );
    assert!(check_hexproof_wave_u(
        &HexproofFilter::All,
        true,
        ColorIdentity::EMPTY,
        &["Creature"],
    ));
    assert_eq!(
        check_ward_wave_u(false, true),
        WardOutcome::BypassedUncounterable
    );
    "s20:prot_ind".to_owned()
}

fn s21_g176_pw_loyalty_emblem_saga_and_redirect() -> String {
    assert_eq!(
        activate_pw_loyalty_ability(2, -3, false, false),
        LoyaltyActivationOutcome::RejectedInsufficientLoyalty
    );
    assert_eq!(
        activate_pw_loyalty_ability(2, 1, true, false),
        LoyaltyActivationOutcome::RejectedAlreadyActivated
    );
    assert_eq!(
        activate_pw_loyalty_ability(2, -2, true, true),
        LoyaltyActivationOutcome::Activated { new_loyalty: 0 }
    );
    assert_eq!(
        emblem_survives_board_wipe(),
        EmblemInteractionVerdict::ImmuneInCommandZone
    );
    assert_eq!(
        evaluate_saga_under_blood_moon(true, true, true),
        SagaBloodMoonVerdict::SacrificedZeroFinalChapter
    );
    assert_eq!(
        redirect_combat_damage_to_pw(5, 3, true),
        CombatRedirectOutcome::RedirectedToPlaneswalker {
            pw_damage: 3,
            player_damage: 2,
        }
    );
    "s21:pw_saga_redir".to_owned()
}

fn s22_g177_ring_tempts_all_four_tiers() -> String {
    let mut ring = WaveVRingTracker::new();
    let s1 = ring.tempt(Some(ObjectId(1)));
    assert!(s1.bearer_is_legendary && !s1.attack_loot_unlocked);
    assert!(!ring.can_block_bearer(3, 2));
    let _ = ring.tempt(Some(ObjectId(1)));
    assert!(ring.on_bearer_attacks(ObjectId(1)));
    let _ = ring.tempt(Some(ObjectId(1)));
    assert!(ring.on_bearer_becomes_blocked(ObjectId(1)));
    let s4 = ring.tempt(Some(ObjectId(1)));
    assert_eq!(s4.unlocked_tier, 4);
    assert_eq!(ring.on_bearer_combat_damage_player(ObjectId(1)), 3);
    assert!(ring.clear_bearer_if_matches(ObjectId(1)));
    "s22:ring_4tiers".to_owned()
}

fn s23_g177_counterspell_cr701_5_matrix() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::PermanentOnBattlefield, false, false),
        CounterspellOutcome::FizzledIllegalTarget
    );
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::SpellOnStack, true, false),
        CounterspellOutcome::BypassedUncounterable
    );
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::AbilityOnStack, false, true),
        CounterspellOutcome::CounteredToExile
    );
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::SpellOnStack, false, false),
        CounterspellOutcome::CounteredToGraveyard
    );
    "s23:counterspell".to_owned()
}

fn s24_g177_mutate_ltb_persist_undying_broodmoth() -> String {
    let comps = [
        MutateComponentRecord {
            object_id: ObjectId(1),
            is_token: false,
        },
        MutateComponentRecord {
            object_id: ObjectId(2),
            is_token: true,
        },
        MutateComponentRecord {
            object_id: ObjectId(3),
            is_token: false,
        },
    ];
    let ctx = MutateLtbContext {
        plus_one_counters: 0,
        minus_one_counters: 0,
        had_flying: false,
        condition_met: true,
    };
    let persist = resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::Persist, ctx);
    assert_eq!(persist.components_moved, vec![ObjectId(1), ObjectId(3)]);
    assert_eq!(persist.added_minus_one_counters, 1);
    let undying = resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::Undying, ctx);
    assert_eq!(undying.added_plus_one_counters, 1);
    let moth = resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::LuminousBroodmoth, ctx);
    assert!(moth.granted_flying);
    "s24:mutate_return".to_owned()
}

fn s25_g177_mutate_ltb_vat_symbiote_conditional() -> String {
    let comps = [
        MutateComponentRecord {
            object_id: ObjectId(1),
            is_token: false,
        },
        MutateComponentRecord {
            object_id: ObjectId(2),
            is_token: true,
        },
    ];
    let ctx_false = MutateLtbContext {
        plus_one_counters: 1,
        minus_one_counters: 1,
        had_flying: true,
        condition_met: false,
    };
    let vat = resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::MimicVatImprint, ctx_false);
    assert_eq!(vat.destination, ZoneKind::Exile);
    assert_eq!(vat.imprinted_cards, vec![ObjectId(1)]);
    let sym = resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::SymbioteToHand, ctx_false);
    assert_eq!(sym.destination, ZoneKind::Hand);
    let cond =
        resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::ConditionalReturn, ctx_false);
    assert_eq!(cond.destination, ZoneKind::Graveyard);
    "s25:mutate_vat_sym".to_owned()
}

fn s26_g177_freeze_stun_and_triggered_animation() -> String {
    let mut fs = FreezeAndStunState::new(true);
    fs.add_freeze(1);
    fs.add_stun(1);
    assert!(!fs.process_untap_step());
    assert_eq!(fs.freeze_turns, 0);
    assert_eq!(fs.stun_counters, 1);
    assert!(!fs.process_untap_step());
    assert_eq!(fs.stun_counters, 0);
    assert!(fs.process_untap_step());
    assert!(!fs.tapped);
    let mut anim = TriggeredAnimationState::new();
    anim.trigger_animate(5, 4);
    assert!(anim.is_creature && anim.has_trample_and_haste);
    anim.cleanup_end_of_turn();
    assert!(!anim.is_creature);
    "s26:freeze_stun_anim".to_owned()
}

fn s27_g177_modal_wrappers() -> String {
    assert!(validate_single_mode_cast(3, 1, &[true, true, true]).is_ok());
    assert!(validate_multi_mode_cast(2, &[0, 0, 1], true, &[true, true]).is_ok());
    assert!(validate_choose_two_mode_cast(3, &[0, 2], false, &[true, false, true]).is_ok());
    "s27:modal_wrappers".to_owned()
}

fn s28_g178_incubate_and_offspring() -> String {
    let mut inc = IncubatorTokenState::incubate(ObjectId(1), 4);
    assert_eq!(
        inc.transform(1),
        Err(IncubateError::InsufficientMana { available: 1 })
    );
    assert_eq!(inc.transform(2), Ok((4, 4)));
    assert_eq!(
        inc.transform(2),
        Err(IncubateError::AlreadyTransformed {
            object_id: ObjectId(1),
        })
    );
    assert_eq!(
        resolve_offspring_cast(2, 2, true, 3),
        Err(OffspringError::InsufficientMana {
            required: 4,
            available: 3,
        })
    );
    assert_eq!(
        resolve_offspring_cast(2, 2, true, 4)
            .expect("offspring")
            .token_pt,
        Some((1, 1))
    );
    "s28:incubate_offspring".to_owned()
}

fn s29_g178_nightmare_shepherd_and_god_eternal_tuck() -> String {
    let comps = [
        MutateComponentRecord {
            object_id: ObjectId(1),
            is_token: false,
        },
        MutateComponentRecord {
            object_id: ObjectId(2),
            is_token: true,
        },
        MutateComponentRecord {
            object_id: ObjectId(3),
            is_token: false,
        },
    ];
    let ns = resolve_mutate_nightmare_shepherd(&comps, ObjectId(99));
    assert_eq!(ns.exiled_cards, vec![ObjectId(1), ObjectId(3)]);
    assert_eq!(ns.token_copies_created, vec![ObjectId(99)]);
    let tuck = resolve_mutate_god_eternal_tuck(&comps, &[ObjectId(10), ObjectId(11), ObjectId(12)]);
    assert_eq!(
        tuck,
        vec![
            ObjectId(10),
            ObjectId(11),
            ObjectId(1),
            ObjectId(3),
            ObjectId(12),
        ]
    );
    "s29:mutate_shep_tuck".to_owned()
}

fn s30_g178_clash_zero_mv_land_beats_empty_library_cr701_23d() -> String {
    let a = ClashPlayerInput {
        player: PlayerId(1),
        revealed_mv: Some(0),
        choice: ClashChoice::PutOnBottom,
        library_top_first: &[ObjectId(1), ObjectId(2)],
    };
    let b = ClashPlayerInput {
        player: PlayerId(2),
        revealed_mv: None,
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[],
    };
    let out_ab = resolve_clash_cr701_23(&a, &b);
    assert_eq!(out_ab.winner, Some(PlayerId(1)));
    assert_eq!(out_ab.library_after_a, vec![ObjectId(2), ObjectId(1)]);
    assert_eq!(resolve_clash_cr701_23(&b, &a).winner, Some(PlayerId(1)));
    assert_eq!(
        check_top_card_revealed(TopCardVisibility::RevealedToAll, 0),
        None
    );
    assert!(check_exiled_card_subtype(&["Goblin", "Wizard"], "wizard"));
    assert_eq!(
        sort_hand_deterministic(&["Z", "A", "M"]),
        vec!["A", "M", "Z"]
    );
    "s30:clash_fix".to_owned()
}

fn s31_g178_bello_control_supertype_and_instances() -> String {
    let bspec = BelloPermanentSpec {
        object_id: ObjectId(5),
        is_artifact_or_enchantment: true,
        is_equipment_or_aura: false,
        mana_value: 4,
        is_controllers_turn: true,
    };
    let b = evaluate_bello_effect(bspec);
    assert!(b.is_animated && b.power == 4 && b.added_subtype == Some("Elemental"));
    let mut ctrl = ControlRecord {
        object_id: ObjectId(5),
        owner: PlayerId(1),
        controller: PlayerId(1),
    };
    transfer_control(&mut ctrl, PlayerId(2));
    assert!(is_under_control(ctrl, PlayerId(2)));
    assert!(has_supertype(&["Legendary", "Snow"], "legendary"));
    assert_eq!(count_ability_instances_triggered(3, 2), 6);
    "s31:bello_ctrl".to_owned()
}

fn s32_g178_duel_commander_random_mode_rainbow_and_hints() -> String {
    let dc = duel_commander_config();
    assert_eq!(dc.starting_life, 20);
    assert_eq!(dc.commander_damage_lethal, 21);
    assert_eq!(select_one_random_mode(0, 1), None);
    assert_eq!(select_one_random_mode(3, 7), select_one_random_mode(3, 7));
    let rl = RainbowLandState {
        base_colors: vec![Color::Green],
        aura_any_color: true,
    };
    assert!(rl.can_produce_color(Color::Blue));
    assert!(compute_life_loss_hint(&[2, 3], 5).meets_threshold);
    assert!(suggest_land_count(30, 100) >= 35);
    "s32:duel_hints".to_owned()
}

#[test]
fn g214_1_g171_g178_comprehensive_rules_matrix() {
    let outcomes = vec![
        s01_g171_monstrosity_and_adapt(),
        s02_g171_renown_combat_gate(),
        s03_g171_bolster_tie_break(),
        s04_g171_support_and_outlast_guards(),
        s05_g171_hideaway_and_impulsive_exile(),
        s06_g171_discover_skips_lands_and_overcost(),
        s07_g171_prototype_and_battle_combat(),
        s08_g171_commander_moves_pairing_and_damage(),
        s09_g172_station_guards_and_online(),
        s10_g172_vanishing_vs_fading_upkeep(),
        s11_g172_echo_and_cumulative_upkeep(),
        s12_g172_layer4_layer5_continuous_effects(),
        s13_g172_modal_escalate_and_omen(),
        s14_g173_trample_deathtouch_zero_toughness_fix_cr702_19b(),
        s15_g173_gravestorm_lifo_and_triggers(),
        s16_g173_casting_timing_trinisphere_and_x(),
        s17_g173_creature_sba_legend_and_losses(),
        s18_g176_fizzle_partial_and_redirect(),
        s19_g176_modal_targets_and_layer7cd(),
        s20_g176_shroud_prot_hexproof_ward_indestructible(),
        s21_g176_pw_loyalty_emblem_saga_and_redirect(),
        s22_g177_ring_tempts_all_four_tiers(),
        s23_g177_counterspell_cr701_5_matrix(),
        s24_g177_mutate_ltb_persist_undying_broodmoth(),
        s25_g177_mutate_ltb_vat_symbiote_conditional(),
        s26_g177_freeze_stun_and_triggered_animation(),
        s27_g177_modal_wrappers(),
        s28_g178_incubate_and_offspring(),
        s29_g178_nightmare_shepherd_and_god_eternal_tuck(),
        s30_g178_clash_zero_mv_land_beats_empty_library_cr701_23d(),
        s31_g178_bello_control_supertype_and_instances(),
        s32_g178_duel_commander_random_mode_rainbow_and_hints(),
    ];
    assert_eq!(outcomes.len(), 32);
    let transcript = outcomes.join("|");
    let digest = fnv1a_64(transcript.as_bytes());
    const EXPECTED_DIGEST: u64 = 0x9167_cd8c_de98_ca47;
    assert_eq!(
        digest, EXPECTED_DIGEST,
        "G214.1 digest drift: transcript={transcript}"
    );
    println!("G214_1_DIGEST=0x{digest:016x} SCENARIOS={}", outcomes.len());
}
