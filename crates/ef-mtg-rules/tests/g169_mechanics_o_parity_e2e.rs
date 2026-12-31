//! Wave G169.2 (`Wave O`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic clusters (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Morph / Megamorph / Disguise / Cloak / Manifest (CR 702.37, 702.168, 701.34, 701.58, 708)
//! 2. Cast-from-Exile / Plot / Foretell / Madness / Escape (CR 702.143, 702.170, 702.35, 702.138)
//! 3. Phasing / Flicker / Blink / Oblivion-Ring & Until-Leaves Exile (CR 702.26, 610.3, 603.6)
//! 4. Multiplayer Politics & Alternate Win/Loss (CR 104.3, 119.7, 701.38, 722, 725)

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::g150_blink_emblem_coin::{
    BlinkResolution, BlinkScheduler, ManifestBlinkOutcome, ManifestCardKind, ManifestCardSpec,
    TargetBlink, execute_target_blink, manifest_card, run_manifest_then_blink,
};
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownError, FaceDownMethod, FaceDownPermanentState, PhasingState,
};
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::{ExiledPlanCard, ExiledPlanError};
use ef_mtg_rules::g169_facedown_exile_phasing_politics::{
    BanishTargetLocation, EscapeError, ExileBanishKind, ExileBanishState, FaceUpPaymentError,
    MadnessError, MadnessState, MadnessStatus, OutcomeLockKind, OutcomeVerdict,
    PlannedExileCastError, PodOutcomeRules, PodPoliticsCoordinator,
    cast_planned_from_exile_with_mana, cast_with_escape, face_down_ward_tax,
    phase_in_with_attachments, phase_out_with_attachments, reveal_face_down_on_leave,
    turn_face_up_with_cost,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::mana::{Color, ManaCost, ManaError, ManaPool, ManaSymbol, ManaUnit};
use ef_mtg_rules::state::{CounterKind, FormatRules, GameState, PermanentState, TapState};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn pool_of(color: Color, amount: u32) -> ManaPool {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(color), amount);
    pool
}

fn face_down(
    id: u64,
    method: FaceDownMethod,
    card_kind: FaceDownCardKind,
) -> FaceDownPermanentState {
    FaceDownPermanentState::new_face_down(
        ObjectId(id),
        CardDefId::new(format!("card_{id}")),
        PlayerId(1),
        PlayerId(1),
        method,
        card_kind,
    )
}

fn four_player_game() -> GameState {
    GameState::new_game(
        FormatRules::Commander,
        vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
    )
    .unwrap()
}

fn insert_perm(state: &mut GameState, id: u64, owner: u32, p: i32, t: i32) {
    let perm = PermanentState {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("perm_{id}")),
        controller: PlayerId(owner),
        owner: PlayerId(owner),
        tapped_state: TapState::Tapped,
        counters: BTreeMap::from([(CounterKind::PlusOnePlusOne, 3)]),
        power: p,
        toughness: t,
        marked_damage: 2,
        is_creature: true,
    };
    let _ = state.permanents.insert(ObjectId(id), perm);
}

// ---------------------------------------------------------------------------
// Cluster 1: Morph / Megamorph / Disguise / Cloak / Manifest
// ---------------------------------------------------------------------------

fn o01_morph_flips_special_action_no_stack() -> String {
    let mut p = face_down(
        1,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 5,
            toughness: 4,
        },
    );
    let out = p.turn_face_up().unwrap();
    assert!(!out.uses_stack);
    assert_eq!(out.object_id, ObjectId(1));
    assert_eq!((out.power, out.toughness), (Some(5), Some(4)));
    assert_eq!(out.plus_one_counters_added, 0);
    "morph:5x4_no_stack".to_owned()
}

fn o02_morph_paid_turn_face_up_spends_mana() -> String {
    let mut p = face_down(
        2,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 2,
        },
    );
    let mut pool = pool_of(Color::Blue, 3);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Blue),
    ]);
    let out = turn_face_up_with_cost(&mut p, &mut pool, &cost).unwrap();
    assert!(!out.uses_stack);
    assert!(!p.is_face_down);
    assert_eq!(pool.total(), 1);
    "morph:paid_mana_left_1".to_owned()
}

fn o03_morph_short_mana_atomic() -> String {
    let mut p = face_down(
        3,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 4,
        },
    );
    let mut pool = pool_of(Color::Red, 1);
    let cost = ManaCost::new(vec![ManaSymbol::Generic(3)]);
    let err = turn_face_up_with_cost(&mut p, &mut pool, &cost).unwrap_err();
    assert!(matches!(
        err,
        FaceUpPaymentError::Mana(ManaError::InsufficientGeneric { .. })
    ));
    assert!(p.is_face_down);
    assert_eq!(pool.total(), 1);
    "morph:short_mana_atomic".to_owned()
}

fn o04_megamorph_adds_plus_one_counter() -> String {
    let mut p = face_down(
        4,
        FaceDownMethod::Megamorph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 3,
        },
    );
    let out = p.turn_face_up().unwrap();
    assert_eq!(out.plus_one_counters_added, 1);
    assert_eq!((out.power, out.toughness), (Some(3), Some(4)));
    "megamorph:3x4".to_owned()
}

fn o05_megamorph_stacks_with_existing_counter() -> String {
    let mut p = face_down(
        5,
        FaceDownMethod::Megamorph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 2,
        },
    );
    p.plus_one_counters = 2;
    let out = p.turn_face_up().unwrap();
    assert_eq!(p.plus_one_counters, 3);
    assert_eq!((out.power, out.toughness), (Some(5), Some(5)));
    "megamorph:stacked_5x5".to_owned()
}

