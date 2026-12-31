//! Wave G183.2 (`Wave AB`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Casey Multi-Mode Cast Triggers, Psychatog Pump/Discard & Draw-Untap (CR 601, 602, 701.8)
//! 2. Face-Down Morph/Manifest Characteristics, Morph Images & View Projection (CR 708.2a, 701.34, 400.2)
//! 3. Zone Change Counter (ZCC), Original Card Data & Image Lists (CR 400.7, 707.2, 111)
//! 4. Partner-With Boosts, Playable Abilities, Tournament & Inequality (CR 702.124, 601.2, 100.6)

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownMethod, FaceDownPermanentState,
};
use ef_mtg_rules::g181_factories_combos_state_lifecycle::ImageNumberRecord;
use ef_mtg_rules::g183_facedown_zcc_partners_views::{
    CaseyCastMode, CaseyCastSpec, DrawUntapComboState, GameViewSnapshot, OriginalCardData,
    PartnerPairSpec, PlayableAbilityEntry, PlayableAbilityFilter, PsychatogActivationError,
    PsychatogState, TournamentMatchResult, assert_face_down_characteristics,
    assert_face_down_manifest, assert_face_down_morph_image_number, assert_not_equals,
    assert_original_data, assert_playable_abilities, assert_psychatog_valid,
    assert_public_only_for_other_viewer, assert_token_or_card_image_number_from_list, cast_casey,
    check_game_view, check_one_partner_boost, inspect_face_down_characteristics, prepare_cards,
    prepare_zone_and_zcc, project_card_view, simulate_tournament,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn make_face_down(
    oid: u64,
    card_id: &str,
    method: FaceDownMethod,
    kind: FaceDownCardKind,
) -> FaceDownPermanentState {
    FaceDownPermanentState::new_face_down(
        ObjectId(oid),
        CardDefId::new(card_id),
        PlayerId(1),
        PlayerId(1),
        method,
        kind,
    )
}

// ---------------------------------------------------------------------------
// Pillar 1: Casey Cast, Psychatog Pump/Discard & Draw-Untap (CR 601, 602, 701.8)
// ---------------------------------------------------------------------------

fn ab01_casey_standard_cast() -> String {
    let spec = CaseyCastSpec {
        spell_name: "Casey Strike".to_owned(),
        base_mv: 3,
        mode: CaseyCastMode::Standard,
        target_count: 1,
    };
    let out = cast_casey(&spec);
    assert!(out.targets_valid);
    assert_eq!(out.effective_mv, 3);
    assert_eq!(out.triggers_queued, 1);
    assert_eq!(out.stack_entries, 2);
    "casey:std".to_owned()
}

fn ab02_casey_trigger_copy_mode() -> String {
    let spec = CaseyCastSpec {
        spell_name: "Casey Storm".to_owned(),
        base_mv: 4,
        mode: CaseyCastMode::WithTriggerCopy,
        target_count: 2,
    };
    let out = cast_casey(&spec);
    assert_eq!(out.triggers_queued, 2);
    assert_eq!(out.stack_entries, 3);
    "casey:copy".to_owned()
}

fn ab03_casey_reduced_alternative_mode() -> String {
    let spec = CaseyCastSpec {
        spell_name: "Casey Surge".to_owned(),
        base_mv: 5,
        mode: CaseyCastMode::ReducedAlternative,
        target_count: 1,
    };
    let out = cast_casey(&spec);
    assert_eq!(out.effective_mv, 3);
    "casey:red".to_owned()
}

fn ab04_casey_reduced_floors_at_zero() -> String {
    let spec = CaseyCastSpec {
        spell_name: "Casey Spark".to_owned(),
        base_mv: 1,
        mode: CaseyCastMode::ReducedAlternative,
        target_count: 1,
    };
    let out = cast_casey(&spec);
    assert_eq!(out.effective_mv, 0);
    "casey:floor".to_owned()
}

fn ab05_casey_flash_timing_mode() -> String {
    let spec = CaseyCastSpec {
        spell_name: "Casey Flash".to_owned(),
        base_mv: 2,
        mode: CaseyCastMode::FlashTiming,
        target_count: 1,
    };
    let out = cast_casey(&spec);
    assert!(out.targets_valid);
    assert_eq!(out.triggers_queued, 1);
    "casey:flash".to_owned()
}

fn ab06_casey_zero_targets_invalid() -> String {
    let spec = CaseyCastSpec {
        spell_name: "Casey Miss".to_owned(),
        base_mv: 3,
        mode: CaseyCastMode::Standard,
        target_count: 0,
    };
    let out = cast_casey(&spec);
    assert!(!out.targets_valid);
    assert_eq!(out.stack_entries, 0);
    "casey:t0".to_owned()
}

fn ab07_casey_excess_targets_invalid() -> String {
    let spec = CaseyCastSpec {
        spell_name: "Casey Over".to_owned(),
        base_mv: 3,
        mode: CaseyCastMode::Standard,
        target_count: 3,
    };
    let out = cast_casey(&spec);
    assert!(!out.targets_valid);
    "casey:t3".to_owned()
}

fn ab08_psychatog_initial_valid() -> String {
    let st = PsychatogState::new(3, 4);
    assert!(assert_psychatog_valid(&st, 1, 2, 3, 4));
    "tog:init".to_owned()
}

fn ab09_psychatog_discard_pumps_and_fills_gy() -> String {
    let mut st = PsychatogState::new(3, 1);
    let pt = st.activate_discard(2).unwrap();
    assert_eq!(pt, (3, 4));
    assert!(assert_psychatog_valid(&st, 3, 4, 1, 3));
    "tog:disc".to_owned()
}

fn ab10_psychatog_exile_gy_pumps_half() -> String {
    let mut st = PsychatogState::new(0, 6);
    let pt = st.activate_exile_graveyard(4).unwrap();
    assert_eq!(pt, (3, 4));
    assert_eq!(st.exiled_from_gy, 4);
    assert!(assert_psychatog_valid(&st, 3, 4, 0, 2));
    "tog:exile".to_owned()
}

fn ab11_psychatog_chain_discard_then_exile() -> String {
    let mut st = PsychatogState::new(2, 2);
    st.activate_discard(2).unwrap();
    st.activate_exile_graveyard(4).unwrap();
    assert!(assert_psychatog_valid(&st, 5, 6, 0, 0));
    "tog:chain".to_owned()
}

fn ab12_psychatog_rejects_over_discard() -> String {
    let mut st = PsychatogState::new(1, 0);
    let err = st.activate_discard(2).unwrap_err();
    assert_eq!(
        err,
        PsychatogActivationError::InsufficientHandCards {
            requested: 2,
            available: 1
        }
    );
    "tog:err_hand".to_owned()
}

fn ab13_psychatog_rejects_odd_gy_exile() -> String {
    let mut st = PsychatogState::new(0, 4);
    let err = st.activate_exile_graveyard(3).unwrap_err();
    assert_eq!(
        err,
        PsychatogActivationError::OddGraveyardExileCount { count: 3 }
    );
    "tog:err_odd".to_owned()
}

fn ab14_psychatog_rejects_over_gy_exile() -> String {
    let mut st = PsychatogState::new(0, 2);
    let err = st.activate_exile_graveyard(4).unwrap_err();
    assert_eq!(
        err,
        PsychatogActivationError::InsufficientGraveyardCards {
            requested: 4,
            available: 2
        }
    );
    "tog:err_gy".to_owned()
}

fn ab15_draw_untap_combo_step() -> String {
    let mut st = DrawUntapComboState {
        library: vec!["CardA".to_owned(), "CardB".to_owned()],
        hand: vec![],
        tapped: true,
        activations: 0,
    };
    let out = ef_mtg_rules::g183_facedown_zcc_partners_views::activate_draw_card_and_untap(&mut st);
    assert_eq!(out.drew_card.as_deref(), Some("CardB"));
    assert!(out.untapped);
    assert_eq!(out.activations, 1);
    assert_eq!(st.hand, vec!["CardB"]);
    "combo:step".to_owned()
}

fn ab16_draw_untap_empty_library_still_untaps() -> String {
    let mut st = DrawUntapComboState {
        library: vec![],
        hand: vec![],
        tapped: true,
        activations: 2,
    };
    let out = ef_mtg_rules::g183_facedown_zcc_partners_views::activate_draw_card_and_untap(&mut st);
    assert!(out.drew_card.is_none());
    assert!(out.untapped);
    assert_eq!(out.activations, 3);
    "combo:empty".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Face-Down Morph/Manifest, Images & View Projection (CR 708.2a, 701.34, 400.2)
// ---------------------------------------------------------------------------

fn ab17_morph_facedown_characteristics() -> String {
    let perm = make_face_down(
        1,
        "morph-creature",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 5,
            toughness: 5,
        },
    );
    assert!(assert_face_down_characteristics(&perm, 2, 2, false));
    "fd:morph".to_owned()
}

fn ab18_disguise_facedown_has_ward_two() -> String {
    let perm = make_face_down(
        2,
        "disguise-creature",
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 3,
        },
    );
    assert!(assert_face_down_characteristics(&perm, 2, 2, true));
    "fd:disguise".to_owned()
}

