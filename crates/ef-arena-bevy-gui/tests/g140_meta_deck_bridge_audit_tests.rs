#![forbid(unsafe_code)]

//! Regression tests for `g125_meta_deck_bridge` pure-ASCII diagnostics,
//! deck-switching state resets, empty-deck fail-closed guards, and stale leak prevention.

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::g125_meta_deck_bridge::{
    G125MetaDeckBridgePlugin, G125MetaDeckBridgeState, MAX_EXPORT_ERROR_BYTES,
    sanitize_ascii_diagnostic,
};
use ef_card_search_filter::ColorSet;
use ef_card_search_filter::commander_lapidary_facets::{
    FacetGemCutTier, FacetIntaglioTier, FacetLegalityStatus, FacetedCommanderCard,
};
use ef_commander_matchmaker::rule0_pod_matcher::{
    PodDecklistPolicy, Rule0PodCandidate, compute_banlist_hash,
};
use ef_deck_share_diff_ux::privacy_and_lapidary_export::{
    DeckSharePrivacyMode, PRIVACY_SHARE_PREFIX,
};
use ef_deck_share_diff_ux::{ColorPips, DeckCard, DeckFormat, DeckSection, DeckSnapshot};
use ef_deck_upgrade_advisor::lapidary_and_ante_advisor::{
    CardSlotAsset, GemCutTier, IntaglioVariant, ProtectionClass,
};
use ef_library_scry_tutor_ux::commander_library_fow_and_tutor::{
    CI_U, CI_W, CommanderTutorEntry, LibraryPartitionQueue, LibraryQueueKind, TutorGemMeta,
};
use ef_library_scry_tutor_ux::{CardType, LibraryCard};

fn sample_deck(name: &str, bracket: Option<u8>, card_name: &str, qty: u16) -> DeckSnapshot {
    DeckSnapshot {
        name: name.to_owned(),
        format: DeckFormat::Commander,
        declared_bracket: bracket,
        commander_color_identity: CI_W | CI_U,
        cards: vec![DeckCard {
            section: DeckSection::Commander,
            name: card_name.to_owned(),
            quantity: qty,
            mana_value: 3,
            pips: ColorPips::default(),
            flags: 0,
        }],
    }
}

fn populate_full_state(state: &mut G125MetaDeckBridgeState) {
    let wu = ColorSet::WHITE.union(ColorSet::BLUE);
    state.search_catalog = vec![FacetedCommanderCard {
        card_id: "c1".to_owned(),
        name: "Starlight Sentinel".to_owned(),
        mana_value: 3,
        color_identity: wu,
        has_gem_socket: true,
        cut_tier: FacetGemCutTier::Flawless,
        intaglio_tier: FacetIntaglioTier::ReversePavilion,
        legality: FacetLegalityStatus::Legal,
        is_soulbound_starter: true,
        is_commander_eligible: true,
        mechanic_tags: vec!["vigilance".to_owned()],
    }];
    state.tutor_entries = vec![CommanderTutorEntry {
        card: LibraryCard {
            card_id: "t1".to_owned(),
            name: "Azure Lens".to_owned(),
            mana_value: 2,
            mana_cost: "{1}{U}".to_owned(),
            supertypes: Vec::new(),
            types: vec![CardType::Artifact],
            subtypes: Vec::new(),
            colors: Vec::new(),
            type_line: "Artifact".to_owned(),
            oracle_text: "Scry 2.".to_owned(),
            power_toughness: None,
        },
        color_identity_mask: CI_U,
        gem_meta: TutorGemMeta {
            socketed: true,
            cut_tier_rank: 5,
            has_intaglio: true,
        },
    }];
    state.active_partition_queue = Some(LibraryPartitionQueue::new(
        LibraryQueueKind::Scry,
        &[("t1", "Azure Lens")],
        None,
    ));
    state.advisor_slots = vec![CardSlotAsset {
        slot_id: "s1".to_owned(),
        card_name: "Command Beacon".to_owned(),
        is_commander: true,
        cut_tier: GemCutTier::Standard,
        intaglio: IntaglioVariant::FrontTable,
        protection: ProtectionClass::StarterBackup,
        value_shards: 500,
    }];
    let ban_hash = compute_banlist_hash(&["mana crypt"], &[]);
    state.pod_candidates = (0..4u32)
        .map(|i| Rule0PodCandidate {
            player_id: format!("p{i}"),
            banlist_hash: ban_hash,
            visibility_policy: PodDecklistPolicy::Hidden,
            bracket: 3,
            ante_opt_in: false,
            match_points: 3,
            opp_match_win_bps: 5_000,
            game_win_bps: 5_000,
            rating_elo: 1_500 + i,
        })
        .collect();
    state.export_deck = Some(sample_deck("Deck Alpha", Some(3), "Starlight Sentinel", 1));
    state.export_privacy_mode = DeckSharePrivacyMode::HostValidationOnly;
    state.dirty = true;
}

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