fn o06_disguise_ward_two_before_and_gone_after_flip() -> String {
    let mut p = face_down(
        6,
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 3,
        },
    );
    assert_eq!(face_down_ward_tax(&p), 2);
    let out = p.turn_face_up().unwrap();
    assert!(out.had_ward_two_before_flip);
    assert_eq!(face_down_ward_tax(&p), 0);
    "disguise:ward2_lost".to_owned()
}

fn o07_cloak_ward_two_flips_creature() -> String {
    let mut p = face_down(
        7,
        FaceDownMethod::Cloak,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 5,
        },
    );
    assert_eq!(face_down_ward_tax(&p), 2);
    let out = p.turn_face_up().unwrap();
    assert!(out.had_ward_two_before_flip);
    assert_eq!((out.power, out.toughness), (Some(3), Some(5)));
    "cloak:3x5".to_owned()
}

fn o08_cloak_rejects_non_creature_permanent_atomic() -> String {
    let mut p = face_down(
        8,
        FaceDownMethod::Cloak,
        FaceDownCardKind::NonCreaturePermanent,
    );
    let mut pool = pool_of(Color::Green, 5);
    let err = turn_face_up_with_cost(
        &mut p,
        &mut pool,
        &ManaCost::new(vec![ManaSymbol::Generic(2)]),
    )
    .unwrap_err();
    assert_eq!(
        err,
        FaceUpPaymentError::FaceDown(FaceDownError::NotCreatureCard {
            object_id: ObjectId(8),
            method: FaceDownMethod::Cloak
        })
    );
    assert!(p.is_face_down);
    assert_eq!(pool.total(), 5);
    "cloak:noncreature_rejected".to_owned()
}

fn o09_cloak_rejects_instant_or_sorcery_atomic() -> String {
    let mut p = face_down(9, FaceDownMethod::Cloak, FaceDownCardKind::InstantOrSorcery);
    let err = p.turn_face_up().unwrap_err();
    assert_eq!(
        err,
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(9),
            method: FaceDownMethod::Cloak
        }
    );
    "cloak:instant_rejected".to_owned()
}

fn o10_manifest_flips_creature_cleanly() -> String {
    let mut p = face_down(
        10,
        FaceDownMethod::Manifest,
        FaceDownCardKind::Creature {
            power: 6,
            toughness: 6,
        },
    );
    assert_eq!(face_down_ward_tax(&p), 0);
    let out = p.turn_face_up().unwrap();
    assert!(!out.had_ward_two_before_flip);
    assert_eq!((out.power, out.toughness), (Some(6), Some(6)));
    "manifest:6x6".to_owned()
}

fn o11_manifest_rejects_non_creature_permanent() -> String {
    let mut p = face_down(
        11,
        FaceDownMethod::Manifest,
        FaceDownCardKind::NonCreaturePermanent,
    );
    assert_eq!(
        p.turn_face_up().unwrap_err(),
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(11),
            method: FaceDownMethod::Manifest
        }
    );
    "manifest:noncreature_rejected".to_owned()
}

fn o12_manifest_rejects_instant_or_sorcery() -> String {
    let mut p = face_down(
        12,
        FaceDownMethod::Manifest,
        FaceDownCardKind::InstantOrSorcery,
    );
    assert_eq!(
        p.turn_face_up().unwrap_err(),
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(12),
            method: FaceDownMethod::Manifest
        }
    );
    "manifest:instant_rejected".to_owned()
}

fn o13_already_face_up_rejects_double_flip_atomic() -> String {
    let mut p = face_down(
        13,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 1,
        },
    );
    let _ = p.turn_face_up().unwrap();
    let mut pool = pool_of(Color::White, 4);
    let err = turn_face_up_with_cost(
        &mut p,
        &mut pool,
        &ManaCost::new(vec![ManaSymbol::Generic(2)]),
    )
    .unwrap_err();
    assert_eq!(
        err,
        FaceUpPaymentError::FaceDown(FaceDownError::AlreadyFaceUp {
            object_id: ObjectId(13)
        })
    );
    assert_eq!(pool.total(), 4);
    "facedown:double_flip_rejected".to_owned()
}

fn o14_face_down_revealed_on_leave_battlefield() -> String {
    let mut p = face_down(
        14,
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 3,
        },
    );
    let reveal = reveal_face_down_on_leave(&mut p, ZoneKind::Graveyard);
    assert!(reveal.was_revealed);
    assert_eq!(reveal.revealed_card_def, "card_14");
    assert_eq!(reveal.destination, ZoneKind::Graveyard);
    assert!(!p.is_face_down);
    "facedown:revealed_on_ltb".to_owned()
}

fn o15_manifest_permanent_blink_returns_face_up() -> String {
    let mut gs = four_player_game();
    let spec = ManifestCardSpec {
        card_def_id: CardDefId::new("hidden_giant"),
        owner: PlayerId(1),
        controller: PlayerId(1),
        kind: ManifestCardKind::Permanent {
            power: 7,
            toughness: 7,
            is_creature: true,
        },
    };
    let man = manifest_card(&mut gs, ObjectId(15), spec).unwrap();
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(115)).unwrap();
    assert!(matches!(
        out,
        ManifestBlinkOutcome::ReturnedFaceUp {
            new_id: ObjectId(115),
            power: 7,
            toughness: 7,
            ..
        }
    ));
    "manifest_blink:7x7_face_up".to_owned()
}