fn ab19_cloak_facedown_has_ward_two() -> String {
    let perm = make_face_down(
        3,
        "cloak-creature",
        FaceDownMethod::Cloak,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 3,
        },
    );
    assert!(assert_face_down_characteristics(&perm, 2, 2, true));
    "fd:cloak".to_owned()
}

fn ab20_facedown_plus_one_counter_modifies_pt() -> String {
    let mut perm = make_face_down(
        4,
        "mega-creature",
        FaceDownMethod::Megamorph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 2,
        },
    );
    perm.plus_one_counters = 2;
    assert!(assert_face_down_characteristics(&perm, 4, 4, false));
    "fd:counter".to_owned()
}

fn ab21_faceup_exposes_name_and_cost() -> String {
    let mut perm = make_face_down(
        5,
        "revealed-morph",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 5,
            toughness: 4,
        },
    );
    perm.turn_face_up().unwrap();
    let s = inspect_face_down_characteristics(&perm);
    assert!(!s.is_face_down);
    assert_eq!(s.visible_name.as_deref(), Some("revealed-morph"));
    assert!(s.mana_cost_visible);
    assert_eq!((s.power, s.toughness), (Some(5), Some(4)));
    "fd:up".to_owned()
}

fn ab22_manifest_creature_can_flip() -> String {
    let perm = make_face_down(
        6,
        "manifest-bear",
        FaceDownMethod::Manifest,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 2,
        },
    );
    let m = assert_face_down_manifest(&perm);
    assert!(m.is_manifested);
    assert!(m.can_turn_face_up_as_creature);
    assert_eq!((m.power, m.toughness), (Some(2), Some(2)));
    "man:cr".to_owned()
}

