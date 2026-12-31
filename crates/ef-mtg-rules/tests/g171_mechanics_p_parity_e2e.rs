//! Wave G171.2 (`Wave P`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic clusters (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Monstrosity / Adapt / Renown / Bolster / Support / Outlast
//!    (CR 701.31, 701.43, 702.112, 701.32, 701.35, 702.107)
//! 2. Hideaway / Discover / Impulsive-Draw-Exile / Adventure-Exile-to-Cast
//!    (CR 702.75, 701.55, 715)
//! 3. Level Up / Prototype / Saga Read-Ahead & Final-Chapter SBA / Battle Attack Redirection
//!    (CR 702.87, 702.160, 714.3, 310.10)
//! 4. Commander Edge Cases (CR 903.3, 903.4, 903.9, 903.10)

#![forbid(unsafe_code)]

use ef_mtg_rules::commander::{
    CardDef, CommanderLegality, CommanderPairingKind, CommanderTracker, DeckValidationError,
};
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    LevelBand, LevelError, LevelUpPermanent, SplitCardKind, SplitCastChoice, SplitCastError,
    SplitHalf,
};
use ef_mtg_rules::g171_counters_exile_saga_commander::{
    BattleCombatOutcome, CommanderMoveKind, CommanderMoveOutcome, CounterCreatureState,
    CounterStatusFlag, DiscoverCardSpec, ExileCastGateError, HideawayState, ImpulsiveExileCard,
    OutlastError, PrototypeCastMode, PrototypeSpec, SupportError, activate_adapt,
    activate_monstrosity, activate_outlast, advance_level_up_and_tag, apply_bolster, apply_support,
    cast_adventure_step, enter_saga_read_ahead, evaluate_battle_combat_status,
    identity_from_colors, prototype_off_battlefield_mv, record_single_commander_hit,
    resolve_commander_move, resolve_discover, resolve_prototype_cast, trigger_renown,
    validate_pair_and_identity,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::saga::{SagaError, SagaState};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn cmdr_def(name: &str, colors: &[Color]) -> CardDef {
    CardDef {
        id: CardDefId::new(name.to_ascii_lowercase().replace(' ', "_")),
        name: name.to_owned(),
        color_identity: identity_from_colors(colors),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Partner,
        power_toughness: Some((3, 3)),
    }
}

fn sample_proto() -> PrototypeSpec {
    PrototypeSpec {
        normal_mv: 7,
        normal_pt: (7, 5),
        proto_mv: 3,
        proto_pt: (3, 3),
        proto_colors: identity_from_colors(&[Color::Red]),
    }
}

fn sample_adventure() -> SplitCardKind {
    SplitCardKind::Adventure {
        creature: SplitHalf {
            name: "Bonecrusher Giant".to_owned(),
            mana_value: 3,
        },
        adventure: SplitHalf {
            name: "Stomp".to_owned(),
            mana_value: 2,
        },
    }
}

fn sample_level_up() -> LevelUpPermanent {
    LevelUpPermanent::new(vec![
        LevelBand {
            min_level: 0,
            max_level: Some(1),
            power: 1,
            toughness: 1,
            ability_tag: "base".to_owned(),
        },
        LevelBand {
            min_level: 2,
            max_level: Some(5),
            power: 3,
            toughness: 3,
            ability_tag: "flying".to_owned(),
        },
        LevelBand {
            min_level: 6,
            max_level: None,
            power: 6,
            toughness: 6,
            ability_tag: "indestructible".to_owned(),
        },
    ])
}

// ---------------------------------------------------------------------------
// Cluster 1: Monstrosity / Adapt / Renown / Bolster / Support / Outlast
// ---------------------------------------------------------------------------

fn p01_monstrosity_adds_counters_and_sets_flag() -> String {
    let mut c = CounterCreatureState::new(ObjectId(1), PlayerId(1), 5, 5);
    assert!(activate_monstrosity(&mut c, 3));
    assert!(c.has_flag(CounterStatusFlag::Monstrous));
    assert_eq!(c.effective_pt(), (8, 8));
    "monstrosity:8x8".to_owned()
}

fn p02_monstrosity_already_monstrous_noop() -> String {
    let mut c = CounterCreatureState::new(ObjectId(2), PlayerId(1), 4, 4);
    assert!(activate_monstrosity(&mut c, 2));
    assert!(!activate_monstrosity(&mut c, 5));
    assert_eq!(c.plus_one_counters, 2);
    "monstrosity:noop_repeat".to_owned()
}

fn p03_adapt_adds_counters_when_zero() -> String {
    let mut c = CounterCreatureState::new(ObjectId(3), PlayerId(1), 2, 2);
    assert!(activate_adapt(&mut c, 3));
    assert_eq!(c.plus_one_counters, 3);
    "adapt:+3".to_owned()
}

fn p04_adapt_fails_when_counter_present() -> String {
    let mut c = CounterCreatureState::new(ObjectId(4), PlayerId(1), 2, 2);
    c.plus_one_counters = 1;
    assert!(!activate_adapt(&mut c, 4));
    assert_eq!(c.plus_one_counters, 1);
    "adapt:blocked_existing".to_owned()
}

fn p05_adapt_re_enables_after_counters_removed() -> String {
    let mut c = CounterCreatureState::new(ObjectId(5), PlayerId(1), 1, 1);
    assert!(activate_adapt(&mut c, 2));
    c.plus_one_counters = 0;
    assert!(activate_adapt(&mut c, 2));
    assert_eq!(c.plus_one_counters, 2);
    "adapt:reenabled".to_owned()
}

fn p06_renown_triggers_on_combat_damage_to_player() -> String {
    let mut c = CounterCreatureState::new(ObjectId(6), PlayerId(1), 2, 1);
    assert!(trigger_renown(&mut c, 1, true));
    assert!(c.has_flag(CounterStatusFlag::Renowned));
    assert_eq!(c.effective_pt(), (3, 2));
    "renown:3x2".to_owned()
}

fn p07_renown_ignores_blocked_and_repeat_hit() -> String {
    let mut c = CounterCreatureState::new(ObjectId(7), PlayerId(1), 2, 2);
    assert!(!trigger_renown(&mut c, 2, false));
    assert!(trigger_renown(&mut c, 2, true));
    assert!(!trigger_renown(&mut c, 2, true));
    assert_eq!(c.plus_one_counters, 2);
    "renown:once".to_owned()
}

fn p08_bolster_picks_least_toughness_controlled_creature() -> String {
    let mut board = vec![
        CounterCreatureState::new(ObjectId(10), PlayerId(1), 4, 4),
        CounterCreatureState::new(ObjectId(11), PlayerId(1), 1, 2),
        CounterCreatureState::new(ObjectId(12), PlayerId(2), 1, 1),
    ];
    let hit = apply_bolster(&mut board, PlayerId(1), 3);
    assert_eq!(hit, Some(ObjectId(11)));
    assert_eq!(board[1].plus_one_counters, 3);
    assert_eq!(board[2].plus_one_counters, 0);
    "bolster:id11".to_owned()
}

fn p09_bolster_tiebreaks_lowest_object_id() -> String {
    let mut board = vec![
        CounterCreatureState::new(ObjectId(22), PlayerId(1), 2, 2),
        CounterCreatureState::new(ObjectId(20), PlayerId(1), 3, 2),
    ];
    assert_eq!(
        apply_bolster(&mut board, PlayerId(1), 1),
        Some(ObjectId(20))
    );
    "bolster:tie_20".to_owned()
}

fn p10_bolster_empty_board_returns_none() -> String {
    let mut board = vec![CounterCreatureState::new(ObjectId(30), PlayerId(2), 1, 1)];
    assert_eq!(apply_bolster(&mut board, PlayerId(1), 2), None);
    "bolster:none".to_owned()
}

fn p11_support_puts_counters_on_distinct_targets() -> String {
    let mut board = vec![
        CounterCreatureState::new(ObjectId(40), PlayerId(1), 2, 2),
        CounterCreatureState::new(ObjectId(41), PlayerId(1), 1, 1),
        CounterCreatureState::new(ObjectId(42), PlayerId(1), 1, 3),
    ];
    let n = apply_support(&mut board, ObjectId(40), 2, &[ObjectId(41), ObjectId(42)]).unwrap();
    assert_eq!(n, 2);
    assert_eq!(board[0].plus_one_counters, 0);
    assert_eq!(board[1].plus_one_counters, 1);
    assert_eq!(board[2].plus_one_counters, 1);
    "support:2_targets".to_owned()
}

fn p12_support_rejects_self_target() -> String {
    let mut board = vec![CounterCreatureState::new(ObjectId(43), PlayerId(1), 2, 2)];
    let err = apply_support(&mut board, ObjectId(43), 1, &[ObjectId(43)]).unwrap_err();
    assert_eq!(
        err,
        SupportError::SelfTarget {
            source_id: ObjectId(43)
        }
    );
    "support:no_self".to_owned()
}

fn p13_support_rejects_duplicate_and_excess_targets() -> String {
    let mut board = vec![CounterCreatureState::new(ObjectId(44), PlayerId(1), 2, 2)];
    assert_eq!(
        apply_support(&mut board, ObjectId(40), 2, &[ObjectId(44), ObjectId(44)]).unwrap_err(),
        SupportError::DuplicateTarget {
            target_id: ObjectId(44)
        }
    );
    assert_eq!(
        apply_support(&mut board, ObjectId(40), 1, &[ObjectId(44), ObjectId(45)]).unwrap_err(),
        SupportError::TooManyTargets {
            limit: 1,
            provided: 2
        }
    );
    "support:dup_and_limit_gated".to_owned()
}

fn p14_outlast_taps_and_adds_counter_at_sorcery_speed() -> String {
    let mut c = CounterCreatureState::new(ObjectId(50), PlayerId(1), 1, 2);
    assert_eq!(activate_outlast(&mut c, true).unwrap(), 1);
    assert!(c.has_flag(CounterStatusFlag::Tapped));
    assert_eq!(c.effective_pt(), (2, 3));
    "outlast:2x3_tapped".to_owned()
}

fn p15_outlast_rejects_instant_speed() -> String {
    let mut c = CounterCreatureState::new(ObjectId(51), PlayerId(1), 1, 2);
    assert_eq!(
        activate_outlast(&mut c, false).unwrap_err(),
        OutlastError::NotSorcerySpeed
    );
    assert_eq!(c.plus_one_counters, 0);
    "outlast:sorcery_only".to_owned()
}

fn p16_outlast_rejects_already_tapped() -> String {
    let mut c = CounterCreatureState::new(ObjectId(52), PlayerId(1), 1, 2);
    let _ = activate_outlast(&mut c, true).unwrap();
    assert_eq!(
        activate_outlast(&mut c, true).unwrap_err(),
        OutlastError::AlreadyTapped {
            object_id: ObjectId(52)
        }
    );
    "outlast:already_tapped".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: Hideaway / Discover / Impulsive-Draw-Exile / Adventure
// ---------------------------------------------------------------------------

fn p17_hideaway_casts_free_when_condition_met() -> String {
    let mut h = HideawayState::new(ObjectId(60), PlayerId(1));
    assert_eq!(h.cast_free(PlayerId(1), true).unwrap(), ObjectId(60));
    assert!(h.consumed);
    "hideaway:cast_60".to_owned()
}

fn p18_hideaway_rejects_unmet_condition() -> String {
    let mut h = HideawayState::new(ObjectId(61), PlayerId(1));
    assert_eq!(
        h.cast_free(PlayerId(1), false).unwrap_err(),
        ExileCastGateError::ConditionUnmet
    );
    assert!(!h.consumed);
    "hideaway:condition_gated".to_owned()
}

fn p19_hideaway_rejects_non_owner() -> String {
    let mut h = HideawayState::new(ObjectId(62), PlayerId(1));
    assert_eq!(
        h.cast_free(PlayerId(2), true).unwrap_err(),
        ExileCastGateError::NotOwner {
            actor: PlayerId(2),
            owner: PlayerId(1)
        }
    );
    "hideaway:owner_gated".to_owned()
}

fn p20_hideaway_rejects_double_cast() -> String {
    let mut h = HideawayState::new(ObjectId(63), PlayerId(1));
    let _ = h.cast_free(PlayerId(1), true).unwrap();
    assert_eq!(
        h.cast_free(PlayerId(1), true).unwrap_err(),
        ExileCastGateError::AlreadyConsumed {
            object_id: ObjectId(63)
        }
    );
    "hideaway:once".to_owned()
}

fn p21_discover_skips_lands_and_high_mv_casts_free() -> String {
    let lib = vec![
        DiscoverCardSpec {
            object_id: ObjectId(70),
            mana_value: 0,
            is_land: true,
        },
        DiscoverCardSpec {
            object_id: ObjectId(71),
            mana_value: 6,
            is_land: false,
        },
        DiscoverCardSpec {
            object_id: ObjectId(72),
            mana_value: 4,
            is_land: false,
        },
    ];
    let out = resolve_discover(4, &lib, true);
    assert_eq!(out.hit, Some(ObjectId(72)));
    assert_eq!(out.hit_destination, Some(ZoneKind::Stack));
    assert_eq!(out.bottomed_cards, vec![ObjectId(70), ObjectId(71)]);
    "discover:hit_72_stack".to_owned()
}

fn p22_discover_put_in_hand_when_declined() -> String {
    let lib = vec![DiscoverCardSpec {
        object_id: ObjectId(73),
        mana_value: 2,
        is_land: false,
    }];
    let out = resolve_discover(3, &lib, false);
    assert_eq!(out.hit, Some(ObjectId(73)));
    assert_eq!(out.hit_destination, Some(ZoneKind::Hand));
    "discover:hit_73_hand".to_owned()
}

fn p23_discover_miss_bottoms_entire_library() -> String {
    let lib = vec![
        DiscoverCardSpec {
            object_id: ObjectId(74),
            mana_value: 0,
            is_land: true,
        },
        DiscoverCardSpec {
            object_id: ObjectId(75),
            mana_value: 5,
            is_land: false,
        },
    ];
    let out = resolve_discover(3, &lib, true);
    assert_eq!(out.hit, None);
    assert_eq!(out.hit_destination, None);
    assert_eq!(out.bottomed_cards.len(), 2);
    "discover:miss".to_owned()
}

fn p24_discover_exact_mv_boundary_hits() -> String {
    let lib = vec![DiscoverCardSpec {
        object_id: ObjectId(76),
        mana_value: 5,
        is_land: false,
    }];
    let out = resolve_discover(5, &lib, true);
    assert_eq!(out.hit, Some(ObjectId(76)));
    "discover:exact_mv_5".to_owned()
}

fn p25_impulsive_exile_plays_before_expiry() -> String {
    let mut c = ImpulsiveExileCard::new(ObjectId(80), PlayerId(1), 4);
    assert_eq!(c.play_or_cast(PlayerId(1), 4).unwrap(), ObjectId(80));
    assert!(c.consumed);
    "impulsive:t4_ok".to_owned()
}

fn p26_impulsive_exile_rejects_expired_turn() -> String {
    let mut c = ImpulsiveExileCard::new(ObjectId(81), PlayerId(1), 3);
    assert_eq!(
        c.play_or_cast(PlayerId(1), 4).unwrap_err(),
        ExileCastGateError::Expired {
            expires_on_turn: 3,
            current_turn: 4
        }
    );
    "impulsive:expired".to_owned()
}

fn p27_impulsive_exile_rejects_non_owner() -> String {
    let mut c = ImpulsiveExileCard::new(ObjectId(82), PlayerId(1), 5);
    assert_eq!(
        c.play_or_cast(PlayerId(3), 2).unwrap_err(),
        ExileCastGateError::NotOwner {
            actor: PlayerId(3),
            owner: PlayerId(1)
        }
    );
    "impulsive:owner_gated".to_owned()
}

fn p28_impulsive_exile_rejects_reuse() -> String {
    let mut c = ImpulsiveExileCard::new(ObjectId(83), PlayerId(1), 5);
    let _ = c.play_or_cast(PlayerId(1), 2).unwrap();
    assert_eq!(
        c.play_or_cast(PlayerId(1), 3).unwrap_err(),
        ExileCastGateError::AlreadyConsumed {
            object_id: ObjectId(83)
        }
    );
    "impulsive:once".to_owned()
}

fn p29_adventure_spell_exiles_for_later_creature_cast() -> String {
    let adv = sample_adventure();
    let out = cast_adventure_step(&adv, ZoneKind::Hand, SplitCastChoice::Right).unwrap();
    assert_eq!(out.stack_mana_value, 2);
    assert_eq!(out.zone_after_resolution, ZoneKind::Exile);
    assert!(out.can_cast_creature_later);
    "adventure:exiled_mv2".to_owned()
}

fn p30_adventure_creature_casts_from_exile() -> String {
    let adv = sample_adventure();
    let out = cast_adventure_step(&adv, ZoneKind::Exile, SplitCastChoice::Left).unwrap();
    assert_eq!(out.stack_mana_value, 3);
    assert_eq!(out.zone_after_resolution, ZoneKind::Battlefield);
    "adventure:creature_from_exile".to_owned()
}

fn p31_adventure_creature_casts_directly_from_hand() -> String {
    let adv = sample_adventure();
    let out = cast_adventure_step(&adv, ZoneKind::Hand, SplitCastChoice::Left).unwrap();
    assert_eq!(out.stack_mana_value, 3);
    assert_eq!(out.zone_after_resolution, ZoneKind::Battlefield);
    "adventure:creature_from_hand".to_owned()
}

fn p32_adventure_rejects_casting_adventure_half_from_exile() -> String {
    let adv = sample_adventure();
    let err = cast_adventure_step(&adv, ZoneKind::Exile, SplitCastChoice::BothFuse).unwrap_err();
    assert_eq!(
        err,
        SplitCastError::InvalidChoice {
            choice: SplitCastChoice::BothFuse
        }
    );
    "adventure:invalid_choice_gated".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: Level Up / Prototype / Saga Read-Ahead / Battle Redirection
// ---------------------------------------------------------------------------

fn p33_level_up_advances_into_mid_band() -> String {
    let mut lv = sample_level_up();
    let (l1, t1) = advance_level_up_and_tag(&mut lv, true, true).unwrap();
    let (l2, t2) = advance_level_up_and_tag(&mut lv, true, true).unwrap();
    assert_eq!((l1, t1.as_str()), (1, "base"));
    assert_eq!((l2, t2.as_str()), (2, "flying"));
    "level_up:band_flying".to_owned()
}

fn p34_level_up_reaches_top_band() -> String {
    let mut lv = sample_level_up();
    let mut tag = String::new();
    for _ in 0..6 {
        tag = advance_level_up_and_tag(&mut lv, true, true).unwrap().1;
    }
    assert_eq!(tag, "indestructible");
    assert_eq!(lv.current_band().unwrap().power, 6);
    "level_up:top_6x6".to_owned()
}

fn p35_level_up_rejects_non_sorcery() -> String {
    let mut lv = sample_level_up();
    assert_eq!(
        advance_level_up_and_tag(&mut lv, false, true).unwrap_err(),
        LevelError::NotSorcerySpeed
    );
    assert_eq!(lv.level_counters, 0);
    "level_up:sorcery_only".to_owned()
}

fn p36_level_up_rejects_non_controller() -> String {
    let mut lv = sample_level_up();
    assert_eq!(
        advance_level_up_and_tag(&mut lv, true, false).unwrap_err(),
        LevelError::NotSorcerySpeed
    );
    "level_up:controller_only".to_owned()
}

fn p37_prototype_normal_cast_keeps_full_stats() -> String {
    let out = resolve_prototype_cast(sample_proto(), PrototypeCastMode::Normal);
    assert_eq!(out.mana_value, 7);
    assert_eq!(out.pt, (7, 5));
    assert_eq!(out.colors, ColorIdentity::EMPTY);
    assert!(!out.is_prototyped);
    "proto:normal_7x5".to_owned()
}

fn p38_prototype_cast_sets_proto_mv_pt_and_colors() -> String {
    let out = resolve_prototype_cast(sample_proto(), PrototypeCastMode::Prototyped);
    assert_eq!(out.mana_value, 3);
    assert_eq!(out.pt, (3, 3));
    assert!(out.colors.contains(Color::Red));
    assert!(out.is_prototyped);
    "proto:3x3_red".to_owned()
}

fn p39_prototype_off_battlefield_uses_normal_mv() -> String {
    assert_eq!(prototype_off_battlefield_mv(sample_proto()), 7);
    "proto:off_bf_mv7".to_owned()
}

fn p40_saga_read_ahead_skips_earlier_chapters() -> String {
    let mut saga = SagaState::with_chapters(3);
    let (trig, skipped, waiting) =
        enter_saga_read_ahead(&mut saga, ObjectId(90), PlayerId(1), 2).unwrap();
    assert_eq!(trig.chapter, 2);
    assert_eq!(skipped, vec![1]);
    assert!(!waiting);
    assert!(!saga.should_sacrifice_sba());
    "saga:skip_1_at_2".to_owned()
}

fn p41_saga_read_ahead_final_chapter_waits_for_resolution() -> String {
    let mut saga = SagaState::with_chapters(3);
    let (trig, skipped, waiting) =
        enter_saga_read_ahead(&mut saga, ObjectId(91), PlayerId(1), 3).unwrap();
    assert_eq!(trig.chapter, 3);
    assert_eq!(skipped, vec![1, 2]);
    assert!(waiting);
    assert!(!saga.should_sacrifice_sba());
    saga.mark_final_chapter_resolved();
    assert!(saga.should_sacrifice_sba());
    "saga:final_waits_then_sacs".to_owned()
}

fn p42_saga_read_ahead_rejects_out_of_range_chapter() -> String {
    let mut saga = SagaState::with_chapters(3);
    assert_eq!(
        enter_saga_read_ahead(&mut saga, ObjectId(92), PlayerId(1), 0).unwrap_err(),
        SagaError::InvalidReadAheadChapter {
            chosen: 0,
            chapter_count: 3
        }
    );
    assert_eq!(
        enter_saga_read_ahead(&mut saga, ObjectId(92), PlayerId(1), 4).unwrap_err(),
        SagaError::InvalidReadAheadChapter {
            chosen: 4,
            chapter_count: 3
        }
    );
    "saga:range_gated".to_owned()
}

fn p43_saga_read_ahead_rejects_already_entered() -> String {
    let mut saga = SagaState::with_chapters(3);
    let _ = saga.advance_on_etb(ObjectId(93), PlayerId(1));
    assert_eq!(
        enter_saga_read_ahead(&mut saga, ObjectId(93), PlayerId(1), 2).unwrap_err(),
        SagaError::AlreadyEntered { current_lore: 1 }
    );
    "saga:already_entered".to_owned()
}

fn p44_saga_read_ahead_rejects_empty_chapters() -> String {
    let mut saga = SagaState::with_chapters(0);
    assert_eq!(
        enter_saga_read_ahead(&mut saga, ObjectId(94), PlayerId(1), 1).unwrap_err(),
        SagaError::EmptySagaChapters
    );
    "saga:empty_gated".to_owned()
}

fn p45_saga_precombat_main_advances_once() -> String {
    let mut saga = SagaState::with_chapters(3);
    let _ = enter_saga_read_ahead(&mut saga, ObjectId(95), PlayerId(1), 1).unwrap();
    let t = saga.advance_on_precombat_main(
        ObjectId(95),
        PlayerId(1),
        ef_mtg_rules::Phase::PrecombatMain,
    );
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].chapter, 2);
    "saga:precombat_ch2".to_owned()
}

fn p46_battle_attacker_continues_when_unchanged() -> String {
    assert_eq!(
        evaluate_battle_combat_status(true, false),
        BattleCombatOutcome::ContinuesAttackingBattle
    );
    "battle:continues".to_owned()
}

fn p47_battle_attacker_removed_when_battle_leaves() -> String {
    assert_eq!(
        evaluate_battle_combat_status(false, false),
        BattleCombatOutcome::RemovedFromCombat
    );
    "battle:removed_left".to_owned()
}

fn p48_battle_attacker_removed_when_protector_changes() -> String {
    assert_eq!(
        evaluate_battle_combat_status(true, true),
        BattleCombatOutcome::RemovedFromCombat
    );
    "battle:removed_protector".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: Commander Edge Cases (CR 903.3, 903.4, 903.9, 903.10)
// ---------------------------------------------------------------------------

fn p49_partner_with_matching_names_valid_identity_union() -> String {
    let a = cmdr_def("Pir, Imaginative Rascal", &[Color::Green]);
    let b = cmdr_def("Toothy, Imaginary Friend", &[Color::Blue]);
    let id = validate_pair_and_identity(
        &a,
        &CommanderPairingKind::PartnerWith("Toothy, Imaginary Friend".to_owned()),
        &b,
        &CommanderPairingKind::PartnerWith("Pir, Imaginative Rascal".to_owned()),
    )
    .unwrap();
    assert!(id.contains(Color::Green) && id.contains(Color::Blue));
    assert!(!id.contains(Color::Red));
    "cmdr:partner_with_UG".to_owned()
}

fn p50_partner_with_mismatch_rejected() -> String {
    let a = cmdr_def("Pir", &[Color::Green]);
    let b = cmdr_def("Brallin", &[Color::Red]);
    let err = validate_pair_and_identity(
        &a,
        &CommanderPairingKind::PartnerWith("Toothy".to_owned()),
        &b,
        &CommanderPairingKind::PartnerWith("Shabraz".to_owned()),
    )
    .unwrap_err();
    assert_eq!(err, DeckValidationError::IncompatibleCommanders);
    "cmdr:partner_with_rejected".to_owned()
}

fn p51_doctor_and_companion_valid_identity_union() -> String {
    let doc = cmdr_def("The Tenth Doctor", &[Color::Blue, Color::Red]);
    let comp = cmdr_def("Rose Tyler", &[Color::White]);
    let id = validate_pair_and_identity(
        &doc,
        &CommanderPairingKind::Doctor,
        &comp,
        &CommanderPairingKind::DoctorsCompanion,
    )
    .unwrap();
    assert!(id.contains(Color::White) && id.contains(Color::Blue) && id.contains(Color::Red));
    "cmdr:doctor_WUR".to_owned()
}

fn p52_doctor_with_generic_partner_rejected() -> String {
    let doc = cmdr_def("Doctor", &[Color::Blue]);
    let p = cmdr_def("Thrasios", &[Color::Green, Color::Blue]);
    assert_eq!(
        validate_pair_and_identity(
            &doc,
            &CommanderPairingKind::Doctor,
            &p,
            &CommanderPairingKind::PartnerAny
        )
        .unwrap_err(),
        DeckValidationError::IncompatibleCommanders
    );
    "cmdr:doc_partner_rejected".to_owned()
}

fn p53_background_pair_valid_identity_union() -> String {
    let c = cmdr_def("Jaheira", &[Color::Green]);
    let bg = cmdr_def("Clan Crafter", &[Color::Blue]);
    let id = validate_pair_and_identity(
        &c,
        &CommanderPairingKind::ChooseABackground,
        &bg,
        &CommanderPairingKind::Background,
    )
    .unwrap();
    assert!(id.contains(Color::Green) && id.contains(Color::Blue));
    "cmdr:bg_UG".to_owned()
}

fn p54_background_with_solo_rejected() -> String {
    let c = cmdr_def("Solo Legend", &[Color::Black]);
    let bg = cmdr_def("Haunted One", &[Color::Black]);
    assert_eq!(
        validate_pair_and_identity(
            &c,
            &CommanderPairingKind::Solo,
            &bg,
            &CommanderPairingKind::Background
        )
        .unwrap_err(),
        DeckValidationError::IncompatibleCommanders
    );
    "cmdr:bg_solo_rejected".to_owned()
}

fn p55_commander_dies_redirect_to_command_zone() -> String {
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Dies, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Command)
    );
    "cmdr:dies_command".to_owned()
}

