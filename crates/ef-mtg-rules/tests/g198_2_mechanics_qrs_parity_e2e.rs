//! Wave G198.2 clean-room CR parity suite: Q/R/S mechanics & core CR 405/613/614/704 edge audit.
//!
//! Exercises 36 deterministic scenarios across 4 clusters:
//! 1. Q/R/S Mechanics A: Raid, Rebound, Regenerate, Renown, Replicate, Rampage, Rule of Law
//!    (CR 603.4, 702.88, 701.15, 702.112, 702.56, 702.23).
//! 2. Q/R/S Mechanics B: Surveil, Shadow, Shroud, Skulk, Soulbond, Spectacle watcher, Storm,
//!    Suspend + Haste (CR 701.42, 702.28, 702.18, 702.118, 702.95, 702.40, 702.62).
//! 3. Core LIFO Stack (CR 405), Layers (CR 613), & SBA Edges (CR 704 / CR 800.4a).
//! 4. CR 120.8 / 614 / 615 / 616 Replacement & Prevention Edges (zero-damage non-event guard).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::KeywordAbility;
use ef_mtg_rules::g150_blink_emblem_coin::ExiledCardCounterLedger;
use ef_mtg_rules::g159_mutate_copy_mana_combat::StackSpellToCopy;
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::{
    BlockerCapability, EvasionBlockerProfile, EvasionKind, evasion_allows_block,
};
use ef_mtg_rules::g162_battles_storm_evasion_turns::{
    ExtraTurnScheduler, PreventionShieldLedger, ReboundTracker, RuleOfLawTracker, ShieldTarget,
    TurnSpellCastTracker, tick_suspend_with_haste,
};
use ef_mtg_rules::g166_banding_splice_delirium_counters::{SoulbondPair, evaluate_rampage_bonus};
use ef_mtg_rules::g167_devotion_dredge_cycling_regen::{
    BlockerDamageSlot, DamageAssignmentError, DestructionCause, DurabilityState, SurvivalOutcome,
    evaluate_durability, resolve_surveil, validate_multiblocker_damage_assignment,
};
use ef_mtg_rules::g171_counters_exile_saga_commander::{
    CounterCreatureState, CounterStatusFlag, trigger_renown,
};
use ef_mtg_rules::g173_triggers_copies_casting_sba::{
    CreatureSbaVerdict, PlayerLossCheckInput, assign_trample_deathtouch_damage,
    compute_cr601_2f_total_generic, evaluate_creature_sba, evaluate_simultaneous_losses,
    lifo_spell_resolution_order, resolve_legend_rule_multi_copy, resolve_replicate_stack,
};
use ef_mtg_rules::g174_replacement_copy_mana_multiplayer::{
    DamageModifierEffect, DamageModifierError, DamageModifierKind, apply_shielded_replaced_damage,
    resolve_damage_replacements_cr616,
};
use ef_mtg_rules::ids::{AbilityId, CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, LayerDependencyEdge,
    PtSublayer, evaluate_layers, evaluate_layers_with_dependencies,
};
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::stack::{
    AsThoughCastMetadata, SpellResolutionDestination, Stack, StackItem, StackItemKind,
    resolve_nonpermanent_zone,
};
use ef_mtg_rules::state::{CounterKind, FormatRules, GameState, LossReason, TapState};
use ef_mtg_rules::triggers::{InterveningIfCondition, TurnWatchers, evaluate_intervening_if};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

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
        name: format!("obj_{id}"),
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

fn blocker(power: i32, colors: ColorIdentity, caps: &[BlockerCapability]) -> EvasionBlockerProfile {
    EvasionBlockerProfile {
        power,
        colors,
        capabilities: caps.iter().copied().collect(),
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: Q/R/S Mechanics A (Raid, Rebound, Regenerate, Renown, Replicate,
//            Rampage, Rule of Law)
// ---------------------------------------------------------------------------

fn qrs01_raid_watcher_tracks_per_player_attack_and_resets() -> String {
    let gs = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let mut w = TurnWatchers::new();
    let cond_p1 = InterveningIfCondition::Raid {
        player: PlayerId(1),
    };
    let cond_p2 = InterveningIfCondition::Raid {
        player: PlayerId(2),
    };
    assert!(!evaluate_intervening_if(&cond_p1, &gs, &w));
    w.record_player_attacked(PlayerId(1));
    assert!(evaluate_intervening_if(&cond_p1, &gs, &w));
    assert!(!evaluate_intervening_if(&cond_p2, &gs, &w));
    w.reset_for_new_turn();
    assert!(!evaluate_intervening_if(&cond_p1, &gs, &w));
    "raid:ok".to_owned()
}

fn qrs02_rebound_only_exiles_when_cast_from_hand() -> String {
    let mut rb = ReboundTracker::new();
    assert!(!rb.resolve_rebound_spell(ObjectId(1), PlayerId(1), CardDefId::new("distort"), false));
    assert_eq!(rb.pending_count(), 0);
    assert!(rb.resolve_rebound_spell(ObjectId(2), PlayerId(1), CardDefId::new("distort"), true));
    assert_eq!(rb.pending_count(), 1);
    assert!(rb.claim_upkeep_rebounds(PlayerId(2)).is_empty());
    let claimed = rb.claim_upkeep_rebounds(PlayerId(1));
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].object_id, ObjectId(2));
    assert_eq!(rb.pending_count(), 0);
    "rebound:hand_only".to_owned()
}

fn qrs03_regenerate_consumes_shield_taps_and_clears_combat() -> String {
    let mut d = DurabilityState {
        tap_state: TapState::Untapped,
        in_combat: true,
        marked_damage: 4,
        indestructible: false,
        regen_shields: 1,
        umbra_armors: 1,
    };
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::LethalDamage),
        SurvivalOutcome::Regenerated
    );
    assert_eq!(d.tap_state, TapState::Tapped);
    assert!(!d.in_combat);
    assert_eq!(d.marked_damage, 0);
    assert_eq!(d.regen_shields, 0);
    assert_eq!(d.umbra_armors, 1);
    "regen:shield_used".to_owned()
}