fn o16_manifest_instant_blink_stays_exiled() -> String {
    let mut gs = four_player_game();
    let spec = ManifestCardSpec {
        card_def_id: CardDefId::new("hidden_bolt"),
        owner: PlayerId(1),
        controller: PlayerId(1),
        kind: ManifestCardKind::Instant,
    };
    let man = manifest_card(&mut gs, ObjectId(16), spec).unwrap();
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(116)).unwrap();
    assert!(matches!(
        out,
        ManifestBlinkOutcome::StayedExiledNonPermanent {
            old_id: ObjectId(16),
            ..
        }
    ));
    assert!(!gs.permanents.contains_key(&ObjectId(116)));
    "manifest_blink:instant_stayed_exiled".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: Cast-from-Exile / Plot / Foretell / Madness / Escape
// ---------------------------------------------------------------------------

fn o17_plot_casts_free_later_turn_sorcery() -> String {
    let mut card = ExiledPlanCard::plot(ObjectId(20), PlayerId(1), 2);
    let mut pool = ManaPool::new();
    let paid =
        cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 3, true, &mut pool).unwrap();
    assert_eq!(paid, 0);
    assert!(card.consumed);
    "plot:free_t3".to_owned()
}

fn o18_plot_rejects_same_turn() -> String {
    let mut card = ExiledPlanCard::plot(ObjectId(21), PlayerId(1), 2);
    let mut pool = ManaPool::new();
    let err =
        cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 2, true, &mut pool).unwrap_err();
    assert_eq!(
        err,
        PlannedExileCastError::Plan(ExiledPlanError::SameTurnForbidden {
            current_turn: 2,
            exiled_on_turn: 2
        })
    );
    "plot:same_turn_rejected".to_owned()
}

fn o19_plot_rejects_instant_speed() -> String {
    let mut card = ExiledPlanCard::plot(ObjectId(22), PlayerId(1), 1);
    let mut pool = ManaPool::new();
    let err =
        cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 3, false, &mut pool).unwrap_err();
    assert_eq!(
        err,
        PlannedExileCastError::Plan(ExiledPlanError::PlotRequiresSorcerySpeed {
            object_id: ObjectId(22)
        })
    );
    "plot:instant_rejected".to_owned()
}

fn o20_plot_rejects_non_owner_and_double_cast() -> String {
    let mut card = ExiledPlanCard::plot(ObjectId(23), PlayerId(1), 1);
    let mut pool = ManaPool::new();
    assert_eq!(
        cast_planned_from_exile_with_mana(&mut card, PlayerId(2), 2, true, &mut pool).unwrap_err(),
        PlannedExileCastError::Plan(ExiledPlanError::NotOwner {
            actor: PlayerId(2),
            owner: PlayerId(1)
        })
    );
    let _ = cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 2, true, &mut pool).unwrap();
    assert_eq!(
        cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 3, true, &mut pool).unwrap_err(),
        PlannedExileCastError::Plan(ExiledPlanError::AlreadyCast {
            object_id: ObjectId(23)
        })
    );
    "plot:owner_and_reuse_gated".to_owned()
}

fn o21_foretell_casts_instant_speed_pays_cost() -> String {
    let mut card = ExiledPlanCard::foretell(ObjectId(24), PlayerId(1), 2, 2);
    let mut pool = pool_of(Color::Blue, 3);
    let paid =
        cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 3, false, &mut pool).unwrap();
    assert_eq!(paid, 2);
    assert_eq!(pool.total(), 1);
    "foretell:paid_2_instant".to_owned()
}

fn o22_foretell_rejects_same_turn() -> String {
    let mut card = ExiledPlanCard::foretell(ObjectId(25), PlayerId(1), 4, 1);
    let mut pool = pool_of(Color::White, 2);
    assert!(matches!(
        cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 4, false, &mut pool),
        Err(PlannedExileCastError::Plan(
            ExiledPlanError::SameTurnForbidden { .. }
        ))
    ));
    assert_eq!(pool.total(), 2);
    "foretell:same_turn_rejected".to_owned()
}

fn o23_foretell_short_mana_atomic() -> String {
    let mut card = ExiledPlanCard::foretell(ObjectId(26), PlayerId(1), 1, 3);
    let mut pool = pool_of(Color::Green, 2);
    assert!(matches!(
        cast_planned_from_exile_with_mana(&mut card, PlayerId(1), 2, true, &mut pool),
        Err(PlannedExileCastError::Mana(
            ManaError::InsufficientGeneric { .. }
        ))
    ));
    assert!(!card.consumed);
    assert_eq!(pool.total(), 2);
    "foretell:short_mana_atomic".to_owned()
}

fn o24_foretell_face_down_vs_plot_face_up() -> String {
    let plot = ExiledPlanCard::plot(ObjectId(27), PlayerId(1), 1);
    let foretell = ExiledPlanCard::foretell(ObjectId(28), PlayerId(1), 1, 2);
    assert!(!plot.is_face_down);
    assert!(foretell.is_face_down);
    "plan:plot_up_foretell_down".to_owned()
}

fn o25_madness_casts_from_exile() -> String {
    let mut m = MadnessState::discard_to_exile(ObjectId(30), PlayerId(1));
    let mut pool = pool_of(Color::Black, 2);
    let cost = ManaCost::new(vec![ManaSymbol::Colored(Color::Black)]);
    let dest = m.cast(PlayerId(1), &mut pool, &cost).unwrap();
    assert_eq!(dest, ZoneKind::Stack);
    assert_eq!(m.status, MadnessStatus::CastFromExile);
    assert_eq!(pool.total(), 1);
    "madness:cast_to_stack".to_owned()
}

