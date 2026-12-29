//! End-to-end headless Bevy `0.20.1` integration tests for `G125MetaDeckBridgePlugin`.

use std::collections::BTreeMap;

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, G115UnifiedGuiState, G125MetaDeckBridgePlugin, G125MetaDeckBridgeState,
    build_headless_arena_app,
};
use ef_card_search_filter::ColorSet;
use ef_card_search_filter::commander_lapidary_facets::{
    FacetGemCutTier, FacetIntaglioTier, FacetLegalityStatus, FacetedCommanderCard,
    Rule0LegalityFilter, StarterProtectionFilter,
};
use ef_commander_matchmaker::rule0_pod_matcher::{
    PodDecklistPolicy, Rule0PodCandidate, compute_banlist_hash,
};
use ef_deck_share_diff_ux::privacy_and_lapidary_export::{
    DeckSharePrivacyMode, PRIVACY_SHARE_PREFIX,
};
use ef_deck_share_diff_ux::{ColorPips, DeckCard, DeckFormat, DeckSection, DeckSnapshot};
use ef_deck_upgrade_advisor::lapidary_and_ante_advisor::{
    CardSlotAsset, ColorPipDemand, GemCutTier, IntaglioVariant, ProtectionClass,
    RISK_FLAG_ANTE_ENABLED,
};
use ef_library_scry_tutor_ux::commander_library_fow_and_tutor::{
    CI_B, CI_U, CI_W, CommanderTutorEntry, LibraryPartitionQueue, LibraryQueueKind, PartitionZone,
    TutorGemMeta,
};
use ef_library_scry_tutor_ux::{CardType, LibraryCard};
use ef_sideboard_bo3_ux::tournament_clock_and_wishboard::{
    CommanderWishboard, SlowPlayEscalation, WishboardMode, execute_wish_swap,
};
use ef_sideboard_bo3_ux::{CardMeta, CardType as SideboardCardType, SeatId};

fn populate_meta_deck_state(state: &mut G125MetaDeckBridgeState) {
    let wu = ColorSet::WHITE.union(ColorSet::BLUE);
    state.search_catalog = vec![
        FacetedCommanderCard {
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
        },
        FacetedCommanderCard {
            card_id: "c2".to_owned(),
            name: "Cinder Drake".to_owned(),
            mana_value: 4,
            color_identity: ColorSet::RED,
            has_gem_socket: false,
            cut_tier: FacetGemCutTier::Unslotted,
            intaglio_tier: FacetIntaglioTier::None,
            legality: FacetLegalityStatus::Legal,
            is_soulbound_starter: false,
            is_commander_eligible: false,
            mechanic_tags: vec!["flying".to_owned()],
        },
    ];
    state.search_query.commander_ci_limit = Some(wu);
    state.search_query.gem_filter.require_gem_socket = true;
    state.search_query.legality_filter = Rule0LegalityFilter::LegalOrRule0;
    state.search_query.starter_filter = StarterProtectionFilter::Any;

    state.tutor_entries = vec![
        CommanderTutorEntry {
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
        },
        CommanderTutorEntry {
            card: LibraryCard {
                card_id: "t2".to_owned(),
                name: "Obsidian Hex".to_owned(),
                mana_value: 3,
                mana_cost: "{2}{B}".to_owned(),
                supertypes: Vec::new(),
                types: vec![CardType::Sorcery],
                subtypes: Vec::new(),
                colors: Vec::new(),
                type_line: "Sorcery".to_owned(),
                oracle_text: "Target opponent discards.".to_owned(),
                power_toughness: None,
            },
            color_identity_mask: CI_B,
            gem_meta: TutorGemMeta {
                socketed: false,
                cut_tier_rank: 0,
                has_intaglio: false,
            },
        },
    ];
    state.tutor_chips.color_identity_subset_mask = Some(CI_W | CI_U);
    state.tutor_chips.gem_socketed_only = true;

    let mut queue =
        LibraryPartitionQueue::new(LibraryQueueKind::Surveil, &[("t1", "Azure Lens")], None);
    queue
        .set_zone("t1", PartitionZone::Graveyard)
        .expect("surveil graveyard zone valid");
    state.active_partition_queue = Some(queue);

    state.advisor_slots = vec![
        CardSlotAsset {
            slot_id: "s1".to_owned(),
            card_name: "Command Beacon".to_owned(),
            is_commander: true,
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            protection: ProtectionClass::StarterBackup,
            value_shards: 500,
        },
        CardSlotAsset {
            slot_id: "s2".to_owned(),
            card_name: "Foraged Gem".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Rough,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::TradableCardCopy,
            value_shards: 200,
        },
    ];
    state.mana_demands = vec![
        ColorPipDemand {
            color: 'W',
            pip_count: 20,
            source_count: 14,
        },
        ColorPipDemand {
            color: 'U',
            pip_count: 20,
            source_count: 16,
        },
    ];
    state.owned_gem_shards = 1_000;
    state.extraction_heat_bps = 4_000;
    state.advisor_risk_flags = RISK_FLAG_ANTE_ENABLED;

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

    state.export_deck = Some(DeckSnapshot {
        name: "Core Guard".to_owned(),
        format: DeckFormat::Commander,
        declared_bracket: Some(3),
        commander_color_identity: CI_W | CI_U,
        cards: vec![
            DeckCard {
                section: DeckSection::Commander,
                name: "Starlight Sentinel".to_owned(),
                quantity: 1,
                mana_value: 3,
                pips: ColorPips::default(),
                flags: 0,
            },
            DeckCard {
                section: DeckSection::Main,
                name: "Azure Lens".to_owned(),
                quantity: 1,
                mana_value: 2,
                pips: ColorPips::default(),
                flags: 0,
            },
        ],
    });
    state.export_privacy_mode = DeckSharePrivacyMode::HostValidationOnly;
    state.dirty = true;
}