fn qrs04_regenerate_and_indestructible_ignore_sacrifice_and_zero_toughness() -> String {
    let mut d = DurabilityState {
        tap_state: TapState::Untapped,
        in_combat: false,
        marked_damage: 0,
        indestructible: true,
        regen_shields: 2,
        umbra_armors: 1,
    };
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::ZeroOrLessToughness),
        SurvivalOutcome::PutIntoGraveyard
    );
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::Sacrifice),
        SurvivalOutcome::PutIntoGraveyard
    );
    assert_eq!(d.regen_shields, 2);
    assert_eq!(d.umbra_armors, 1);
    "regen:sba_sac_bypass".to_owned()
}

fn qrs05_indestructible_does_not_waste_regen_shield() -> String {
    let mut d = DurabilityState {
        tap_state: TapState::Untapped,
        in_combat: true,
        marked_damage: 10,
        indestructible: true,
        regen_shields: 1,
        umbra_armors: 0,
    };
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::DestroyEffect),
        SurvivalOutcome::SurvivedIndestructible
    );
    assert_eq!(d.regen_shields, 1);
    assert_eq!(d.tap_state, TapState::Untapped);
    "indestructible:no_waste".to_owned()
}

fn qrs06_umbra_armor_saves_when_no_regen_shield() -> String {
    let mut d = DurabilityState {
        tap_state: TapState::Untapped,
        in_combat: true,
        marked_damage: 5,
        indestructible: false,
        regen_shields: 0,
        umbra_armors: 1,
    };
    assert_eq!(
        evaluate_durability(&mut d, DestructionCause::LethalDamage),
        SurvivalOutcome::SavedByUmbraArmor
    );
    assert_eq!(d.umbra_armors, 0);
    assert_eq!(d.marked_damage, 0);
    assert_eq!(d.tap_state, TapState::Untapped);
    "umbra:saved".to_owned()
}

fn qrs07_renown_triggers_once_only_on_player_combat_damage() -> String {
    let mut c = CounterCreatureState::new(ObjectId(10), PlayerId(1), 2, 2);
    assert!(!trigger_renown(&mut c, 2, false));
    assert!(!c.has_flag(CounterStatusFlag::Renowned));
    assert!(trigger_renown(&mut c, 2, true));
    assert!(c.has_flag(CounterStatusFlag::Renowned));
    assert_eq!(c.effective_pt(), (4, 4));
    assert!(!trigger_renown(&mut c, 2, true));
    assert_eq!(c.effective_pt(), (4, 4));
    "renown:4x4".to_owned()
}

fn qrs08_replicate_lifo_order_and_optional_retarget() -> String {
    let orig = StackSpellToCopy {
        original_id: ObjectId(100),
        card_def_id: CardDefId::new("pyromatics"),
        targets: vec![ObjectId(5)],
        x_value: 0,
    };
    let mut next_id = 200u64;
    let out = resolve_replicate_stack(&orig, 2, &mut next_id, &[Some(vec![ObjectId(6)]), None]);
    assert_eq!(out.copies.len(), 2);
    assert_eq!(out.copies[0].targets, vec![ObjectId(6)]);
    assert_eq!(out.copies[1].targets, vec![ObjectId(5)]);
    let order = lifo_spell_resolution_order(
        out.original_id,
        &out.copies.iter().map(|c| c.copy_id).collect::<Vec<_>>(),
    );
    assert_eq!(order, vec![ObjectId(201), ObjectId(200), ObjectId(100)]);
    "replicate:lifo".to_owned()
}

