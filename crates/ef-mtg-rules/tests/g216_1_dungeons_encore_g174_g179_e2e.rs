#![forbid(unsafe_code)]

//! Wave G216.1 clean-room CR edge-case E2E suite covering:
//! - Lost Mine of Phandelver full branch graph (CR 309.5a: `Goblin Lair -> Dark Pool`,
//!   `Mine Tunnels -> Fungi Cavern`).
//! - Encore vs Unearth (CR 702.141a vs CR 702.84a: Encore has no LTB exile replacement and
//!   sacrifices at end step).
//! - `g174_replacement_copy_mana_multiplayer.rs` (CR 614-616, 707, 605, 800.4a).
//! - `g175_combat_artifacts_graveyard_zones.rs` (CR 508-510, 301.5, 303.4, 310, 400.7, 111.8).
//! - `g179_aliases_targets_decks_triggers.rs` (CR 115, 201.3, 100.2, 107.1, 603.7, 111.10).

use std::collections::BTreeSet;

use ef_mtg_rules::g150_blink_emblem_coin::{BlinkTiming, TargetBlink};
use ef_mtg_rules::g159_mutate_copy_mana_combat::{
    CopiableObject, CopyException, MergedPermanent, MutateComponent,
};
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::{PredefinedTokenEffect, PredefinedTokenKind};
use ef_mtg_rules::g161_planeswalkers_triggers_mana_crew::{
    ManaPersistence, ManaSpendRestriction, SpellCategory,
};
use ef_mtg_rules::g162_battles_storm_evasion_turns::{
    ExtraTurnScheduler, PreventionShieldLedger, ShieldTarget,
};
use ef_mtg_rules::g167_devotion_dredge_cycling_regen::{GraveyardBlitzKind, GraveyardBlitzState};
use ef_mtg_rules::g168_mutate_daynight_dungeons_costs::{
    ClassicDungeon, DungeonBranch, DungeonProgressState,
};
use ef_mtg_rules::g174_replacement_copy_mana_multiplayer::{
    AlternateCostPayment, CloneLegendVerdict, DamageModifierEffect, DamageModifierError,
    DamageModifierKind, ManaAbilityCandidateKind, ManaAbilityTimingVerdict, PermanentControlRecord,
    RangeDirection, TrackedManaPool, TrackedSpellCost, apply_shielded_replaced_damage,
    check_mana_ability_cr605, cleanup_player_leave_cr800_4a, clone_of_clone_preserves_chain,
    copy_merged_permanent, copy_transforming_dfc, evaluate_clone_legend_rule,
    legal_attack_defenders, phased_out_blocks_action, resolve_damage_replacements_cr616,
    resolve_mana_ability_under_split_second,
};
use ef_mtg_rules::g175_combat_artifacts_graveyard_zones::{
    AuraSbaVerdict, BlockerTrait, CollectEvidenceError, DelayedReturnEntry, EquipError,
    EquipmentState, GraveyardCastMechanic, MustAttackVerdict, ReplacementVsTriggerOutcome,
    SiegeFlipOutcome, WaveTCombatKeyword, attacker_taps_on_attack, blitz_graveyard_leave_zone,
    can_block_wave_t, detach_equipment_on_animate, embalm_or_eternalize_token_stats,
    evaluate_aura_attachment_sba, evaluate_must_attack_goad, evaluate_replacement_vs_trigger,
    evaluate_siege_zero_defense, flush_delayed_end_step_returns, graveyard_cast_leave_replacement,
    inspect_predefined_token, resolve_strike_exchange, schedule_delayed_blink_entry,
    transition_object_cr400_7, try_equip, validate_collect_evidence, validate_menace_blocker_count,
};
use ef_mtg_rules::g179_aliases_targets_decks_triggers::{
    ChoiceAliasMap, DeckPrepError, DelayedDiesReturn, DelayedDiesReturnQueue,
    SourceIdentityVerdict, StepCheckpoint, TargetDefinitionMark, TargetValidationVerdict,
    TokenBatchError, TokenBatchKind, UnconstrainedBounds, UnconstrainedParseError,
    activate_token_batch, auto_select_targets, filter_remaining_choices, find_card_in_deck,
    parse_unconstrained_value, prepare_and_validate_deck, remove_current_targets,
    validate_target_definition_marks, verify_ability_source_identity, verify_step_checkpoints,
    visible_name_matches_predicate,
};
use ef_mtg_rules::{Color, ColorIdentity, ManaUnit, ObjectId, PlayerId, ZoneKind};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv1a_hash_str(mut hash: u64, text: &str) -> u64 {
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash ^= u64::from(b'|');
    hash.wrapping_mul(FNV_PRIME)
}