fn o26_madness_rejects_non_owner() -> String {
    let mut m = MadnessState::discard_to_exile(ObjectId(31), PlayerId(1));
    let mut pool = pool_of(Color::Red, 2);
    let err = m
        .cast(
            PlayerId(3),
            &mut pool,
            &ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
        )
        .unwrap_err();
    assert_eq!(
        err,
        MadnessError::NotOwner {
            actor: PlayerId(3),
            owner: PlayerId(1)
        }
    );
    assert_eq!(m.status, MadnessStatus::PendingExileTrigger);
    "madness:owner_gated".to_owned()
}

fn o27_madness_short_mana_atomic() -> String {
    let mut m = MadnessState::discard_to_exile(ObjectId(32), PlayerId(1));
    let mut pool = ManaPool::new();
    let err = m
        .cast(
            PlayerId(1),
            &mut pool,
            &ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        MadnessError::Mana(ManaError::InsufficientColored { .. })
    ));
    assert_eq!(m.status, MadnessStatus::PendingExileTrigger);
    "madness:short_mana_atomic".to_owned()
}

fn o28_madness_decline_routes_graveyard_and_closes_window() -> String {
    let mut m = MadnessState::discard_to_exile(ObjectId(33), PlayerId(1));
    assert_eq!(m.decline().unwrap(), ZoneKind::Graveyard);
    let mut pool = pool_of(Color::Black, 5);
    assert!(matches!(
        m.cast(PlayerId(1), &mut pool, &ManaCost::new(vec![])),
        Err(MadnessError::NotPending {
            status: MadnessStatus::MovedToGraveyard,
            ..
        })
    ));
    assert!(matches!(m.decline(), Err(MadnessError::NotPending { .. })));
    "madness:declined_to_gy".to_owned()
}

fn o29_escape_casts_exiles_fodder_spends_mana() -> String {
    let mut gy = vec![
        ObjectId(40),
        ObjectId(41),
        ObjectId(42),
        ObjectId(43),
        ObjectId(44),
    ];
    let mut pool = pool_of(Color::Green, 3);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Green),
    ]);
    let out = cast_with_escape(
        ObjectId(40),
        ZoneKind::Graveyard,
        3,
        &cost,
        &mut pool,
        &mut gy,
        &[ObjectId(41), ObjectId(42), ObjectId(43)],
    )
    .unwrap();
    assert_eq!(out.escaped_card, ObjectId(40));
    assert_eq!(out.exiled_fodder.len(), 3);
    assert_eq!(out.remaining_graveyard, vec![ObjectId(44)]);
    assert_eq!(pool.total(), 1);
    "escape:3_fodder_1_left".to_owned()
}

fn o30_escape_rejects_non_graveyard_origin() -> String {
    let mut gy = vec![ObjectId(45), ObjectId(46)];
    let mut pool = pool_of(Color::Blue, 2);
    let err = cast_with_escape(
        ObjectId(45),
        ZoneKind::Hand,
        1,
        &ManaCost::new(vec![]),
        &mut pool,
        &mut gy,
        &[ObjectId(46)],
    )
    .unwrap_err();
    assert_eq!(
        err,
        EscapeError::NotInGraveyard {
            origin: ZoneKind::Hand
        }
    );
    "escape:gy_only".to_owned()
}

fn o31_escape_rejects_self_dup_and_missing_fodder() -> String {
    let mut gy = vec![ObjectId(50), ObjectId(51), ObjectId(52)];
    let mut pool = pool_of(Color::Black, 2);
    let c = ManaCost::new(vec![]);
    assert_eq!(
        cast_with_escape(
            ObjectId(50),
            ZoneKind::Graveyard,
            1,
            &c,
            &mut pool,
            &mut gy,
            &[ObjectId(50)]
        )
        .unwrap_err(),
        EscapeError::CannotExileSelf {
            object_id: ObjectId(50)
        }
    );
    assert_eq!(
        cast_with_escape(
            ObjectId(50),
            ZoneKind::Graveyard,
            2,
            &c,
            &mut pool,
            &mut gy,
            &[ObjectId(51), ObjectId(51)]
        )
        .unwrap_err(),
        EscapeError::DuplicateFodder {
            object_id: ObjectId(51)
        }
    );
    assert_eq!(
        cast_with_escape(
            ObjectId(50),
            ZoneKind::Graveyard,
            1,
            &c,
            &mut pool,
            &mut gy,
            &[ObjectId(99)]
        )
        .unwrap_err(),
        EscapeError::FodderMissingFromGraveyard {
            object_id: ObjectId(99)
        }
    );
    "escape:fodder_checks_ok".to_owned()
}

fn o32_escape_short_mana_atomic() -> String {
    let mut gy = vec![ObjectId(55), ObjectId(56)];
    let mut pool = ManaPool::new();
    let c = ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]);
    assert!(matches!(
        cast_with_escape(
            ObjectId(55),
            ZoneKind::Graveyard,
            1,
            &c,
            &mut pool,
            &mut gy,
            &[ObjectId(56)]
        ),
        Err(EscapeError::Mana(_))
    ));
    assert_eq!(gy, vec![ObjectId(55), ObjectId(56)]);
    "escape:short_mana_atomic".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: Phasing / Flicker / Blink / Oblivion-Ring & Until-Leaves Exile
