//! Comprehensive integration tests for `ef-arena-deckbuilder-ui`.

use ef_arena_deckbuilder_ui::{
    BadgeTone, CardLegalityBadge, CollectionSort, DeckPaneSection, DeckbuilderAction,
    DeckbuilderInput, DeckbuilderState, DiagnosticJumpTarget, FormatBanlistAnnotations, FormatId,
    LegalityFilter, LobbyAdminCommand, LobbyRole, Rule0Preset, Rule0Toggle, SavedDeckStore,
    run_arena_deckbuilder_ui_showcase, run_arena_deckbuilder_ui_showcase_json,
    sample_deckbuilder_catalog,
};
use ef_mtg_rules::Color;

fn make_admin_state(format: FormatId) -> DeckbuilderState {
    DeckbuilderState::new(
        sample_deckbuilder_catalog(),
        format,
        "pod-test",
        LobbyRole::Admin,
    )
}

fn make_player_state(format: FormatId) -> DeckbuilderState {
    DeckbuilderState::new(
        sample_deckbuilder_catalog(),
        format,
        "pod-test",
        LobbyRole::Player,
    )
}

fn fill_legal_sunday_commander(state: &mut DeckbuilderState) {
    state.apply(DeckbuilderInput::SetDeckName {
        name: "Sunday Control".to_owned(),
    });
    state.apply(DeckbuilderInput::SetCommander {
        card_name: "Sunday, Harmonious Choir".to_owned(),
    });
    for name in [
        "Sol Ring",
        "Dream Cancel",
        "Astral Decree",
        "Harmony Field",
        "Stellaron Colossus",
    ] {
        state.apply(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: name.to_owned(),
            quantity: 1,
        });
    }
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Plains".to_owned(),
        quantity: 47,
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Island".to_owned(),
        quantity: 47,
    });
}

#[test]
fn format_selector_supports_all_thirteen_slugs_and_defaults() {
    let expected = [
        "commander",
        "standard",
        "modern",
        "legacy",
        "vintage",
        "pauper",
        "pioneer",
        "oathbreaker",
        "brawl",
        "tiny-leaders",
        "pauper-commander",
        "hsr-planar-commander",
        "sandbox",
    ];
    assert_eq!(FormatId::ALL.len(), expected.len());
    for slug in expected {
        let parsed = FormatId::from_slug(slug).expect("valid format slug");
        assert_eq!(parsed.as_str(), slug);
    }

    let mut state = make_admin_state(FormatId::Commander);
    let actions = state.apply(DeckbuilderInput::SelectFormat {
        format: FormatId::TinyLeaders,
    });
    assert_eq!(
        actions,
        vec![DeckbuilderAction::FormatChanged {
            format: FormatId::TinyLeaders
        }]
    );
    assert_eq!(state.rule0_editor.overrides.min_deck_size, 50);
    assert_eq!(state.rule0_editor.overrides.max_mana_value, Some(3));
    assert_eq!(state.rule0_editor.overrides.starting_life, 25);
}

#[test]
fn collection_search_matches_name_and_oracle_text_case_insensitively() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::SetSearchText {
        text: "DREAMSCAPE".to_owned(),
    });
    let rows = state.collection_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Dream Cancel");

    state.apply(DeckbuilderInput::SetSearchText {
        text: "sol ring".to_owned(),
    });
    let rows = state.collection_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Sol Ring");
}

#[test]
fn collection_filters_by_color_pips_and_colorless() {
    let mut state = make_admin_state(FormatId::Sandbox);
    state.apply(DeckbuilderInput::ToggleColorlessPip);
    let colorless_rows = state.collection_rows();
    assert!(!colorless_rows.is_empty());
    assert!(
        colorless_rows
            .iter()
            .all(|r| r.color_identity.is_empty() && r.color_identity_label == "C")
    );

    state.apply(DeckbuilderInput::ToggleColorlessPip);
    state.apply(DeckbuilderInput::ToggleColorPip { color: Color::Red });
    let red_rows = state.collection_rows();
    assert!(red_rows.iter().any(|r| r.name == "Lightning Bolt"));
    assert!(red_rows.iter().any(|r| r.name == "Topaz, Debt Collector"));
    assert!(!red_rows.iter().any(|r| r.name == "Dream Cancel"));
}