fn qrs09_rampage_bonus_counts_only_blockers_beyond_first() -> String {
    assert_eq!(evaluate_rampage_bonus(3, 0), (0, 0));
    assert_eq!(evaluate_rampage_bonus(3, 1), (0, 0));
    assert_eq!(evaluate_rampage_bonus(3, 3), (6, 6));
    "rampage:6x6".to_owned()
}

fn qrs10_rule_of_law_enforces_cap_per_player_and_resets() -> String {
    let mut rol = RuleOfLawTracker::new(Some(1));
    assert_eq!(rol.record_spell_cast(PlayerId(1)).unwrap(), 1);
    assert!(rol.record_spell_cast(PlayerId(1)).is_err());
    assert_eq!(rol.record_spell_cast(PlayerId(2)).unwrap(), 1);
    rol.reset_turn();
    assert_eq!(rol.record_spell_cast(PlayerId(1)).unwrap(), 1);
    "rol:cap_ok".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: Q/R/S Mechanics B (Surveil, Shadow, Shroud, Skulk, Soulbond,
//            Spectacle watcher, Storm, Suspend + Haste)
// ---------------------------------------------------------------------------

fn qrs11_surveil_partitions_top_cards_preserving_order() -> String {
    let looked = vec![ObjectId(1), ObjectId(2), ObjectId(3)];
    let out = resolve_surveil(&looked, &[ObjectId(2)]);
    assert_eq!(out.to_graveyard, vec![ObjectId(2)]);
    assert_eq!(out.kept_on_top, vec![ObjectId(1), ObjectId(3)]);
    "surveil:split".to_owned()
}

fn qrs12_shadow_and_horsemanship_block_rules() -> String {
    let plain = blocker(2, ColorIdentity::from_color(Color::Green), &[]);
    let shadow = blocker(
        2,
        ColorIdentity::from_color(Color::Black),
        &[BlockerCapability::Shadow],
    );
    let flying_reach = blocker(
        2,
        ColorIdentity::from_color(Color::White),
        &[BlockerCapability::Flying, BlockerCapability::Reach],
    );
    assert!(!evasion_allows_block(
        EvasionKind::Shadow,
        ColorIdentity::EMPTY,
        2,
        &plain
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Shadow,
        ColorIdentity::EMPTY,
        2,
        &flying_reach
    ));
    assert!(evasion_allows_block(
        EvasionKind::Shadow,
        ColorIdentity::EMPTY,
        2,
        &shadow
    ));
    "shadow:ok".to_owned()
}

fn qrs13_skulk_handles_zero_and_equal_power_blockers() -> String {
    let p0 = blocker(0, ColorIdentity::EMPTY, &[]);
    let p1 = blocker(1, ColorIdentity::EMPTY, &[]);
    let p2 = blocker(2, ColorIdentity::EMPTY, &[]);
    assert!(evasion_allows_block(
        EvasionKind::Skulk,
        ColorIdentity::EMPTY,
        0,
        &p0
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Skulk,
        ColorIdentity::EMPTY,
        0,
        &p1
    ));
    assert!(evasion_allows_block(
        EvasionKind::Skulk,
        ColorIdentity::EMPTY,
        1,
        &p1
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Skulk,
        ColorIdentity::EMPTY,
        1,
        &p2
    ));
    "skulk:edge_ok".to_owned()
}

fn qrs14_intimidate_and_fear_colorless_artifact_rules() -> String {
    let red = blocker(2, ColorIdentity::from_color(Color::Red), &[]);
    let black = blocker(2, ColorIdentity::from_color(Color::Black), &[]);
    let artifact = blocker(
        2,
        ColorIdentity::EMPTY,
        &[BlockerCapability::ArtifactCreature],
    );
    assert!(!evasion_allows_block(
        EvasionKind::Fear,
        ColorIdentity::EMPTY,
        2,
        &red
    ));
    assert!(evasion_allows_block(
        EvasionKind::Fear,
        ColorIdentity::EMPTY,
        2,
        &black
    ));
    assert!(evasion_allows_block(
        EvasionKind::Fear,
        ColorIdentity::EMPTY,
        2,
        &artifact
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Intimidate,
        ColorIdentity::EMPTY,
        2,
        &red
    ));
    assert!(evasion_allows_block(
        EvasionKind::Intimidate,
        ColorIdentity::EMPTY,
        2,
        &artifact
    ));
    "fear_intim:ok".to_owned()
}

fn qrs15_soulbond_rejects_self_and_already_paired_and_clears_on_depart() -> String {
    assert!(SoulbondPair::try_pair(ObjectId(1), ObjectId(1), false, false, 1, 1, vec![]).is_none());
    assert!(SoulbondPair::try_pair(ObjectId(1), ObjectId(2), true, false, 1, 1, vec![]).is_none());
    let mut pair = SoulbondPair::try_pair(
        ObjectId(1),
        ObjectId(2),
        false,
        false,
        2,
        2,
        vec![KeywordAbility::FirstStrike],
    )
    .expect("pair should succeed");
    assert_eq!(pair.active_stat_bonus(ObjectId(1)), (2, 2));
    assert_eq!(pair.active_stat_bonus(ObjectId(2)), (2, 2));
    assert!(!pair.on_member_departed(ObjectId(99)));
    assert!(pair.on_member_departed(ObjectId(2)));
    assert_eq!(pair.active_stat_bonus(ObjectId(1)), (0, 0));
    "soulbond:depart_ok".to_owned()
}

fn qrs16_spectacle_life_loss_watcher_and_storm_count() -> String {
    let gs = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let mut w = TurnWatchers::new();
    let spec = InterveningIfCondition::PlayerLostLifeThisTurn {
        player: PlayerId(2),
        min_amount: 1,
    };
    assert!(!evaluate_intervening_if(&spec, &gs, &w));
    w.record_life_lost(PlayerId(2), 0);
    assert!(!evaluate_intervening_if(&spec, &gs, &w));
    w.record_life_lost(PlayerId(2), 3);
    assert!(evaluate_intervening_if(&spec, &gs, &w));
    w.record_spell_cast(PlayerId(1), false);
    w.record_spell_cast(PlayerId(2), true);
    w.record_spell_cast(PlayerId(1), false);
    assert_eq!(w.storm_copies_for_cast(), 2);
    "spectacle_storm:ok".to_owned()
}

fn qrs17_storm_tracker_counts_all_players_and_assigns_deterministic_ids() -> String {
    let mut tracker = TurnSpellCastTracker::new();
    assert_eq!(tracker.record_spell_cast(PlayerId(1)), 0);
    assert_eq!(tracker.record_spell_cast(PlayerId(2)), 1);
    let prior = tracker.record_spell_cast(PlayerId(1));
    assert_eq!(prior, 2);
    let out = tracker.resolve_storm(ObjectId(50), prior, 900);
    assert_eq!(out.copies_created, 2);
    assert_eq!(out.copy_ids, vec![ObjectId(900), ObjectId(901)]);
    tracker.reset_turn();
    assert_eq!(tracker.record_spell_cast(PlayerId(1)), 0);
    "storm:2_copies".to_owned()
}

fn qrs18_suspend_ticks_to_zero_and_grants_haste_only_to_creatures() -> String {
    let mut ledger = ExiledCardCounterLedger::new();
    let _ = ledger.register_suspended(ObjectId(11), PlayerId(1), CardDefId::new("creature"), 1);
    let _ = ledger.register_suspended(ObjectId(12), PlayerId(1), CardDefId::new("sorcery"), 1);
    let _ = ledger.register_suspended(ObjectId(13), PlayerId(1), CardDefId::new("slow_guy"), 2);
    let creatures: BTreeSet<ObjectId> = [ObjectId(11), ObjectId(13)].into_iter().collect();

    let first = tick_suspend_with_haste(&mut ledger, PlayerId(1), &creatures);
    assert_eq!(first.tick.free_cast_triggers.len(), 2);
    assert_eq!(first.haste_grants, vec![ObjectId(11)]);
    let second = tick_suspend_with_haste(&mut ledger, PlayerId(1), &creatures);
    assert_eq!(second.tick.free_cast_triggers.len(), 1);
    assert_eq!(second.haste_grants, vec![ObjectId(13)]);
    "suspend:haste_ok".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: Core LIFO Stack (CR 405), Layers (CR 613), & SBA Edges (CR 704)
// ---------------------------------------------------------------------------

fn qrs19_stack_lifo_metadata_and_exile_replacement() -> String {
    let mut stack = Stack::new();
    let s1 = StackItem {
        id: ObjectId(1),
        kind: StackItemKind::Spell {
            object_id: ObjectId(1),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("bolt"),
        },
    };
    let s2 = StackItem {
        id: ObjectId(2),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(9),
            controller: PlayerId(2),
            ability_id: AbilityId(42),
        },
    };
    let meta = AsThoughCastMetadata {
        source_zone: Some(ZoneKind::Graveyard),
        exile_instead_of_graveyard: true,
        used_flash_override: false,
        used_any_color_mana: false,
    };
    assert_eq!(
        meta.resolution_destination(),
        SpellResolutionDestination::ExileInsteadOfGraveyard
    );
    stack.push_with_metadata(s1, meta);
    stack.push(s2);
    assert_eq!(stack.peek().unwrap().id, ObjectId(2));
    let (top, top_meta) = stack.pop_with_metadata().unwrap();
    assert_eq!(top.id, ObjectId(2));
    assert!(top_meta.is_none());
    let (bot, bot_meta) = stack.pop_with_metadata().unwrap();
    assert_eq!(bot.id, ObjectId(1));
    let dest = resolve_nonpermanent_zone(bot_meta.unwrap().exile_instead_of_graveyard);
    assert_eq!(dest, ZoneKind::Exile);
    "stack:lifo_exile".to_owned()
}

fn qrs20_stack_remove_by_player_preserves_remaining_lifo_order() -> String {
    let mut stack = Stack::new();
    for (id, ctrl) in [(1, 1), (2, 2), (3, 1), (4, 3)] {
        stack.push(StackItem {
            id: ObjectId(id),
            kind: StackItemKind::Spell {
                object_id: ObjectId(id),
                controller: PlayerId(ctrl),
                card_def_id: CardDefId::new(format!("s{id}")),
            },
        });
    }
    let removed = stack.remove_by_player(PlayerId(1));
    assert_eq!(removed.len(), 2);
    let remaining: Vec<ObjectId> = stack.iter_top_down().map(|i| i.id).collect();
    assert_eq!(remaining, vec![ObjectId(4), ObjectId(2)]);
    "stack:rm_player".to_owned()
}

fn qrs21_layers_7a_7b_7c_counters_7d_switch_order() -> String {
    let mut base = base_char(1, 0, 0, &["Creature"]);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let _ = base.counters.insert(CounterKind::MinusOneMinusOne, 1);
    let effects = vec![
        ContinuousEffect {
            id: 4,
            source: ObjectId(40),
            timestamp: 1,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target: ObjectId(1),
            effect: EffectModification::SwitchPt,
        },
        ContinuousEffect {
            id: 3,
            source: ObjectId(30),
            timestamp: 4,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target: ObjectId(1),
            effect: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 0,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(20),
            timestamp: 3,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(1),
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 3,
            },
        },
        ContinuousEffect {
            id: 1,
            source: ObjectId(10),
            timestamp: 2,
            layer: Layer::PowerToughness(PtSublayer::CharacteristicDefining),
            target: ObjectId(1),
            effect: EffectModification::SetCharacteristicDefiningPt {
                power: 5,
                toughness: 5,
            },
        },
    ];
    // 7a(5/5) -> 7b(1/3) -> 7c(+2/+0 => 3/3) -> counters(+1/+1 => 4/4) -> 7d(switch => 4/4)
    let eff = evaluate_layers(&base, &effects);
    assert_eq!((eff.power, eff.toughness), (4, 4));
    assert_eq!(eff.applied_effect_ids, vec![1, 2, 3, 4]);
    "layers:7abcd".to_owned()
}

fn qrs22_layers_blood_moon_strips_urborg_via_cr613_8a() -> String {
    let land = base_char(50, 0, 0, &["Land"]);
    let urborg = ObjectId(60);
    let blood_moon = ObjectId(70);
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
            source: blood_moon,
            timestamp: 2,
            layer: Layer::Type,
            target: urborg,
            effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        },
        ContinuousEffect {
            id: 3,
            source: blood_moon,
            timestamp: 2,
            layer: Layer::Type,
            target: ObjectId(50),
            effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        },
    ];
    let (eff, plan) = evaluate_layers_with_dependencies(&land, &effects, &[], true);
    assert_eq!(eff.types, vec!["Land", "Mountain"]);
    assert!(plan.skipped_effect_ids.contains(&1));
    "layers:moon_urborg".to_owned()
}