// ---------------------------------------------------------------------------

fn o33_phase_out_no_ltb_or_etb() -> String {
    let mut h = PhasingState::new();
    let out = h.phase_out();
    assert!(out.phased_out);
    assert!(!out.triggers_ltb);
    assert!(!out.triggers_etb);
    "phase_out:silent".to_owned()
}

fn o34_phase_in_before_untap_no_ltb_or_etb() -> String {
    let mut h = PhasingState::new();
    let _ = h.phase_out();
    let out = h.phase_in_before_untap();
    assert!(!out.phased_out);
    assert!(!out.triggers_ltb);
    assert!(!out.triggers_etb);
    "phase_in:silent".to_owned()
}

fn o35_indirect_phase_out_pulls_attachments() -> String {
    let mut h = PhasingState::new();
    let out = phase_out_with_attachments(&mut h, &[ObjectId(61), ObjectId(62)]);
    assert!(out.host_transition.phased_out);
    assert!(!out.host_transition.triggers_ltb);
    assert_eq!(
        out.indirectly_phased_attachments,
        vec![ObjectId(61), ObjectId(62)]
    );
    "phase_out:indirect_2".to_owned()
}

fn o36_indirect_phase_in_returns_attachments() -> String {
    let mut h = PhasingState::new();
    let _ = phase_out_with_attachments(&mut h, &[ObjectId(63)]);
    let out = phase_in_with_attachments(&mut h, &[ObjectId(63)]);
    assert!(!out.host_transition.phased_out);
    assert!(!out.host_transition.triggers_etb);
    assert_eq!(out.indirectly_phased_attachments, vec![ObjectId(63)]);
    "phase_in:indirect_1".to_owned()
}

fn o37_immediate_blink_fresh_id_strips_state() -> String {
    let mut gs = four_player_game();
    insert_perm(&mut gs, 70, 1, 3, 3);
    let out = execute_target_blink(
        &mut gs,
        TargetBlink::immediate(ObjectId(70)),
        Some(ObjectId(170)),
    )
    .unwrap();
    assert_eq!(out.returned_id(), Some(ObjectId(170)));
    let p = gs.permanents.get(&ObjectId(170)).unwrap();
    assert_eq!(p.tapped_state, TapState::Untapped);
    assert_eq!(p.marked_damage, 0);
    assert!(p.counters.is_empty());
    "blink:fresh_id_clean".to_owned()
}

fn o38_end_step_blink_flushes_on_owner_end_step() -> String {
    let mut gs = four_player_game();
    insert_perm(&mut gs, 71, 1, 2, 2);
    let mut sched = BlinkScheduler::new();
    let first = sched
        .execute_blink(
            &mut gs,
            TargetBlink::end_step(ObjectId(71)),
            None,
            Some(PlayerId(1)),
        )
        .unwrap();
    assert_eq!(first.resolution, BlinkResolution::PendingEndStep);
    let mut next_id = 200;
    let flushed = sched
        .flush_end_step_blinks(&mut gs, PlayerId(1), &mut next_id)
        .unwrap();
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].returned_id(), Some(ObjectId(200)));
    "blink:end_step_flushed".to_owned()
}

fn o39_end_step_blink_waits_for_matching_player() -> String {
    let mut gs = four_player_game();
    insert_perm(&mut gs, 72, 1, 2, 2);
    let mut sched = BlinkScheduler::new();
    let _ = sched
        .execute_blink(
            &mut gs,
            TargetBlink::end_step(ObjectId(72)),
            None,
            Some(PlayerId(2)),
        )
        .unwrap();
    let mut next_id = 210;
    assert!(
        sched
            .flush_end_step_blinks(&mut gs, PlayerId(1), &mut next_id)
            .unwrap()
            .is_empty()
    );
    assert_eq!(sched.pending_len(), 1);
    assert_eq!(
        sched
            .flush_end_step_blinks(&mut gs, PlayerId(2), &mut next_id)
            .unwrap()
            .len(),
        1
    );
    "blink:waits_owner_end_step".to_owned()
}

fn o40_blink_token_ceases_to_exist() -> String {
    let mut gs = four_player_game();
    insert_perm(&mut gs, 73, 1, 1, 1);
    let out = execute_target_blink(
        &mut gs,
        TargetBlink::immediate(ObjectId(73)).as_token(),
        None,
    )
    .unwrap();
    assert_eq!(out.resolution, BlinkResolution::CeasedAsToken);
    assert!(!gs.permanents.contains_key(&ObjectId(73)));
    "blink:token_ceased".to_owned()
}

fn o41_oblivion_ring_normal_etb_then_ltb() -> String {
    let mut b = ExileBanishState::new(
        ObjectId(80),
        ObjectId(81),
        ExileBanishKind::LegacyTwoTrigger,
    );
    assert_eq!(b.resolve_etb(), BanishTargetLocation::ExiledUnderBanisher);
    assert_eq!(
        b.on_banisher_leaves(),
        BanishTargetLocation::ReturnedToBattlefield
    );
    "oring:normal_returned".to_owned()
}

fn o42_oblivion_ring_ltb_before_etb_permanently_exiles() -> String {
    let mut b = ExileBanishState::new(
        ObjectId(82),
        ObjectId(83),
        ExileBanishKind::LegacyTwoTrigger,
    );
    assert_eq!(
        b.on_banisher_leaves(),
        BanishTargetLocation::StillOnBattlefield
    );
    assert_eq!(b.resolve_etb(), BanishTargetLocation::PermanentlyExiled);
    "oring:permanent_exile".to_owned()
}