#[test]
fn collection_filters_by_mana_value_range_and_type_line() {
    let mut state = make_admin_state(FormatId::Sandbox);
    state.apply(DeckbuilderInput::SetManaValueRange {
        min: Some(3),
        max: Some(4),
    });
    state.apply(DeckbuilderInput::SetTypeFilter {
        card_type: Some("instant".to_owned()),
    });
    let rows = state.collection_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Dream Cancel");
}

#[test]
fn collection_filters_by_legality_status_pills() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::SetLegalityFilter {
        filter: LegalityFilter::BannedOrIllegal,
    });
    let banned_names: Vec<String> = state
        .collection_rows()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert!(banned_names.contains(&"Black Lotus".to_owned()));
    assert!(banned_names.contains(&"Mana Crypt".to_owned()));

    state.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Mana Crypt".to_owned(),
    });
    state.apply(DeckbuilderInput::SetLegalityFilter {
        filter: LegalityFilter::Rule0Unbanned,
    });
    let rescued: Vec<String> = state
        .collection_rows()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(rescued, vec!["Mana Crypt".to_owned()]);

    state.apply(DeckbuilderInput::SetLegalityFilter {
        filter: LegalityFilter::LegalOnly,
    });
    let legal_names: Vec<String> = state
        .collection_rows()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert!(legal_names.contains(&"Mana Crypt".to_owned()));
    assert!(!legal_names.contains(&"Black Lotus".to_owned()));
}

#[test]
fn collection_commander_only_toggle_respects_rule0_overrides() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::SetCommanderOnlyFilter { enabled: true });
    let base_names: Vec<String> = state
        .collection_rows()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert!(base_names.contains(&"Sunday, Harmonious Choir".to_owned()));
    assert!(!base_names.contains(&"Aether Sculptor".to_owned()));
    assert!(!base_names.contains(&"Silvermane Recruit".to_owned()));

    state.apply(DeckbuilderInput::SetRule0Toggle {
        toggle: Rule0Toggle::AllowPlaneswalkerCommander,
        enabled: true,
    });
    state.apply(DeckbuilderInput::SetRule0Toggle {
        toggle: Rule0Toggle::AllowAnyCreatureCommander,
        enabled: true,
    });
    let expanded_names: Vec<String> = state
        .collection_rows()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert!(expanded_names.contains(&"Aether Sculptor".to_owned()));
    assert!(expanded_names.contains(&"Silvermane Recruit".to_owned()));
}

#[test]
fn collection_sorting_is_deterministic_across_all_sort_modes() {
    let mut state = make_admin_state(FormatId::Sandbox);

    state.apply(DeckbuilderInput::SetSortBy {
        sort_by: CollectionSort::ManaValue,
    });
    let mv_rows = state.collection_rows();
    for pair in mv_rows.windows(2) {
        assert!(
            (pair[0].mana_value, &pair[0].name) <= (pair[1].mana_value, &pair[1].name),
            "MV sort violated between {} and {}",
            pair[0].name,
            pair[1].name
        );
    }

    state.apply(DeckbuilderInput::SetSortBy {
        sort_by: CollectionSort::Name,
    });
    let name_rows = state.collection_rows();
    for pair in name_rows.windows(2) {
        assert!(pair[0].name <= pair[1].name);
    }

    state.apply(DeckbuilderInput::SetSortBy {
        sort_by: CollectionSort::Rarity,
    });
    let rarity_rows = state.collection_rows();
    assert_eq!(
        rarity_rows.first().map(|r| r.rarity),
        Some(ef_mtg_deckbuilder::Rarity::Common)
    );
    assert_eq!(
        rarity_rows.last().map(|r| r.rarity),
        Some(ef_mtg_deckbuilder::Rarity::Mythic)
    );

    state.apply(DeckbuilderInput::SetSortBy {
        sort_by: CollectionSort::Color,
    });
    let color_rows = state.collection_rows();
    for pair in color_rows.windows(2) {
        assert!(pair[0].color_identity.bits() <= pair[1].color_identity.bits());
    }
}