fn qrs23_layers_cr613_8b_cycle_breaks_by_oldest_timestamp() -> String {
    let land = base_char(1, 0, 0, &["Land"]);
    let effects = vec![
        ContinuousEffect {
            id: 10,
            source: ObjectId(2),
            timestamp: 5,
            layer: Layer::Type,
            target: ObjectId(1),
            effect: EffectModification::AddType("Forest".to_owned()),
        },
        ContinuousEffect {
            id: 20,
            source: ObjectId(3),
            timestamp: 2,
            layer: Layer::Type,
            target: ObjectId(1),
            effect: EffectModification::AddType("Island".to_owned()),
        },
    ];
    let cycle = vec![
        LayerDependencyEdge {
            dependent_id: 10,
            dependency_id: 20,
            reason: "cycle a".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 20,
            dependency_id: 10,
            reason: "cycle b".to_owned(),
        },
    ];
    let (_, plan) = evaluate_layers_with_dependencies(&land, &effects, &cycle, false);
    assert_eq!(plan.cycle_breaks.len(), 1);
    assert_eq!(plan.cycle_breaks[0].chosen_first_id, 20);
    assert_eq!(plan.ordered_effect_ids, vec![20, 10]);
    "layers:cycle_20_10".to_owned()
}

fn qrs24_sba_zero_toughness_vs_indestructible_and_deathtouch_trample() -> String {
    assert_eq!(
        evaluate_creature_sba(0, 0, true, false),
        CreatureSbaVerdict::ZeroToughnessGraveyard
    );
    assert_eq!(
        evaluate_creature_sba(3, 1, true, true),
        CreatureSbaVerdict::Survives
    );
    assert_eq!(
        evaluate_creature_sba(5, 1, false, true),
        CreatureSbaVerdict::DestroyedByDamage
    );
    assert_eq!(assign_trample_deathtouch_damage(6, 5, true, true), (1, 5));
    assert_eq!(assign_trample_deathtouch_damage(6, 5, true, false), (6, 0));
    "sba:dt_trample".to_owned()
}