#[test]
fn headless_arena_app_mounts_g125_meta_deck_bridge_and_syncs_chapter() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    assert!(app.is_plugin_added::<G125MetaDeckBridgePlugin>());

    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .current_chapter = 5;
    app.update();

    let state = app.world().resource::<G125MetaDeckBridgeState>();
    assert_eq!(state.observed_chapter, 5);
    assert!(state.tick_count >= 1);
    assert_ne!(state.snapshot_digest, 0);
}

#[test]
fn search_tutor_advisor_matchmaker_and_privacy_share_work_end_to_end() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));
    populate_meta_deck_state(&mut app.world_mut().resource_mut::<G125MetaDeckBridgeState>());
    app.update();

    let state = app.world().resource::<G125MetaDeckBridgeState>();
    let search = state
        .search_result
        .as_ref()
        .expect("search result computed");
    assert_eq!(search.total_matches, 1);
    assert_eq!(search.matches[0].card_id, "c1");

    let tutor = state.tutor_result.as_ref().expect("tutor result computed");
    assert_eq!(tutor.matched_card_ids, vec!["t1".to_owned()]);

    let queue = state
        .active_partition_queue
        .as_ref()
        .expect("partition queue present");
    assert!(queue.conserves_multiset());
    let committed = queue.commit().expect("surveil commit succeeds");
    assert_eq!(committed.graveyard_ids, vec!["t1".to_owned()]);

    let advisor = state
        .advisor_report
        .as_ref()
        .expect("advisor report present");
    assert_eq!(advisor.ante_risk.protected_count, 1);
    assert!(advisor.ante_risk.entries[0].retained_on_loss);

    let seating = state.pod_seating.as_ref().expect("pod seating present");
    assert_eq!(seating.pods.len(), 1);
    assert!(seating.unmatched_player_ids.is_empty());

    let code = state
        .last_share_code
        .as_ref()
        .expect("privacy share code emitted");
    assert!(code.starts_with(PRIVACY_SHARE_PREFIX));
    let decoded = state
        .last_decoded_export
        .as_ref()
        .expect("decoded privacy export present");
    assert!(decoded.satisfies_privacy_contract());
    assert!(decoded.snapshot.cards.is_empty());
}

#[test]
fn wishboard_swap_bo3_clock_slow_play_and_fnv1a_digest_are_deterministic() {
    let mut app_a = App::new();
    app_a.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));
    let mut app_b = App::new();
    app_b.add_plugins((MinimalPlugins, G125MetaDeckBridgePlugin));

    populate_meta_deck_state(&mut app_a.world_mut().resource_mut::<G125MetaDeckBridgeState>());
    populate_meta_deck_state(&mut app_b.world_mut().resource_mut::<G125MetaDeckBridgeState>());
    app_a.update();
    app_b.update();

    let digest_a = app_a
        .world()
        .resource::<G125MetaDeckBridgeState>()
        .snapshot_digest;
    let digest_b = app_b
        .world()
        .resource::<G125MetaDeckBridgeState>()
        .snapshot_digest;
    assert_eq!(digest_a, digest_b);

    let mut state = app_a.world_mut().resource_mut::<G125MetaDeckBridgeState>();
    let _ = state.bo3_clock.tick(1_500);
    assert_eq!(
        state.slow_play_tracker.record_idle(SeatId::SeatA, 30_000),
        SlowPlayEscalation::Warning
    );

    let mut main_99 = BTreeMap::from([("Azure Lens".to_owned(), 1u32)]);
    let mut wishboard = CommanderWishboard {
        mode: WishboardMode::Rule0TenCardWishboard,
        commander_color_identity_mask: CI_W | CI_U,
        cards: BTreeMap::from([("Silver Ward".to_owned(), 1u32)]),
        companion: None,
    };
    let catalog = BTreeMap::from([
        (
            "Azure Lens".to_owned(),
            CardMeta {
                name: "Azure Lens".to_owned(),
                mana_cost: "{1}{U}".to_owned(),
                mana_value: 2,
                supertypes: Vec::new(),
                card_types: vec![SideboardCardType::Artifact],
                subtypes: Vec::new(),
                allow_any_number: false,
                has_activated_ability: false,
            },
        ),
        (
            "Silver Ward".to_owned(),
            CardMeta {
                name: "Silver Ward".to_owned(),
                mana_cost: "{1}{W}".to_owned(),
                mana_value: 2,
                supertypes: Vec::new(),
                card_types: vec![SideboardCardType::Enchantment],
                subtypes: Vec::new(),
                allow_any_number: false,
                has_activated_ability: false,
            },
        ),
    ]);
    let swap = execute_wish_swap(
        &mut main_99,
        &mut wishboard,
        "Azure Lens",
        "Silver Ward",
        &catalog,
        CI_W,
        1,
    )
    .expect("wishboard swap valid");
    assert_eq!(swap.total_cards_conserved, 2);

    state.wishboard = wishboard;
    let summary = state.summary();
    assert_eq!(summary.search_match_count, 1);
    assert_eq!(summary.tutor_match_count, 1);
    assert_eq!(summary.protected_slot_count, 1);
    assert_eq!(summary.matched_pod_count, 1);
    assert!(summary.has_privacy_share_code);
    assert_eq!(summary.wishboard_card_count, 1);
}