#[test]
fn active_deck_supports_commander_and_partner_slots_and_target_indicator() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::SetCommander {
        card_name: "Topaz, Debt Collector".to_owned(),
    });
    state.apply(DeckbuilderInput::SetPartnerCommander {
        card_name: "Numby, Star Trotter".to_owned(),
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
        quantity: 1,
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Plains".to_owned(),
        quantity: 97,
    });

    let view = state.active_deck_view();
    assert_eq!(
        view.commander.as_ref().map(|c| c.name.as_str()),
        Some("Topaz, Debt Collector")
    );
    assert_eq!(
        view.partner_commander.as_ref().map(|c| c.name.as_str()),
        Some("Numby, Star Trotter")
    );
    assert_eq!(view.count_indicator.current, 100);
    assert_eq!(view.count_indicator.label, "100/100");
    assert!(
        state.legality.is_legal,
        "issues: {:?}",
        state.legality.issues
    );
}

#[test]
fn incompatible_partner_pair_produces_diagnostic_error() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::SetCommander {
        card_name: "Sunday, Harmonious Choir".to_owned(),
    });
    state.apply(DeckbuilderInput::SetPartnerCommander {
        card_name: "Topaz, Debt Collector".to_owned(),
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Plains".to_owned(),
        quantity: 98,
    });
    assert!(!state.legality.is_legal);
    assert!(
        state
            .legality
            .issues
            .iter()
            .any(|i| i.message.contains("cannot be paired as partner"))
    );
}

#[test]
fn increment_decrement_move_and_remove_copy_controls() {
    let mut state = make_admin_state(FormatId::Standard);
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
        quantity: 2,
    });
    state.apply(DeckbuilderInput::IncrementCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
    });
    assert_eq!(state.mainboard[0].quantity, 3);

    state.apply(DeckbuilderInput::MoveCard {
        from: DeckPaneSection::Mainboard,
        to: DeckPaneSection::Sideboard,
        card_name: "Lightning Bolt".to_owned(),
    });
    assert_eq!(state.mainboard[0].quantity, 2);
    assert_eq!(state.sideboard[0].quantity, 1);

    state.apply(DeckbuilderInput::DecrementCard {
        section: DeckPaneSection::Sideboard,
        card_name: "Lightning Bolt".to_owned(),
    });
    assert!(state.sideboard.is_empty());

    state.apply(DeckbuilderInput::RemoveCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
    });
    assert!(state.mainboard.is_empty());
}

#[test]
fn analytics_computes_mana_curve_pips_types_and_fixed_point_avg_mv() {
    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);

    // Nonland cards:
    // Sunday (MV 4, W1 U1, Creature)
    // Sol Ring (MV 1, Artifact)
    // Dream Cancel (MV 3, U2, Instant)
    // Astral Decree (MV 4, W2, Sorcery)
    // Harmony Field (MV 3, W1 U1, Enchantment)
    // Stellaron Colossus (MV 8, Creature) -> bucket 7+
    // Sum = 23, Count = 6 -> 2300 / 6 = 383.33 -> rounded half-up = 383 ("3.83")
    let a = &state.analytics;
    assert_eq!(a.total_cards, 100);
    assert_eq!(a.nonland_cards, 6);
    assert_eq!(a.land_cards, 94);
    assert_eq!(a.mana_curve, [0, 1, 0, 2, 2, 0, 0, 1]);
    assert_eq!(a.color_pips.white, 4);
    assert_eq!(a.color_pips.blue, 4);
    assert_eq!(a.color_pips.red, 0);
    assert_eq!(a.type_counts.creature, 2);
    assert_eq!(a.type_counts.artifact, 1);
    assert_eq!(a.type_counts.instant, 1);
    assert_eq!(a.type_counts.sorcery, 1);
    assert_eq!(a.type_counts.enchantment, 1);
    assert_eq!(a.type_counts.land, 94);
    assert_eq!(a.avg_mv_x100, 383);
    assert_eq!(a.format_avg_mv(), "3.83");
}