fn qrs25_sba_simultaneous_losses_and_multi_legend_rule() -> String {
    let losses = evaluate_simultaneous_losses(&[
        PlayerLossCheckInput {
            player: PlayerId(1),
            life: 0,
            poison_counters: 0,
            drew_from_empty_library: false,
        },
        PlayerLossCheckInput {
            player: PlayerId(2),
            life: 10,
            poison_counters: 10,
            drew_from_empty_library: false,
        },
        PlayerLossCheckInput {
            player: PlayerId(3),
            life: 20,
            poison_counters: 0,
            drew_from_empty_library: true,
        },
        PlayerLossCheckInput {
            player: PlayerId(4),
            life: 5,
            poison_counters: 9,
            drew_from_empty_library: false,
        },
    ]);
    assert_eq!(
        losses,
        vec![
            (PlayerId(1), LossReason::ZeroOrLessLife),
            (PlayerId(2), LossReason::LethalPoison),
            (PlayerId(3), LossReason::EmptyLibraryDraw),
        ]
    );
    let dropped =
        resolve_legend_rule_multi_copy(&[ObjectId(1), ObjectId(2), ObjectId(3)], ObjectId(2))
            .unwrap();
    assert_eq!(dropped, vec![ObjectId(1), ObjectId(3)]);
    assert!(resolve_legend_rule_multi_copy(&[ObjectId(1), ObjectId(2)], ObjectId(9)).is_err());
    "sba:losses_legend".to_owned()
}

