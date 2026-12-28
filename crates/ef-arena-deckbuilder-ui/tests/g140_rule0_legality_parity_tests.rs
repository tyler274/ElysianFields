#![forbid(unsafe_code)]

use ef_arena_deckbuilder_ui::{
    BanlistResolutionKind, CardLegalityBadge, DeckPaneSection, DeckbuilderInput, DeckbuilderState,
    FormatBanlistAnnotations, FormatId, LobbyRole, Rule0Toggle, resolve_banlist_badge,
    sample_deckbuilder_catalog,
};

fn collection_badge_for(state: &DeckbuilderState, name: &str) -> CardLegalityBadge {
    state
        .collection_rows()
        .into_iter()
        .find(|row| row.name == name)
        .expect("card in sample catalog")
        .badge
}

fn deck_badge_for(state: &DeckbuilderState, name: &str) -> CardLegalityBadge {
    let key = name.trim().to_ascii_lowercase();
    *state
        .legality
        .card_badges
        .get(&key)
        .expect("card in deck legality map")
}

#[test]
fn rule0_unban_does_not_mask_color_identity_or_mv_cap_in_collection_view() {
    let mut state = DeckbuilderState::new(
        sample_deckbuilder_catalog(),
        FormatId::Commander,
        "pod-parity",
        LobbyRole::Admin,
    );
    state.apply(DeckbuilderInput::SetCommander {
        card_name: "Sunday, Harmonious Choir".to_owned(),
    });
    for name in ["Mana Crypt", "Lightning Bolt", "Stellaron Colossus"] {
        state.apply(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: name.to_owned(),
            quantity: 1,
        });
    }

    // Mark Lightning Bolt (Red, off-color for WU Sunday) as also standard-banned.
    let mut annotations = FormatBanlistAnnotations::default_for(FormatId::Commander);
    annotations.add_banned("Lightning Bolt");
    state.apply(DeckbuilderInput::SyncFormatAnnotations { annotations });

    // Unbanning on-color Mana Crypt -> Rule0Allowed in both views.
    state.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Mana Crypt".to_owned(),
    });
    assert_eq!(
        collection_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::Rule0Allowed
    );
    assert_eq!(
        deck_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::Rule0Allowed
    );

    // Unbanning off-color Lightning Bolt MUST still report ColorIdentityViolation
    // in both collection_rows() and deck legality (no silent masking as Rule0Allowed).
    state.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Lightning Bolt".to_owned(),
    });
    assert_eq!(
        collection_badge_for(&state, "Lightning Bolt"),
        CardLegalityBadge::ColorIdentityViolation
    );
    assert_eq!(
        deck_badge_for(&state, "Lightning Bolt"),
        CardLegalityBadge::ColorIdentityViolation
    );

    // Disabling color-identity enforcement flips Lightning Bolt to Rule0Allowed in both views.
    state.apply(DeckbuilderInput::SetRule0Toggle {
        toggle: Rule0Toggle::EnforceColorIdentity,
        enabled: false,
    });
    assert_eq!(
        collection_badge_for(&state, "Lightning Bolt"),
        CardLegalityBadge::Rule0Allowed
    );
    assert_eq!(
        deck_badge_for(&state, "Lightning Bolt"),
        CardLegalityBadge::Rule0Allowed
    );

    // House-banning overrides prior unban atomically in both views.
    state.apply(DeckbuilderInput::Rule0AddHouseBanned {
        card_name: "Mana Crypt".to_owned(),
    });
    assert!(!state.rule0_editor.overrides.is_unbanned("Mana Crypt"));
    assert_eq!(
        collection_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::HouseBanned
    );
    assert_eq!(
        deck_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::HouseBanned
    );

    // Switching to TinyLeaders resets Rule-0 overrides cleanly and enforces MV <= 3
    // in BOTH collection_rows() and deck legality.
    state.apply(DeckbuilderInput::SelectFormat {
        format: FormatId::TinyLeaders,
    });
    assert!(state.rule0_editor.overrides.house_banned_cards.is_empty());
    assert!(state.rule0_editor.overrides.unbanned_cards.is_empty());
    assert_eq!(state.rule0_editor.overrides.max_mana_value, Some(3));
    assert_eq!(
        collection_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::Banned
    );
    assert_eq!(
        deck_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::Banned
    );
    assert_eq!(
        collection_badge_for(&state, "Stellaron Colossus"),
        CardLegalityBadge::Banned
    );
    assert_eq!(
        deck_badge_for(&state, "Stellaron Colossus"),
        CardLegalityBadge::Banned
    );

    // Raising the MV cap clears the MV ban immediately with zero stale errors.
    state.apply(DeckbuilderInput::Rule0SetMaxManaValue { max_mv: None });
    assert_eq!(
        collection_badge_for(&state, "Stellaron Colossus"),
        CardLegalityBadge::Legal
    );
    assert_eq!(
        deck_badge_for(&state, "Stellaron Colossus"),
        CardLegalityBadge::Legal
    );

    // Switching to Sandbox clears banlist, CI, and MV restrictions immediately.
    state.apply(DeckbuilderInput::SelectFormat {
        format: FormatId::Sandbox,
    });
    assert_eq!(
        collection_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::Legal
    );
    assert_eq!(
        deck_badge_for(&state, "Mana Crypt"),
        CardLegalityBadge::Legal
    );
    assert_eq!(
        collection_badge_for(&state, "Lightning Bolt"),
        CardLegalityBadge::Legal
    );
    assert_eq!(
        deck_badge_for(&state, "Lightning Bolt"),
        CardLegalityBadge::Legal
    );
}

#[test]
fn resolve_banlist_badge_precedence_matrix_is_exact() {
    let cases = [
        (false, false, false, BanlistResolutionKind::Legal, "LEGAL"),
        (false, true, false, BanlistResolutionKind::Legal, "LEGAL"),
        (
            true,
            false,
            false,
            BanlistResolutionKind::StandardBanned,
            "STD BANNED",
        ),
        (
            true,
            true,
            false,
            BanlistResolutionKind::LobbyAdminUnbanned,
            "ADMIN UNBAN",
        ),
        (
            false,
            false,
            true,
            BanlistResolutionKind::LobbyAdminExtraBanned,
            "ADMIN BAN",
        ),
        (
            false,
            true,
            true,
            BanlistResolutionKind::LobbyAdminExtraBanned,
            "ADMIN BAN",
        ),
        (
            true,
            false,
            true,
            BanlistResolutionKind::LobbyAdminExtraBanned,
            "ADMIN BAN",
        ),
        (
            true,
            true,
            true,
            BanlistResolutionKind::LobbyAdminExtraBanned,
            "ADMIN BAN",
        ),
    ];
    for (std_ban, unban, extra_ban, kind, label) in cases {
        let badge = resolve_banlist_badge("Card", std_ban, unban, extra_ban);
        assert_eq!(badge.kind, kind);
        assert_eq!(badge.label, label);
    }
}