#[test]
fn clickable_legality_diagnostic_jumps_to_offending_card() {
    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);
    state.apply(DeckbuilderInput::DecrementCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Plains".to_owned(),
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
        quantity: 1,
    });

    assert!(!state.legality.is_legal);
    assert_eq!(
        state.legality.badge_for("Lightning Bolt"),
        CardLegalityBadge::ColorIdentityViolation
    );
    assert_eq!(
        state.legality.badge_for("Lightning Bolt").tone(),
        BadgeTone::Red
    );

    let bolt_issue = state
        .legality
        .issues
        .iter()
        .find(|i| i.card_name.as_deref() == Some("Lightning Bolt"))
        .expect("off-color bolt diagnostic")
        .clone();
    let actions = state.apply(DeckbuilderInput::ClickDiagnosticIssue {
        issue_id: bolt_issue.id,
    });
    assert_eq!(
        actions,
        vec![DeckbuilderAction::JumpedToDiagnostic {
            issue_id: bolt_issue.id,
            card_name: Some("Lightning Bolt".to_owned()),
            target: DiagnosticJumpTarget::Card {
                card_name: "Lightning Bolt".to_owned(),
                section: Some(DeckPaneSection::Mainboard),
            },
        }]
    );
    assert_eq!(state.filter.search_text, "Lightning Bolt");
    assert_eq!(state.focused_card.as_deref(), Some("Lightning Bolt"));
}

#[test]
fn rule0_badges_distinguish_red_amber_and_teal_tones() {
    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);
    state.apply(DeckbuilderInput::Rule0AddHouseBanned {
        card_name: "Sol Ring".to_owned(),
    });
    state.apply(DeckbuilderInput::Rule0AddHouseRestricted {
        card_name: "Dream Cancel".to_owned(),
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Mana Crypt".to_owned(),
        quantity: 1,
    });
    state.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Mana Crypt".to_owned(),
    });

    assert_eq!(
        state.legality.badge_for("Sol Ring"),
        CardLegalityBadge::HouseBanned
    );
    assert_eq!(state.legality.badge_for("Sol Ring").tone(), BadgeTone::Red);
    assert_eq!(
        state.legality.badge_for("Dream Cancel"),
        CardLegalityBadge::Restricted
    );
    assert_eq!(
        state.legality.badge_for("Dream Cancel").tone(),
        BadgeTone::Amber
    );
    assert_eq!(
        state.legality.badge_for("Mana Crypt"),
        CardLegalityBadge::Rule0Allowed
    );
    assert_eq!(
        state.legality.badge_for("Mana Crypt").tone(),
        BadgeTone::Teal
    );
}

#[test]
fn mtga_import_export_round_trip_preserves_deck_and_handles_parse_errors() {
    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);
    let export_actions = state.apply(DeckbuilderInput::ExportMtgaText);
    let text = match &export_actions[0] {
        DeckbuilderAction::DeckExported { text } => text.clone(),
        other => panic!("unexpected action: {other:?}"),
    };
    assert!(text.contains("Commander\n1 Sunday, Harmonious Choir"));

    let mut fresh = make_admin_state(FormatId::Commander);
    let import_actions = fresh.apply(DeckbuilderInput::ImportMtgaText { text });
    assert!(import_actions.iter().any(|a| matches!(
        a,
        DeckbuilderAction::DeckImported {
            commander_count: 1,
            mainboard_count: 99,
            sideboard_count: 0,
            ..
        }
    )));
    assert_eq!(fresh.count_indicator().current, 100);
    assert!(fresh.legality.is_legal);

    // Malformed import leaves deck completely unchanged.
    let bad_actions = fresh.apply(DeckbuilderInput::ImportMtgaText {
        text: "Commander\n0 Plains\n".to_owned(),
    });
    assert!(matches!(
        &bad_actions[0],
        DeckbuilderAction::ImportFailed {
            line_number: Some(2),
            ..
        }
    ));
    assert_eq!(fresh.count_indicator().current, 100);
    assert!(fresh.last_error.is_some());
}