#[test]
fn empty_deck_fails_closed_and_clears_stale_share_code_and_error() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));

    {
        let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
        state.export_deck = Some(sample_deck("Deck Alpha", Some(3), "Starlight Sentinel", 1));
        state.dirty = true;
    }
    app.update();

    let digest_with_deck = {
        let state = app.world().resource::<G125MetaDeckBridgeState>();
        assert!(state.last_share_code.is_some());
        assert!(state.last_decoded_export.is_some());
        assert!(state.last_export_error.is_none());
        assert!(state.summary().has_privacy_share_code);
        state.snapshot_digest
    };

    // Switch to an empty deck; must fail closed without emitting a code or retaining Deck Alpha.
    {
        let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
        state.export_deck = Some(DeckSnapshot {
            name: "Empty Shell".to_owned(),
            format: DeckFormat::Commander,
            declared_bracket: Some(2),
            commander_color_identity: CI_W,
            cards: Vec::new(),
        });
        state.dirty = true;
    }
    app.update();

    {
        let state = app.world().resource::<G125MetaDeckBridgeState>();
        assert!(state.last_share_code.is_none());
        assert!(state.last_decoded_export.is_none());
        assert!(state.last_export_error.is_none());
        assert!(!state.summary().has_privacy_share_code);
        assert_ne!(state.snapshot_digest, digest_with_deck);
    }

    // Direct call on None deck also returns Ok(None) cleanly.
    let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
    state.export_deck = None;
    assert_eq!(state.refresh_privacy_share_export().expect("ok"), None);
    assert!(state.last_share_code.is_none());
    assert!(state.last_decoded_export.is_none());
    assert!(state.last_export_error.is_none());
}

#[test]
fn invalid_deck_clears_stale_share_code_and_recovers_without_stale_diagnostic() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));

    {
        let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
        state.export_deck = Some(sample_deck("Deck Alpha", Some(3), "Starlight Sentinel", 1));
        state.dirty = true;
    }
    app.update();
    assert!(
        app.world()
            .resource::<G125MetaDeckBridgeState>()
            .last_share_code
            .is_some()
    );

    // Invalid bracket must clear stale code/export and record printable ASCII error.
    {
        let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
        state.export_deck = Some(sample_deck("Bad Deck", Some(9), "Starlight Sentinel", 1));
        state.dirty = true;
    }
    app.update();

    {
        let state = app.world().resource::<G125MetaDeckBridgeState>();
        assert!(state.last_share_code.is_none());
        assert!(state.last_decoded_export.is_none());
        assert!(!state.summary().has_privacy_share_code);
        let err = state
            .last_export_error
            .as_deref()
            .expect("export error captured");
        assert!(!err.is_empty());
        assert!(is_printable_ascii(err));
        assert!(err.len() <= MAX_EXPORT_ERROR_BYTES);
    }

    // Invalid quantity with non-ASCII + control bytes in card name must scrub cleanly.
    {
        let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
        state.export_deck = Some(sample_deck(
            "Bad Name",
            Some(3),
            "Bad\u{2014}Card\x07\nName",
            0,
        ));
        assert!(state.refresh_privacy_share_export().is_err());
        let err = state
            .last_export_error
            .as_deref()
            .expect("scrubbed error captured");
        assert!(is_printable_ascii(err));
        assert!(err.len() <= MAX_EXPORT_ERROR_BYTES);
        assert!(state.last_share_code.is_none());
        assert!(state.last_decoded_export.is_none());
    }

    // Switching back to a valid deck must clear the previous diagnostic completely.
    {
        let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
        state.export_deck = Some(sample_deck("Deck Beta", Some(3), "Azure Lens", 1));
        state.dirty = true;
    }
    app.update();

    let state = app.world().resource::<G125MetaDeckBridgeState>();
    assert!(state.last_export_error.is_none());
    let code = state.last_share_code.as_deref().expect("new share code");
    assert!(code.starts_with(PRIVACY_SHARE_PREFIX));
    let decoded = state
        .last_decoded_export
        .as_ref()
        .expect("decoded export present");
    assert!(decoded.satisfies_privacy_contract());
}