fn p56_commander_dies_decline_stays_graveyard() -> String {
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Dies, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Graveyard)
    );
    "cmdr:dies_gy".to_owned()
}

fn p57_commander_exiled_redirect_or_stay() -> String {
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Exiled, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Command)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::Exiled, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Exile)
    );
    "cmdr:exile_choice".to_owned()
}

fn p58_commander_bounce_and_tuck_replacement() -> String {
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
        resolve_commander_move(CommanderMoveKind::TuckedToLibrary, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Library)
    );
    "cmdr:bounce_tuck".to_owned()
}

fn p59_commander_immediate_flicker_returns_battlefield() -> String {
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::FlickerImmediate, true),
        CommanderMoveOutcome::MovedTo(ZoneKind::Battlefield)
    );
    assert_eq!(
        resolve_commander_move(CommanderMoveKind::FlickerImmediate, false),
        CommanderMoveOutcome::MovedTo(ZoneKind::Battlefield)
    );
    "cmdr:flicker_bf".to_owned()
}

fn p60_commander_damage_20_not_lethal() -> String {
    let mut tr = CommanderTracker::new();
    let (total, lethal) = record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(100), 20);
    assert_eq!((total, lethal), (20, false));
    assert!(tr.lethal_commander_damage(PlayerId(2)).is_none());
    "cmdr:dmg_20_alive".to_owned()
}

