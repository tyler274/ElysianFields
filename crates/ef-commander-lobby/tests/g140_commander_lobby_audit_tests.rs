#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_lobby::{
    CommanderRoom, DecklistPrivacyMode, LobbyAdminPrivacyConfig, LobbyError, LobbyPrivacyError,
    MAX_COMMANDER_SEATS, ProjectedDecklistView, RoomPhase, Rule0Agreement,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat, DeckList, LandKind, Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, PlayerId};

fn make_card(
    id: &str,
    name: &str,
    type_line: &str,
    colors: &[Color],
    land_kind: LandKind,
    is_legendary: bool,
    commander_legality: CommanderLegality,
) -> CatalogCardEntry {
    let color_identity = colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    });
    CatalogCardEntry {
        id: CardDefId(id.to_owned()),
        name: name.to_owned(),
        set_code: "TST".to_owned(),
        collector_number: Some(id.to_owned()),
        color_identity,
        colors: color_identity,
        mana_value: 1,
        color_pips: BTreeMap::new(),
        rarity: Rarity::Rare,
        type_line: type_line.to_owned(),
        oracle_text: String::new(),
        path_tag: None,
        land_kind,
        is_legendary,
        commander_legality,
    }
}

fn sample_catalog_and_deck() -> (CardCatalogSnapshot, DeckList) {
    let cards = vec![
        make_card(
            "cmdr",
            "Test Commander",
            "Legendary Creature - Guard",
            &[Color::White],
            LandKind::NonLand,
            true,
            CommanderLegality::Single,
        ),
        make_card(
            "relic",
            "Banned Relic",
            "Artifact",
            &[],
            LandKind::NonLand,
            false,
            CommanderLegality::NotEligible,
        ),
        make_card(
            "plains",
            "Plains",
            "Basic Land - Plains",
            &[],
            LandKind::BasicLand,
            false,
            CommanderLegality::NotEligible,
        ),
    ];
    let catalog = CardCatalogSnapshot::new(cards);
    let deck = DeckList {
        name: Some("Audit Deck".to_owned()),
        commander: vec![DeckEntry::new(1, "Test Commander")],
        companion: Vec::new(),
        deck: vec![
            DeckEntry::new(1, "Banned Relic"),
            DeckEntry::new(98, "Plains"),
        ],
        sideboard: Vec::new(),
        maybeboard: Vec::new(),
    };
    (catalog, deck)
}

#[test]
fn house_banned_overrides_custom_allowlist_fail_closed() {
    let (catalog, deck) = sample_catalog_and_deck();

    let mut cfg = LobbyAdminPrivacyConfig {
        privacy_mode: DecklistPrivacyMode::HostValidationOnly,
        format: DeckFormat::Commander100,
        custom_allowlist: BTreeSet::from(["banned relic".to_owned()]),
        ..LobbyAdminPrivacyConfig::default()
    };
    cfg.banlist
        .standard_banned_cards
        .insert("Banned Relic".to_owned());
    cfg.banlist
        .house_banned_cards
        .insert("BANNED RELIC".to_owned());

    let res = cfg.validate_deck_as_host(PlayerId(0), &deck, &catalog, false, false);
    assert!(!res.is_legal, "house ban must beat custom allowlist");
    assert!(
        res.allowlisted_cards_used.is_empty(),
        "house-banned card must never count as allowlisted"
    );

    // Owner view keeps error diagnostics, non-owner stays strictly redacted.
    let owner_view = cfg.project_for_viewer(&deck, &res, Some(PlayerId(0)));
    assert!(!owner_view.decklist_redacted);
    assert!(owner_view.validation_messages.is_some());

    let peer_view = cfg.project_for_viewer(&deck, &res, Some(PlayerId(1)));
    assert!(peer_view.decklist_redacted);
    assert!(peer_view.visible_commanders.is_none());
    assert!(peer_view.visible_decklist.is_none());
    assert!(peer_view.validation_messages.is_none());
    assert!(!peer_view.exposes_card_name("Banned Relic"));
}

#[test]
fn exposes_card_name_ignores_empty_and_whitespace_needle() {
    let view = ProjectedDecklistView {
        player_id: PlayerId(0),
        is_self: true,
        privacy_mode: DecklistPrivacyMode::FullOpenDecklists,
        is_validated_legal: false,
        validation_error_count: 1,
        total_card_count: 1,
        decklist_redacted: false,
        visible_commanders: None,
        visible_decklist: None,
        validation_messages: Some(vec!["deck contains illegal card".to_owned()]),
    };
    assert!(!view.exposes_card_name(""));
    assert!(!view.exposes_card_name("   "));
    assert!(view.exposes_card_name("illegal"));
}

#[test]
fn room_leave_clears_proposer_and_veto_and_enforces_seat_caps() {
    let mut room = CommanderRoom::new("audit-room", PlayerId(0), "Host", "Deck0");
    for seat in 1..MAX_COMMANDER_SEATS {
        room.join(
            PlayerId(seat as u32),
            format!("P{seat}"),
            format!("Deck{seat}"),
        )
        .expect("join within cap");
    }
    assert_eq!(
        room.join(PlayerId(99), "Overflow", "DeckX"),
        Err(LobbyError::RoomFull {
            max: MAX_COMMANDER_SEATS
        })
    );

    room.propose_rule0(PlayerId(1), Rule0Agreement::default())
        .expect("propose rule0");
    assert_eq!(room.rule0_proposer, Some(PlayerId(1)));
    assert_eq!(room.phase, RoomPhase::Rule0Negotiation);

    let accepted = room.vote_rule0(PlayerId(2), false).expect("veto vote");
    assert!(!accepted);
    assert_eq!(room.rule0_vetoed_by, Some(PlayerId(2)));

    // Departing proposer and vetoer must not leave stale seat IDs behind.
    let _ = room.leave(PlayerId(1)).expect("proposer leaves");
    assert_eq!(room.rule0_proposer, None);
    let _ = room.leave(PlayerId(2)).expect("vetoer leaves");
    assert_eq!(room.rule0_vetoed_by, None);

    // Non-host admin mutation fails closed with UnauthorizedAdmin.
    let mut privacy = LobbyAdminPrivacyConfig::default();
    assert_eq!(
        privacy.set_privacy_mode_as_admin(
            PlayerId(3),
            room.host,
            DecklistPrivacyMode::FullOpenDecklists
        ),
        Err(LobbyPrivacyError::UnauthorizedAdmin {
            actor: PlayerId(3),
            host: Some(PlayerId(0)),
        })
    );
}