fn ab23_manifest_instant_cannot_flip() -> String {
    let perm = make_face_down(
        7,
        "manifest-bolt",
        FaceDownMethod::Manifest,
        FaceDownCardKind::InstantOrSorcery,
    );
    let m = assert_face_down_manifest(&perm);
    assert!(m.is_manifested);
    assert!(!m.can_turn_face_up_as_creature);
    "man:inst".to_owned()
}

fn ab24_manifest_noncreature_permanent_cannot_flip() -> String {
    let perm = make_face_down(
        8,
        "manifest-land",
        FaceDownMethod::Manifest,
        FaceDownCardKind::NonCreaturePermanent,
    );
    let m = assert_face_down_manifest(&perm);
    assert!(m.is_manifested);
    assert!(!m.can_turn_face_up_as_creature);
    "man:land".to_owned()
}

fn ab25_morph_image_number_facedown_uses_token() -> String {
    let perm = make_face_down(
        9,
        "morph-card",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 4,
        },
    );
    let rec = ImageNumberRecord {
        card_name: "Morph".to_owned(),
        set_code: "KTK".to_owned(),
        collector_number: 999,
        is_token: true,
    };
    assert!(assert_face_down_morph_image_number(&perm, &rec, "ktk", 999));
    "img:morph_down".to_owned()
}

fn ab26_morph_image_number_faceup_uses_printed() -> String {
    let mut perm = make_face_down(
        10,
        "morph-card",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 4,
        },
    );
    perm.turn_face_up().unwrap();
    let rec = ImageNumberRecord {
        card_name: "morph-card".to_owned(),
        set_code: "KTK".to_owned(),
        collector_number: 120,
        is_token: false,
    };
    assert!(assert_face_down_morph_image_number(&perm, &rec, "KTK", 120));
    "img:morph_up".to_owned()
}

fn ab27_morph_image_number_rejects_mismatch_set() -> String {
    let perm = make_face_down(
        11,
        "morph-card",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 4,
        },
    );
    let rec = ImageNumberRecord {
        card_name: "Morph".to_owned(),
        set_code: "DTK".to_owned(),
        collector_number: 999,
        is_token: true,
    };
    assert!(!assert_face_down_morph_image_number(
        &perm, &rec, "KTK", 999
    ));
    "img:morph_badset".to_owned()
}

fn ab28_public_only_hides_facedown_from_opponent() -> String {
    let perm = make_face_down(
        12,
        "secret-morph",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 3,
        },
    );
    assert!(assert_public_only_for_other_viewer(
        PlayerId(1),
        PlayerId(2),
        ZoneKind::Battlefield,
        &perm
    ));
    "view:opp_fd".to_owned()
}

fn ab29_public_only_hides_hand_from_opponent() -> String {
    let mut perm = make_face_down(
        13,
        "hand-card",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 2,
        },
    );
    perm.turn_face_up().unwrap();
    assert!(assert_public_only_for_other_viewer(
        PlayerId(1),
        PlayerId(2),
        ZoneKind::Hand,
        &perm
    ));
    "view:opp_hand".to_owned()
}