#[test]
fn saved_deck_store_crud_and_json_round_trip() {
    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);

    state.apply(DeckbuilderInput::SaveCurrentDeck);
    assert!(state.saved_decks.get("sunday-control").is_some());

    state.apply(DeckbuilderInput::DuplicateSavedDeck {
        deck_id: "sunday-control".to_owned(),
        new_name: "Sunday v2".to_owned(),
    });
    assert!(state.saved_decks.get("sunday-v2").is_some());

    state.apply(DeckbuilderInput::RenameSavedDeck {
        deck_id: "sunday-v2".to_owned(),
        new_name: "Sunday Tuned".to_owned(),
    });
    assert_eq!(
        state.saved_decks.get("sunday-v2").map(|d| d.name.as_str()),
        Some("Sunday Tuned")
    );

    let export_actions = state.apply(DeckbuilderInput::ExportSavedDecksJson);
    let (json, digest) = match &export_actions[0] {
        DeckbuilderAction::SavedDecksJsonExported { json, digest } => (json.clone(), *digest),
        other => panic!("unexpected export action: {other:?}"),
    };
    let parsed_store = SavedDeckStore::from_json(&json).expect("valid store JSON");
    assert_eq!(parsed_store.digest(), digest);
    assert_eq!(parsed_store.decks.len(), 2);

    // Load deck into a blank state after importing JSON.
    let mut other = make_admin_state(FormatId::Standard);
    other.apply(DeckbuilderInput::ImportSavedDecksJson { json });
    other.apply(DeckbuilderInput::LoadSavedDeck {
        deck_id: "sunday-control".to_owned(),
    });
    assert_eq!(other.format, FormatId::Commander);
    assert_eq!(other.count_indicator().current, 100);

    other.apply(DeckbuilderInput::DeleteSavedDeck {
        deck_id: "sunday-v2".to_owned(),
    });
    assert!(other.saved_decks.get("sunday-v2").is_none());
}

#[test]
fn non_admin_is_rejected_for_every_rule0_mutation_and_commit() {
    let mut state = make_player_state(FormatId::Commander);
    let before_digest = state.digest();

    let attempts = vec![
        DeckbuilderInput::SetRule0Toggle {
            toggle: Rule0Toggle::DisableBanlist,
            enabled: true,
        },
        DeckbuilderInput::Rule0AddUnbanned {
            card_name: "Mana Crypt".to_owned(),
        },
        DeckbuilderInput::Rule0AddHouseBanned {
            card_name: "Sol Ring".to_owned(),
        },
        DeckbuilderInput::Rule0AddHouseRestricted {
            card_name: "Dream Cancel".to_owned(),
        },
        DeckbuilderInput::Rule0SetCopyLimit { limit: Some(4) },
        DeckbuilderInput::Rule0SetDeckSize {
            min: 60,
            max: Some(60),
        },
        DeckbuilderInput::Rule0SetStartingLife { life: 20 },
        DeckbuilderInput::Rule0SetMaxManaValue { max_mv: Some(3) },
        DeckbuilderInput::ApplyRule0Preset {
            preset: Rule0Preset::NoBanlistChaos,
        },
        DeckbuilderInput::CommitRule0Override,
    ];

    for input in attempts {
        let actions = state.apply(input);
        assert!(
            matches!(
                actions.as_slice(),
                [DeckbuilderAction::RejectedNonAdmin { .. }]
            ),
            "expected RejectedNonAdmin, got {actions:?}"
        );
    }
    assert_eq!(state.digest(), before_digest);
}

#[test]
fn admin_rule0_toggles_and_color_identity_override_revalidate_live() {
    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);
    state.apply(DeckbuilderInput::DecrementCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Plains".to_owned(),
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
        quantity: 1,
    });
    assert!(!state.legality.is_legal);

    state.apply(DeckbuilderInput::SetRule0Toggle {
        toggle: Rule0Toggle::EnforceColorIdentity,
        enabled: false,
    });
    state.apply(DeckbuilderInput::SetRule0Toggle {
        toggle: Rule0Toggle::HybridCountsAsEitherColor,
        enabled: true,
    });
    state.apply(DeckbuilderInput::SetRule0Toggle {
        toggle: Rule0Toggle::FreeCommanderTax,
        enabled: true,
    });

    assert!(
        state.legality.is_legal,
        "issues: {:?}",
        state.legality.issues
    );
    assert!(state.rule0_editor.overrides.hybrid_counts_as_either_color());
    assert!(state.rule0_editor.overrides.free_commander_tax());
}

