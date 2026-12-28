//! Integration QA tests for MTG Arena deckbuilder filtering, mana-curve
//! histogram conservation, banlist checks, and Rule-0 lobby override legality.

use ef_arena_deckbuilder_ui::{
    BadgeTone, BanlistResolutionKind, CollectionSort, DEFAULT_OPENING_HAND_SIZE, DeckPaneSection,
    DeckbuilderAction, DeckbuilderInput, DeckbuilderState, FormatBanlistAnnotations, FormatId,
    LEGALITY_EXPLAINER_BPS_FULL, LobbyAdminCommand, LobbyRole, build_mana_curve_and_odds,
    explain_wubrg_violation, hypergeometric_exact_bps, resolve_banlist_badge,
    sample_deckbuilder_catalog,
};
use ef_mtg_rules::Color;

fn make_state(format: FormatId, role: LobbyRole) -> DeckbuilderState {
    DeckbuilderState::new(sample_deckbuilder_catalog(), format, "g140-pod", role)
}

fn fill_legal_sunday_commander(state: &mut DeckbuilderState) {
    state.apply(DeckbuilderInput::SetDeckName {
        name: "G140 Sunday Control".to_owned(),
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
fn color_mana_type_and_reset_filtering() {
    let mut state = make_state(FormatId::Sandbox, LobbyRole::Admin);
    let baseline_count = state.collection_rows().len();
    assert!(baseline_count >= 6);

    // Colorless filter returns only colorless cards (e.g., Sol Ring / Stellaron Colossus).
    state.apply(DeckbuilderInput::ToggleColorlessPip);
    let colorless_rows = state.collection_rows();
    assert!(!colorless_rows.is_empty());
    assert!(colorless_rows.len() < baseline_count);
    assert!(colorless_rows.iter().any(|r| r.name == "Sol Ring"));

    // Reset restores full baseline.
    state.apply(DeckbuilderInput::ResetFilters);
    assert_eq!(state.collection_rows().len(), baseline_count);

    // Color pip filter (Blue) + mana value range (1..=4).
    state.apply(DeckbuilderInput::ToggleColorPip { color: Color::Blue });
    state.apply(DeckbuilderInput::SetManaValueRange {
        min: Some(1),
        max: Some(4),
    });
    let blue_mid = state.collection_rows();
    assert!(!blue_mid.is_empty());
    assert!(
        blue_mid
            .iter()
            .all(|r| r.mana_value >= 1 && r.mana_value <= 4)
    );

    // Type filter ("Instant") narrows further and deterministic sort keeps stable order.
    state.apply(DeckbuilderInput::SetTypeFilter {
        card_type: Some("Instant".to_owned()),
    });
    state.apply(DeckbuilderInput::SetSortBy {
        sort_by: CollectionSort::Name,
    });
    let blue_instants = state.collection_rows();
    assert!(blue_instants.iter().any(|r| r.name == "Dream Cancel"));
    for pair in blue_instants.windows(2) {
        assert!(pair[0].name <= pair[1].name);
    }

    // Commander-only filter after reset returns eligible commanders.
    state.apply(DeckbuilderInput::ResetFilters);
    state.apply(DeckbuilderInput::SetCommanderOnlyFilter { enabled: true });
    let cmd_rows = state.collection_rows();
    assert!(!cmd_rows.is_empty());
    assert!(
        cmd_rows
            .iter()
            .any(|r| r.name == "Sunday, Harmonious Choir")
    );

    // Free-text search matches oracle text case-insensitively.
    state.apply(DeckbuilderInput::ResetFilters);
    state.apply(DeckbuilderInput::SetSearchText {
        text: "sol ring".to_owned(),
    });
    let searched = state.collection_rows();
    assert_eq!(searched.len(), 1);
    assert_eq!(searched[0].name, "Sol Ring");
}

#[test]
fn mana_curve_histogram_conservation_and_odds_bounds() {
    let mut state = make_state(FormatId::Commander, LobbyRole::Admin);
    fill_legal_sunday_commander(&mut state);
    assert!(state.legality.is_legal);

    let analytics = &state.analytics;
    let curve_sum: u32 = analytics.mana_curve.iter().copied().sum();
    assert_eq!(curve_sum, analytics.nonland_cards);
    assert_eq!(
        analytics.nonland_cards + analytics.land_cards,
        analytics.total_cards
    );
    assert_eq!(analytics.total_cards, 100);
    assert_eq!(analytics.land_cards, 94);

    // Pure-integer mana-curve and hypergeometric odds builder check.
    let nonlands = [0_u8, 1, 2, 2, 3, 4, 5, 6, 7, 9];
    let land_count = 37_u32;
    let (curve, odds) = build_mana_curve_and_odds(&nonlands, land_count, DEFAULT_OPENING_HAND_SIZE);
    let bucket_sum: u32 = curve.buckets.iter().copied().sum();
    assert_eq!(bucket_sum, curve.nonland_total);
    assert_eq!(curve.nonland_total, nonlands.len() as u32);
    assert_eq!(curve.land_total, land_count);
    assert_eq!(curve.total_cards, curve.nonland_total + curve.land_total);

    let sum_bps: u32 = (0..=DEFAULT_OPENING_HAND_SIZE)
        .map(|k| {
            u32::from(hypergeometric_exact_bps(
                curve.total_cards,
                land_count,
                7,
                k,
            ))
        })
        .sum();
    assert!(sum_bps <= u32::from(LEGALITY_EXPLAINER_BPS_FULL));
    assert!(odds.at_least_two_lands_bps <= LEGALITY_EXPLAINER_BPS_FULL);
    assert!(odds.at_least_two_lands_bps >= odds.at_least_three_lands_bps);
    assert!(odds.exact_zero_lands_bps <= LEGALITY_EXPLAINER_BPS_FULL);
}

#[test]
fn banlist_and_rule0_lobby_override_legality() {
    let mut admin = make_state(FormatId::Commander, LobbyRole::Admin);
    fill_legal_sunday_commander(&mut admin);
    assert!(admin.legality.is_legal);

    // Standard ban makes deck illegal and yields StandardBanned (Red) badge.
    let mut ann = FormatBanlistAnnotations::new();
    ann.add_banned("Sol Ring");
    admin.apply(DeckbuilderInput::SyncFormatAnnotations { annotations: ann });
    assert!(!admin.legality.is_legal);
    let banned_badge = resolve_banlist_badge("Sol Ring", true, false, false);
    assert_eq!(banned_badge.kind, BanlistResolutionKind::StandardBanned);
    assert_eq!(banned_badge.tone, BadgeTone::Red);

    // Admin Rule-0 unban restores legality and yields LobbyAdminUnbanned (Teal) badge.
    admin.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Sol Ring".to_owned(),
    });
    assert!(admin.legality.is_legal);
    let unban_badge = resolve_banlist_badge("Sol Ring", true, true, false);
    assert_eq!(unban_badge.kind, BanlistResolutionKind::LobbyAdminUnbanned);
    assert_eq!(unban_badge.tone, BadgeTone::Teal);

    // Admin Rule-0 house ban blocks deck and yields LobbyAdminExtraBanned (Amber) badge.
    admin.apply(DeckbuilderInput::Rule0AddHouseBanned {
        card_name: "Dream Cancel".to_owned(),
    });
    assert!(!admin.legality.is_legal);
    let house_ban_badge = resolve_banlist_badge("Dream Cancel", false, true, true);
    assert_eq!(
        house_ban_badge.kind,
        BanlistResolutionKind::LobbyAdminExtraBanned
    );
    assert_eq!(house_ban_badge.tone, BadgeTone::Amber);

    // Remove house ban and verify typed LobbyAdminCommand commit + JSON round-trip.
    admin.apply(DeckbuilderInput::Rule0RemoveHouseBanned {
        card_name: "Dream Cancel".to_owned(),
    });
    assert!(admin.legality.is_legal);
    let actions = admin.apply(DeckbuilderInput::CommitRule0Override);
    let cmd = match &actions[0] {
        DeckbuilderAction::EmitLobbyCommand(cmd) => cmd.clone(),
        other => panic!("expected EmitLobbyCommand, got {other:?}"),
    };
    let json = serde_json::to_string(&cmd).expect("serialize LobbyAdminCommand");
    let decoded: LobbyAdminCommand =
        serde_json::from_str(&json).expect("deserialize LobbyAdminCommand");
    assert_eq!(cmd, decoded);
    assert!(!admin.rule0_editor.has_uncommitted_changes);

    // Non-admin player cannot mutate Rule-0 house bans.
    let mut player = make_state(FormatId::Commander, LobbyRole::Player);
    fill_legal_sunday_commander(&mut player);
    assert!(player.legality.is_legal);
    player.apply(DeckbuilderInput::Rule0AddHouseBanned {
        card_name: "Sol Ring".to_owned(),
    });
    assert!(player.legality.is_legal);
    assert!(!player.rule0_editor.has_uncommitted_changes);

    // WUBRG violation explainer flags off-identity pips accurately.
    let violation = explain_wubrg_violation("OffColorCard", 0b00011, 0b01001)
        .expect("R (0b01000) is outside W/U (0b00011)");
    assert_eq!(violation.offending_pips, vec!['R']);
    assert_eq!(violation.tone, BadgeTone::Red);
}