fn ab30_public_only_rejects_same_viewer() -> String {
    let perm = make_face_down(
        14,
        "self-morph",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 2,
        },
    );
    assert!(!assert_public_only_for_other_viewer(
        PlayerId(1),
        PlayerId(1),
        ZoneKind::Battlefield,
        &perm
    ));
    "view:same".to_owned()
}

fn ab31_owner_sees_own_hand_and_facedown() -> String {
    let perm = make_face_down(
        15,
        "own-secret",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 6,
            toughness: 6,
        },
    );
    let proj_bf = project_card_view(&perm, ZoneKind::Battlefield, PlayerId(1));
    let proj_hand = project_card_view(&perm, ZoneKind::Hand, PlayerId(1));
    let proj_lib = project_card_view(&perm, ZoneKind::Library, PlayerId(1));
    assert_eq!(proj_bf.visible_name.as_deref(), Some("own-secret"));
    assert_eq!(proj_hand.visible_name.as_deref(), Some("own-secret"));
    assert!(proj_lib.visible_name.is_none());
    "view:owner".to_owned()
}

fn ab32_check_game_view_counts_named_cards() -> String {
    let perm_hidden = make_face_down(
        16,
        "hidden-one",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 2,
        },
    );
    let mut perm_pub = make_face_down(
        17,
        "public-one",
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 3,
        },
    );
    perm_pub.turn_face_up().unwrap();
    let snap = GameViewSnapshot {
        turn: 4,
        active_player: PlayerId(1),
        viewer: PlayerId(2),
        visible_cards: vec![
            project_card_view(&perm_hidden, ZoneKind::Battlefield, PlayerId(2)),
            project_card_view(&perm_pub, ZoneKind::Battlefield, PlayerId(2)),
        ],
    };
    assert!(check_game_view(&snap, 4, 1));
    assert!(!check_game_view(&snap, 4, 2));
    "view:snap".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: ZCC, Original Card Data & Image Lists (CR 400.7, 707.2, 111)
// ---------------------------------------------------------------------------

fn ab33_zcc_initial_transition_card() -> String {
    let orig = OriginalCardData::new("Bear", 2, 2, 2, &["Creature", "Bear"]);
    let rec = prepare_zone_and_zcc(
        ObjectId(1),
        ObjectId(2),
        orig,
        ZoneKind::Hand,
        ZoneKind::Battlefield,
        false,
    );
    assert_eq!(rec.zcc, 1);
    assert_eq!(rec.current_id, Some(ObjectId(2)));
    assert_eq!(rec.zone, ZoneKind::Battlefield);
    "zcc:init".to_owned()
}

fn ab34_zcc_increments_on_blink() -> String {
    let orig = OriginalCardData::new("Angel", 4, 3, 4, &["Creature", "Angel"]);
    let mut rec = prepare_zone_and_zcc(
        ObjectId(10),
        ObjectId(11),
        orig,
        ZoneKind::Hand,
        ZoneKind::Battlefield,
        false,
    );
    rec.transition(ObjectId(12), ZoneKind::Exile);
    rec.transition(ObjectId(13), ZoneKind::Battlefield);
    assert_eq!(rec.zcc, 3);
    assert_eq!(rec.current_id, Some(ObjectId(13)));
    assert_eq!(rec.history.len(), 3);
    "zcc:blink".to_owned()
}

fn ab35_zcc_token_ceases_to_exist_on_leave() -> String {
    let orig = OriginalCardData::new("Soldier Token", 0, 1, 1, &["Creature", "Soldier"]);
    let rec = prepare_zone_and_zcc(
        ObjectId(20),
        ObjectId(21),
        orig,
        ZoneKind::Battlefield,
        ZoneKind::Graveyard,
        true,
    );
    assert_eq!(rec.zcc, 1);
    assert_eq!(rec.current_id, None);
    assert!(rec.history[0].ceases_to_exist);
    "zcc:tok_gone".to_owned()
}

fn ab36_zcc_token_stays_on_battlefield() -> String {
    let orig = OriginalCardData::new("Saproling", 0, 1, 1, &["Creature"]);
    let rec = prepare_zone_and_zcc(
        ObjectId(30),
        ObjectId(31),
        orig,
        ZoneKind::Stack,
        ZoneKind::Battlefield,
        true,
    );
    assert_eq!(rec.current_id, Some(ObjectId(31)));
    assert!(!rec.history[0].ceases_to_exist);
    "zcc:tok_bf".to_owned()
}

