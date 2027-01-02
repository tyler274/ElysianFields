//! Wave G207.2 clean-room CR 306 / 606 / 714 / 712 Planeswalker, Saga & DFC audit suite.
//!
//! Exercises 32 deterministic scenarios across 3 clusters:
//! 1. CR 306 / 606 / 310 / 114: Planeswalker loyalty ETB, sorcery-speed & controller guards,
//!    once-per-turn cap, negative cost / `i32::MIN` / overflow, damage-to-loyalty, CR 704.5i
//!    zero-loyalty SBA into owner graveyard, Battle/Siege defense & protector invariants, and
//!    command-zone EmblemRegistry bounds.
//! 2. CR 714 / 702.155 / 704.5s: Saga ETB lore, precombat main trigger only, multi-counter
//!    chapter skip/ordering, Read Ahead entry/validation/final-chapter guard, CR 704.5s
//!    sacrifice only after final chapter leaves stack, and GameState SBA application.
//! 3. CR 712 / 707 / 708 / 709 / 715: TDFC transform preserving identity/counters/attachments/
//!    tap state, CR 712.8e front-face mana value, Copy/Mutate pile rules & depth cap, FaceDown
//!    Morph/Manifest/Disguise/Cloak Ward {2}, and Split/Adventure/Room MultiFaceState.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::dfc::{
    CardSideSelection, CopiableValues, CopyEffectKind, DfcFace, DfcFaceSpec, DfcState,
    FaceDownKind, FaceDownState, MAX_MUTATE_STACK_DEPTH, MultiFaceState, MutateStack,
    apply_copy_effect, copy_spell_preserving_targets, transform_permanent,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId, ZoneId};
use ef_mtg_rules::planeswalker::{
    BattleError, BattleState, EmblemDescriptor, EmblemRegistry, LoyaltyActivationContext,
    LoyaltyActivationError, MAX_EMBLEMS_PER_REGISTRY, PlaneswalkerState,
    RULE_PLANESWALKER_ZERO_LOYALTY, apply_planeswalker_zero_loyalty_sbas,
    check_planeswalker_zero_loyalty_sbas,
};
use ef_mtg_rules::saga::{
    RULE_SAGA_READ_AHEAD, RULE_SAGA_SACRIFICE, SagaError, SagaState, apply_saga_sacrifice_sbas,
    check_saga_sacrifice_sbas,
};
use ef_mtg_rules::state::{CounterKind, FormatRules, GameState, PermanentState, TapState};
use ef_mtg_rules::turn::Phase;
use ef_mtg_rules::zones::{ZoneContents, ZoneKind};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn pw_ctx(
    id: u64,
    ctrl: u32,
    actor: u32,
    active: u32,
    phase: Phase,
    stack_empty: bool,
) -> LoyaltyActivationContext {
    LoyaltyActivationContext {
        object_id: ObjectId(id),
        controller: PlayerId(ctrl),
        actor: PlayerId(actor),
        active_player: PlayerId(active),
        phase,
        stack_empty,
    }
}

fn game_with_owner_gy(id: u64, owner: u32, ctrl: u32) -> GameState {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.zones.insert(
        ZoneId(1),
        ZoneContents::new(ZoneId(1), ZoneKind::Graveyard, Some(PlayerId(1))),
    );
    let _ = gs.zones.insert(
        ZoneId(2),
        ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(2))),
    );
    let _ = gs.permanents.insert(
        ObjectId(id),
        PermanentState {
            object_id: ObjectId(id),
            card_def_id: CardDefId::new("perm"),
            controller: PlayerId(ctrl),
            owner: PlayerId(owner),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 2,
            toughness: 2,
            marked_damage: 0,
            is_creature: false,
        },
    );
    gs
}