#[test]
fn admin_rule0_presets_configure_expected_formats_and_flags() {
    let mut state = make_admin_state(FormatId::Commander);

    state.apply(DeckbuilderInput::ApplyRule0Preset {
        preset: Rule0Preset::NoBanlistChaos,
    });
    assert!(state.rule0_editor.overrides.disable_banlist());
    assert!(state.rule0_editor.overrides.enforce_color_identity());

    state.apply(DeckbuilderInput::ApplyRule0Preset {
        preset: Rule0Preset::NoColorIdentityChaos,
    });
    assert!(!state.rule0_editor.overrides.disable_banlist());
    assert!(!state.rule0_editor.overrides.enforce_color_identity());

    state.apply(DeckbuilderInput::ApplyRule0Preset {
        preset: Rule0Preset::TinyLeaders,
    });
    assert_eq!(state.format, FormatId::TinyLeaders);
    assert_eq!(state.rule0_editor.overrides.min_deck_size, 50);
    assert_eq!(state.rule0_editor.overrides.max_mana_value, Some(3));

    state.apply(DeckbuilderInput::ApplyRule0Preset {
        preset: Rule0Preset::StandardCommander,
    });
    assert_eq!(state.format, FormatId::Commander);
    assert_eq!(state.rule0_editor.overrides.min_deck_size, 100);
    assert_eq!(state.rule0_editor.overrides.starting_life, 40);

    state.apply(DeckbuilderInput::Rule0SetStartingLife { life: 60 });
    state.apply(DeckbuilderInput::ApplyRule0Preset {
        preset: Rule0Preset::ResetToFormatDefault,
    });
    assert_eq!(state.rule0_editor.overrides.starting_life, 40);
}

#[test]
fn admin_rule0_numeric_limits_update_legality_and_commit_typed_command() {
    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);

    // Stellaron Colossus has MV 8 -> fails when max_mv set to 4.
    state.apply(DeckbuilderInput::Rule0SetMaxManaValue { max_mv: Some(4) });
    assert!(!state.legality.is_legal);
    assert!(
        state
            .legality
            .issues
            .iter()
            .any(|i| i.card_name.as_deref() == Some("Stellaron Colossus"))
    );

    state.apply(DeckbuilderInput::Rule0SetMaxManaValue { max_mv: None });
    state.apply(DeckbuilderInput::Rule0SetStartingLife { life: 50 });
    state.apply(DeckbuilderInput::Rule0SetCopyLimit { limit: Some(2) });
    state.apply(DeckbuilderInput::Rule0SetDeckSize {
        min: 60,
        max: Some(120),
    });
    assert!(state.legality.is_legal);

    let actions = state.apply(DeckbuilderInput::CommitRule0Override);
    let cmd = match &actions[0] {
        DeckbuilderAction::EmitLobbyCommand(cmd) => cmd.clone(),
        other => panic!("expected EmitLobbyCommand, got {other:?}"),
    };
    let json = serde_json::to_string(&cmd).expect("serialize command");
    let round_tripped: LobbyAdminCommand =
        serde_json::from_str(&json).expect("deserialize command");
    assert_eq!(cmd, round_tripped);
    assert!(!state.rule0_editor.has_uncommitted_changes);
    assert_eq!(state.rule0_editor.committed_revision, 1);
}

#[test]
fn custom_format_annotations_sync_and_restricted_copy_violations() {
    let mut state = make_admin_state(FormatId::Vintage);
    let mut custom = FormatBanlistAnnotations::new();
    custom.add_restricted("Lightning Bolt");
    state.apply(DeckbuilderInput::SyncFormatAnnotations {
        annotations: custom,
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
        quantity: 2,
    });
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Mountain".to_owned(),
        quantity: 58,
    });

    assert!(!state.legality.is_legal);
    assert_eq!(
        state.legality.badge_for("Lightning Bolt"),
        CardLegalityBadge::Restricted
    );
    assert!(
        state
            .legality
            .issues
            .iter()
            .any(|i| i.message.contains("restricted to 1 copy"))
    );
}