#[test]
fn deck_switch_reset_clears_all_cached_outputs_and_resets_digest() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));

    populate_full_state(&mut app.world_mut().resource_mut::<G125MetaDeckBridgeState>());
    app.update();

    let populated_digest = {
        let state = app.world().resource::<G125MetaDeckBridgeState>();
        let summary = state.summary();
        assert_eq!(summary.search_match_count, 1);
        assert_eq!(summary.tutor_match_count, 1);
        assert_eq!(summary.protected_slot_count, 1);
        assert_eq!(summary.matched_pod_count, 1);
        assert!(summary.has_privacy_share_code);
        assert!(state.active_partition_queue.is_some());
        state.snapshot_digest
    };

    {
        let mut state = app.world_mut().resource_mut::<G125MetaDeckBridgeState>();
        state.last_export_error = Some("stale diagnostic".to_owned());
        state.reset_for_deck_switch();
        assert!(state.search_result.is_none());
        assert!(state.tutor_result.is_none());
        assert!(state.active_partition_queue.is_none());
        assert!(state.advisor_report.is_none());
        assert!(state.pod_seating.is_none());
        assert!(state.last_share_code.is_none());
        assert!(state.last_decoded_export.is_none());
        assert!(state.last_export_error.is_none());
        assert!(state.dirty);
        assert_ne!(state.snapshot_digest, populated_digest);

        state.search_catalog.clear();
        state.tutor_entries.clear();
        state.advisor_slots.clear();
        state.pod_candidates.clear();
        state.export_deck = None;
    }
    app.update();

    let state = app.world().resource::<G125MetaDeckBridgeState>();
    let summary = state.summary();
    assert_eq!(summary.search_match_count, 0);
    assert_eq!(summary.tutor_match_count, 0);
    assert_eq!(summary.protected_slot_count, 0);
    assert_eq!(summary.matched_pod_count, 0);
    assert!(!summary.has_privacy_share_code);
    assert!(state.last_export_error.is_none());
    assert!(!state.dirty);
}

#[test]
fn sanitize_ascii_diagnostic_clamps_length_and_scrubs_controls_and_non_ascii() {
    assert_eq!(sanitize_ascii_diagnostic("   \t\n  "), "");
    assert_eq!(
        sanitize_ascii_diagnostic("  err:\u{2014}bad\x07\x1bline\n "),
        "err:?bad??line"
    );

    let oversized = "x".repeat(MAX_EXPORT_ERROR_BYTES + 140);
    let clamped = sanitize_ascii_diagnostic(&oversized);
    assert_eq!(clamped.len(), MAX_EXPORT_ERROR_BYTES);
    assert!(is_printable_ascii(&clamped));
}

#[test]
fn empty_state_plugin_update_is_deterministic_and_pure_ascii() {
    let mut app_a = App::new();
    app_a.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));
    let mut app_b = App::new();
    app_b.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));

    app_a.update();
    app_b.update();

    let state_a = app_a.world().resource::<G125MetaDeckBridgeState>();
    let state_b = app_b.world().resource::<G125MetaDeckBridgeState>();
    assert_eq!(state_a.snapshot_digest, state_b.snapshot_digest);
    assert_eq!(state_a.summary(), state_b.summary());
    assert!(state_a.last_share_code.is_none());
    assert!(state_a.last_export_error.is_none());

    let json = serde_json::to_string(&state_a.summary()).expect("serialize summary");
    assert!(is_printable_ascii(&json));
}