fn ab37_zcc_preserves_original_data() -> String {
    let orig = OriginalCardData::new("Knight", 3, 2, 3, &["Creature", "Knight"]);
    let mut rec = prepare_zone_and_zcc(
        ObjectId(40),
        ObjectId(41),
        orig.clone(),
        ZoneKind::Library,
        ZoneKind::Hand,
        false,
    );
    rec.transition(ObjectId(42), ZoneKind::Graveyard);
    assert!(assert_original_data(&orig, &rec.original));
    "zcc:orig_keep".to_owned()
}

fn ab38_original_data_matches_normalized_types() -> String {
    let a = OriginalCardData::new("Golem", 4, 3, 3, &["ARTIFACT", "creature"]);
    let b = OriginalCardData::new("Golem", 4, 3, 3, &["creature", "artifact"]);
    assert!(assert_original_data(&a, &b));
    "orig:norm".to_owned()
}

fn ab39_original_data_detects_name_drift() -> String {
    let a = OriginalCardData::new("Golem", 4, 3, 3, &["artifact", "creature"]);
    let b = OriginalCardData::new("Construct", 4, 3, 3, &["artifact", "creature"]);
    assert!(!assert_original_data(&a, &b));
    "orig:name".to_owned()
}

fn ab40_original_data_detects_pt_drift() -> String {
    let a = OriginalCardData::new("Golem", 4, 3, 3, &["artifact", "creature"]);
    let b = OriginalCardData::new("Golem", 4, 4, 3, &["artifact", "creature"]);
    assert!(!assert_original_data(&a, &b));
    "orig:pt".to_owned()
}

fn ab41_original_data_detects_mv_drift() -> String {
    let a = OriginalCardData::new("Golem", 4, 3, 3, &["artifact", "creature"]);
    let b = OriginalCardData::new("Golem", 5, 3, 3, &["artifact", "creature"]);
    assert!(!assert_original_data(&a, &b));
    "orig:mv".to_owned()
}

fn ab42_prepare_cards_empty() -> String {
    let batch = prepare_cards(&[]);
    assert_eq!(batch.count, 0);
    assert!(batch.cards.is_empty());
    "prep:empty".to_owned()
}

fn ab43_prepare_cards_multi_zone() -> String {
    let batch = prepare_cards(&[
        ("Island", ZoneKind::Battlefield, 0),
        ("Counterspell", ZoneKind::Hand, 2),
        ("Opt", ZoneKind::Graveyard, 1),
    ]);
    assert_eq!(batch.count, 3);
    assert_eq!(batch.cards[1].0, "Counterspell");
    assert_eq!(batch.cards[1].1, ZoneKind::Hand);
    "prep:multi".to_owned()
}

fn ab44_prepare_cards_preserves_order() -> String {
    let batch = prepare_cards(&[("A", ZoneKind::Library, 1), ("B", ZoneKind::Library, 2)]);
    assert_eq!(batch.cards[0].0, "A");
    assert_eq!(batch.cards[1].0, "B");
    "prep:order".to_owned()
}

fn ab45_image_list_finds_token() -> String {
    let list = vec![
        ImageNumberRecord {
            card_name: "Soldier".to_owned(),
            set_code: "M21".to_owned(),
            collector_number: 5,
            is_token: true,
        },
        ImageNumberRecord {
            card_name: "Plains".to_owned(),
            set_code: "M21".to_owned(),
            collector_number: 260,
            is_token: false,
        },
    ];
    assert!(assert_token_or_card_image_number_from_list(
        &list, "soldier", "m21", 5, true
    ));
    "imglist:tok".to_owned()
}

fn ab46_image_list_finds_card() -> String {
    let list = vec![ImageNumberRecord {
        card_name: "Plains".to_owned(),
        set_code: "M21".to_owned(),
        collector_number: 260,
        is_token: false,
    }];
    assert!(assert_token_or_card_image_number_from_list(
        &list, "Plains", "M21", 260, false
    ));
    "imglist:card".to_owned()
}

fn ab47_image_list_rejects_wrong_token_flag() -> String {
    let list = vec![ImageNumberRecord {
        card_name: "Soldier".to_owned(),
        set_code: "M21".to_owned(),
        collector_number: 5,
        is_token: true,
    }];
    assert!(!assert_token_or_card_image_number_from_list(
        &list, "Soldier", "M21", 5, false
    ));
    "imglist:flag".to_owned()
}