fn o43_until_leaves_normal_etb_then_ltb() -> String {
    let mut b = ExileBanishState::new(
        ObjectId(84),
        ObjectId(85),
        ExileBanishKind::UntilLeavesBattlefield,
    );
    assert_eq!(b.resolve_etb(), BanishTargetLocation::ExiledUnderBanisher);
    assert_eq!(
        b.on_banisher_leaves(),
        BanishTargetLocation::ReturnedToBattlefield
    );
    "until_leaves:normal_returned".to_owned()
}

fn o44_until_leaves_ltb_before_etb_never_exiles() -> String {
    let mut b = ExileBanishState::new(
        ObjectId(86),
        ObjectId(87),
        ExileBanishKind::UntilLeavesBattlefield,
    );
    assert_eq!(
        b.on_banisher_leaves(),
        BanishTargetLocation::StillOnBattlefield
    );
    assert_eq!(b.resolve_etb(), BanishTargetLocation::StillOnBattlefield);
    "until_leaves:never_exiled".to_owned()
}

fn o45_banisher_leave_idempotent() -> String {
    let mut b = ExileBanishState::new(
        ObjectId(88),
        ObjectId(89),
        ExileBanishKind::UntilLeavesBattlefield,
    );
    let _ = b.resolve_etb();
    assert_eq!(
        b.on_banisher_leaves(),
        BanishTargetLocation::ReturnedToBattlefield
    );
    assert_eq!(
        b.on_banisher_leaves(),
        BanishTargetLocation::ReturnedToBattlefield
    );
    "banish:leave_idempotent".to_owned()
}

fn o46_banisher_etb_idempotent() -> String {
    let mut b = ExileBanishState::new(
        ObjectId(90),
        ObjectId(91),
        ExileBanishKind::LegacyTwoTrigger,
    );
    assert_eq!(b.resolve_etb(), BanishTargetLocation::ExiledUnderBanisher);
    assert_eq!(b.resolve_etb(), BanishTargetLocation::ExiledUnderBanisher);
    "banish:etb_idempotent".to_owned()
}

fn o47_immediate_blink_replaces_old_object_id() -> String {
    let mut gs = four_player_game();
    insert_perm(&mut gs, 92, 1, 4, 4);
    let _ = execute_target_blink(
        &mut gs,
        TargetBlink::immediate(ObjectId(92)),
        Some(ObjectId(192)),
    )
    .unwrap();
    assert!(!gs.permanents.contains_key(&ObjectId(92)));
    assert!(gs.permanents.contains_key(&ObjectId(192)));
    "blink:old_gone_new_present".to_owned()
}

fn o48_end_step_blink_assigns_non_colliding_ids() -> String {
    let mut gs = four_player_game();
    insert_perm(&mut gs, 93, 1, 1, 1);
    insert_perm(&mut gs, 94, 1, 2, 2);
    let mut sched = BlinkScheduler::new();
    let _ = sched
        .execute_blink(
            &mut gs,
            TargetBlink::end_step(ObjectId(93)),
            None,
            Some(PlayerId(1)),
        )
        .unwrap();
    let _ = sched
        .execute_blink(
            &mut gs,
            TargetBlink::end_step(ObjectId(94)),
            None,
            Some(PlayerId(1)),
        )
        .unwrap();
    let mut next_id = 300;
    let out = sched
        .flush_end_step_blinks(&mut gs, PlayerId(1), &mut next_id)
        .unwrap();
    assert_eq!(out[0].returned_id(), Some(ObjectId(300)));
    assert_eq!(out[1].returned_id(), Some(ObjectId(301)));
    "blink:seq_ids_300_301".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: Multiplayer Politics & Alternate Win/Loss
// ---------------------------------------------------------------------------

fn o49_goad_excludes_goader_when_others_exist() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    pod.goad.goad_creature(ObjectId(1), PlayerId(2));
    let targets = pod
        .goad
        .legal_attack_targets(ObjectId(1), &[PlayerId(2), PlayerId(3), PlayerId(4)]);
    assert_eq!(targets, vec![PlayerId(3), PlayerId(4)]);
    "goad:excludes_p2".to_owned()
}

fn o50_goad_falls_back_when_only_goader_remains() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    pod.goad.goad_creature(ObjectId(1), PlayerId(2));
    let targets = pod.goad.legal_attack_targets(ObjectId(1), &[PlayerId(2)]);
    assert_eq!(targets, vec![PlayerId(2)]);
    "goad:fallback_p2".to_owned()
}

fn o51_double_goad_excludes_both_goaders() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    pod.goad.goad_creature(ObjectId(1), PlayerId(2));
    pod.goad.goad_creature(ObjectId(1), PlayerId(3));
    let targets = pod
        .goad
        .legal_attack_targets(ObjectId(1), &[PlayerId(2), PlayerId(3), PlayerId(4)]);
    assert_eq!(targets, vec![PlayerId(4)]);
    "goad:only_p4".to_owned()
}

fn o52_triple_goad_falls_back_to_all() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    for g in [2, 3, 4] {
        pod.goad.goad_creature(ObjectId(1), PlayerId(g));
    }
    let targets = pod
        .goad
        .legal_attack_targets(ObjectId(1), &[PlayerId(2), PlayerId(3), PlayerId(4)]);
    assert_eq!(targets, vec![PlayerId(2), PlayerId(3), PlayerId(4)]);
    "goad:triple_fallback".to_owned()
}