fn plain_copiable(name: &str, legendary: bool) -> CopiableObject {
    CopiableObject {
        name: name.to_owned(),
        types: vec!["Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::Blue),
        keywords: BTreeSet::new(),
        power: 3,
        toughness: 3,
        is_legendary: legendary,
        is_token: false,
    }
}

fn s01_lost_mine_goblin_lair_right_to_dark_pool() -> String {
    let mut d = DungeonProgressState::new();
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Cave Entrance")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Goblin Lair")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Dark Pool")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Temple of Dumathoin")
    );
    assert!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .completed
    );
    "s01:goblin_lair_dark_pool".to_owned()
}

fn s02_lost_mine_mine_tunnels_left_and_right() -> String {
    let mut left_run = DungeonProgressState::new();
    let _ = left_run.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right);
    assert_eq!(
        left_run
            .venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Mine Tunnels")
    );
    assert_eq!(
        left_run
            .venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Dark Pool")
    );
    assert_eq!(
        left_run
            .venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Temple of Dumathoin")
    );

    let mut right_run = DungeonProgressState::new();
    let _ = right_run.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right);
    let _ = right_run.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right);
    assert_eq!(
        right_run
            .venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Fungi Cavern")
    );
    assert_eq!(
        right_run
            .venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Temple of Dumathoin")
    );
    assert!(
        right_run
            .venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .completed
    );
    "s02:mine_tunnels_fungi_cavern".to_owned()
}

fn s03_encore_has_no_ltb_exile_replacement_and_sacs_at_end_step() -> String {
    let enc = GraveyardBlitzState::new(ObjectId(1), GraveyardBlitzKind::Encore, PlayerId(1));
    assert!(enc.has_haste);
    assert_eq!(
        enc.leave_battlefield_destination(ZoneKind::Graveyard),
        ZoneKind::Graveyard
    );
    assert_eq!(
        enc.leave_battlefield_destination(ZoneKind::Hand),
        ZoneKind::Hand
    );
    assert_eq!(
        enc.leave_battlefield_destination(ZoneKind::Library),
        ZoneKind::Library
    );
    assert_eq!(enc.end_step_destination(), ZoneKind::Graveyard);
    assert_eq!(
        blitz_graveyard_leave_zone(
            ObjectId(1),
            GraveyardBlitzKind::Encore,
            PlayerId(1),
            ZoneKind::Hand
        ),
        ZoneKind::Hand
    );
    "s03:encore_cr702_141a".to_owned()
}