#[test]
fn house_ban_overrides_explicit_unban_and_remove_restores_status() {
    let mut state = make_admin_state(FormatId::Commander);
    state.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Mana Crypt".to_owned(),
    });
    assert!(state.rule0_editor.overrides.is_unbanned("Mana Crypt"));

    state.apply(DeckbuilderInput::Rule0AddHouseBanned {
        card_name: "Mana Crypt".to_owned(),
    });
    assert!(!state.rule0_editor.overrides.is_unbanned("Mana Crypt"));
    assert!(state.rule0_editor.overrides.is_house_banned("Mana Crypt"));

    state.apply(DeckbuilderInput::Rule0RemoveHouseBanned {
        card_name: "Mana Crypt".to_owned(),
    });
    assert!(!state.rule0_editor.overrides.is_house_banned("Mana Crypt"));
}

#[test]
fn deterministic_digest_replay_and_showcase_pass() {
    let report_a = run_arena_deckbuilder_ui_showcase();
    let report_b = run_arena_deckbuilder_ui_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_checks_passed);
    assert_eq!(report_a.deck_count_label, "100/100");
    assert!(report_a.diagnostic_jump.is_passed());
    assert!(report_a.non_admin_rejection.is_passed());
    assert!(report_a.rule0_unban_teal.is_passed());
    assert!(report_a.lobby_command_emission.is_passed());
    assert!(report_a.mtga_round_trip.is_passed());
    assert!(report_a.saved_store_digest.is_passed());

    let json = run_arena_deckbuilder_ui_showcase_json().expect("showcase JSON");
    assert!(json.contains("\"all_checks_passed\": true"));
}

#[test]
fn catalog_views_labels_and_showcase_json_are_ascii_only() {
    let catalog = sample_deckbuilder_catalog();
    for card in catalog.cards() {
        for field in [
            card.id.as_str(),
            card.name.as_str(),
            card.set_code.as_str(),
            card.type_line.as_str(),
            card.oracle_text.as_str(),
        ] {
            assert!(
                field.is_ascii(),
                "catalog card `{}` contains non-ASCII text: {field}",
                card.name
            );
        }
    }

    for format in FormatId::ALL {
        assert!(format.as_str().is_ascii());
    }

    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);
    state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Mana Crypt".to_owned(),
        quantity: 1,
    });
    for row in state.collection_rows() {
        assert!(row.name.is_ascii());
        assert!(row.type_line.is_ascii());
        assert!(row.color_identity_label.is_ascii());
    }

    let view = state.active_deck_view();
    assert!(view.count_indicator.label.is_ascii());
    for issue in &state.legality.issues {
        assert!(issue.message.is_ascii());
        if let Some(card_name) = &issue.card_name {
            assert!(card_name.is_ascii());
        }
    }

    let avg_mv = state.analytics.format_avg_mv();
    assert!(avg_mv.is_ascii());

    let reject_actions =
        make_player_state(FormatId::Commander).apply(DeckbuilderInput::SetRule0Toggle {
            toggle: Rule0Toggle::DisableBanlist,
            enabled: true,
        });
    for action in reject_actions {
        if let DeckbuilderAction::RejectedNonAdmin {
            attempted_action,
            message,
        } = action
        {
            assert!(attempted_action.is_ascii());
            assert!(message.is_ascii());
        }
    }

    let json = run_arena_deckbuilder_ui_showcase_json().expect("showcase JSON");
    assert!(json.is_ascii(), "showcase JSON must be ASCII-only");
}

#[test]
fn showcase_and_deck_state_snapshots_are_byte_identical_and_deterministic() {
    let json_a = run_arena_deckbuilder_ui_showcase_json().expect("showcase JSON a");
    let json_b = run_arena_deckbuilder_ui_showcase_json().expect("showcase JSON b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());

    let report_a = run_arena_deckbuilder_ui_showcase();
    let report_rt: ef_arena_deckbuilder_ui::DeckbuilderShowcaseReport =
        serde_json::from_str(&json_a).expect("deserialize showcase report");
    assert_eq!(report_rt, report_a);
    let json_c = serde_json::to_string_pretty(&report_rt).expect("re-serialize showcase report");
    assert_eq!(json_c, json_a);

    let mut state = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut state);
    let digest_before = state.digest();
    let state_json_1 = serde_json::to_string_pretty(&state).expect("serialize state");
    assert!(state_json_1.is_ascii());
    let restored: DeckbuilderState =
        serde_json::from_str(&state_json_1).expect("deserialize state");
    let state_json_2 = serde_json::to_string_pretty(&restored).expect("re-serialize state");
    assert_eq!(state_json_1, state_json_2);
    assert_eq!(restored.digest(), digest_before);
}