fn o53_goad_clears_at_goader_turn_start() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    pod.goad.goad_creature(ObjectId(1), PlayerId(2));
    assert!(pod.goad.is_goaded(ObjectId(1)));
    pod.goad.clear_for_goader_turn_start(PlayerId(2));
    assert!(!pod.goad.is_goaded(ObjectId(1)));
    "goad:expired".to_owned()
}

fn o54_cant_win_blocks_alternate_win() -> String {
    let mut rules = PodOutcomeRules::with_players(&[(PlayerId(1), 40), (PlayerId(2), 40)]);
    rules.add_lock(PlayerId(1), OutcomeLockKind::CantWin);
    assert_eq!(
        rules.check_alternate_win(PlayerId(1), &[PlayerId(2)]),
        OutcomeVerdict::BlockedByLock
    );
    "win:blocked_cant_win".to_owned()
}

fn o55_opponent_cant_lose_blocks_alternate_win() -> String {
    let mut rules = PodOutcomeRules::with_players(&[(PlayerId(1), 40), (PlayerId(2), 40)]);
    rules.add_lock(PlayerId(2), OutcomeLockKind::CantLose);
    assert_eq!(
        rules.check_alternate_win(PlayerId(1), &[PlayerId(2)]),
        OutcomeVerdict::BlockedByLock
    );
    "win:blocked_opp_cant_lose".to_owned()
}

fn o56_removing_locks_allows_alternate_win() -> String {
    let mut rules = PodOutcomeRules::with_players(&[(PlayerId(1), 40), (PlayerId(2), 40)]);
    rules.add_lock(PlayerId(1), OutcomeLockKind::CantWin);
    rules.add_lock(PlayerId(2), OutcomeLockKind::CantLose);
    rules.remove_lock(PlayerId(1), OutcomeLockKind::CantWin);
    rules.remove_lock(PlayerId(2), OutcomeLockKind::CantLose);
    assert_eq!(
        rules.check_alternate_win(PlayerId(1), &[PlayerId(2)]),
        OutcomeVerdict::PlayerWins(PlayerId(1))
    );
    "win:p1_succeeds".to_owned()
}

fn o57_cant_lose_blocks_lethal_loss() -> String {
    let mut rules = PodOutcomeRules::with_players(&[(PlayerId(1), 0)]);
    rules.add_lock(PlayerId(1), OutcomeLockKind::CantLose);
    assert_eq!(
        rules.check_loss(PlayerId(1), true),
        OutcomeVerdict::BlockedByLock
    );
    "loss:blocked_cant_lose".to_owned()
}

fn o58_without_cant_lose_lethal_loses() -> String {
    let rules = PodOutcomeRules::with_players(&[(PlayerId(2), 0)]);
    assert_eq!(
        rules.check_loss(PlayerId(2), true),
        OutcomeVerdict::PlayerLoses(PlayerId(2))
    );
    "loss:p2_loses".to_owned()
}

fn o59_life_total_cant_change_blocks_gain_and_loss() -> String {
    let mut rules = PodOutcomeRules::with_players(&[(PlayerId(1), 17)]);
    rules.add_lock(PlayerId(1), OutcomeLockKind::LifeTotalCantChange);
    assert_eq!(rules.apply_life_change(PlayerId(1), -10), (17, false));
    assert_eq!(rules.apply_life_change(PlayerId(1), 10), (17, false));
    "life:locked_17".to_owned()
}

fn o60_removing_life_lock_restores_deltas() -> String {
    let mut rules = PodOutcomeRules::with_players(&[(PlayerId(1), 17)]);
    rules.add_lock(PlayerId(1), OutcomeLockKind::LifeTotalCantChange);
    rules.remove_lock(PlayerId(1), OutcomeLockKind::LifeTotalCantChange);
    assert_eq!(rules.apply_life_change(PlayerId(1), -5), (12, true));
    assert_eq!(rules.apply_life_change(PlayerId(1), 3), (15, true));
    "life:restored_15".to_owned()
}

fn o61_pod_combat_damage_steals_monarch() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    pod.monarch.become_monarch(PlayerId(1));
    assert!(pod.monarch.should_draw_at_end_step(PlayerId(1)));
    let res = pod.on_combat_damage(PlayerId(3), PlayerId(1));
    assert!(res.monarch_stolen);
    assert_eq!(res.monarch, Some(PlayerId(3)));
    assert!(!pod.monarch.should_draw_at_end_step(PlayerId(1)));
    assert!(pod.monarch.should_draw_at_end_step(PlayerId(3)));
    "monarch:p1_to_p3".to_owned()
}

fn o62_pod_combat_damage_steals_initiative_and_ventures() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    let _ = pod.initiative.take_initiative(PlayerId(1));
    let res = pod.on_combat_damage(PlayerId(4), PlayerId(1));
    assert_eq!(res.initiative_holder, Some(PlayerId(4)));
    assert_eq!(
        res.initiative_room,
        Some(RulesUndercityRoom::SecretEntrance)
    );
    "initiative:p1_to_p4".to_owned()
}

fn o63_pod_combat_damage_steals_both_crowns() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    pod.monarch.become_monarch(PlayerId(2));
    let _ = pod.initiative.take_initiative(PlayerId(2));
    let res = pod.on_combat_damage(PlayerId(1), PlayerId(2));
    assert!(res.monarch_stolen);
    assert_eq!(res.monarch, Some(PlayerId(1)));
    assert_eq!(res.initiative_holder, Some(PlayerId(1)));
    assert_eq!(
        res.initiative_room,
        Some(RulesUndercityRoom::SecretEntrance)
    );
    "crowns:both_to_p1".to_owned()
}