fn s04_unearth_still_exiles_on_ltb_and_end_step() -> String {
    let un = GraveyardBlitzState::new(ObjectId(2), GraveyardBlitzKind::Unearth, PlayerId(1));
    assert!(un.has_haste);
    assert_eq!(
        un.leave_battlefield_destination(ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    assert_eq!(
        un.leave_battlefield_destination(ZoneKind::Hand),
        ZoneKind::Exile
    );
    assert_eq!(un.end_step_destination(), ZoneKind::Exile);
    "s04:unearth_cr702_84a".to_owned()
}

fn s05_cr616_self_replacement_and_ordering() -> String {
    let effs = vec![
        DamageModifierEffect {
            id: 1,
            kind: DamageModifierKind::FlatAdd(2),
            is_self_replacement: false,
            label: "add2".to_owned(),
        },
        DamageModifierEffect {
            id: 2,
            kind: DamageModifierKind::Multiply(2),
            is_self_replacement: true,
            label: "self_x2".to_owned(),
        },
    ];
    assert!(matches!(
        resolve_damage_replacements_cr616(3, false, &effs, &[1, 2]),
        Err(DamageModifierError::SelfReplacementOutOfOrder { id: 2 })
    ));
    let out = resolve_damage_replacements_cr616(3, false, &effs, &[2, 1]).expect("valid order");
    assert_eq!(out.final_damage, 8);
    assert_eq!(out.applied_order, vec![2, 1]);
    "s05:cr616_order".to_owned()
}

fn s06_cr614_zero_damage_and_unpreventable() -> String {
    let add = vec![DamageModifierEffect {
        id: 1,
        kind: DamageModifierKind::FlatAdd(2),
        is_self_replacement: false,
        label: "add2".to_owned(),
    }];
    let zero = resolve_damage_replacements_cr616(0, false, &add, &[]).expect("zero ok");
    assert_eq!(zero.final_damage, 0);
    assert!(zero.applied_order.is_empty());

    let fog = vec![DamageModifierEffect {
        id: 2,
        kind: DamageModifierKind::PreventAll,
        is_self_replacement: false,
        label: "fog".to_owned(),
    }];
    let unprev = resolve_damage_replacements_cr616(5, true, &fog, &[]).expect("unprev ok");
    assert_eq!(unprev.final_damage, 5);
    assert_eq!(unprev.prevented_damage, 0);
    "s06:cr614_zero_unprev".to_owned()
}

fn s07_shielded_replaced_damage() -> String {
    let effs = vec![DamageModifierEffect {
        id: 1,
        kind: DamageModifierKind::FlatAdd(2),
        is_self_replacement: false,
        label: "torbran".to_owned(),
    }];
    let mut ledger = PreventionShieldLedger::new();
    let _ = ledger.add_prevention_shield(ShieldTarget::Player(PlayerId(1)), 4, true);
    let (rep, shield) = apply_shielded_replaced_damage(
        3,
        false,
        &effs,
        &[],
        &mut ledger,
        ShieldTarget::Player(PlayerId(1)),
    )
    .expect("shielded ok");
    assert_eq!(rep.final_damage, 5);
    assert_eq!(shield.unwrap().final_damage, 1);
    "s07:shielded_dmg".to_owned()
}

fn s08_copy_merged_permanent_and_transform_dfc() -> String {
    let mut merged = MergedPermanent::new(MutateComponent {
        object_id: ObjectId(10),
        name: "Base".to_owned(),
        power: 1,
        toughness: 1,
        subtypes: vec!["Beast".to_owned()],
        abilities: vec!["flying".to_owned()],
    });
    let _ = merged.resolve_mutate(
        MutateComponent {
            object_id: ObjectId(11),
            name: "Apex".to_owned(),
            power: 6,
            toughness: 6,
            subtypes: vec!["Cat".to_owned()],
            abilities: vec!["trample".to_owned()],
        },
        ef_mtg_rules::g159_mutate_copy_mana_combat::MutatePlacement::Over,
        true,
    );
    let cloned = copy_merged_permanent(
        ObjectId(99),
        PlayerId(1),
        &merged,
        ColorIdentity::from_color(Color::Green),
        &["Creature".to_owned()],
        false,
        &CopyException::default(),
    );
    assert_eq!(cloned.characteristics.name, "Apex");
    assert_eq!(
        (
            cloned.characteristics.power,
            cloned.characteristics.toughness
        ),
        (6, 6)
    );

    let front = plain_copiable("Front", false);
    let back = plain_copiable("Back", false);
    let tf = copy_transforming_dfc(&front, &back, true, false);
    assert!(tf.copied_back_face && !tf.can_transform);
    assert_eq!(tf.characteristics.name, "Back");
    "s08:copy_merged_dfc".to_owned()
}

fn s09_clone_legend_rule_and_clone_chain() -> String {
    let leg = plain_copiable("Hero", true);
    assert!(matches!(
        evaluate_clone_legend_rule(&leg, &CopyException::default(), true),
        CloneLegendVerdict::LegendRuleApplies {
            owner_keeps_one: true
        }
    ));
    let bypass = CopyException {
        not_legendary: true,
        ..CopyException::default()
    };
    assert_eq!(
        evaluate_clone_legend_rule(&leg, &bypass, true),
        CloneLegendVerdict::BothSurvive
    );
    let rename = CopyException {
        override_name: Some("Spark Double".to_owned()),
        ..CopyException::default()
    };
    let chain = clone_of_clone_preserves_chain(
        ObjectId(1),
        ObjectId(2),
        PlayerId(1),
        &leg,
        &rename,
        &CopyException::default(),
    );
    assert_eq!(chain.characteristics.name, "Spark Double");
    "s09:clone_legend_chain".to_owned()
}

fn s10_mana_ability_cr605_and_split_second() -> String {
    assert!(check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        false,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        true,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        false,
        true,
        true
    ));
    assert_eq!(
        resolve_mana_ability_under_split_second(true, true),
        ManaAbilityTimingVerdict::ResolvesImmediately
    );
    assert_eq!(
        resolve_mana_ability_under_split_second(false, true),
        ManaAbilityTimingVerdict::BlockedBySplitSecond
    );
    "s10:mana_cr605".to_owned()
}

fn s11_tracked_mana_pool_snow_and_convoke() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Green),
        2,
        true,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    pool.add_tracked(
        ManaUnit::Colorless,
        1,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let cost = TrackedSpellCost {
        spell_categories: &[SpellCategory::Creature],
        generic_required: 2,
        colored_required: &[ManaUnit::Colored(Color::Green)],
        snow_required: 1,
        hybrid_choices: &[],
    };
    let alt = AlternateCostPayment {
        convoke_generic: 1,
        ..AlternateCostPayment::default()
    };
    let (rec, hp) = pool.pay_spell_with_tracking(&cost, &alt, 20).expect("paid");
    assert_eq!(hp, 20);
    assert_eq!(rec.snow_spent, 1);
    assert_eq!(rec.alt_generic_reduction, 1);
    assert_eq!(rec.total_mana_spent, 2);
    "s11:tracked_mana_snow".to_owned()
}

