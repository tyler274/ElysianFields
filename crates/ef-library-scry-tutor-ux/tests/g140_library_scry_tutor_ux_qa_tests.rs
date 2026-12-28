#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_library_scry_tutor_ux::{
    CI_B, CI_G, CI_R, CI_U, CI_W, CascadeHitChoice, CascadePhase, CascadeRevealModal,
    CommanderTutorChips, CommanderTutorEntry, LibraryCard, LibraryInspectionKind,
    LibraryModalController, LibraryModalError, LibraryPartitionQueue, LibraryQueueError,
    LibraryQueueKind, ModalCardSlot, PartitionZone, ScryDestination, ScrySurveilModal,
    TutorDestination, TutorGemMeta, TutorPredicate, TutorRevealPolicy, TutorSearchModal,
    can_view_library_order, project_library_for_viewer, search_commander_tutor,
    showcase_library_scry_tutor_ux, showcase_library_scry_tutor_ux_json,
};

fn is_lower_hex_16(s: &str) -> bool {
    s.len() == 16
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn card_id_set(cards: &[LibraryCard]) -> BTreeSet<String> {
    cards.iter().map(|c| c.card_id.clone()).collect()
}

#[test]
fn scry_surveil_and_partition_queue_conservation_and_bounds() {
    let cards = vec![
        LibraryCard::basic_land("a", "Island", "Island"),
        LibraryCard::basic_land("b", "Plains", "Plains"),
        LibraryCard::basic_land("c", "Swamp", "Swamp"),
        LibraryCard::basic_land("d", "Forest", "Forest"),
    ];
    let expected_ids = card_id_set(&cards);

    // Scry: out-of-bounds moves fail atomically before removing cards from lanes,
    // leaving both lanes intact and conservation valid (same-lane and cross-lane).
    let mut oob_scry = ScrySurveilModal::new_scry(0, "Opt", cards.clone()).expect("oob scry");
    let before_top = oob_scry.top_order().to_vec();
    let before_sec = oob_scry.secondary_order().to_vec();
    assert_eq!(
        oob_scry.move_to_top("a", Some(4)),
        Err(LibraryModalError::IndexOutOfBounds { index: 4, len: 4 })
    );
    assert_eq!(oob_scry.top_order(), before_top.as_slice());
    assert_eq!(oob_scry.secondary_order(), before_sec.as_slice());
    assert_eq!(oob_scry.validate_conservation(), Ok(()));

    assert_eq!(
        oob_scry.move_to_secondary("b", Some(1)),
        Err(LibraryModalError::IndexOutOfBounds { index: 1, len: 1 })
    );
    assert_eq!(oob_scry.top_order(), before_top.as_slice());
    assert_eq!(oob_scry.secondary_order(), before_sec.as_slice());
    assert_eq!(oob_scry.validate_conservation(), Ok(()));

    // Same-lane secondary OOB check accounts for removal length shift.
    oob_scry
        .move_to_secondary("b", Some(0))
        .expect("b to secondary");
    oob_scry
        .move_to_secondary("c", Some(1))
        .expect("c to secondary");
    let mid_top = oob_scry.top_order().to_vec();
    let mid_sec = oob_scry.secondary_order().to_vec();
    assert_eq!(
        oob_scry.move_to_secondary("b", Some(2)),
        Err(LibraryModalError::IndexOutOfBounds { index: 2, len: 2 })
    );
    assert_eq!(
        oob_scry.move_to_top("b", Some(3)),
        Err(LibraryModalError::IndexOutOfBounds { index: 3, len: 3 })
    );
    assert_eq!(oob_scry.top_order(), mid_top.as_slice());
    assert_eq!(oob_scry.secondary_order(), mid_sec.as_slice());
    assert_eq!(oob_scry.validate_conservation(), Ok(()));
    assert!(oob_scry.commit().is_ok());

    // Exact upper-bound valid moves succeed for both same-lane and cross-lane.
    oob_scry
        .move_to_secondary("b", Some(1))
        .expect("b to end of secondary");
    assert_eq!(oob_scry.secondary_order(), &["c", "b"]);
    oob_scry
        .move_to_top("b", Some(2))
        .expect("b cross-lane to end of top");
    assert_eq!(oob_scry.top_order(), &["a", "d", "b"]);
    assert_eq!(oob_scry.secondary_order(), &["c"]);
    assert_eq!(oob_scry.validate_conservation(), Ok(()));

    // Scry: top/bottom moves, missing-card errors, and swap clamping at ends.
    let mut scry = ScrySurveilModal::new_scry(0, "Opt", cards.clone()).expect("scry new");
    assert_eq!(
        scry.move_top_up("missing"),
        Err(LibraryModalError::CardNotFound {
            card_id: "missing".to_owned(),
        })
    );
    assert_eq!(
        scry.move_top_down("missing"),
        Err(LibraryModalError::CardNotFound {
            card_id: "missing".to_owned(),
        })
    );
    scry.move_top_up("a").expect("clamp at top");
    assert_eq!(scry.top_order()[0], "a");
    scry.move_top_down("d").expect("clamp at bottom");
    assert_eq!(scry.top_order()[3], "d");

    scry.move_to_secondary("b", Some(0)).expect("b to bottom");
    scry.move_to_secondary("c", Some(1)).expect("c to bottom");
    assert_eq!(scry.validate_conservation(), Ok(()));
    assert_eq!(
        scry.reorder_secondary(0, 2),
        Err(LibraryModalError::IndexOutOfBounds { index: 2, len: 2 })
    );
    let outcome = scry.commit().expect("scry commit");
    assert_eq!(outcome.kind, LibraryInspectionKind::Scry);
    assert_eq!(
        outcome.secondary_destination,
        ScryDestination::BottomOfLibrary
    );
    let mut combined = card_id_set(&outcome.top_cards);
    combined.extend(card_id_set(&outcome.bottom_or_graveyard_cards));
    assert_eq!(combined, expected_ids);

    // Surveil: move card to graveyard and back to top.
    let mut surveil = ScrySurveilModal::new_surveil(1, "Consider", cards).expect("surveil new");
    surveil.move_to_secondary("a", None).expect("a to gy");
    surveil.move_to_top("a", Some(0)).expect("a back to top");
    let sv_out = surveil.commit().expect("surveil commit");
    assert_eq!(sv_out.secondary_destination, ScryDestination::Graveyard);
    assert_eq!(sv_out.bottom_or_graveyard_cards.len(), 0);
    assert_eq!(card_id_set(&sv_out.top_cards), expected_ids);

    // LibraryPartitionQueue legal/illegal destinations and Brainstorm count check.
    let mut scry_q = LibraryPartitionQueue::new(
        LibraryQueueKind::Scry,
        &[("q1", "One"), ("q2", "Two"), ("q3", "Three")],
        None,
    );
    assert_eq!(
        scry_q.set_zone("q1", PartitionZone::Graveyard),
        Err(LibraryQueueError::IllegalDestination {
            kind: LibraryQueueKind::Scry,
            zone: PartitionZone::Graveyard,
        })
    );
    assert_eq!(
        scry_q.set_zone("unknown", PartitionZone::Bottom),
        Err(LibraryQueueError::CardNotFound {
            card_id: "unknown".to_owned(),
        })
    );
    scry_q
        .set_zone("q2", PartitionZone::Bottom)
        .expect("q2 bottom");
    scry_q.reorder_in_zone("q3", 99).expect("reorder clamps");
    assert!(scry_q.conserves_multiset());
    assert_eq!(scry_q.partition_counts(), (2, 1, 0));
    let scry_commit = scry_q.commit().expect("queue commit");
    assert_eq!(scry_commit.top_ids, vec!["q1", "q3"]);
    assert_eq!(scry_commit.bottom_ids, vec!["q2"]);
    assert!(scry_commit.graveyard_ids.is_empty());
    assert!(is_lower_hex_16(&scry_commit.digest_hex));

    let mut brain = LibraryPartitionQueue::new(
        LibraryQueueKind::Brainstorm,
        &[("b1", "One"), ("b2", "Two"), ("b3", "Three")],
        Some(2),
    );
    assert_eq!(
        brain.commit(),
        Err(LibraryQueueError::InvalidBrainstormTopCount {
            expected: 2,
            actual: 3,
        })
    );
    brain
        .set_zone("b1", PartitionZone::Bottom)
        .expect("b1 keep");
    assert_eq!(
        brain.set_zone("b2", PartitionZone::Graveyard),
        Err(LibraryQueueError::IllegalDestination {
            kind: LibraryQueueKind::Brainstorm,
            zone: PartitionZone::Graveyard,
        })
    );
    assert_eq!(brain.partition_counts(), (2, 1, 0));
    assert!(is_lower_hex_16(
        &brain.commit().expect("brain commit").digest_hex
    ));

    // Exhaustive PartitionZone mod mapping check across all 256 byte values.
    for raw in 0u8..=u8::MAX {
        let z = PartitionZone::from_u8_mod(raw);
        assert!(matches!(
            z,
            PartitionZone::Top | PartitionZone::Bottom | PartitionZone::Graveyard
        ));
    }
}

#[test]
fn tutor_privacy_redaction_fow_and_empty_library_safety() {
    let secret_cards = vec![
        LibraryCard::basic_land("secret_land_1", "Snow Plains Alpha", "Plains"),
        LibraryCard::basic_land("secret_land_2", "Snow Island Beta", "Island"),
    ];

    // Hidden-destination tutor hides candidate/filter/selection from opponents
    // and omits card names from the public log.
    let mut hidden_tutor = TutorSearchModal::new(
        0,
        "Cultivate",
        secret_cards.clone(),
        TutorPredicate::BasicLand,
        TutorDestination::Hand,
        false,
    )
    .expect("tutor new")
    .with_max_picks(0);
    assert_eq!(hidden_tutor.max_picks, 1, "max_picks clamps to at least 1");
    assert_eq!(
        hidden_tutor.commit_pick(),
        Err(LibraryModalError::NoTutorSelection)
    );
    hidden_tutor.select_card("secret_land_1").expect("pick 1");
    // Re-selecting same card is idempotent.
    hidden_tutor
        .select_card("secret_land_1")
        .expect("re-pick 1");

    let opp_view = hidden_tutor.view_for_seat(1);
    assert!(!opp_view.is_owner);
    assert_eq!(opp_view.reveal_policy, TutorRevealPolicy::KeepHidden);
    assert!(opp_view.filter.is_none());
    assert!(opp_view.candidates.is_empty());
    assert!(opp_view.selected_card_ids.is_empty());
    let opp_json = serde_json::to_string(&opp_view).expect("serialize opp view");
    assert!(!opp_json.contains("secret_land_1"));
    assert!(!opp_json.contains("Snow Plains Alpha"));
    assert!(!opp_json.contains("Snow Island Beta"));

    let hidden_out = hidden_tutor.commit_pick().expect("commit hidden");
    assert!(hidden_out.requires_shuffle);
    assert!(hidden_out.revealed_cards.is_empty());
    assert!(!hidden_out.public_log.message.contains("Snow Plains Alpha"));

    // Even when reveal_to_opponents is true, the searching modal view hides
    // the entire library from opponents until commit.
    let reveal_tutor = TutorSearchModal::new(
        0,
        "Worldly Tutor",
        secret_cards,
        TutorPredicate::BasicLand,
        TutorDestination::TopOfLibrary,
        true,
    )
    .expect("reveal tutor");
    let reveal_opp = reveal_tutor.view_for_seat(2);
    assert_eq!(
        reveal_opp.reveal_policy,
        TutorRevealPolicy::RevealToOpponents
    );
    assert!(reveal_opp.candidates.is_empty());
    assert!(reveal_opp.selected_card_ids.is_empty());

    // Scry view redacts card contents for opponents using opaque card backs.
    let scry = ScrySurveilModal::new_scry(
        0,
        "Preordain",
        vec![LibraryCard::basic_land("can_1", "Canary Secret", "Island")],
    )
    .expect("scry");
    let scry_opp = scry.view_for_seat(3);
    assert_eq!(scry_opp.top_slots.len(), 1);
    assert!(matches!(
        scry_opp.top_slots[0],
        ModalCardSlot::Hidden { .. }
    ));
    let scry_opp_json = serde_json::to_string(&scry_opp).expect("serialize scry opp");
    assert!(!scry_opp_json.contains("can_1"));
    assert!(!scry_opp_json.contains("Canary Secret"));

    // Library fog-of-war helper across owner, opponent, spectator, and visible modes.
    let lib_ids = vec!["lib_secret_1".to_owned(), "lib_secret_2".to_owned()];
    let deck_ids = vec!["deck_secret_1".to_owned()];
    assert!(can_view_library_order(0, Some(0), false));
    assert!(!can_view_library_order(0, Some(1), false));
    assert!(!can_view_library_order(0, None, false));
    assert!(can_view_library_order(0, None, true));

    let fow_opp = project_library_for_viewer(0, Some(1), false, &lib_ids, &deck_ids);
    assert!(fow_opp.hidden_redacted);
    assert_eq!(fow_opp.library_count, 2);
    assert_eq!(fow_opp.decklist_count, 1);
    assert!(!fow_opp.leaks_any_id(&["lib_secret_1", "lib_secret_2", "deck_secret_1"]));
    assert!(is_lower_hex_16(&fow_opp.digest_hex));

    let fow_spec = project_library_for_viewer(0, None, false, &lib_ids, &deck_ids);
    assert!(fow_spec.hidden_redacted);
    assert!(!fow_spec.leaks_any_id(&["lib_secret_1", "deck_secret_1"]));

    let fow_owner = project_library_for_viewer(0, Some(0), false, &lib_ids, &deck_ids);
    assert!(!fow_owner.hidden_redacted);
    assert!(fow_owner.leaks_any_id(&["lib_secret_1", "deck_secret_1"]));

    // High bits outside WUBRG mask are ignored by color-identity subset matching.
    let entries = vec![CommanderTutorEntry {
        card: LibraryCard::basic_land("ci_g", "Forest Relic", "Forest"),
        color_identity_mask: CI_G | 0b1110_0000,
        gem_meta: TutorGemMeta {
            socketed: true,
            cut_tier_rank: 3,
            has_intaglio: false,
        },
    }];
    let chips = CommanderTutorChips {
        color_identity_subset_mask: Some(CI_G | CI_W | CI_U | CI_B | CI_R),
        gem_socketed_only: true,
        min_cut_tier_rank: Some(2),
        ..Default::default()
    };
    let search = search_commander_tutor(&entries, &chips);
    assert_eq!(search.matched_card_ids, vec!["ci_g"]);
    assert!(is_lower_hex_16(&search.digest_hex));

    // Empty-library safety across Scry, Surveil, PartitionQueue, Tutor, and Cascade.
    let empty_scry = ScrySurveilModal::new_scry(0, "Empty Scry", vec![]).expect("empty scry");
    assert_eq!(empty_scry.total_count(), 0);
    assert_eq!(
        empty_scry
            .commit()
            .expect("empty scry commit")
            .top_cards
            .len(),
        0
    );

    let empty_surveil =
        ScrySurveilModal::new_surveil(0, "Empty Surveil", vec![]).expect("empty surveil");
    assert_eq!(
        empty_surveil
            .commit()
            .expect("empty surveil commit")
            .bottom_or_graveyard_cards
            .len(),
        0
    );

    let empty_q = LibraryPartitionQueue::new(
        LibraryQueueKind::Brainstorm,
        &[] as &[(&str, &str)],
        Some(0),
    );
    assert!(empty_q.conserves_multiset());
    assert!(empty_q.commit().is_ok());

    let empty_tutor = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        vec![],
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .expect("empty tutor");
    assert!(empty_tutor.can_fail_to_find());
    let ftf = empty_tutor
        .commit_fail_to_find()
        .expect("empty fail to find");
    assert!(ftf.failed_to_find);
    assert!(ftf.requires_shuffle);

    let mut empty_cascade =
        CascadeRevealModal::new(0, "Shardless Agent", 3, vec![], 7).expect("empty cascade");
    assert_eq!(
        empty_cascade.resolve(CascadeHitChoice::CastWithoutPayingManaCost),
        Err(LibraryModalError::CascadeStillRevealing)
    );
    empty_cascade.reveal_until_hit().expect("reveal empty");
    assert_eq!(empty_cascade.phase, CascadePhase::AwaitingChoice);
    assert!(!empty_cascade.can_cast_hit());
    assert_eq!(
        empty_cascade.resolve(CascadeHitChoice::CastWithoutPayingManaCost),
        Err(LibraryModalError::NoCascadeHit { cascade_mv: 3 })
    );
    let casc_out = empty_cascade
        .resolve(CascadeHitChoice::Decline)
        .expect("decline empty cascade");
    assert_eq!(casc_out.revealed_count, 0);
    assert!(casc_out.cast_card.is_none());
}

#[test]
fn deterministic_digest_showcase_and_clean_output() {
    let s1 = showcase_library_scry_tutor_ux();
    let s2 = showcase_library_scry_tutor_ux();
    assert_eq!(s1, s2);
    assert_eq!(s1.public_log_count, 5);
    assert!(is_lower_hex_16(&s1.digest));

    let j1 = showcase_library_scry_tutor_ux_json();
    let j2 = showcase_library_scry_tutor_ux_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert!(!j1.contains(concat!("/", "ho", "me/")));
    assert!(!j1.contains(concat!("/", "t", "mp/")));

    let mut c1 = LibraryModalController::new();
    let mut c2 = LibraryModalController::new();
    let d0 = c1.state_digest();
    assert!(is_lower_hex_16(&d0));
    assert_eq!(d0, c2.state_digest());

    c1.open_scry(
        0,
        "Opt",
        vec![LibraryCard::basic_land("x1", "Island", "Island")],
    )
    .expect("c1 open");
    c2.open_scry(
        0,
        "Opt",
        vec![LibraryCard::basic_land("x1", "Island", "Island")],
    )
    .expect("c2 open");
    assert_eq!(c1.state_digest(), c2.state_digest());
    assert_ne!(c1.state_digest(), d0);
    c1.clear();
    assert_eq!(c1.state_digest(), d0);
}