fn o64_pod_departure_transfers_crowns_and_clears_goad() -> String {
    let mut pod = PodPoliticsCoordinator::new();
    pod.monarch.become_monarch(PlayerId(2));
    let _ = pod.initiative.take_initiative(PlayerId(2));
    pod.goad.goad_creature(ObjectId(5), PlayerId(2));
    pod.on_player_left_game(PlayerId(2), Some(PlayerId(3)));
    assert_eq!(pod.monarch.current(), Some(PlayerId(3)));
    assert_eq!(pod.initiative.holder(), Some(PlayerId(3)));
    assert!(!pod.goad.is_goaded(ObjectId(5)));
    "departure:p2_to_p3_goad_cleared".to_owned()
}

#[test]
fn g169_wave_o_64_scenarios_parity_and_digest() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        ("o01", o01_morph_flips_special_action_no_stack),
        ("o02", o02_morph_paid_turn_face_up_spends_mana),
        ("o03", o03_morph_short_mana_atomic),
        ("o04", o04_megamorph_adds_plus_one_counter),
        ("o05", o05_megamorph_stacks_with_existing_counter),
        ("o06", o06_disguise_ward_two_before_and_gone_after_flip),
        ("o07", o07_cloak_ward_two_flips_creature),
        ("o08", o08_cloak_rejects_non_creature_permanent_atomic),
        ("o09", o09_cloak_rejects_instant_or_sorcery_atomic),
        ("o10", o10_manifest_flips_creature_cleanly),
        ("o11", o11_manifest_rejects_non_creature_permanent),
        ("o12", o12_manifest_rejects_instant_or_sorcery),
        ("o13", o13_already_face_up_rejects_double_flip_atomic),
        ("o14", o14_face_down_revealed_on_leave_battlefield),
        ("o15", o15_manifest_permanent_blink_returns_face_up),
        ("o16", o16_manifest_instant_blink_stays_exiled),
        ("o17", o17_plot_casts_free_later_turn_sorcery),
        ("o18", o18_plot_rejects_same_turn),
        ("o19", o19_plot_rejects_instant_speed),
        ("o20", o20_plot_rejects_non_owner_and_double_cast),
        ("o21", o21_foretell_casts_instant_speed_pays_cost),
        ("o22", o22_foretell_rejects_same_turn),
        ("o23", o23_foretell_short_mana_atomic),
        ("o24", o24_foretell_face_down_vs_plot_face_up),
        ("o25", o25_madness_casts_from_exile),
        ("o26", o26_madness_rejects_non_owner),
        ("o27", o27_madness_short_mana_atomic),
        (
            "o28",
            o28_madness_decline_routes_graveyard_and_closes_window,
        ),
        ("o29", o29_escape_casts_exiles_fodder_spends_mana),
        ("o30", o30_escape_rejects_non_graveyard_origin),
        ("o31", o31_escape_rejects_self_dup_and_missing_fodder),
        ("o32", o32_escape_short_mana_atomic),
        ("o33", o33_phase_out_no_ltb_or_etb),
        ("o34", o34_phase_in_before_untap_no_ltb_or_etb),
        ("o35", o35_indirect_phase_out_pulls_attachments),
        ("o36", o36_indirect_phase_in_returns_attachments),
        ("o37", o37_immediate_blink_fresh_id_strips_state),
        ("o38", o38_end_step_blink_flushes_on_owner_end_step),
        ("o39", o39_end_step_blink_waits_for_matching_player),
        ("o40", o40_blink_token_ceases_to_exist),
        ("o41", o41_oblivion_ring_normal_etb_then_ltb),
        ("o42", o42_oblivion_ring_ltb_before_etb_permanently_exiles),
        ("o43", o43_until_leaves_normal_etb_then_ltb),
        ("o44", o44_until_leaves_ltb_before_etb_never_exiles),
        ("o45", o45_banisher_leave_idempotent),
        ("o46", o46_banisher_etb_idempotent),
        ("o47", o47_immediate_blink_replaces_old_object_id),
        ("o48", o48_end_step_blink_assigns_non_colliding_ids),
        ("o49", o49_goad_excludes_goader_when_others_exist),
        ("o50", o50_goad_falls_back_when_only_goader_remains),
        ("o51", o51_double_goad_excludes_both_goaders),
        ("o52", o52_triple_goad_falls_back_to_all),
        ("o53", o53_goad_clears_at_goader_turn_start),
        ("o54", o54_cant_win_blocks_alternate_win),
        ("o55", o55_opponent_cant_lose_blocks_alternate_win),
        ("o56", o56_removing_locks_allows_alternate_win),
        ("o57", o57_cant_lose_blocks_lethal_loss),
        ("o58", o58_without_cant_lose_lethal_loses),
        ("o59", o59_life_total_cant_change_blocks_gain_and_loss),
        ("o60", o60_removing_life_lock_restores_deltas),
        ("o61", o61_pod_combat_damage_steals_monarch),
        ("o62", o62_pod_combat_damage_steals_initiative_and_ventures),
        ("o63", o63_pod_combat_damage_steals_both_crowns),
        ("o64", o64_pod_departure_transfers_crowns_and_clears_goad),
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
        "G169_2_STATS total={} passed={} failed=0 digest={hash:016x}",
        scenarios.len(),
        passed
    );
}