fn s12_multiplayer_range_directions() -> String {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    assert_eq!(
        legal_attack_defenders(PlayerId(1), &seats, RangeDirection::AttackLeft),
        vec![PlayerId(2)]
    );
    assert_eq!(
        legal_attack_defenders(PlayerId(1), &seats, RangeDirection::AttackRight),
        vec![PlayerId(4)]
    );
    assert_eq!(
        legal_attack_defenders(PlayerId(1), &seats, RangeDirection::FreeForAll).len(),
        3
    );
    assert!(phased_out_blocks_action(true, true, false));
    assert!(!phased_out_blocks_action(true, false, true));
    "s12:range_and_phasing".to_owned()
}

fn s13_cr800_4a_cleanup_phased_owned_and_stolen_cast() -> String {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = vec![
        PermanentControlRecord {
            object_id: ObjectId(1),
            owner: PlayerId(2),
            controller: PlayerId(2),
            control_effects: vec![],
            entered_via_stolen_cast: false,
            phased_out: true,
        },
        PermanentControlRecord {
            object_id: ObjectId(2),
            owner: PlayerId(1),
            controller: PlayerId(2),
            control_effects: vec![(10, PlayerId(3)), (11, PlayerId(2))],
            entered_via_stolen_cast: false,
            phased_out: false,
        },
        PermanentControlRecord {
            object_id: ObjectId(3),
            owner: PlayerId(1),
            controller: PlayerId(2),
            control_effects: vec![],
            entered_via_stolen_cast: true,
            phased_out: false,
        },
    ];
    let out = cleanup_player_leave_cr800_4a(PlayerId(2), &seats, &mut sched, &mut perms);
    assert_eq!(out.exiled_owned, vec![ObjectId(1)]);
    assert_eq!(out.reverted_control, vec![(ObjectId(2), PlayerId(3))]);
    assert_eq!(out.exiled_unrevertable, vec![ObjectId(3)]);
    assert_eq!(out.remaining_seats, vec![PlayerId(1), PlayerId(3)]);
    "s13:cr800_4a_cleanup".to_owned()
}

fn s14_wave_t_combat_evasion_and_menace() -> String {
    let mut kws = BTreeSet::new();
    let _ = kws.insert(WaveTCombatKeyword::Skulk);
    let _ = kws.insert(WaveTCombatKeyword::Fear);
    let _ = kws.insert(WaveTCombatKeyword::Intimidate);
    assert!(!can_block_wave_t(2, &kws, 3, &BTreeSet::new()));
    let mut traits = BTreeSet::new();
    let _ = traits.insert(BlockerTrait::Artifact);
    assert!(can_block_wave_t(2, &kws, 2, &traits));
    assert!(validate_menace_blocker_count(true, 0));
    assert!(!validate_menace_blocker_count(true, 1));
    assert!(validate_menace_blocker_count(true, 2));
    assert!(attacker_taps_on_attack(&kws));
    "s14:wave_t_evasion".to_owned()
}