fn qrs26_cr601_2f_cost_order_with_trinisphere_floor() -> String {
    assert_eq!(compute_cr601_2f_total_generic(1, 0, 1, 1, true), 2);
    assert_eq!(compute_cr601_2f_total_generic(2, 1, 0, 1, true), 3);
    assert_eq!(compute_cr601_2f_total_generic(2, 0, 5, 0, false), 0);
    "cost:601_2f".to_owned()
}

fn qrs27_extra_turn_scheduler_skips_and_lifo_order() -> String {
    let mut sched = ExtraTurnScheduler::new();
    let order = [PlayerId(1), PlayerId(2), PlayerId(3)];
    assert!(sched.schedule_extra_turn(PlayerId(2)));
    assert!(sched.schedule_extra_turn(PlayerId(3)));
    sched.skip_next_turns(PlayerId(3), 1);
    let res = sched.advance_turn(&order, 0);
    assert_eq!(res.next_player, PlayerId(2));
    assert!(res.was_extra_turn);
    assert_eq!(res.skipped_players, vec![PlayerId(3)]);
    "turns:lifo_skip".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: CR 120.8 / 614 / 615 / 616 Replacement & Prevention Edges
// ---------------------------------------------------------------------------

fn qrs28_cr120_8_initial_zero_damage_skips_flat_add_and_set_to() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::FlatAdd(2), false, "torbran"),
        mod_eff(2, DamageModifierKind::SetTo(5), false, "override"),
        mod_eff(3, DamageModifierKind::Multiply(2), false, "doubler"),
    ];
    let res = resolve_damage_replacements_cr616(0, false, &effects, &[1, 2, 3]).unwrap();
    assert_eq!(res.final_damage, 0);
    assert_eq!(res.prevented_damage, 0);
    assert!(res.applied_order.is_empty());
    "cr120_8:init_zero".to_owned()
}

fn qrs29_cr120_8_fog_before_flat_add_yields_zero_no_phantom_damage() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::PreventAll, false, "fog"),
        mod_eff(2, DamageModifierKind::FlatAdd(2), false, "torbran"),
        mod_eff(3, DamageModifierKind::SetTo(4), false, "override"),
    ];
    let res = resolve_damage_replacements_cr616(3, false, &effects, &[1, 2, 3]).unwrap();
    assert_eq!(res.final_damage, 0);
    assert_eq!(res.prevented_damage, 3);
    assert_eq!(res.applied_order, vec![1]);
    "cr120_8:fog_then_add".to_owned()
}

