use ef_library_scry_tutor_ux::{
    CardColor, CardType, CascadeHitChoice, CascadePhase, CascadeRevealModal, LibraryCard,
    LibraryInspectionKind, LibraryModalController, LibraryModalError, ModalCardSlot,
    ModalViewForSeat, MulliganBottomModal, ScryDestination, ScrySurveilModal, TutorDestination,
    TutorPredicate, TutorRevealPolicy, TutorSearchModal, TutorSortOrder, fnv1a_64, json_digest,
    showcase_library_scry_tutor_ux, showcase_library_scry_tutor_ux_json,
};

fn sample_scry_cards() -> Vec<LibraryCard> {
    vec![
        LibraryCard::basic_land("c1", "Secret Island", "Island"),
        LibraryCard::spell(
            "c2",
            "Force of Will",
            5,
            "{3}{U}{U}",
            vec![CardType::Instant],
            vec![CardColor::Blue],
        ),
        LibraryCard::spell(
            "c3",
            "Ponder",
            1,
            "{U}",
            vec![CardType::Sorcery],
            vec![CardColor::Blue],
        ),
    ]
}

fn sample_opening_seven() -> Vec<LibraryCard> {
    vec![
        LibraryCard::basic_land("h1", "Alpha Plains", "Plains"),
        LibraryCard::basic_land("h2", "Beta Island", "Island"),
        LibraryCard::spell(
            "h3",
            "Swords to Plowshares",
            1,
            "{W}",
            vec![CardType::Instant],
            vec![CardColor::White],
        ),
        LibraryCard::spell(
            "h4",
            "Path to Exile",
            1,
            "{W}",
            vec![CardType::Instant],
            vec![CardColor::White],
        ),
        LibraryCard::spell(
            "h5",
            "Teferi, Time Raveler",
            3,
            "{1}{W}{U}",
            vec![CardType::Planeswalker],
            vec![CardColor::White, CardColor::Blue],
        ),
        LibraryCard::spell(
            "h6",
            "Sunfall",
            5,
            "{3}{W}{W}",
            vec![CardType::Sorcery],
            vec![CardColor::White],
        ),
        LibraryCard::spell(
            "h7",
            "Elspeth Conquers Death",
            5,
            "{3}{W}{W}",
            vec![CardType::Enchantment],
            vec![CardColor::White],
        ),
    ]
}

fn sample_tutor_library() -> Vec<LibraryCard> {
    vec![
        LibraryCard::basic_land("t1", "Forest", "Forest"),
        LibraryCard::basic_land("t2", "Mountain", "Mountain"),
        LibraryCard::spell("t3", "Sol Ring", 1, "{1}", vec![CardType::Artifact], vec![])
            .with_oracle_text("Tap: Add {C}{C}."),
        LibraryCard::spell(
            "t4",
            "Llanowar Elves",
            1,
            "{G}",
            vec![CardType::Creature],
            vec![CardColor::Green],
        )
        .with_subtypes(vec!["Elf", "Druid"])
        .with_pt("1/1"),
        LibraryCard::spell(
            "t5",
            "Sylvan Library",
            2,
            "{1}{G}",
            vec![CardType::Enchantment],
            vec![CardColor::Green],
        ),
        LibraryCard::spell(
            "t6",
            "Nissa, Who Shakes the World",
            5,
            "{3}{G}{G}",
            vec![CardType::Planeswalker],
            vec![CardColor::Green],
        ),
        LibraryCard::spell(
            "t7",
            "Lightning Bolt",
            1,
            "{R}",
            vec![CardType::Instant],
            vec![CardColor::Red],
        )
        .with_oracle_text("Lightning Bolt deals 3 damage to any target."),
        LibraryCard::spell(
            "t8",
            "Cultivate",
            3,
            "{2}{G}",
            vec![CardType::Sorcery],
            vec![CardColor::Green],
        )
        .with_oracle_text("Search your library for up to two basic land cards."),
        LibraryCard::spell(
            "t9",
            "Craterhoof Behemoth",
            8,
            "{5}{G}{G}{G}",
            vec![CardType::Creature],
            vec![CardColor::Green],
        )
        .with_subtypes(vec!["Beast"])
        .with_pt("5/5"),
    ]
}