fn s15_goad_and_strike_exchange() -> String {
    assert_eq!(
        evaluate_must_attack_goad(Some(PlayerId(2)), &[PlayerId(2), PlayerId(3)], false),
        MustAttackVerdict::MustAttackOtherThan(PlayerId(2))
    );
    assert_eq!(
        evaluate_must_attack_goad(Some(PlayerId(2)), &[PlayerId(2)], false),
        MustAttackVerdict::MustAttackAny
    );
    let mut kws = BTreeSet::new();
    let _ = kws.insert(WaveTCombatKeyword::DoubleStrike);
    let _ = kws.insert(WaveTCombatKeyword::Deathtouch);
    let _ = kws.insert(WaveTCombatKeyword::Lifelink);
    let sum = resolve_strike_exchange(3, &kws, 10, 2);
    assert_eq!(sum.first_strike_damage, 1);
    assert_eq!(sum.regular_strike_damage, 0);
    assert_eq!(sum.lifelink_gained, 1);
    assert!(sum.blocker_lethal);
    "s15:goad_strike_exchange".to_owned()
}

fn s16_equipment_animate_detach_and_reconfigure() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(1),
        attached_to: None,
        is_creature: true,
        is_reconfigure: false,
    };
    assert!(matches!(
        try_equip(&mut eq, ObjectId(2), true, true),
        Err(EquipError::CannotAttachWhileCreature { .. })
    ));
    eq.is_reconfigure = true;
    try_equip(&mut eq, ObjectId(2), true, true).expect("reconfig ok");
    assert!(!eq.is_creature && eq.attached_to == Some(ObjectId(2)));
    assert!(detach_equipment_on_animate(&mut eq));
    assert!(eq.is_creature && eq.attached_to.is_none());
    "s16:equip_detach_reconfig".to_owned()
}

fn s17_aura_sba_token_inspect_and_siege() -> String {
    assert_eq!(
        evaluate_aura_attachment_sba(true, true, false),
        AuraSbaVerdict::RemainsAttached
    );
    assert_eq!(
        evaluate_aura_attachment_sba(true, true, true),
        AuraSbaVerdict::PutIntoGraveyardIllegalHost
    );
    let (cost, eff) = inspect_predefined_token(&PredefinedTokenKind::Treasure);
    assert_eq!(cost.generic_mana, 0);
    assert_eq!(eff, PredefinedTokenEffect::AddAnyColorMana(1));
    assert_eq!(
        evaluate_siege_zero_defense(0, true),
        SiegeFlipOutcome::ExiledAndCastTransformed { free_cast: true }
    );
    assert_eq!(
        evaluate_siege_zero_defense(0, false),
        SiegeFlipOutcome::ExiledNotCast
    );
    "s17:aura_token_siege".to_owned()
}

fn s18_graveyard_cast_embalm_eternalize_collect_evidence() -> String {
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Flashback, ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Escape, ZoneKind::Graveyard),
        ZoneKind::Graveyard
    );
    assert_eq!(
        embalm_or_eternalize_token_stats(GraveyardCastMechanic::Embalm, (2, 1)),
        Some((2, 1, "white_zombie"))
    );
    assert_eq!(
        embalm_or_eternalize_token_stats(GraveyardCastMechanic::Eternalize, (1, 1)),
        Some((4, 4, "black_zombie"))
    );
    assert!(matches!(
        validate_collect_evidence(6, &[2, 3]),
        Err(CollectEvidenceError::InsufficientManaValue {
            required: 6,
            provided: 5
        })
    ));
    assert_eq!(validate_collect_evidence(6, &[2, 4]).unwrap(), 6);
    "s18:gy_cast_collect_evidence".to_owned()
}