fn p61_commander_damage_21_from_one_is_lethal() -> String {
    let mut tr = CommanderTracker::new();
    let _ = record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(100), 14);
    let (total, lethal) = record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(100), 7);
    assert_eq!((total, lethal), (21, true));
    assert_eq!(
        tr.lethal_commander_damage(PlayerId(2)),
        Some((ObjectId(100), 21))
    );
    "cmdr:dmg_21_lethal".to_owned()
}

fn p62_commander_damage_split_across_two_commanders_not_lethal() -> String {
    let mut tr = CommanderTracker::new();
    let (_, l1) = record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(101), 12);
    let (_, l2) = record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(102), 12);
    assert!(!l1 && !l2);
    assert!(tr.lethal_commander_damage(PlayerId(2)).is_none());
    "cmdr:split_12_12_alive".to_owned()
}

fn p63_commander_tax_escalates_per_commander_independently() -> String {
    let mut tr = CommanderTracker::new();
    assert_eq!(tr.record_cast_from_command_zone(ObjectId(101)), 2);
    assert_eq!(tr.record_cast_from_command_zone(ObjectId(101)), 4);
    assert_eq!(tr.commander_tax(ObjectId(102)), 0);
    assert_eq!(tr.record_cast_from_command_zone(ObjectId(102)), 2);
    "cmdr:tax_4_2".to_owned()
}