fn copiable(name: &str, mv: u32, p: i32, t: i32, kws: &[&str], abs: &[&str]) -> CopiableValues {
    CopiableValues {
        card_def_id: CardDefId::new(name),
        name: name.to_owned(),
        mana_value: mv,
        types: vec!["Creature".to_owned()],
        power: p,
        toughness: t,
        keywords: kws.iter().map(|s| (*s).to_owned()).collect(),
        abilities: abs.iter().map(|s| (*s).to_owned()).collect(),
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: CR 306 / 606 / 310 / 114 Planeswalkers, Battles & Emblems
// ---------------------------------------------------------------------------

fn pw01_starting_loyalty_and_positive_activation() -> String {
    let mut pw = PlaneswalkerState::new(3);
    assert_eq!(pw.starting_loyalty, 3);
    assert_eq!(pw.loyalty_counters, 3);
    let out = pw
        .activate_loyalty(pw_ctx(1, 1, 1, 1, Phase::PrecombatMain, true), 2)
        .expect("plus 2 legal");
    assert_eq!(out.previous_loyalty, 3);
    assert_eq!(out.new_loyalty, 5);
    assert!(pw.loyalty_activated_this_turn);
    "cr306:plus2".to_owned()
}

fn pw02_loyalty_activation_rejects_wrong_controller_and_timing() -> String {
    let pw = PlaneswalkerState::new(4);
    assert!(matches!(
        pw.check_loyalty_activation(pw_ctx(1, 1, 2, 1, Phase::PrecombatMain, true), 1),
        Err(LoyaltyActivationError::NotController { .. })
    ));
    assert!(matches!(
        pw.check_loyalty_activation(pw_ctx(1, 1, 1, 2, Phase::PrecombatMain, true), 1),
        Err(LoyaltyActivationError::NotSorcerySpeed { .. })
    ));
    assert!(matches!(
        pw.check_loyalty_activation(pw_ctx(1, 1, 1, 1, Phase::PostcombatMain, false), 1),
        Err(LoyaltyActivationError::NotSorcerySpeed { .. })
    ));
    assert!(
        pw.check_loyalty_activation(pw_ctx(1, 1, 1, 1, Phase::PostcombatMain, true), 0)
            .is_ok()
    );
    "cr606:guards".to_owned()
}

fn pw03_once_per_turn_cap_and_reset_for_new_turn() -> String {
    let mut pw = PlaneswalkerState::new(3);
    let _ = pw
        .activate_loyalty(pw_ctx(1, 1, 1, 1, Phase::PrecombatMain, true), 1)
        .unwrap();
    assert!(matches!(
        pw.activate_loyalty(pw_ctx(1, 1, 1, 1, Phase::PostcombatMain, true), 0),
        Err(LoyaltyActivationError::AlreadyActivatedThisTurn { .. })
    ));
    pw.reset_turn_activation();
    assert!(
        pw.activate_loyalty(pw_ctx(1, 1, 1, 1, Phase::PrecombatMain, true), -4)
            .is_ok()
    );
    assert!(pw.is_zero_loyalty());
    "cr606:once".to_owned()
}

fn pw04_negative_cost_insufficient_i32_min_and_overflow() -> String {
    let mut pw = PlaneswalkerState::new(2);
    assert!(matches!(
        pw.check_loyalty_activation(pw_ctx(1, 1, 1, 1, Phase::PrecombatMain, true), -3),
        Err(LoyaltyActivationError::InsufficientLoyalty {
            required: 3,
            available: 2,
            ..
        })
    ));
    assert!(matches!(
        pw.check_loyalty_activation(pw_ctx(1, 1, 1, 1, Phase::PrecombatMain, true), i32::MIN),
        Err(LoyaltyActivationError::InsufficientLoyalty { .. })
    ));
    pw.loyalty_counters = u32::MAX;
    assert!(matches!(
        pw.check_loyalty_activation(pw_ctx(1, 1, 1, 1, Phase::PrecombatMain, true), 1),
        Err(LoyaltyActivationError::LoyaltyOverflow { .. })
    ));
    "cr606:bounds".to_owned()
}

fn pw05_damage_removes_loyalty_and_saturates_at_zero() -> String {
    let mut pw = PlaneswalkerState::new(4);
    assert_eq!(pw.apply_damage(2), 2);
    assert!(!pw.is_zero_loyalty());
    assert_eq!(pw.apply_damage(9), 0);
    assert!(pw.is_zero_loyalty());
    "cr306_8:dmg".to_owned()
}

fn pw06_zero_loyalty_sba_moves_to_owner_graveyard() -> String {
    let mut gs = game_with_owner_gy(10, 1, 2);
    let mut dead_pw = PlaneswalkerState::new(3);
    let _ = dead_pw.apply_damage(3);
    let alive_pw = PlaneswalkerState::new(2);
    let sbas = check_planeswalker_zero_loyalty_sbas([
        (ObjectId(10), PlayerId(2), &dead_pw),
        (ObjectId(11), PlayerId(1), &alive_pw),
    ]);
    assert_eq!(sbas.len(), 1);
    assert_eq!(sbas[0].rule, RULE_PLANESWALKER_ZERO_LOYALTY);
    let moved = apply_planeswalker_zero_loyalty_sbas(&mut gs, &sbas);
    assert_eq!(moved, vec![ObjectId(10)]);
    assert!(!gs.permanents.contains_key(&ObjectId(10)));
    assert!(gs.zones[&ZoneId(1)].contains(ObjectId(10)));
    "cr704_5i:gy".to_owned()
}

fn pw07_siege_battle_defense_and_protector_invariants() -> String {
    assert_eq!(
        BattleState::new_siege(ObjectId(1), PlayerId(1), PlayerId(1), 5),
        Err(BattleError::ProtectorMatchesController {
            controller: PlayerId(1),
            protector: PlayerId(1),
        })
    );
    let mut b = BattleState::new_siege(ObjectId(1), PlayerId(1), PlayerId(2), 4).unwrap();
    assert_eq!(
        b.change_protector(PlayerId(1)),
        Err(BattleError::ProtectorMatchesController {
            controller: PlayerId(1),
            protector: PlayerId(1),
        })
    );
    assert!(b.change_protector(PlayerId(3)).is_ok());
    let hit1 = b.apply_damage(2);
    assert!(!hit1.triggered_flip_cast);
    let hit2 = b.apply_damage(5);
    assert!(hit2.triggered_flip_cast);
    assert!(b.defeated());
    assert!(b.back_face_ready_to_cast);
    "cr310:siege".to_owned()
}

fn pw08_siege_starting_zero_defense_is_immediately_defeated() -> String {
    let b = BattleState::new_siege(ObjectId(2), PlayerId(1), PlayerId(2), 0).unwrap();
    assert!(b.defeated());
    assert!(b.back_face_ready_to_cast);
    "cr310:zero".to_owned()
}

fn pw09_emblem_registry_enforces_command_zone_and_cap() -> String {
    let mut reg = EmblemRegistry::new();
    assert!(reg.is_empty());
    let mut e = EmblemDescriptor::new_command_zone(ObjectId(1), PlayerId(1), "Liliana", "Sac");
    e.in_command_zone = false;
    assert!(reg.push(e));
    assert!(reg.for_controller(PlayerId(1))[0].in_command_zone);
    for idx in 1..MAX_EMBLEMS_PER_REGISTRY {
        assert!(reg.push(EmblemDescriptor::new_command_zone(
            ObjectId(idx as u64 + 10),
            PlayerId(2),
            "PW",
            "Eff",
        )));
    }
    assert!(!reg.push(EmblemDescriptor::new_command_zone(
        ObjectId(999),
        PlayerId(1),
        "Extra",
        "Eff",
    )));
    assert_eq!(reg.len(), MAX_EMBLEMS_PER_REGISTRY);
    "cr114:emblem".to_owned()
}

fn pw10_apply_zero_loyalty_sba_ignores_already_removed_object() -> String {
    let mut gs = game_with_owner_gy(99, 1, 1);
    let pw = PlaneswalkerState::new(0);
    let sbas = check_planeswalker_zero_loyalty_sbas([(ObjectId(77), PlayerId(1), &pw)]);
    assert!(apply_planeswalker_zero_loyalty_sbas(&mut gs, &sbas).is_empty());
    "cr704_5i:noop".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: CR 714 / 702.155 / 704.5s Sagas & Read Ahead
// ---------------------------------------------------------------------------

fn sg11_saga_etb_and_precombat_main_chapter_progression() -> String {
    let mut saga = SagaState::new(3, [(1, "Draw"), (2, "Ramp"), (3, "Win")]);
    let etb = saga.advance_on_etb(ObjectId(1), PlayerId(1));
    assert_eq!(etb.len(), 1);
    assert_eq!(etb[0].chapter, 1);
    assert_eq!(etb[0].label, "Draw");
    assert!(
        saga.advance_on_precombat_main(ObjectId(1), PlayerId(1), Phase::PostcombatMain)
            .is_empty()
    );
    let ch2 = saga.advance_on_precombat_main(ObjectId(1), PlayerId(1), Phase::PrecombatMain);
    assert_eq!(ch2[0].chapter, 2);
    assert!(!saga.final_chapter_on_stack);
    let ch3 = saga.advance_on_precombat_main(ObjectId(1), PlayerId(1), Phase::PrecombatMain);
    assert_eq!(ch3[0].chapter, 3);
    assert!(saga.final_chapter_on_stack);
    assert!(!saga.should_sacrifice_sba());
    saga.mark_final_chapter_resolved();
    assert!(saga.should_sacrifice_sba());
    "cr714:prog".to_owned()
}

fn sg12_saga_multi_counter_advance_triggers_crossed_chapters_in_order() -> String {
    let mut saga = SagaState::with_chapters(3);
    let fired = saga.advance_lore(ObjectId(2), PlayerId(1), 4);
    assert_eq!(
        fired.iter().map(|t| t.chapter).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(saga.lore_counters, 4);
    assert!(saga.final_chapter_on_stack);
    let drained = saga.drain_triggered_chapters();
    assert_eq!(drained.len(), 3);
    assert!(saga.drain_triggered_chapters().is_empty());
    "cr714_2b:multi".to_owned()
}

fn sg13_saga_zero_lore_advance_is_noop() -> String {
    let mut saga = SagaState::with_chapters(3);
    assert!(saga.advance_lore(ObjectId(1), PlayerId(1), 0).is_empty());
    assert_eq!(saga.lore_counters, 0);
    "cr714:zero".to_owned()
}

fn sg14_saga_read_ahead_skips_earlier_and_guards_final_chapter() -> String {
    let mut saga = SagaState::with_chapters(3);
    let out = saga
        .enter_with_read_ahead(ObjectId(5), PlayerId(1), 3)
        .expect("read ahead ch3");
    assert_eq!(out.rule, RULE_SAGA_READ_AHEAD);
    assert_eq!(out.triggered.chapter, 3);
    assert_eq!(out.skipped_chapters, vec![1, 2]);
    assert!(saga.final_chapter_on_stack);
    assert!(!saga.should_sacrifice_sba());
    saga.mark_final_chapter_resolved();
    assert!(saga.should_sacrifice_sba());
    "cr702_155:final".to_owned()
}

fn sg15_saga_read_ahead_validation_errors() -> String {
    let mut empty = SagaState::with_chapters(0);
    assert_eq!(
        empty.enter_with_read_ahead(ObjectId(1), PlayerId(1), 1),
        Err(SagaError::EmptySagaChapters)
    );
    let mut saga = SagaState::with_chapters(3);
    assert_eq!(
        saga.enter_with_read_ahead(ObjectId(1), PlayerId(1), 0),
        Err(SagaError::InvalidReadAheadChapter {
            chosen: 0,
            chapter_count: 3
        })
    );
    assert_eq!(
        saga.enter_with_read_ahead(ObjectId(1), PlayerId(1), 4),
        Err(SagaError::InvalidReadAheadChapter {
            chosen: 4,
            chapter_count: 3
        })
    );
    let _ = saga.advance_on_etb(ObjectId(1), PlayerId(1));
    assert_eq!(
        saga.enter_with_read_ahead(ObjectId(1), PlayerId(1), 2),
        Err(SagaError::AlreadyEntered { current_lore: 1 })
    );
    "cr702_155:errs".to_owned()
}

fn sg16_saga_sacrifice_sba_moves_to_owner_graveyard() -> String {
    let mut gs = game_with_owner_gy(20, 1, 2);
    let mut done = SagaState::with_chapters(2);
    let _ = done.advance_lore(ObjectId(20), PlayerId(2), 2);
    done.mark_final_chapter_resolved();
    let mut active = SagaState::with_chapters(2);
    let _ = active.advance_lore(ObjectId(21), PlayerId(1), 2);
    let sbas = check_saga_sacrifice_sbas([
        (ObjectId(20), PlayerId(2), &done),
        (ObjectId(21), PlayerId(1), &active),
    ]);
    assert_eq!(sbas.len(), 1);
    assert_eq!(sbas[0].rule, RULE_SAGA_SACRIFICE);
    let moved = apply_saga_sacrifice_sbas(&mut gs, &sbas);
    assert_eq!(moved, vec![ObjectId(20)]);
    assert!(!gs.permanents.contains_key(&ObjectId(20)));
    assert!(gs.zones[&ZoneId(1)].contains(ObjectId(20)));
    "cr704_5s:sac".to_owned()
}

fn sg17_saga_zero_chapters_never_triggers_sacrifice_in_sba_helper() -> String {
    let saga = SagaState::with_chapters(0);
    assert!(!saga.should_sacrifice_sba());
    "cr714:empty".to_owned()
}

fn sg18_saga_default_label_fallback_for_unlabeled_chapter() -> String {
    let saga = SagaState::new(3, [(1, "Intro")]);
    assert_eq!(saga.chapter_label(1), "Intro");
    assert_eq!(saga.chapter_label(2), "Chapter 2");
    "cr714:label".to_owned()
}

fn sg19_saga_read_ahead_middle_chapter_does_not_flag_final() -> String {
    let mut saga = SagaState::with_chapters(4);
    let out = saga
        .enter_with_read_ahead(ObjectId(3), PlayerId(1), 2)
        .unwrap();
    assert_eq!(out.skipped_chapters, vec![1]);
    assert!(!saga.final_chapter_on_stack);
    assert!(!saga.should_sacrifice_sba());
    "cr702_155:mid".to_owned()
}

fn sg20_saga_extra_lore_after_final_resolved_keeps_sba_ready() -> String {
    let mut saga = SagaState::with_chapters(2);
    let _ = saga.advance_lore(ObjectId(1), PlayerId(1), 2);
    saga.mark_final_chapter_resolved();
    assert!(saga.advance_lore(ObjectId(1), PlayerId(1), 1).is_empty());
    assert!(saga.should_sacrifice_sba());
    "cr704_5s:over".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: CR 712 / 707 / 708 / 709 / 715 DFC, Copy, Face-Down & Multi-Face
// ---------------------------------------------------------------------------

fn df21_dfc_transform_preserves_id_counters_attachments_tap_state() -> String {
    let front = DfcFaceSpec::creature("Pilot", CardDefId::new("pilot"), 3, 2, 2)
        .legendary()
        .with_subtype("Human");
    let back = DfcFaceSpec::creature("Mecha", CardDefId::new("mecha"), 0, 5, 5)
        .legendary()
        .with_card_type("Artifact")
        .with_ability("flying");
    let mut dfc = DfcState::new(front, back);
    let mut perm = PermanentState {
        object_id: ObjectId(42),
        card_def_id: CardDefId::new("pilot"),
        controller: PlayerId(2),
        owner: PlayerId(1),
        tapped_state: TapState::Tapped,
        counters: BTreeMap::from([(CounterKind::PlusOnePlusOne, 2)]),
        power: 2,
        toughness: 2,
        marked_damage: 1,
        is_creature: true,
    };
    let atts = [ObjectId(100), ObjectId(101)];
    let out = transform_permanent(&mut perm, &mut dfc, &atts);
    assert_eq!(out.object_id, ObjectId(42));
    assert_eq!(out.from_face, DfcFace::Front);
    assert_eq!(out.to_face, DfcFace::Back);
    assert_eq!(out.preserved_tapped_state, TapState::Tapped);
    assert_eq!(out.preserved_attachments, atts);
    assert_eq!(out.preserved_counters[&CounterKind::PlusOnePlusOne], 2);
    assert_eq!(perm.card_def_id, CardDefId::new("mecha"));
    assert_eq!((perm.power, perm.toughness), (5, 5));
    assert_eq!(perm.marked_damage, 1);
    assert_eq!(perm.controller, PlayerId(2));
    assert_eq!(perm.owner, PlayerId(1));
    assert_eq!(dfc.transform_count, 1);
    "cr712_18:xform".to_owned()
}

fn df22_dfc_effective_mana_value_uses_front_face_cr712_8e() -> String {
    let front = DfcFaceSpec::creature("Front", CardDefId::new("f"), 4, 2, 2);
    let back = DfcFaceSpec::creature("Back", CardDefId::new("b"), 0, 6, 6);
    let mut dfc = DfcState::new(front, back);
    assert_eq!(dfc.effective_mana_value(), 4);
    assert_eq!(dfc.inactive_face().name, "Back");
    let _ = dfc.flip();
    assert_eq!(dfc.current_face, DfcFace::Back);
    assert_eq!(dfc.effective_mana_value(), 4);
    assert_eq!(dfc.inactive_face().name, "Front");
    "cr712_8e:mv".to_owned()
}

fn df23_dfc_double_flip_restores_front_and_counts_transforms() -> String {
    let front = DfcFaceSpec::creature("Day", CardDefId::new("day"), 2, 2, 2);
    let back = DfcFaceSpec::creature("Night", CardDefId::new("night"), 0, 3, 3);
    let mut dfc = DfcState::new(front, back);
    let _ = dfc.flip();
    let (from, to) = dfc.flip();
    assert_eq!((from, to), (DfcFace::Back, DfcFace::Front));
    assert_eq!(dfc.transform_count, 2);
    "cr712:roundtrip".to_owned()
}

fn df24_copy_effect_clone_and_mutate_top_vs_under() -> String {
    let base = copiable("Base", 2, 1, 1, &["reach"], &["ab_base"]);
    let src = copiable("Top", 5, 4, 4, &["flying"], &["ab_top", "ab_base"]);
    let clone = apply_copy_effect(&base, &src, &CopyEffectKind::Clone);
    assert_eq!(clone.name, "Top");
    assert_eq!(clone.abilities, vec!["ab_top", "ab_base"]);

    let on_top = apply_copy_effect(&base, &src, &CopyEffectKind::Mutate { on_top: true });
    assert_eq!((on_top.name.as_str(), on_top.power), ("Top", 4));
    assert!(on_top.keywords.contains("reach") && on_top.keywords.contains("flying"));
    assert_eq!(on_top.abilities, vec!["ab_top", "ab_base"]);

    let under = apply_copy_effect(&base, &src, &CopyEffectKind::Mutate { on_top: false });
    assert_eq!((under.name.as_str(), under.power), ("Base", 1));
    assert!(under.keywords.contains("reach") && under.keywords.contains("flying"));
    assert_eq!(under.abilities, vec!["ab_base", "ab_top"]);
    "cr707_729:copy".to_owned()
}

fn df25_copy_spell_preserving_targets_cr707_10() -> String {
    let base = copiable("Bolt", 1, 0, 0, &[], &["dmg3"]);
    let kind = copy_spell_preserving_targets(&[ObjectId(1), ObjectId(2)], ObjectId(99));
    assert!(matches!(
        kind,
        CopyEffectKind::SpellCopy {
            copy_id: ObjectId(99),
            keep_targets: true,
            ..
        }
    ));
    assert_eq!(apply_copy_effect(&base, &base, &kind).name, "Bolt");
    "cr707_10:spell".to_owned()
}

fn df26_mutate_stack_depth_cap_and_effective_values() -> String {
    let mut stack = MutateStack::new(copiable("B", 1, 1, 1, &["k0"], &["a0"]));
    assert!(stack.push_mutate(copiable("U", 2, 2, 2, &["k1"], &["a1"]), false));
    assert!(stack.push_mutate(copiable("T", 4, 4, 4, &["k2"], &["a2"]), true));
    let eff = stack.effective_copiable_values().unwrap();
    assert_eq!((eff.name.as_str(), eff.mana_value, eff.power), ("T", 4, 4));
    assert_eq!(eff.keywords.len(), 3);
    assert_eq!(eff.abilities, vec!["a2", "a0", "a1"]);
    while stack.depth() < MAX_MUTATE_STACK_DEPTH {
        assert!(stack.push_mutate(copiable("X", 1, 1, 1, &[], &[]), false));
    }
    assert!(!stack.push_mutate(copiable("Overflow", 1, 1, 1, &[], &[]), true));
    "cr729:stack_cap".to_owned()
}

fn df27_face_down_morph_manifest_disguise_cloak_ward() -> String {
    let hidden = copiable("Dragon", 6, 5, 5, &["flying"], &[]);
    let morph = FaceDownState::new(FaceDownKind::Morph, hidden.clone(), Some("{5}".to_owned()));
    assert!(!morph.has_ward_two());
    assert_eq!(morph.effective_power_toughness(), (2, 2));

    let manifest = FaceDownState::new(FaceDownKind::Manifest, hidden.clone(), None);
    assert!(!manifest.has_ward_two());

    let mut disguise = FaceDownState::new(FaceDownKind::Disguise, hidden.clone(), None);
    assert!(disguise.has_ward_two());
    assert!(disguise.turn_face_up());
    assert!(!disguise.has_ward_two());
    assert!(!disguise.turn_face_up());
    assert_eq!(disguise.effective_power_toughness(), (5, 5));

    let cloak = FaceDownState::new(FaceDownKind::Cloak, hidden, None);
    assert!(cloak.has_ward_two());
    "cr708:ward2".to_owned()
}

fn df28_multi_face_split_side_selection_rejects_invalid() -> String {
    let mut split = MultiFaceState::new_split("Fire", "Ice");
    assert!(split.select_side(CardSideSelection::Right));
    assert!(split.select_side(CardSideSelection::Fused));
    assert!(!split.select_side(CardSideSelection::AdventureSpell));
    assert!(!split.unlock_room(true));
    "cr709:split".to_owned()
}

fn df29_multi_face_adventure_sets_exile_flag() -> String {
    let mut adv = MultiFaceState::new_adventure("Giant", "Stomp");
    assert!(!adv.on_adventure_exile);
    assert!(!adv.select_side(CardSideSelection::Fused));
    assert!(adv.select_side(CardSideSelection::AdventureSpell));
    assert!(adv.on_adventure_exile);
    assert!(adv.select_side(CardSideSelection::CreatureMain));
    "cr715:adv".to_owned()
}

fn df30_multi_face_room_independent_door_unlock() -> String {
    let mut room = MultiFaceState::new_room("Hall", "Crypt");
    assert!(!room.unlocked_left && !room.unlocked_right);
    assert!(room.unlock_room(false));
    assert_eq!(room.selected, CardSideSelection::Right);
    assert!(room.unlock_room(true));
    assert_eq!(room.selected, CardSideSelection::BothRoomsUnlocked);
    assert!(!room.select_side(CardSideSelection::CreatureMain));
    "cr709_5:room".to_owned()
}

fn df31_transform_non_creature_to_creature_updates_flag() -> String {
    let front = DfcFaceSpec {
        is_creature: false,
        ..DfcFaceSpec::creature("Amulet", CardDefId::new("amulet"), 2, 0, 0)
    };
    let back = DfcFaceSpec::creature("Titan", CardDefId::new("titan"), 0, 7, 7);
    let mut dfc = DfcState::new(front, back);
    let mut perm = PermanentState {
        object_id: ObjectId(50),
        card_def_id: CardDefId::new("amulet"),
        controller: PlayerId(1),
        owner: PlayerId(1),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 0,
        toughness: 0,
        marked_damage: 0,
        is_creature: false,
    };
    let _ = transform_permanent(&mut perm, &mut dfc, &[]);
    assert!(perm.is_creature);
    assert_eq!((perm.power, perm.toughness), (7, 7));
    "cr712:nc_to_c".to_owned()
}

fn df32_dfc_face_opposite_involution() -> String {
    assert_eq!(DfcFace::Front.opposite(), DfcFace::Back);
    assert_eq!(DfcFace::Back.opposite().opposite(), DfcFace::Back);
    "cr712:inv".to_owned()
}

#[test]
fn wave_g207_2_pw_saga_dfc_cr306_cr714_cr712_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        ("pw01", pw01_starting_loyalty_and_positive_activation),
        (
            "pw02",
            pw02_loyalty_activation_rejects_wrong_controller_and_timing,
        ),
        ("pw03", pw03_once_per_turn_cap_and_reset_for_new_turn),
        ("pw04", pw04_negative_cost_insufficient_i32_min_and_overflow),
        ("pw05", pw05_damage_removes_loyalty_and_saturates_at_zero),
        ("pw06", pw06_zero_loyalty_sba_moves_to_owner_graveyard),
        ("pw07", pw07_siege_battle_defense_and_protector_invariants),
        (
            "pw08",
            pw08_siege_starting_zero_defense_is_immediately_defeated,
        ),
        ("pw09", pw09_emblem_registry_enforces_command_zone_and_cap),
        (
            "pw10",
            pw10_apply_zero_loyalty_sba_ignores_already_removed_object,
        ),
        ("sg11", sg11_saga_etb_and_precombat_main_chapter_progression),
        (
            "sg12",
            sg12_saga_multi_counter_advance_triggers_crossed_chapters_in_order,
        ),
        ("sg13", sg13_saga_zero_lore_advance_is_noop),
        (
            "sg14",
            sg14_saga_read_ahead_skips_earlier_and_guards_final_chapter,
        ),
        ("sg15", sg15_saga_read_ahead_validation_errors),
        ("sg16", sg16_saga_sacrifice_sba_moves_to_owner_graveyard),
        (
            "sg17",
            sg17_saga_zero_chapters_never_triggers_sacrifice_in_sba_helper,
        ),
        (
            "sg18",
            sg18_saga_default_label_fallback_for_unlabeled_chapter,
        ),
        (
            "sg19",
            sg19_saga_read_ahead_middle_chapter_does_not_flag_final,
        ),
        (
            "sg20",
            sg20_saga_extra_lore_after_final_resolved_keeps_sba_ready,
        ),
        (
            "df21",
            df21_dfc_transform_preserves_id_counters_attachments_tap_state,
        ),
        (
            "df22",
            df22_dfc_effective_mana_value_uses_front_face_cr712_8e,
        ),
        (
            "df23",
            df23_dfc_double_flip_restores_front_and_counts_transforms,
        ),
        ("df24", df24_copy_effect_clone_and_mutate_top_vs_under),
        ("df25", df25_copy_spell_preserving_targets_cr707_10),
        ("df26", df26_mutate_stack_depth_cap_and_effective_values),
        ("df27", df27_face_down_morph_manifest_disguise_cloak_ward),
        ("df28", df28_multi_face_split_side_selection_rejects_invalid),
        ("df29", df29_multi_face_adventure_sets_exile_flag),
        ("df30", df30_multi_face_room_independent_door_unlock),
        ("df31", df31_transform_non_creature_to_creature_updates_flag),
        ("df32", df32_dfc_face_opposite_involution),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut digest = FNV_OFFSET;
    for &(label, run) in scenarios {
        let token = run();
        assert!(!token.is_empty(), "empty token for {label}");
        fold(&mut digest, label.as_bytes());
        fold(&mut digest, b":");
        fold(&mut digest, token.as_bytes());
        fold(&mut digest, b";");
    }
    assert_eq!(scenarios.len(), 32);
    assert_ne!(digest, FNV_OFFSET);
    println!("G207_2_DIGEST=0x{digest:016x}");
}