fn s19_cr400_7_cr111_8_transitions_and_delayed_blink() -> String {
    let tok_leave = transition_object_cr400_7(
        ObjectId(1),
        ObjectId(2),
        ZoneKind::Battlefield,
        ZoneKind::Graveyard,
        true,
    );
    assert!(tok_leave.ceases_to_exist && tok_leave.new_id.is_none());
    let stranded = transition_object_cr400_7(
        ObjectId(1),
        ObjectId(3),
        ZoneKind::Graveyard,
        ZoneKind::Battlefield,
        true,
    );
    assert!(stranded.ceases_to_exist && stranded.to == ZoneKind::Graveyard);

    assert!(
        schedule_delayed_blink_entry(
            TargetBlink {
                target_id: ObjectId(1),
                timing: BlinkTiming::EndStep,
                is_token: true,
            },
            PlayerId(1),
        )
        .is_none()
    );
    let mut entries = vec![
        DelayedReturnEntry {
            object_id: ObjectId(5),
            owner: PlayerId(1),
            was_token: false,
        },
        DelayedReturnEntry {
            object_id: ObjectId(6),
            owner: PlayerId(1),
            was_token: true,
        },
    ];
    assert_eq!(
        flush_delayed_end_step_returns(&mut entries),
        vec![(ObjectId(5), PlayerId(1))]
    );
    assert_eq!(
        evaluate_replacement_vs_trigger(true, false),
        ReplacementVsTriggerOutcome::ReplacedNoTrigger
    );
    "s19:cr400_7_delayed_blink".to_owned()
}

fn s20_target_marks_and_auto_select() -> String {
    let def = TargetDefinitionMark {
        min_targets: 2,
        max_targets: 2,
        allow_duplicates: false,
    };
    assert_eq!(
        validate_target_definition_marks(def, &[(ObjectId(1), true), (ObjectId(1), true)]),
        TargetValidationVerdict::DuplicateDisallowed(ObjectId(1))
    );
    assert_eq!(
        validate_target_definition_marks(def, &[(ObjectId(1), true), (ObjectId(2), false)]),
        TargetValidationVerdict::IllegalTarget(ObjectId(2))
    );
    assert_eq!(
        remove_current_targets(&[ObjectId(1), ObjectId(2), ObjectId(3)], &[ObjectId(2)]),
        vec![ObjectId(1), ObjectId(3)]
    );
    assert_eq!(
        auto_select_targets(def, &[ObjectId(1), ObjectId(2)]),
        Some(vec![ObjectId(1), ObjectId(2)])
    );
    assert_eq!(auto_select_targets(def, &[ObjectId(1)]), None);
    "s20:targets_and_auto".to_owned()
}

fn s21_choice_aliases_and_visible_name() -> String {
    let mut map = ChoiceAliasMap::new();
    map.bind_alias("a", ObjectId(10), ZoneKind::Battlefield);
    map.bind_alias("b", ObjectId(11), ZoneKind::Graveyard);
    assert!(map.check_alias_zone("a", ZoneKind::Battlefield));
    assert!(!map.check_alias_zone("b", ZoneKind::Battlefield));
    assert_eq!(
        map.resolve_alias_list(&["a", "b"]),
        Some(vec![ObjectId(10), ObjectId(11)])
    );
    assert_eq!(map.resolve_alias_list(&["a", "missing"]), None);
    assert_eq!(
        filter_remaining_choices(&["red", "green", "blue"], &["green"]),
        vec!["red".to_owned(), "blue".to_owned()]
    );
    assert!(visible_name_matches_predicate(
        Some("Sol Ring"),
        false,
        "sol ring"
    ));
    assert!(!visible_name_matches_predicate(
        Some("Sol Ring"),
        true,
        "sol ring"
    ));
    "s21:aliases_visible_name".to_owned()
}

fn s22_deck_prep_and_unconstrained_bounds() -> String {
    assert!(matches!(
        prepare_and_validate_deck(
            &["Bolt", "Bolt", "Bolt", "Bolt", "Bolt"],
            5,
            4,
            &["Mountain"]
        ),
        Err(DeckPrepError::TooManyCopies { .. })
    ));
    let sum = prepare_and_validate_deck(
        &["Mountain", "Mountain", "Mountain", "Mountain", "Mountain"],
        5,
        4,
        &["Mountain"],
    )
    .expect("basics exempt");
    assert_eq!(sum.total_cards, 5);
    assert!(find_card_in_deck(&["Sol Ring"], "sol ring"));

    let b = UnconstrainedBounds {
        min: 0,
        max: 10,
        default_value: 2,
    };
    assert_eq!(parse_unconstrained_value("default", b).unwrap(), 2);
    assert_eq!(parse_unconstrained_value("*", b).unwrap(), 10);
    assert!(matches!(
        parse_unconstrained_value("11", b),
        Err(UnconstrainedParseError::OutOfBounds { .. })
    ));
    "s22:deck_prep_bounds".to_owned()
}