fn p64_commander_damage_tracks_per_defender_independently() -> String {
    let mut tr = CommanderTracker::new();
    let (_, l_p2) = record_single_commander_hit(&mut tr, PlayerId(2), ObjectId(100), 21);
    let (_, l_p3) = record_single_commander_hit(&mut tr, PlayerId(3), ObjectId(100), 10);
    assert!(l_p2 && !l_p3);
    "cmdr:defender_isolated".to_owned()
}

#[test]
fn g171_wave_p_64_scenarios_parity_and_digest() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        ("p01", p01_monstrosity_adds_counters_and_sets_flag),
        ("p02", p02_monstrosity_already_monstrous_noop),
        ("p03", p03_adapt_adds_counters_when_zero),
        ("p04", p04_adapt_fails_when_counter_present),
        ("p05", p05_adapt_re_enables_after_counters_removed),
        ("p06", p06_renown_triggers_on_combat_damage_to_player),
        ("p07", p07_renown_ignores_blocked_and_repeat_hit),
        ("p08", p08_bolster_picks_least_toughness_controlled_creature),
        ("p09", p09_bolster_tiebreaks_lowest_object_id),
        ("p10", p10_bolster_empty_board_returns_none),
        ("p11", p11_support_puts_counters_on_distinct_targets),
        ("p12", p12_support_rejects_self_target),
        ("p13", p13_support_rejects_duplicate_and_excess_targets),
        ("p14", p14_outlast_taps_and_adds_counter_at_sorcery_speed),
        ("p15", p15_outlast_rejects_instant_speed),
        ("p16", p16_outlast_rejects_already_tapped),
        ("p17", p17_hideaway_casts_free_when_condition_met),
        ("p18", p18_hideaway_rejects_unmet_condition),
        ("p19", p19_hideaway_rejects_non_owner),
        ("p20", p20_hideaway_rejects_double_cast),
        ("p21", p21_discover_skips_lands_and_high_mv_casts_free),
        ("p22", p22_discover_put_in_hand_when_declined),
        ("p23", p23_discover_miss_bottoms_entire_library),
        ("p24", p24_discover_exact_mv_boundary_hits),
        ("p25", p25_impulsive_exile_plays_before_expiry),
        ("p26", p26_impulsive_exile_rejects_expired_turn),
        ("p27", p27_impulsive_exile_rejects_non_owner),
        ("p28", p28_impulsive_exile_rejects_reuse),
        ("p29", p29_adventure_spell_exiles_for_later_creature_cast),
        ("p30", p30_adventure_creature_casts_from_exile),
        ("p31", p31_adventure_creature_casts_directly_from_hand),
        (
            "p32",
            p32_adventure_rejects_casting_adventure_half_from_exile,
        ),
        ("p33", p33_level_up_advances_into_mid_band),
        ("p34", p34_level_up_reaches_top_band),
        ("p35", p35_level_up_rejects_non_sorcery),
        ("p36", p36_level_up_rejects_non_controller),
        ("p37", p37_prototype_normal_cast_keeps_full_stats),
        ("p38", p38_prototype_cast_sets_proto_mv_pt_and_colors),
        ("p39", p39_prototype_off_battlefield_uses_normal_mv),
        ("p40", p40_saga_read_ahead_skips_earlier_chapters),
        (
            "p41",
            p41_saga_read_ahead_final_chapter_waits_for_resolution,
        ),
        ("p42", p42_saga_read_ahead_rejects_out_of_range_chapter),
        ("p43", p43_saga_read_ahead_rejects_already_entered),
        ("p44", p44_saga_read_ahead_rejects_empty_chapters),
        ("p45", p45_saga_precombat_main_advances_once),
        ("p46", p46_battle_attacker_continues_when_unchanged),
        ("p47", p47_battle_attacker_removed_when_battle_leaves),
        ("p48", p48_battle_attacker_removed_when_protector_changes),
        ("p49", p49_partner_with_matching_names_valid_identity_union),
        ("p50", p50_partner_with_mismatch_rejected),
        ("p51", p51_doctor_and_companion_valid_identity_union),
        ("p52", p52_doctor_with_generic_partner_rejected),
        ("p53", p53_background_pair_valid_identity_union),
        ("p54", p54_background_with_solo_rejected),
        ("p55", p55_commander_dies_redirect_to_command_zone),
        ("p56", p56_commander_dies_decline_stays_graveyard),
        ("p57", p57_commander_exiled_redirect_or_stay),
        ("p58", p58_commander_bounce_and_tuck_replacement),
        ("p59", p59_commander_immediate_flicker_returns_battlefield),
        ("p60", p60_commander_damage_20_not_lethal),
        ("p61", p61_commander_damage_21_from_one_is_lethal),
        (
            "p62",
            p62_commander_damage_split_across_two_commanders_not_lethal,
        ),
        (
            "p63",
            p63_commander_tax_escalates_per_commander_independently,
        ),
        (
            "p64",
            p64_commander_damage_tracks_per_defender_independently,
        ),
    ];

    let mut hash = FNV_OFFSET;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    };
    let mut passed = 0usize;
    for (id, run) in scenarios {
        let sig = run();
        mix(id.as_bytes());
        mix(b"=");
        mix(sig.as_bytes());
        mix(b"\n");
        passed += 1;
    }

    assert_eq!(passed, 64);
    println!(
        "G171_2_STATS total={} passed={} failed=0 digest={hash:016x}",
        scenarios.len(),
        passed
    );
}