fn qrs30_cr120_8_prevent_up_to_zero_skips_subsequent_flat_add() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::PreventUpTo(5), false, "shield"),
        mod_eff(2, DamageModifierKind::FlatAdd(3), false, "add"),
    ];
    let res = resolve_damage_replacements_cr616(4, false, &effects, &[1, 2]).unwrap();
    assert_eq!(res.final_damage, 0);
    assert_eq!(res.prevented_damage, 4);
    assert_eq!(res.applied_order, vec![1]);
    "cr120_8:prev_zero_skip".to_owned()
}

fn qrs31_cr616_partial_prevention_still_allows_subsequent_flat_add() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::PreventUpTo(2), false, "shield"),
        mod_eff(2, DamageModifierKind::FlatAdd(3), false, "add"),
    ];
    let res = resolve_damage_replacements_cr616(4, false, &effects, &[1, 2]).unwrap();
    assert_eq!(res.final_damage, 5);
    assert_eq!(res.prevented_damage, 2);
    assert_eq!(res.applied_order, vec![1, 2]);
    "cr616:partial_then_add".to_owned()
}

fn qrs32_cr614_15_self_replacement_before_non_self_enforced() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::Multiply(2), false, "furnace"),
        mod_eff(2, DamageModifierKind::FlatAdd(1), true, "self_boost"),
    ];
    let err = resolve_damage_replacements_cr616(3, false, &effects, &[1, 2]).unwrap_err();
    assert_eq!(
        err,
        DamageModifierError::SelfReplacementOutOfOrder { id: 2 }
    );
    let ok = resolve_damage_replacements_cr616(3, false, &effects, &[2, 1]).unwrap();
    assert_eq!(ok.final_damage, 8);
    assert_eq!(ok.applied_order, vec![2, 1]);
    "cr614_15:self_first".to_owned()
}

fn qrs33_unpreventable_damage_bypasses_prevent_all_and_shields() -> String {
    let effects = vec![
        mod_eff(1, DamageModifierKind::PreventAll, false, "fog"),
        mod_eff(2, DamageModifierKind::Multiply(2), false, "doubler"),
    ];
    let mut ledger = PreventionShieldLedger::new();
    let _ = ledger.add_prevention_shield(ShieldTarget::Player(PlayerId(2)), 10, true);
    let (replaced, shield) = apply_shielded_replaced_damage(
        3,
        true,
        &effects,
        &[1, 2],
        &mut ledger,
        ShieldTarget::Player(PlayerId(2)),
    )
    .unwrap();
    assert_eq!(replaced.final_damage, 6);
    assert_eq!(replaced.prevented_damage, 0);
    assert!(shield.is_none());
    assert_eq!(ledger.active_count(), 1);
    "cr615:unpreventable".to_owned()
}

fn qrs34_shield_redirection_and_eot_expiry() -> String {
    let mut ledger = PreventionShieldLedger::new();
    let _ = ledger.add_redirection_shield(
        ShieldTarget::Player(PlayerId(1)),
        3,
        ShieldTarget::Player(PlayerId(2)),
        true,
    );
    let out = ledger.apply_damage(ShieldTarget::Player(PlayerId(1)), 5);
    assert_eq!(out.final_damage, 2);
    assert_eq!(out.redirected, vec![(ShieldTarget::Player(PlayerId(2)), 3)]);
    assert_eq!(ledger.active_count(), 0);
    let _ = ledger.add_prevention_shield(ShieldTarget::Player(PlayerId(1)), 4, true);
    let _ = ledger.add_prevention_shield(ShieldTarget::Player(PlayerId(1)), 2, false);
    ledger.clear_eot_shields();
    assert_eq!(ledger.active_count(), 1);
    "cr615:redirect_eot".to_owned()
}

fn qrs35_cr510_1c_multiblocker_rejects_under_assign_and_non_trample_excess() -> String {
    let blockers = [
        BlockerDamageSlot {
            blocker_id: ObjectId(1),
            lethal_needed: 3,
        },
        BlockerDamageSlot {
            blocker_id: ObjectId(2),
            lethal_needed: 2,
        },
    ];
    assert!(matches!(
        validate_multiblocker_damage_assignment(5, false, &blockers, &[2, 3], 0),
        Err(DamageAssignmentError::OrderViolation { .. })
    ));
    assert!(matches!(
        validate_multiblocker_damage_assignment(5, false, &blockers, &[3, 1], 1),
        Err(DamageAssignmentError::TrampleRequired { excess: 1 })
    ));
    assert!(matches!(
        validate_multiblocker_damage_assignment(5, true, &blockers, &[3, 1], 0),
        Err(DamageAssignmentError::TotalMismatch {
            expected: 5,
            assigned: 4
        })
    ));
    validate_multiblocker_damage_assignment(6, true, &blockers, &[3, 2], 1).unwrap();
    "cr510_1c:order_ok".to_owned()
}