fn s23_step_checks_source_id_delayed_dies_token_batches() -> String {
    let cp = StepCheckpoint {
        turn: 1,
        step_tag: "end".to_owned(),
        life_a: 20,
        life_b: 19,
    };
    assert!(verify_step_checkpoints(
        std::slice::from_ref(&cp),
        std::slice::from_ref(&cp)
    ));
    assert_eq!(
        verify_ability_source_identity(ObjectId(1), ObjectId(1), &[ObjectId(1)]),
        SourceIdentityVerdict::Canceled
    );
    assert_eq!(
        verify_ability_source_identity(ObjectId(1), ObjectId(2), &[]),
        SourceIdentityVerdict::Mismatch
    );
    assert_eq!(
        verify_ability_source_identity(ObjectId(1), ObjectId(1), &[]),
        SourceIdentityVerdict::Accepted
    );

    let mut q = DelayedDiesReturnQueue::new();
    q.schedule(DelayedDiesReturn {
        object_id: ObjectId(5),
        owner: PlayerId(1),
        trigger_step: "upkeep".to_owned(),
        life_loss: 1,
    });
    assert_eq!(q.resolve_for_step("end").len(), 0);
    assert_eq!(
        q.resolve_for_step("upkeep"),
        vec![(ObjectId(5), PlayerId(1), 1)]
    );
    assert_eq!(q.pending_len(), 0);

    assert!(matches!(
        activate_token_batch(TokenBatchKind::MemorialToGlory, 3),
        Err(TokenBatchError::InsufficientMana { .. })
    ));
    let out = activate_token_batch(TokenBatchKind::TheHive, 5).unwrap();
    assert_eq!(out.count, 1);
    "s23:steps_source_delayed_tokens".to_owned()
}

fn s24_cr616_duplicate_modifier_id_rejected() -> String {
    let effs = vec![
        DamageModifierEffect {
            id: 7,
            kind: DamageModifierKind::FlatAdd(1),
            is_self_replacement: false,
            label: "a".to_owned(),
        },
        DamageModifierEffect {
            id: 7,
            kind: DamageModifierKind::FlatAdd(2),
            is_self_replacement: false,
            label: "b".to_owned(),
        },
    ];
    assert!(matches!(
        resolve_damage_replacements_cr616(2, false, &effs, &[]),
        Err(DamageModifierError::DuplicateModifierId { id: 7 })
    ));
    "s24:cr616_dup_id".to_owned()
}

fn s25_cr616_missing_modifier_id_in_order() -> String {
    let effs = vec![DamageModifierEffect {
        id: 1,
        kind: DamageModifierKind::SetTo(5),
        is_self_replacement: false,
        label: "set5".to_owned(),
    }];
    assert!(matches!(
        resolve_damage_replacements_cr616(2, false, &effs, &[1, 99]),
        Err(DamageModifierError::MissingModifierId { id: 99 })
    ));
    "s25:cr616_missing_id".to_owned()
}

fn s26_cr614_prevent_up_to_partial_reduction() -> String {
    let effs = vec![DamageModifierEffect {
        id: 1,
        kind: DamageModifierKind::PreventUpTo(3),
        is_self_replacement: false,
        label: "prev3".to_owned(),
    }];
    let out = resolve_damage_replacements_cr616(5, false, &effs, &[]).unwrap();
    assert_eq!((out.final_damage, out.prevented_damage), (2, 3));
    "s26:cr614_prev_up_to".to_owned()
}

fn s27_copy_transforming_dfc_front_face() -> String {
    let front = plain_copiable("Delver", false);
    let back = plain_copiable("Aberration", false);
    let out = copy_transforming_dfc(&front, &back, false, true);
    assert!(!out.copied_back_face && out.can_transform);
    assert_eq!(out.characteristics.name, "Delver");
    "s27:copy_dfc_front".to_owned()
}

fn s28_clone_legend_rule_different_controllers() -> String {
    let leg = plain_copiable("Legend", true);
    assert_eq!(
        evaluate_clone_legend_rule(&leg, &CopyException::default(), false),
        CloneLegendVerdict::BothSurvive
    );
    "s28:clone_diff_ctrl".to_owned()
}