#[test]
fn structural_legality_diagnostics_use_accurate_error_badges() {
    use ef_arena_deckbuilder_ui::DiagnosticSeverity;

    let empty = make_admin_state(FormatId::Commander);
    assert!(!empty.legality.is_legal);
    assert_eq!(empty.legality.error_count, 2);

    let missing_cmdr = empty
        .legality
        .issues
        .iter()
        .find(|i| i.message.contains("requires a designated commander"))
        .expect("missing commander diagnostic");
    assert_eq!(missing_cmdr.severity, DiagnosticSeverity::Error);
    assert_eq!(missing_cmdr.badge, CardLegalityBadge::MissingCommander);
    assert_eq!(missing_cmdr.badge.label(), "MISSING CMDR");
    assert_eq!(missing_cmdr.badge.tone(), BadgeTone::Red);
    assert!(missing_cmdr.badge.is_illegal());

    let deck_too_small = empty
        .legality
        .issues
        .iter()
        .find(|i| i.message.contains("requires at least 100"))
        .expect("deck size too small diagnostic");
    assert_eq!(deck_too_small.severity, DiagnosticSeverity::Error);
    assert_eq!(deck_too_small.badge, CardLegalityBadge::DeckSizeViolation);
    assert_eq!(deck_too_small.badge.label(), "DECK SIZE");
    assert_eq!(deck_too_small.badge.tone(), BadgeTone::Red);
    assert!(deck_too_small.badge.is_illegal());

    // Oversized deck also emits DECK SIZE error badge (not RESTRICTED).
    let mut oversized = make_admin_state(FormatId::Commander);
    fill_legal_sunday_commander(&mut oversized);
    oversized.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Plains".to_owned(),
        quantity: 2,
    });
    let deck_too_large = oversized
        .legality
        .issues
        .iter()
        .find(|i| i.message.contains("allows at most 100"))
        .expect("deck size too large diagnostic");
    assert_eq!(deck_too_large.severity, DiagnosticSeverity::Error);
    assert_eq!(deck_too_large.badge, CardLegalityBadge::DeckSizeViolation);
    assert!(deck_too_large.badge.is_illegal());

    // Ineligible commander and incompatible partners emit INVALID CMDR (not BANNED / LEGAL).
    let mut ineligible = make_admin_state(FormatId::Commander);
    ineligible.apply(DeckbuilderInput::SetCommander {
        card_name: "Sol Ring".to_owned(),
    });
    let ineligible_issue = ineligible
        .legality
        .issues
        .iter()
        .find(|i| i.message.contains("not eligible to be a commander"))
        .expect("ineligible commander diagnostic");
    assert_eq!(ineligible_issue.severity, DiagnosticSeverity::Error);
    assert_eq!(ineligible_issue.badge, CardLegalityBadge::InvalidCommander);
    assert_eq!(ineligible_issue.badge.label(), "INVALID CMDR");
    assert_eq!(ineligible_issue.badge.tone(), BadgeTone::Red);
    assert!(ineligible_issue.badge.is_illegal());

    let mut bad_partners = make_admin_state(FormatId::Commander);
    bad_partners.apply(DeckbuilderInput::SetCommander {
        card_name: "Sunday, Harmonious Choir".to_owned(),
    });
    bad_partners.apply(DeckbuilderInput::SetPartnerCommander {
        card_name: "Topaz, Debt Collector".to_owned(),
    });
    let partner_issue = bad_partners
        .legality
        .issues
        .iter()
        .find(|i| i.message.contains("cannot be paired as partner"))
        .expect("incompatible partners diagnostic");
    assert_eq!(partner_issue.severity, DiagnosticSeverity::Error);
    assert_eq!(partner_issue.badge, CardLegalityBadge::InvalidCommander);
    assert!(partner_issue.badge.is_illegal());
}