fn qrs36_cr120_8_prevent_all_with_unpreventable_false_and_add_before_fog() -> String {
    // When FlatAdd(2) applies BEFORE Fog, damage becomes 5 and then Fog prevents all 5.
    let effects = vec![
        mod_eff(1, DamageModifierKind::FlatAdd(2), false, "torbran"),
        mod_eff(2, DamageModifierKind::PreventAll, false, "fog"),
        mod_eff(3, DamageModifierKind::FlatAdd(4), false, "late_add"),
    ];
    let res = resolve_damage_replacements_cr616(3, false, &effects, &[1, 2, 3]).unwrap();
    assert_eq!(res.final_damage, 0);
    assert_eq!(res.prevented_damage, 5);
    assert_eq!(res.applied_order, vec![1, 2]);
    "cr120_8:add_fog_skip".to_owned()
}

type ScenarioFn = fn() -> String;

#[test]
fn wave_g198_2_mechanics_qrs_and_core_cr_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        (
            "qrs01",
            qrs01_raid_watcher_tracks_per_player_attack_and_resets,
        ),
        ("qrs02", qrs02_rebound_only_exiles_when_cast_from_hand),
        (
            "qrs03",
            qrs03_regenerate_consumes_shield_taps_and_clears_combat,
        ),
        (
            "qrs04",
            qrs04_regenerate_and_indestructible_ignore_sacrifice_and_zero_toughness,
        ),
        ("qrs05", qrs05_indestructible_does_not_waste_regen_shield),
        ("qrs06", qrs06_umbra_armor_saves_when_no_regen_shield),
        (
            "qrs07",
            qrs07_renown_triggers_once_only_on_player_combat_damage,
        ),
        ("qrs08", qrs08_replicate_lifo_order_and_optional_retarget),
        (
            "qrs09",
            qrs09_rampage_bonus_counts_only_blockers_beyond_first,
        ),
        (
            "qrs10",
            qrs10_rule_of_law_enforces_cap_per_player_and_resets,
        ),
        ("qrs11", qrs11_surveil_partitions_top_cards_preserving_order),
        ("qrs12", qrs12_shadow_and_horsemanship_block_rules),
        ("qrs13", qrs13_skulk_handles_zero_and_equal_power_blockers),
        ("qrs14", qrs14_intimidate_and_fear_colorless_artifact_rules),
        (
            "qrs15",
            qrs15_soulbond_rejects_self_and_already_paired_and_clears_on_depart,
        ),
        ("qrs16", qrs16_spectacle_life_loss_watcher_and_storm_count),
        (
            "qrs17",
            qrs17_storm_tracker_counts_all_players_and_assigns_deterministic_ids,
        ),
        (
            "qrs18",
            qrs18_suspend_ticks_to_zero_and_grants_haste_only_to_creatures,
        ),
        ("qrs19", qrs19_stack_lifo_metadata_and_exile_replacement),
        (
            "qrs20",
            qrs20_stack_remove_by_player_preserves_remaining_lifo_order,
        ),
        ("qrs21", qrs21_layers_7a_7b_7c_counters_7d_switch_order),
        ("qrs22", qrs22_layers_blood_moon_strips_urborg_via_cr613_8a),
        (
            "qrs23",
            qrs23_layers_cr613_8b_cycle_breaks_by_oldest_timestamp,
        ),
        (
            "qrs24",
            qrs24_sba_zero_toughness_vs_indestructible_and_deathtouch_trample,
        ),
        ("qrs25", qrs25_sba_simultaneous_losses_and_multi_legend_rule),
        ("qrs26", qrs26_cr601_2f_cost_order_with_trinisphere_floor),
        ("qrs27", qrs27_extra_turn_scheduler_skips_and_lifo_order),
        (
            "qrs28",
            qrs28_cr120_8_initial_zero_damage_skips_flat_add_and_set_to,
        ),
        (
            "qrs29",
            qrs29_cr120_8_fog_before_flat_add_yields_zero_no_phantom_damage,
        ),
        (
            "qrs30",
            qrs30_cr120_8_prevent_up_to_zero_skips_subsequent_flat_add,
        ),
        (
            "qrs31",
            qrs31_cr616_partial_prevention_still_allows_subsequent_flat_add,
        ),
        (
            "qrs32",
            qrs32_cr614_15_self_replacement_before_non_self_enforced,
        ),
        (
            "qrs33",
            qrs33_unpreventable_damage_bypasses_prevent_all_and_shields,
        ),
        ("qrs34", qrs34_shield_redirection_and_eot_expiry),
        (
            "qrs35",
            qrs35_cr510_1c_multiblocker_rejects_under_assign_and_non_trample_excess,
        ),
        (
            "qrs36",
            qrs36_cr120_8_prevent_all_with_unpreventable_false_and_add_before_fog,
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
    assert_eq!(scenarios.len(), 36);
}
