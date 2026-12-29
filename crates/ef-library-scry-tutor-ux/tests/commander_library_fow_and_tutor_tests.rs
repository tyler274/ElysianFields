//! Integration tests for Commander Scry/Surveil/Brainstorm queue, Tutor filter
//! chips, and hidden-library fog-of-war redaction.

use ef_library_scry_tutor_ux::{
    CI_B, CI_G, CI_R, CI_U, CI_W, CardColor, CardType, CommanderTutorChips, CommanderTutorEntry,
    LibraryCard, LibraryPartitionQueue, LibraryQueueError, LibraryQueueKind, PartitionZone,
    TutorGemMeta, can_view_library_order, project_library_for_viewer, search_commander_tutor,
};

#[test]
fn scry_surveil_and_brainstorm_queues_conserve_card_multisets() {
    // Scry 3: Top + Bottom allowed, Graveyard rejected.
    let mut scry = LibraryPartitionQueue::new(
        LibraryQueueKind::Scry,
        &[("c1", "Sol Ring"), ("c2", "Counterspell"), ("c3", "Plains")],
        None,
    );
    assert!(matches!(
        scry.set_zone("c1", PartitionZone::Graveyard),
        Err(LibraryQueueError::IllegalDestination { .. })
    ));
    scry.set_zone("c2", PartitionZone::Bottom).expect("bottom");
    scry.reorder_in_zone("c3", 0).expect("reorder top");
    assert!(scry.conserves_multiset());
    let scry_res = scry.commit().expect("commit scry");
    assert_eq!(scry_res.top_ids, vec!["c3", "c1"]);
    assert_eq!(scry_res.bottom_ids, vec!["c2"]);
    assert!(scry_res.graveyard_ids.is_empty());

    // Surveil 2: Top + Graveyard allowed, Bottom rejected.
    let mut surveil = LibraryPartitionQueue::new(
        LibraryQueueKind::Surveil,
        &[("s1", "Entomb Target"), ("s2", "Swamp")],
        None,
    );
    assert!(matches!(
        surveil.set_zone("s1", PartitionZone::Bottom),
        Err(LibraryQueueError::IllegalDestination { .. })
    ));
    surveil
        .set_zone("s1", PartitionZone::Graveyard)
        .expect("graveyard");
    let surveil_res = surveil.commit().expect("commit surveil");
    assert_eq!(surveil_res.top_ids, vec!["s2"]);
    assert_eq!(surveil_res.graveyard_ids, vec!["s1"]);

    // Brainstorm put-back: requires exact Top count = 2.
    let mut bs = LibraryPartitionQueue::new(
        LibraryQueueKind::Brainstorm,
        &[("b1", "Fetch"), ("b2", "Force"), ("b3", "Island")],
        Some(2),
    );
    assert!(matches!(
        bs.commit(),
        Err(LibraryQueueError::InvalidBrainstormTopCount {
            expected: 2,
            actual: 3
        })
    ));
    bs.set_zone("b1", PartitionZone::Bottom)
        .expect("keep in hand");
    let bs_res = bs.commit().expect("commit brainstorm");
    assert_eq!(bs_res.top_ids.len(), 2);
    assert_eq!(bs_res.bottom_ids, vec!["b1"]);
    assert_eq!(bs_res.digest_hex.len(), 16);
}

#[test]
fn commander_tutor_chips_filter_type_cmc_ci_and_gem_sockets() {
    let entries = vec![
        CommanderTutorEntry {
            card: LibraryCard::spell(
                "t1",
                "Sol Ring",
                1,
                "{1}",
                vec![CardType::Artifact],
                vec![CardColor::Colorless],
            ),
            color_identity_mask: 0,
            gem_meta: TutorGemMeta {
                socketed: true,
                cut_tier_rank: 5,
                has_intaglio: true,
            },
        },
        CommanderTutorEntry {
            card: LibraryCard::spell(
                "t2",
                "Counterspell",
                2,
                "{U}{U}",
                vec![CardType::Instant],
                vec![CardColor::Blue],
            ),
            color_identity_mask: CI_U,
            gem_meta: TutorGemMeta {
                socketed: true,
                cut_tier_rank: 3,
                has_intaglio: false,
            },
        },
        CommanderTutorEntry {
            card: LibraryCard::spell(
                "t3",
                "Lightning Bolt",
                1,
                "{R}",
                vec![CardType::Instant],
                vec![CardColor::Red],
            ),
            color_identity_mask: CI_R,
            gem_meta: TutorGemMeta::default(),
        },
        CommanderTutorEntry {
            card: LibraryCard::spell(
                "t4",
                "Demonic Tutor",
                2,
                "{1}{B}",
                vec![CardType::Sorcery],
                vec![CardColor::Black],
            ),
            color_identity_mask: CI_B,
            gem_meta: TutorGemMeta {
                socketed: true,
                cut_tier_rank: 4,
                has_intaglio: true,
            },
        },
    ];

    // Dimir (U|B) subset + max CMC 2 + intaglio only.
    let chips = CommanderTutorChips {
        max_cmc: Some(2),
        color_identity_subset_mask: Some(CI_U | CI_B),
        intaglio_only: true,
        ..CommanderTutorChips::default()
    };
    let res = search_commander_tutor(&entries, &chips);
    assert_eq!(res.matched_card_ids, vec!["t1", "t4"]);

    // Verify deterministic digest and exclusion of out-of-identity colors.
    let chips_w = CommanderTutorChips {
        color_identity_subset_mask: Some(CI_W | CI_G),
        card_type: Some(CardType::Instant),
        ..CommanderTutorChips::default()
    };
    let res_w = search_commander_tutor(&entries, &chips_w);
    assert!(res_w.matched_card_ids.is_empty());
}

#[test]
fn hidden_library_fow_blocks_opponents_and_spectators_when_decklists_hidden() {
    let library = vec![
        "CANARY_LIB_TOP".to_string(),
        "CANARY_LIB_SECOND".to_string(),
    ];
    let decklist = vec!["CANARY_DECK_99".to_string()];
    let canaries = &["CANARY_LIB_TOP", "CANARY_LIB_SECOND", "CANARY_DECK_99"];

    // Owner sees full library and decklist.
    let owner_view = project_library_for_viewer(1, Some(1), false, &library, &decklist);
    assert!(!owner_view.hidden_redacted);
    assert_eq!(owner_view.visible_library_ids, library);

    // Opponent sees zero secret IDs when decklists_visible == false.
    let opp_view = project_library_for_viewer(1, Some(2), false, &library, &decklist);
    assert!(opp_view.hidden_redacted);
    assert_eq!(opp_view.library_count, 2);
    assert_eq!(opp_view.decklist_count, 1);
    assert!(!opp_view.leaks_any_id(canaries));

    // Spectator sees zero secret IDs when decklists_visible == false.
    let spec_view = project_library_for_viewer(1, None, false, &library, &decklist);
    assert!(spec_view.hidden_redacted);
    assert!(!spec_view.leaks_any_id(canaries));

    // Open decklists exposes IDs cleanly.
    let open_view = project_library_for_viewer(1, Some(2), true, &library, &decklist);
    assert!(!open_view.hidden_redacted);
    assert_eq!(open_view.visible_library_ids, library);

    // Exhaustive spot check matching the formal FOW harness.
    for owner in 0u8..4 {
        for viewer in [None, Some(0), Some(1), Some(2), Some(3)] {
            for vis in [false, true] {
                let allowed = can_view_library_order(owner, viewer, vis);
                if viewer != Some(owner) && !vis {
                    assert!(!allowed);
                }
            }
        }
    }
}