#[test]
fn scry_three_reorder_and_conservation() {
    let mut modal = ScrySurveilModal::new_scry(0, "Preordain", sample_scry_cards()).unwrap();
    // Initial top order: [c1, c2, c3]
    modal.move_top_up("c3").unwrap(); // [c1, c3, c2]
    modal.move_top_up("c3").unwrap(); // [c3, c1, c2]
    modal.move_top_down("c1").unwrap(); // [c3, c2, c1]
    assert_eq!(modal.top_order(), &["c3", "c2", "c1"]);

    modal.reorder_top(2, 0).unwrap(); // [c1, c3, c2]
    assert_eq!(modal.top_order(), &["c1", "c3", "c2"]);

    // Keep c3 on top, put c1 and c2 on bottom.
    modal.move_to_secondary("c1", None).unwrap();
    modal.move_to_secondary("c2", None).unwrap();
    modal.validate_conservation().unwrap();

    let outcome = modal.commit().unwrap();
    assert_eq!(
        outcome.secondary_destination,
        ScryDestination::BottomOfLibrary
    );
    assert_eq!(
        outcome
            .top_cards
            .iter()
            .map(|c| c.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["c3"]
    );
    assert_eq!(
        outcome
            .bottom_or_graveyard_cards
            .iter()
            .map(|c| c.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["c1", "c2"]
    );
    assert_eq!(
        outcome.public_log.message,
        "Seat 0 scried 3: kept 1 on top, put 2 on bottom"
    );
    assert!(!outcome.public_log.message.contains("Secret Island"));
    assert!(!outcome.public_log.message.contains("Force of Will"));
    assert!(!outcome.public_log.message.contains("Ponder"));
}

#[test]
fn scry_rejects_duplicate_ids_on_construct() {
    let cards = vec![
        LibraryCard::basic_land("dup", "Island", "Island"),
        LibraryCard::basic_land("dup", "Plains", "Plains"),
    ];
    let err = ScrySurveilModal::new_scry(0, "Opt", cards).unwrap_err();
    assert_eq!(
        err,
        LibraryModalError::DuplicateCardId {
            card_id: "dup".to_owned()
        }
    );
}

#[test]
fn scry_rejects_unknown_card_move() {
    let mut modal = ScrySurveilModal::new_scry(0, "Opt", sample_scry_cards()).unwrap();
    let err = modal.move_to_secondary("missing", None).unwrap_err();
    assert_eq!(
        err,
        LibraryModalError::CardNotFound {
            card_id: "missing".to_owned()
        }
    );
}

#[test]
fn scry_explicit_index_insert_and_bottom_reorder() {
    let mut modal = ScrySurveilModal::new_scry(0, "Serum Visions", sample_scry_cards()).unwrap();
    modal.move_to_secondary("c1", None).unwrap();
    modal.move_to_secondary("c2", None).unwrap();
    modal.move_to_secondary("c3", Some(0)).unwrap();
    assert_eq!(modal.secondary_order(), &["c3", "c1", "c2"]);

    modal.reorder_secondary(0, 2).unwrap();
    assert_eq!(modal.secondary_order(), &["c1", "c2", "c3"]);

    modal.move_to_top("c2", Some(0)).unwrap();
    assert_eq!(modal.top_order(), &["c2"]);
    assert_eq!(modal.secondary_order(), &["c1", "c3"]);
}

#[test]
fn surveil_three_top_and_graveyard_split() {
    let mut modal =
        ScrySurveilModal::new_surveil(1, "Doom Whisperer", sample_scry_cards()).unwrap();
    modal.move_to_secondary("c2", None).unwrap();
    modal.move_top_up("c3").unwrap();

    let outcome = modal.commit().unwrap();
    assert_eq!(outcome.kind, LibraryInspectionKind::Surveil);
    assert_eq!(outcome.secondary_destination, ScryDestination::Graveyard);
    assert_eq!(
        outcome
            .top_cards
            .iter()
            .map(|c| c.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["c3", "c1"]
    );
    assert_eq!(
        outcome
            .bottom_or_graveyard_cards
            .iter()
            .map(|c| c.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["c2"]
    );
    assert_eq!(
        outcome.public_log.message,
        "Seat 1 surveilled 3: kept 2 on top, put 1 in graveyard"
    );
    assert!(!outcome.public_log.message.contains("Force of Will"));
}

#[test]
fn surveil_all_to_graveyard_and_restore_one() {
    let mut modal =
        ScrySurveilModal::new_surveil(0, "Search for Azcanta", sample_scry_cards()).unwrap();
    modal.move_to_secondary("c1", None).unwrap();
    modal.move_to_secondary("c2", None).unwrap();
    modal.move_to_secondary("c3", None).unwrap();
    assert!(modal.top_order().is_empty());
    assert_eq!(modal.secondary_order().len(), 3);

    modal.move_to_top("c1", None).unwrap();
    let outcome = modal.commit().unwrap();
    assert_eq!(outcome.top_cards.len(), 1);
    assert_eq!(outcome.bottom_or_graveyard_cards.len(), 2);
}

#[test]
fn mulligan_bottom_two_blocks_wrong_selection_count() {
    let mut modal = MulliganBottomModal::new(0, sample_opening_seven(), 2).unwrap();
    assert!(!modal.can_confirm());
    assert_eq!(modal.remaining_to_select(), 2);
    assert_eq!(
        modal.commit().unwrap_err(),
        LibraryModalError::MulliganSelectionMismatch {
            required: 2,
            selected: 0
        }
    );

    modal.select_for_bottom("h6").unwrap();
    assert!(!modal.can_confirm());
    assert_eq!(modal.remaining_to_select(), 1);
    assert_eq!(
        modal.commit().unwrap_err(),
        LibraryModalError::MulliganSelectionMismatch {
            required: 2,
            selected: 1
        }
    );

    modal.select_for_bottom("h7").unwrap();
    assert!(modal.can_confirm());
    modal.select_for_bottom("h5").unwrap();
    assert!(!modal.can_confirm());
    assert_eq!(
        modal.commit().unwrap_err(),
        LibraryModalError::MulliganSelectionMismatch {
            required: 2,
            selected: 3
        }
    );
}

#[test]
fn mulligan_bottom_two_preserves_exact_order_and_redacts_log() {
    let mut modal = MulliganBottomModal::new(0, sample_opening_seven(), 2).unwrap();
    modal.toggle_select("h7").unwrap();
    modal.toggle_select("h6").unwrap();
    modal.move_selected_up("h6").unwrap();
    assert_eq!(modal.selected_bottom_order(), &["h6", "h7"]);

    modal.reorder_selected(0, 1).unwrap();
    assert_eq!(modal.selected_bottom_order(), &["h7", "h6"]);

    let outcome = modal.commit().unwrap();
    assert_eq!(outcome.kept_hand.len(), 5);
    assert_eq!(
        outcome
            .bottom_cards
            .iter()
            .map(|c| c.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["h7", "h6"]
    );
    assert!(!outcome.public_log.message.contains("Sunfall"));
    assert!(!outcome.public_log.message.contains("Elspeth"));
}

#[test]
fn mulligan_rejects_excessive_count_and_allows_zero() {
    let err = MulliganBottomModal::new(0, sample_scry_cards(), 4).unwrap_err();
    assert_eq!(
        err,
        LibraryModalError::InvalidMulliganCount {
            required: 4,
            hand_size: 3
        }
    );

    let modal = MulliganBottomModal::new(0, sample_opening_seven(), 0).unwrap();
    assert!(modal.can_confirm());
    let outcome = modal.commit().unwrap();
    assert_eq!(outcome.kept_hand.len(), 7);
    assert!(outcome.bottom_cards.is_empty());
}

#[test]
fn tutor_search_text_matches_name_type_and_oracle() {
    let mut modal = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        sample_tutor_library(),
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();

    modal.set_search_text("lightning");
    assert_eq!(
        modal
            .filtered_entries()
            .iter()
            .map(|e| e.card.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["t7"]
    );

    modal.set_search_text("two basic land");
    assert_eq!(
        modal
            .filtered_entries()
            .iter()
            .map(|e| e.card.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["t8"]
    );

    modal.set_search_text("elf druid");
    assert_eq!(
        modal
            .filtered_entries()
            .iter()
            .map(|e| e.card.card_id.as_str())
            .collect::<Vec<_>>(),
        vec!["t4"]
    );
}

#[test]
fn tutor_type_tabs_cover_all_major_types() {
    let mut modal = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        sample_tutor_library(),
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();

    let expected = [
        (CardType::Land, vec!["t1", "t2"]),
        (CardType::Creature, vec!["t4", "t9"]),
        (CardType::Artifact, vec!["t3"]),
        (CardType::Enchantment, vec!["t5"]),
        (CardType::Instant, vec!["t7"]),
        (CardType::Sorcery, vec!["t8"]),
        (CardType::Planeswalker, vec!["t6"]),
    ];

    for (tab, ids) in expected {
        modal.set_type_tab(Some(tab));
        let got: Vec<String> = modal
            .filtered_entries()
            .into_iter()
            .map(|e| e.card.card_id)
            .collect();
        assert_eq!(got, ids, "mismatch for tab {tab:?}");
    }
}

#[test]
fn tutor_color_filter_and_sort_orders() {
    let mut modal = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        sample_tutor_library(),
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();

    modal.set_color_filter(Some(CardColor::Green));
    modal.set_sort_order(TutorSortOrder::ManaValueAsc);
    let asc: Vec<String> = modal
        .filtered_entries()
        .into_iter()
        .map(|e| e.card.card_id)
        .collect();
    assert_eq!(asc, vec!["t4", "t5", "t8", "t6", "t9"]);

    modal.set_sort_order(TutorSortOrder::ManaValueDesc);
    let desc: Vec<String> = modal
        .filtered_entries()
        .into_iter()
        .map(|e| e.card.card_id)
        .collect();
    assert_eq!(desc, vec!["t9", "t6", "t8", "t5", "t4"]);

    modal.set_color_filter(Some(CardColor::Colorless));
    modal.set_sort_order(TutorSortOrder::NameAsc);
    let colorless: Vec<String> = modal
        .filtered_entries()
        .into_iter()
        .map(|e| e.card.card_id)
        .collect();
    assert_eq!(colorless, vec!["t1", "t2", "t3"]);
}

#[test]
fn tutor_rejects_illegal_pick_and_filters_only_legal() {
    let mut modal = TutorSearchModal::new(
        0,
        "Green Sun's Zenith",
        sample_tutor_library(),
        TutorPredicate::TypeAndMaxManaValue {
            card_type: CardType::Creature,
            max_mv: 3,
        },
        TutorDestination::BattlefieldUntapped,
        true,
    )
    .unwrap();

    let err = modal.select_card("t9").unwrap_err();
    assert!(matches!(err, LibraryModalError::IllegalTutorTarget { .. }));

    modal.set_only_legal_targets(true);
    let legal: Vec<String> = modal
        .filtered_entries()
        .into_iter()
        .map(|e| e.card.card_id)
        .collect();
    assert_eq!(legal, vec!["t4"]);
    assert_eq!(modal.library_size(), 9);
}

#[test]
fn tutor_constrained_allows_fail_to_find_and_sets_shuffle() {
    let modal = TutorSearchModal::new(
        0,
        "Evolving Wilds",
        sample_tutor_library(),
        TutorPredicate::BasicLand,
        TutorDestination::BattlefieldTapped,
        true,
    )
    .unwrap();

    assert!(modal.can_fail_to_find());
    assert!(modal.requires_shuffle);

    let outcome = modal.commit_fail_to_find().unwrap();
    assert!(outcome.failed_to_find);
    assert!(outcome.requires_shuffle);
    assert!(outcome.selected_cards.is_empty());
    assert_eq!(outcome.remaining_library.len(), 9);
    assert!(outcome.public_log.message.contains("failed to find"));
    assert!(outcome.public_log.message.contains("shuffled"));
}

#[test]
fn tutor_unconstrained_blocks_fail_to_find_unless_empty() {
    let modal = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        sample_tutor_library(),
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();
    assert!(!modal.can_fail_to_find());
    assert_eq!(
        modal.commit_fail_to_find().unwrap_err(),
        LibraryModalError::FailToFindNotAllowed
    );

    let empty = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        vec![],
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();
    assert!(empty.can_fail_to_find());
    assert!(empty.commit_fail_to_find().unwrap().failed_to_find);
}

#[test]
fn tutor_reveal_flag_controls_public_log_visibility() {
    let mut hidden_tutor = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        sample_tutor_library(),
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();
    hidden_tutor.select_card("t9").unwrap();
    let hidden_outcome = hidden_tutor.commit_pick().unwrap();
    assert!(hidden_outcome.requires_shuffle);
    assert!(hidden_outcome.revealed_cards.is_empty());
    assert!(!hidden_outcome.public_log.message.contains("Craterhoof"));

    let mut revealed_tutor = TutorSearchModal::new(
        0,
        "Worldly Tutor",
        sample_tutor_library(),
        TutorPredicate::CardTypeIs {
            card_type: CardType::Creature,
        },
        TutorDestination::TopOfLibrary,
        true,
    )
    .unwrap();
    revealed_tutor.select_card("t9").unwrap();
    let revealed_outcome = revealed_tutor.commit_pick().unwrap();
    assert!(revealed_outcome.requires_shuffle);
    assert_eq!(revealed_outcome.revealed_cards.len(), 1);
    assert!(
        revealed_outcome
            .public_log
            .message
            .contains("Craterhoof Behemoth")
    );
}

#[test]
fn tutor_multi_pick_enforces_limit() {
    let mut modal = TutorSearchModal::new(
        0,
        "Cultivate",
        sample_tutor_library(),
        TutorPredicate::BasicLand,
        TutorDestination::Hand,
        true,
    )
    .unwrap()
    .with_max_picks(2);

    modal.select_card("t1").unwrap();
    modal.select_card("t2").unwrap();
    let outcome = modal.commit_pick().unwrap();
    assert_eq!(outcome.selected_cards.len(), 2);
    assert_eq!(outcome.remaining_library.len(), 7);
    assert!(outcome.requires_shuffle);
}

#[test]
fn cascade_reveals_sequentially_and_casts_hit() {
    let library = vec![
        LibraryCard::basic_land("d1", "Forest", "Forest"),
        LibraryCard::spell(
            "d2",
            "Overrun",
            5,
            "{2}{G}{G}{G}",
            vec![CardType::Sorcery],
            vec![CardColor::Green],
        ),
        LibraryCard::basic_land("d3", "Mountain", "Mountain"),
        LibraryCard::spell(
            "d4",
            "Shardless Hit",
            3,
            "{1}{R}{G}",
            vec![CardType::Creature],
            vec![CardColor::Red, CardColor::Green],
        ),
        LibraryCard::spell(
            "d5",
            "Hidden Topcard",
            2,
            "{U}{U}",
            vec![CardType::Instant],
            vec![CardColor::Blue],
        ),
    ];

    let mut modal =
        CascadeRevealModal::new(0, "Bloodbraid Elf", 4, library, 0x1234_5678_9abc_def0).unwrap();

    // Still revealing -> resolve rejected.
    assert_eq!(
        modal
            .resolve(CascadeHitChoice::CastWithoutPayingManaCost)
            .unwrap_err(),
        LibraryModalError::CascadeStillRevealing
    );

    let first = modal.reveal_next().unwrap().unwrap();
    assert_eq!(first.card_id, "d1");
    assert_eq!(modal.phase, CascadePhase::Revealing);

    let hit = modal.reveal_until_hit().unwrap().unwrap();
    assert_eq!(hit.card_id, "d4");
    assert_eq!(modal.revealed_strip().len(), 4);
    assert_eq!(modal.remaining_deck_count(), 1);
    assert!(modal.can_cast_hit());

    let outcome = modal
        .resolve(CascadeHitChoice::CastWithoutPayingManaCost)
        .unwrap();
    assert_eq!(outcome.cast_card.as_ref().unwrap().card_id, "d4");
    assert_eq!(outcome.bottom_cards.len(), 3);
    assert_eq!(outcome.remaining_library.len(), 1);
    assert_eq!(outcome.remaining_library[0].card_id, "d5");
    assert!(outcome.bottom_cards.iter().all(|c| c.card_id != "d4"));

    // Double resolve rejected.
    assert_eq!(
        modal.resolve(CascadeHitChoice::Decline).unwrap_err(),
        LibraryModalError::CascadeAlreadyResolved
    );
}

#[test]
fn cascade_decline_puts_hit_and_misses_on_bottom_deterministically() {
    let build_deck = || {
        vec![
            LibraryCard::basic_land("d1", "Island", "Island"),
            LibraryCard::basic_land("d2", "Swamp", "Swamp"),
            LibraryCard::spell(
                "d3",
                "Ancestral Vision",
                0,
                "",
                vec![CardType::Sorcery],
                vec![CardColor::Blue],
            ),
            LibraryCard::basic_land("d4", "Plains", "Plains"),
        ]
    };

    let mut m1 = CascadeRevealModal::new(0, "Shardless Agent", 3, build_deck(), 42).unwrap();
    let mut m2 = CascadeRevealModal::new(0, "Shardless Agent", 3, build_deck(), 42).unwrap();
    m1.reveal_until_hit().unwrap();
    m2.reveal_until_hit().unwrap();

    let o1 = m1.resolve(CascadeHitChoice::Decline).unwrap();
    let o2 = m2.resolve(CascadeHitChoice::Decline).unwrap();
    assert!(o1.cast_card.is_none());
    assert_eq!(o1.bottom_cards.len(), 3);
    assert_eq!(o1.bottom_cards, o2.bottom_cards);
}

#[test]
fn cascade_no_hit_exhausts_deck_and_rejects_cast() {
    let deck = vec![
        LibraryCard::basic_land("d1", "Island", "Island"),
        LibraryCard::spell(
            "d2",
            "Big Spell",
            6,
            "{4}{U}{U}",
            vec![CardType::Sorcery],
            vec![CardColor::Blue],
        ),
    ];

    let mut modal = CascadeRevealModal::new(0, "Maelstrom Wanderer", 4, deck, 7).unwrap();
    assert!(modal.reveal_until_hit().unwrap().is_none());
    assert!(!modal.can_cast_hit());
    assert_eq!(
        modal
            .resolve(CascadeHitChoice::CastWithoutPayingManaCost)
            .unwrap_err(),
        LibraryModalError::NoCascadeHit { cascade_mv: 4 }
    );

    let outcome = modal.resolve(CascadeHitChoice::Decline).unwrap();
    assert!(outcome.cast_card.is_none());
    assert_eq!(outcome.bottom_cards.len(), 2);
    assert!(outcome.remaining_library.is_empty());
    assert!(outcome.public_log.message.contains("with no hit"));
}

#[test]
fn strict_redaction_scry_and_surveil() {
    let mut modal = ScrySurveilModal::new_scry(0, "Preordain", sample_scry_cards()).unwrap();
    modal.move_to_secondary("c1", None).unwrap();

    let owner_view = modal.view_for_seat(0);
    assert!(owner_view.is_owner);
    assert!(matches!(
        owner_view.top_slots[0],
        ModalCardSlot::Visible { .. }
    ));

    let opp_view = modal.view_for_seat(1);
    assert!(!opp_view.is_owner);
    assert_eq!(opp_view.total_count, 3);
    assert_eq!(opp_view.top_count, 2);
    assert_eq!(opp_view.secondary_count, 1);
    assert!(
        opp_view
            .top_slots
            .iter()
            .all(|s| matches!(s, ModalCardSlot::Hidden { .. }))
    );
    assert!(
        opp_view
            .secondary_slots
            .iter()
            .all(|s| matches!(s, ModalCardSlot::Hidden { .. }))
    );

    let opp_json = serde_json::to_string(&opp_view).unwrap();
    for secret in ["Secret Island", "Force of Will", "Ponder", "c1", "c2", "c3"] {
        assert!(
            !opp_json.contains(secret),
            "leaked `{secret}` in {opp_json}"
        );
    }
}

#[test]
fn strict_redaction_mulligan() {
    let mut modal = MulliganBottomModal::new(0, sample_opening_seven(), 2).unwrap();
    modal.select_for_bottom("h6").unwrap();

    let opp_view = modal.view_for_seat(2);
    assert!(!opp_view.is_owner);
    assert_eq!(opp_view.hand_size, 7);
    assert_eq!(opp_view.required_bottom, 2);
    assert_eq!(opp_view.selected_count, 1);
    assert!(opp_view.selected_bottom_ids.is_empty());
    assert!(
        opp_view
            .hand_slots
            .iter()
            .all(|s| matches!(s, ModalCardSlot::Hidden { .. }))
    );

    let opp_json = serde_json::to_string(&opp_view).unwrap();
    for secret in [
        "Alpha Plains",
        "Swords to Plowshares",
        "Sunfall",
        "h1",
        "h6",
        "h7",
    ] {
        assert!(
            !opp_json.contains(secret),
            "leaked `{secret}` in {opp_json}"
        );
    }
}

#[test]
fn strict_redaction_tutor() {
    let mut modal = TutorSearchModal::new(
        0,
        "Demonic Tutor",
        sample_tutor_library(),
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();
    modal.select_card("t9").unwrap();

    let opp_view = modal.view_for_seat(1);
    assert!(!opp_view.is_owner);
    assert_eq!(opp_view.reveal_policy, TutorRevealPolicy::KeepHidden);
    assert!(opp_view.candidates.is_empty());
    assert!(opp_view.selected_card_ids.is_empty());
    assert!(opp_view.filter.is_none());
    assert_eq!(opp_view.library_size, 9);

    let opp_json = serde_json::to_string(&opp_view).unwrap();
    for secret in [
        "Craterhoof Behemoth",
        "Lightning Bolt",
        "Sylvan Library",
        "t1",
        "t9",
    ] {
        assert!(
            !opp_json.contains(secret),
            "leaked `{secret}` in {opp_json}"
        );
    }
}

#[test]
fn cascade_view_hides_unrevealed_library_cards_from_all_seats() {
    let deck = vec![
        LibraryCard::basic_land("d1", "Forest", "Forest"),
        LibraryCard::spell(
            "d2",
            "Lightning Bolt",
            1,
            "{R}",
            vec![CardType::Instant],
            vec![CardColor::Red],
        ),
        LibraryCard::spell(
            "d3",
            "Ultra Secret Combo Piece",
            2,
            "{U}{B}",
            vec![CardType::Instant],
            vec![CardColor::Blue, CardColor::Black],
        ),
    ];

    let mut modal = CascadeRevealModal::new(0, "Bloodbraid Elf", 4, deck, 99).unwrap();
    modal.reveal_until_hit().unwrap();

    for seat in [0, 1] {
        let view = modal.view_for_seat(seat);
        assert_eq!(view.remaining_deck_count, 1);
        let encoded = serde_json::to_string(&view).unwrap();
        assert!(encoded.contains("Lightning Bolt"));
        assert!(!encoded.contains("Ultra Secret Combo Piece"));
        assert!(!encoded.contains("d3"));
    }
}

#[test]
fn controller_atomic_commit_and_redacted_projection() {
    let mut ctrl = LibraryModalController::new();
    ctrl.open_mulligan_bottom(0, sample_opening_seven(), 2)
        .unwrap();
    assert!(ctrl.is_open());

    // Invalid commit leaves modal open and logs nothing.
    assert!(ctrl.commit_mulligan_bottom().is_err());
    assert!(ctrl.is_open());
    assert!(ctrl.public_log().is_empty());

    assert!(matches!(
        ctrl.view_for_seat(1),
        Some(ModalViewForSeat::MulliganBottom(v)) if !v.is_owner
    ));

    ctrl.mulligan_mut()
        .unwrap()
        .select_for_bottom("h1")
        .unwrap();
    ctrl.mulligan_mut()
        .unwrap()
        .select_for_bottom("h2")
        .unwrap();
    let outcome = ctrl.commit_mulligan_bottom().unwrap();
    assert_eq!(outcome.bottom_cards.len(), 2);
    assert!(!ctrl.is_open());
    assert_eq!(ctrl.public_log().len(), 1);
}

#[test]
fn digest_determinism_and_showcase_helper() {
    assert_eq!(fnv1a_64(b"ef-library"), fnv1a_64(b"ef-library"));
    assert_ne!(fnv1a_64(b"ef-library"), fnv1a_64(b"ef-Library"));

    let s1 = showcase_library_scry_tutor_ux();
    let s2 = showcase_library_scry_tutor_ux();
    assert_eq!(s1, s2);
    assert_eq!(s1.public_log_count, 5);
    assert_eq!(s1.digest.len(), 16);
    assert_eq!(json_digest(&s1), json_digest(&s2));

    let json = showcase_library_scry_tutor_ux_json();
    assert!(json.contains("Seat 0 scried 3: kept 1 on top, put 2 on bottom"));
}

#[test]
fn json_round_trip_controller_and_views() {
    let mut ctrl = LibraryModalController::new();
    ctrl.open_tutor(
        0,
        "Evolving Wilds",
        sample_tutor_library(),
        TutorPredicate::BasicLand,
        TutorDestination::BattlefieldTapped,
        true,
    )
    .unwrap();
    ctrl.tutor_mut().unwrap().set_search_text("for");
    ctrl.tutor_mut().unwrap().select_card("t1").unwrap();

    let serialized = serde_json::to_string(&ctrl).unwrap();
    let restored: LibraryModalController = serde_json::from_str(&serialized).unwrap();
    assert_eq!(ctrl, restored);
    assert_eq!(ctrl.state_digest(), restored.state_digest());

    let view = restored.view_for_seat(0).unwrap();
    let view_json = serde_json::to_string(&view).unwrap();
    let view_rt: ModalViewForSeat = serde_json::from_str(&view_json).unwrap();
    assert_eq!(view, view_rt);
}

#[test]
fn card_type_lines_redacted_views_and_showcase_are_ascii_only() {
    let land = LibraryCard::basic_land("l1", "Plains", "Plains");
    assert_eq!(land.type_line, "Basic Land - Plains");
    assert!(land.type_line.is_ascii());

    let creature = LibraryCard::spell(
        "cr1",
        "Silvermane Recruit",
        2,
        "{1}{W}",
        vec![CardType::Creature],
        vec![CardColor::White],
    )
    .with_subtypes(vec!["Human", "Soldier"])
    .with_pt("2/2");
    assert_eq!(creature.type_line, "Creature - Human Soldier");
    assert!(creature.type_line.is_ascii());

    let mut ctrl = LibraryModalController::new();
    ctrl.open_scry(0, "Preordain", sample_scry_cards()).unwrap();
    for seat in [0, 1] {
        let json = serde_json::to_string(&ctrl.view_for_seat(seat).unwrap()).unwrap();
        assert!(json.is_ascii(), "scry seat {seat} JSON must be ASCII-only");
    }

    ctrl.open_mulligan_bottom(0, sample_opening_seven(), 2)
        .unwrap();
    for seat in [0, 1] {
        let json = serde_json::to_string(&ctrl.view_for_seat(seat).unwrap()).unwrap();
        assert!(
            json.is_ascii(),
            "mulligan seat {seat} JSON must be ASCII-only"
        );
    }

    ctrl.open_tutor(
        0,
        "Demonic Tutor",
        sample_tutor_library(),
        TutorPredicate::AnyCard,
        TutorDestination::Hand,
        false,
    )
    .unwrap();
    for seat in [0, 1] {
        let json = serde_json::to_string(&ctrl.view_for_seat(seat).unwrap()).unwrap();
        assert!(json.is_ascii(), "tutor seat {seat} JSON must be ASCII-only");
    }

    let showcase = showcase_library_scry_tutor_ux();
    for line in [
        showcase.scry_log.as_str(),
        showcase.surveil_log.as_str(),
        showcase.mulligan_log.as_str(),
        showcase.tutor_log.as_str(),
        showcase.cascade_log.as_str(),
        showcase.digest.as_str(),
    ] {
        assert!(line.is_ascii(), "showcase log must be ASCII-only: {line}");
    }
    let showcase_json = showcase_library_scry_tutor_ux_json();
    assert!(showcase_json.is_ascii());
}

#[test]
fn showcase_snapshot_is_byte_identical_and_controller_digest_is_stable() {
    let json_1 = showcase_library_scry_tutor_ux_json();
    let json_2 = showcase_library_scry_tutor_ux_json();
    assert_eq!(json_1, json_2);
    assert!(json_1.is_ascii());

    let parsed: ef_library_scry_tutor_ux::LibraryScryTutorShowcase =
        serde_json::from_str(&json_1).expect("deserialize showcase");
    let json_3 = serde_json::to_string_pretty(&parsed).expect("re-serialize showcase");
    assert_eq!(json_3, json_1);

    let mut ctrl = LibraryModalController::new();
    ctrl.open_scry(0, "Preordain", sample_scry_cards()).unwrap();
    ctrl.scry_surveil_mut()
        .unwrap()
        .move_to_secondary("c1", None)
        .unwrap();
    let snap_1 = serde_json::to_string_pretty(&ctrl).unwrap();
    assert!(snap_1.is_ascii());
    let restored: LibraryModalController = serde_json::from_str(&snap_1).unwrap();
    let snap_2 = serde_json::to_string_pretty(&restored).unwrap();
    assert_eq!(snap_1, snap_2);
    assert_eq!(ctrl.state_digest(), restored.state_digest());
}