fn s29_mana_ability_rejects_triggered_and_static() -> String {
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Triggered,
        false,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Static,
        false,
        false,
        true
    ));
    "s29:mana_non_activated".to_owned()
}

fn s30_wave_t_first_strike_without_deathtouch() -> String {
    let mut kws = BTreeSet::new();
    let _ = kws.insert(WaveTCombatKeyword::FirstStrike);
    let sum = resolve_strike_exchange(3, &kws, 4, 0);
    assert_eq!((sum.first_strike_damage, sum.regular_strike_damage), (3, 0));
    assert!(!sum.blocker_lethal);
    "s30:first_strike_nonlethal".to_owned()
}

fn s31_graveyard_cast_jump_start_and_aftermath_exile() -> String {
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::JumpStart, ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Aftermath, ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Retrace, ZoneKind::Graveyard),
        ZoneKind::Graveyard
    );
    "s31:gy_cast_exile_rules".to_owned()
}

fn s32_replacement_vs_trigger_modified_and_original() -> String {
    assert_eq!(
        evaluate_replacement_vs_trigger(true, true),
        ReplacementVsTriggerOutcome::ReplacedAndTriggered
    );
    assert_eq!(
        evaluate_replacement_vs_trigger(false, true),
        ReplacementVsTriggerOutcome::OriginalAndTriggered
    );
    "s32:repl_vs_trig".to_owned()
}

#[test]
fn g216_1_dungeons_encore_g174_g179_suite() {
    type ScenarioFn = (&'static str, fn() -> String);
    let scenarios: &[ScenarioFn] = &[
        ("s01", s01_lost_mine_goblin_lair_right_to_dark_pool),
        ("s02", s02_lost_mine_mine_tunnels_left_and_right),
        (
            "s03",
            s03_encore_has_no_ltb_exile_replacement_and_sacs_at_end_step,
        ),
        ("s04", s04_unearth_still_exiles_on_ltb_and_end_step),
        ("s05", s05_cr616_self_replacement_and_ordering),
        ("s06", s06_cr614_zero_damage_and_unpreventable),
        ("s07", s07_shielded_replaced_damage),
        ("s08", s08_copy_merged_permanent_and_transform_dfc),
        ("s09", s09_clone_legend_rule_and_clone_chain),
        ("s10", s10_mana_ability_cr605_and_split_second),
        ("s11", s11_tracked_mana_pool_snow_and_convoke),
        ("s12", s12_multiplayer_range_directions),
        ("s13", s13_cr800_4a_cleanup_phased_owned_and_stolen_cast),
        ("s14", s14_wave_t_combat_evasion_and_menace),
        ("s15", s15_goad_and_strike_exchange),
        ("s16", s16_equipment_animate_detach_and_reconfigure),
        ("s17", s17_aura_sba_token_inspect_and_siege),
        ("s18", s18_graveyard_cast_embalm_eternalize_collect_evidence),
        ("s19", s19_cr400_7_cr111_8_transitions_and_delayed_blink),
        ("s20", s20_target_marks_and_auto_select),
        ("s21", s21_choice_aliases_and_visible_name),
        ("s22", s22_deck_prep_and_unconstrained_bounds),
        ("s23", s23_step_checks_source_id_delayed_dies_token_batches),
        ("s24", s24_cr616_duplicate_modifier_id_rejected),
        ("s25", s25_cr616_missing_modifier_id_in_order),
        ("s26", s26_cr614_prevent_up_to_partial_reduction),
        ("s27", s27_copy_transforming_dfc_front_face),
        ("s28", s28_clone_legend_rule_different_controllers),
        ("s29", s29_mana_ability_rejects_triggered_and_static),
        ("s30", s30_wave_t_first_strike_without_deathtouch),
        ("s31", s31_graveyard_cast_jump_start_and_aftermath_exile),
        ("s32", s32_replacement_vs_trigger_modified_and_original),
    ];

    let mut digest = FNV_OFFSET_BASIS;
    for (id, func) in scenarios {
        let label = func();
        digest = fnv1a_hash_str(digest, id);
        digest = fnv1a_hash_str(digest, &label);
    }

    println!(
        "G216_1_DIGEST=0x{digest:016x} SCENARIOS={}",
        scenarios.len()
    );
    assert_eq!(scenarios.len(), 32);
    assert_eq!(digest, 0x0ac1_85eb_40b5_bc0d);
}