fn ab48_image_list_rejects_missing_entry() -> String {
    let list = vec![ImageNumberRecord {
        card_name: "Soldier".to_owned(),
        set_code: "M21".to_owned(),
        collector_number: 5,
        is_token: true,
    }];
    assert!(!assert_token_or_card_image_number_from_list(
        &list, "Knight", "M21", 5, true
    ));
    "imglist:miss".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Partner-With, Playable Abilities, Tournament & Inequality (CR 702.124, 601.2, 100.6)
// ---------------------------------------------------------------------------

fn ab49_partner_boost_applied_when_present() -> String {
    let spec = PartnerPairSpec {
        primary_name: "Okaun".to_owned(),
        partner_name: "Zndrsplt".to_owned(),
        primary_base_pt: (3, 3),
        bonus_pt: (2, 2),
    };
    let bf: BTreeSet<String> = ["Okaun".to_owned(), "zndrsplt".to_owned()]
        .into_iter()
        .collect();
    let out = check_one_partner_boost(&spec, &bf);
    assert!(out.partner_present);
    assert!(out.bonus_applied);
    assert_eq!(out.effective_pt, (5, 5));
    "part:on".to_owned()
}

fn ab50_partner_boost_absent_stays_base() -> String {
    let spec = PartnerPairSpec {
        primary_name: "Okaun".to_owned(),
        partner_name: "Zndrsplt".to_owned(),
        primary_base_pt: (3, 3),
        bonus_pt: (2, 2),
    };
    let bf: BTreeSet<String> = ["Okaun".to_owned()].into_iter().collect();
    let out = check_one_partner_boost(&spec, &bf);
    assert!(!out.partner_present);
    assert!(!out.bonus_applied);
    assert_eq!(out.effective_pt, (3, 3));
    "part:off".to_owned()
}

fn ab51_partner_boost_asymmetric_bonus() -> String {
    let spec = PartnerPairSpec {
        primary_name: "Pir".to_owned(),
        partner_name: "Toothy".to_owned(),
        primary_base_pt: (1, 1),
        bonus_pt: (1, 3),
    };
    let bf: BTreeSet<String> = ["Toothy".to_owned()].into_iter().collect();
    let out = check_one_partner_boost(&spec, &bf);
    assert_eq!(out.effective_pt, (2, 4));
    "part:asym".to_owned()
}

fn ab52_partner_boost_empty_battlefield() -> String {
    let spec = PartnerPairSpec {
        primary_name: "Pir".to_owned(),
        partner_name: "Toothy".to_owned(),
        primary_base_pt: (1, 1),
        bonus_pt: (1, 1),
    };
    let out = check_one_partner_boost(&spec, &BTreeSet::new());
    assert!(!out.partner_present);
    assert_eq!(out.effective_pt, (1, 1));
    "part:empty".to_owned()
}

fn ab53_playable_abilities_main_phase_filters_mana() -> String {
    let cands = vec![
        PlayableAbilityEntry {
            ability_id: "ping".to_owned(),
            sorcery_speed: false,
            mana_cost_generic: 1,
            requires_tap: false,
        },
        PlayableAbilityEntry {
            ability_id: "big_draw".to_owned(),
            sorcery_speed: true,
            mana_cost_generic: 4,
            requires_tap: false,
        },
    ];
    let f = PlayableAbilityFilter {
        available_mana: 2,
        is_main_phase_empty_stack: true,
        summoning_sick: false,
    };
    assert!(assert_playable_abilities(&cands, &f, &["ping"]));
    "play:mana".to_owned()
}

fn ab54_playable_abilities_blocks_sorcery_off_main() -> String {
    let cands = vec![
        PlayableAbilityEntry {
            ability_id: "instant_opt".to_owned(),
            sorcery_speed: false,
            mana_cost_generic: 1,
            requires_tap: false,
        },
        PlayableAbilityEntry {
            ability_id: "sorcery_equip".to_owned(),
            sorcery_speed: true,
            mana_cost_generic: 1,
            requires_tap: false,
        },
    ];
    let f = PlayableAbilityFilter {
        available_mana: 3,
        is_main_phase_empty_stack: false,
        summoning_sick: false,
    };
    assert!(assert_playable_abilities(&cands, &f, &["instant_opt"]));
    "play:timing".to_owned()
}

fn ab55_playable_abilities_blocks_tap_when_sick() -> String {
    let cands = vec![
        PlayableAbilityEntry {
            ability_id: "tap_mana".to_owned(),
            sorcery_speed: false,
            mana_cost_generic: 0,
            requires_tap: true,
        },
        PlayableAbilityEntry {
            ability_id: "sac_free".to_owned(),
            sorcery_speed: false,
            mana_cost_generic: 0,
            requires_tap: false,
        },
    ];
    let f = PlayableAbilityFilter {
        available_mana: 0,
        is_main_phase_empty_stack: true,
        summoning_sick: true,
    };
    assert!(assert_playable_abilities(&cands, &f, &["sac_free"]));
    "play:sick".to_owned()
}

fn ab56_playable_abilities_all_allowed() -> String {
    let cands = vec![
        PlayableAbilityEntry {
            ability_id: "a1".to_owned(),
            sorcery_speed: true,
            mana_cost_generic: 2,
            requires_tap: true,
        },
        PlayableAbilityEntry {
            ability_id: "a2".to_owned(),
            sorcery_speed: false,
            mana_cost_generic: 0,
            requires_tap: false,
        },
    ];
    let f = PlayableAbilityFilter {
        available_mana: 2,
        is_main_phase_empty_stack: true,
        summoning_sick: false,
    };
    assert!(assert_playable_abilities(&cands, &f, &["a1", "a2"]));
    "play:all".to_owned()
}

fn ab57_playable_abilities_mismatch_fails() -> String {
    let cands = vec![PlayableAbilityEntry {
        ability_id: "a1".to_owned(),
        sorcery_speed: false,
        mana_cost_generic: 0,
        requires_tap: false,
    }];
    let f = PlayableAbilityFilter {
        available_mana: 0,
        is_main_phase_empty_stack: true,
        summoning_sick: false,
    };
    assert!(!assert_playable_abilities(&cands, &f, &["other"]));
    "play:miss".to_owned()
}

fn ab58_tournament_three_player_round_robin() -> String {
    let matches = vec![
        TournamentMatchResult {
            player_a: PlayerId(1),
            player_b: PlayerId(2),
            winner: Some(PlayerId(1)),
        },
        TournamentMatchResult {
            player_a: PlayerId(2),
            player_b: PlayerId(3),
            winner: Some(PlayerId(2)),
        },
        TournamentMatchResult {
            player_a: PlayerId(1),
            player_b: PlayerId(3),
            winner: Some(PlayerId(1)),
        },
    ];
    let s = simulate_tournament(&matches);
    assert_eq!(s.len(), 3);
    assert_eq!(
        (s[0].player, s[0].match_points, s[0].wins),
        (PlayerId(1), 6, 2)
    );
    assert_eq!(
        (s[1].player, s[1].match_points, s[1].wins),
        (PlayerId(2), 3, 1)
    );
    assert_eq!(
        (s[2].player, s[2].match_points, s[2].losses),
        (PlayerId(3), 0, 2)
    );
    "tour:rr".to_owned()
}

fn ab59_tournament_draw_awards_one_each() -> String {
    let matches = vec![TournamentMatchResult {
        player_a: PlayerId(1),
        player_b: PlayerId(2),
        winner: None,
    }];
    let s = simulate_tournament(&matches);
    assert_eq!((s[0].match_points, s[0].draws), (1, 1));
    assert_eq!((s[1].match_points, s[1].draws), (1, 1));
    "tour:draw".to_owned()
}

fn ab60_tournament_tiebreak_by_wins_then_seat() -> String {
    let matches = vec![
        TournamentMatchResult {
            player_a: PlayerId(3),
            player_b: PlayerId(4),
            winner: Some(PlayerId(3)),
        },
        TournamentMatchResult {
            player_a: PlayerId(1),
            player_b: PlayerId(2),
            winner: None,
        },
        TournamentMatchResult {
            player_a: PlayerId(1),
            player_b: PlayerId(4),
            winner: None,
        },
        TournamentMatchResult {
            player_a: PlayerId(1),
            player_b: PlayerId(2),
            winner: None,
        },
    ];
    let s = simulate_tournament(&matches);
    // Player 3: 3 pts, 1 win; Player 1: 3 pts, 0 wins -> Player 3 ranks first.
    assert_eq!(s[0].player, PlayerId(3));
    assert_eq!(s[1].player, PlayerId(1));
    "tour:tie".to_owned()
}

fn ab61_tournament_empty_input() -> String {
    assert!(simulate_tournament(&[]).is_empty());
    "tour:empty".to_owned()
}

fn ab62_assert_not_equals_distinct_ints() -> String {
    assert!(assert_not_equals(&3u32, &4u32));
    assert!(!assert_not_equals(&3u32, &3u32));
    "neq:int".to_owned()
}

fn ab63_assert_not_equals_distinct_strings() -> String {
    assert!(assert_not_equals(&"alpha", &"beta"));
    assert!(!assert_not_equals(&"alpha", &"alpha"));
    "neq:str".to_owned()
}

fn ab64_assert_not_equals_player_ids() -> String {
    assert!(assert_not_equals(&PlayerId(1), &PlayerId(2)));
    assert!(!assert_not_equals(&PlayerId(1), &PlayerId(1)));
    "neq:pid".to_owned()
}

#[test]
fn g183_mechanics_ab_64_scenarios_parity_and_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        ("ab01", ab01_casey_standard_cast),
        ("ab02", ab02_casey_trigger_copy_mode),
        ("ab03", ab03_casey_reduced_alternative_mode),
        ("ab04", ab04_casey_reduced_floors_at_zero),
        ("ab05", ab05_casey_flash_timing_mode),
        ("ab06", ab06_casey_zero_targets_invalid),
        ("ab07", ab07_casey_excess_targets_invalid),
        ("ab08", ab08_psychatog_initial_valid),
        ("ab09", ab09_psychatog_discard_pumps_and_fills_gy),
        ("ab10", ab10_psychatog_exile_gy_pumps_half),
        ("ab11", ab11_psychatog_chain_discard_then_exile),
        ("ab12", ab12_psychatog_rejects_over_discard),
        ("ab13", ab13_psychatog_rejects_odd_gy_exile),
        ("ab14", ab14_psychatog_rejects_over_gy_exile),
        ("ab15", ab15_draw_untap_combo_step),
        ("ab16", ab16_draw_untap_empty_library_still_untaps),
        ("ab17", ab17_morph_facedown_characteristics),
        ("ab18", ab18_disguise_facedown_has_ward_two),
        ("ab19", ab19_cloak_facedown_has_ward_two),
        ("ab20", ab20_facedown_plus_one_counter_modifies_pt),
        ("ab21", ab21_faceup_exposes_name_and_cost),
        ("ab22", ab22_manifest_creature_can_flip),
        ("ab23", ab23_manifest_instant_cannot_flip),
        ("ab24", ab24_manifest_noncreature_permanent_cannot_flip),
        ("ab25", ab25_morph_image_number_facedown_uses_token),
        ("ab26", ab26_morph_image_number_faceup_uses_printed),
        ("ab27", ab27_morph_image_number_rejects_mismatch_set),
        ("ab28", ab28_public_only_hides_facedown_from_opponent),
        ("ab29", ab29_public_only_hides_hand_from_opponent),
        ("ab30", ab30_public_only_rejects_same_viewer),
        ("ab31", ab31_owner_sees_own_hand_and_facedown),
        ("ab32", ab32_check_game_view_counts_named_cards),
        ("ab33", ab33_zcc_initial_transition_card),
        ("ab34", ab34_zcc_increments_on_blink),
        ("ab35", ab35_zcc_token_ceases_to_exist_on_leave),
        ("ab36", ab36_zcc_token_stays_on_battlefield),
        ("ab37", ab37_zcc_preserves_original_data),
        ("ab38", ab38_original_data_matches_normalized_types),
        ("ab39", ab39_original_data_detects_name_drift),
        ("ab40", ab40_original_data_detects_pt_drift),
        ("ab41", ab41_original_data_detects_mv_drift),
        ("ab42", ab42_prepare_cards_empty),
        ("ab43", ab43_prepare_cards_multi_zone),
        ("ab44", ab44_prepare_cards_preserves_order),
        ("ab45", ab45_image_list_finds_token),
        ("ab46", ab46_image_list_finds_card),
        ("ab47", ab47_image_list_rejects_wrong_token_flag),
        ("ab48", ab48_image_list_rejects_missing_entry),
        ("ab49", ab49_partner_boost_applied_when_present),
        ("ab50", ab50_partner_boost_absent_stays_base),
        ("ab51", ab51_partner_boost_asymmetric_bonus),
        ("ab52", ab52_partner_boost_empty_battlefield),
        ("ab53", ab53_playable_abilities_main_phase_filters_mana),
        ("ab54", ab54_playable_abilities_blocks_sorcery_off_main),
        ("ab55", ab55_playable_abilities_blocks_tap_when_sick),
        ("ab56", ab56_playable_abilities_all_allowed),
        ("ab57", ab57_playable_abilities_mismatch_fails),
        ("ab58", ab58_tournament_three_player_round_robin),
        ("ab59", ab59_tournament_draw_awards_one_each),
        ("ab60", ab60_tournament_tiebreak_by_wins_then_seat),
        ("ab61", ab61_tournament_empty_input),
        ("ab62", ab62_assert_not_equals_distinct_ints),
        ("ab63", ab63_assert_not_equals_distinct_strings),
        ("ab64", ab64_assert_not_equals_player_ids),
    ];
    assert_eq!(scenarios.len(), 64);

    let mut hash = FNV_OFFSET;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut passed = 0usize;
    for (id, func) in scenarios {
        let tag = func();
        mix(id.as_bytes());
        mix(b":");
        mix(tag.as_bytes());
        mix(b"\n");
        passed += 1;
    }

    assert_eq!(passed, 64);
    println!("G183_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}
