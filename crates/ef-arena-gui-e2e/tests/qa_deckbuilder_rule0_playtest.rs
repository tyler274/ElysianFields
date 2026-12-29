//! Adversarial end-to-end QA playtest suite for the MTG Arena Deckbuilder,
//! format ruleset engine, and Lobby Admin Rule-0 Editor across real Bevy GUI
//! and loopback TCP (`127.0.0.1:0`).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::ruleset_bridge::{
    apply_config_to_effective_ruleset, build_deckbuilder_catalog,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaScreenMarker,
    LiveSessionPodHandler, SharedLiveSessionPodHandler, build_headless_arena_app,
};
use ef_arena_deckbuilder_ui::{
    CardLegalityBadge, DeckPaneSection, DeckbuilderAction, DeckbuilderInput, DeckbuilderState,
    FormatId as DbFormatId, LegalityFilter, LobbyRole,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput, ToastSeverity};
use ef_commander_live_session::{
    ClientCommand, CommandRejectReason, CommanderLiveSession, CustomDeckCardEntry,
    CustomDeckSubmission, DeckId, LobbyRulesetConfig, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionConfig, SessionPhase,
};
use ef_commander_tcp_net::{ClientNetEvent, LiveTcpClient, LiveTcpPodServer};
use ef_format_ruleset_engine::{
    CardIssue, CardLegalityStatus, DeckIssue, EffectiveRuleset, FormatId, builtin_ruleset,
    default_extended_catalog, is_card_legal_in_ruleset, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckList, LandKind, Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, PlayerId};

const IO_TIMEOUT: Duration = Duration::from_secs(4);

fn collect_all_ui_text(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut query = world.query::<&Text>();
    query.iter(world).map(|t| t.0.clone()).collect()
}

fn find_button_entity(app: &mut App, target: &ArenaButtonAction) -> Option<Entity> {
    let world = app.world_mut();
    let mut query = world.query::<(Entity, &ArenaButtonAction)>();
    query
        .iter(world)
        .find_map(|(entity, action)| (action == target).then_some(entity))
}

fn click_button(app: &mut App, target: &ArenaButtonAction) {
    let entity = find_button_entity(app, target)
        .unwrap_or_else(|| panic!("button not found in UI tree: {target:?}"));
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
}

fn step_until(
    app: &mut App,
    timeout: Duration,
    label: &str,
    mut pred: impl FnMut(&ArenaGuiSessionResource) -> bool,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        app.update();
        if pred(app.world().resource::<ArenaGuiSessionResource>()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for GUI condition: {label}");
}

fn wait_for_event(
    client: &mut LiveTcpClient,
    timeout: Duration,
    label: &str,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> ClientNetEvent {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if pred(&ev) {
                return ev;
            }
        } else {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    panic!("timed out waiting for TCP event: {label}");
}

fn wait_for_both_apps(
    host: &mut App,
    guest: &mut App,
    timeout: Duration,
    label: &str,
    mut pred: impl FnMut(&ArenaGuiSessionResource, &ArenaGuiSessionResource) -> bool,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        host.update();
        guest.update();
        if pred(
            host.world().resource::<ArenaGuiSessionResource>(),
            guest.world().resource::<ArenaGuiSessionResource>(),
        ) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for dual-app condition: {label}");
}

fn make_commander_deck(
    commander: &str,
    nonbasics: &[(&str, u32)],
    plains: u32,
    islands: u32,
) -> DeckList {
    let mut deck = DeckList::new();
    deck.commander.push(DeckEntry::new(1, commander));
    for &(name, qty) in nonbasics {
        deck.deck.push(DeckEntry::new(qty, name));
    }
    if plains > 0 {
        deck.deck.push(DeckEntry::new(plains, "Plains"));
    }
    if islands > 0 {
        deck.deck.push(DeckEntry::new(islands, "Island"));
    }
    deck
}

fn make_constructed_deck(main: &[(&str, u32)], sideboard: &[(&str, u32)]) -> DeckList {
    let mut deck = DeckList::new();
    for &(name, qty) in main {
        deck.deck.push(DeckEntry::new(qty, name));
    }
    for &(name, qty) in sideboard {
        deck.sideboard.push(DeckEntry::new(qty, name));
    }
    deck
}

fn make_illegal_sunday_submission(
    name: &str,
    include_extra_sol_ring: bool,
) -> CustomDeckSubmission {
    let main_deck = vec![
        CustomDeckCardEntry {
            name: "Mana Crypt".to_owned(),
            quantity: 1,
        },
        CustomDeckCardEntry {
            name: "Lightning Bolt".to_owned(),
            quantity: 1,
        },
        CustomDeckCardEntry {
            name: "Sol Ring".to_owned(),
            quantity: if include_extra_sol_ring { 2 } else { 1 },
        },
        CustomDeckCardEntry {
            name: "Counterspell".to_owned(),
            quantity: 1,
        },
        CustomDeckCardEntry {
            name: "Plains".to_owned(),
            quantity: if include_extra_sol_ring { 44 } else { 45 },
        },
        CustomDeckCardEntry {
            name: "Island".to_owned(),
            quantity: 50,
        },
    ];
    let total: u32 = main_deck.iter().map(|e| e.quantity).sum();
    assert_eq!(total, 99, "main deck plus 1 commander must total 100");
    CustomDeckSubmission {
        name: name.to_owned(),
        commander_name: Some("Sunday, Harmonious Choir".to_owned()),
        partner_name: None,
        main_deck,
        sideboard: Vec::new(),
        mtga_text: None,
    }
}

fn four_seat_session_config() -> SessionConfig {
    SessionConfig::new(
        0xCAFE_0054,
        vec![
            SeatConfig {
                seat: PlayerId(1),
                display_name: "Admin".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: "Guest".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: "Third".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: PlayerId(4),
                display_name: "Bot4".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::PenaconyReverie,
            },
        ],
    )
}

#[test]
fn commander_default_legality_rejects_off_color_banned_dupes_wrong_size_and_jumps_through_filters()
{
    let catalog = build_deckbuilder_catalog();
    let commander_rules = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));

    // Baseline legal 100-card UW Commander deck passes.
    let valid_deck = make_commander_deck(
        "Sunday, Harmonious Choir",
        &[
            ("Sol Ring", 1),
            ("Counterspell", 1),
            ("Swords to Plowshares", 1),
        ],
        48,
        48,
    );
    let valid_report = validate_deck_against_ruleset(&valid_deck, &commander_rules, &catalog);
    assert!(
        valid_report.is_legal,
        "valid UW Commander deck should pass, got: {:?} / {:?}",
        valid_report.deck_issues, valid_report.card_issues
    );

    // Every major Commander-banned card is rejected even in single-card checks.
    let uw = ColorIdentity::from_color(Color::White).union(ColorIdentity::from_color(Color::Blue));
    for banned in [
        "Mana Crypt",
        "Dockside Extortionist",
        "Golos, Tireless Pilgrim",
        "Black Lotus",
        "Primeval Titan",
    ] {
        let check = is_card_legal_in_ruleset(banned, uw, &commander_rules, &catalog);
        assert!(
            !check.is_legal && check.status == CardLegalityStatus::Banned,
            "{banned} must be banned in Commander, got {check:?}"
        );
    }

    // Off-color + banned + duplicate non-basic + wrong deck size (99 cards) all fire simultaneously.
    let broken_99 = make_commander_deck(
        "Sunday, Harmonious Choir",
        &[
            ("Lightning Bolt", 1),
            ("Mana Crypt", 1),
            ("Dockside Extortionist", 1),
            ("Black Lotus", 1),
            ("Sol Ring", 2),
        ],
        46,
        46,
    );
    let broken_report = validate_deck_against_ruleset(&broken_99, &commander_rules, &catalog);
    assert!(!broken_report.is_legal);
    assert!(broken_report.deck_issues.iter().any(|i| matches!(
        i,
        DeckIssue::DeckSizeTooSmall {
            min: 100,
            actual: 99
        }
    )));
    assert!(broken_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::ColorIdentityViolation { card_name, .. } if card_name == "Lightning Bolt"
    )));
    assert!(broken_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::Banned { card_name } if card_name == "Mana Crypt"
    )));
    assert!(broken_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::Banned { card_name } if card_name == "Dockside Extortionist"
    )));
    assert!(broken_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::Banned { card_name } if card_name == "Black Lotus"
    )));
    assert!(broken_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::CopyLimitExceeded {
            card_name,
            max_copies: 1,
            actual_copies: 2
        } if card_name == "Sol Ring"
    )));

    // 101-card deck rejected as DeckSizeTooLarge.
    let oversized_101 = make_commander_deck("Sunday, Harmonious Choir", &[("Sol Ring", 1)], 50, 49);
    let over_report = validate_deck_against_ruleset(&oversized_101, &commander_rules, &catalog);
    assert!(over_report.deck_issues.iter().any(|i| matches!(
        i,
        DeckIssue::DeckSizeTooLarge {
            max: 100,
            actual: 101
        }
    )));

    // Clickable legality diagnostic jump finds offending card EVEN when blocking filters are active.
    let mut db = DeckbuilderState::new(catalog, DbFormatId::Commander, "qa-pod", LobbyRole::Admin);
    let _ = db.apply(DeckbuilderInput::SetCommander {
        card_name: "Sunday, Harmonious Choir".to_owned(),
    });
    let _ = db.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
        quantity: 1,
    });
    // Turn on restrictive filters that would normally hide Lightning Bolt (Red, MV 1, non-commander).
    let _ = db.apply(DeckbuilderInput::ToggleColorPip {
        color: Color::White,
    });
    let _ = db.apply(DeckbuilderInput::SetCommanderOnlyFilter { enabled: true });
    let _ = db.apply(DeckbuilderInput::SetManaValueRange {
        min: Some(4),
        max: Some(7),
    });
    let _ = db.apply(DeckbuilderInput::SetTypeFilter {
        card_type: Some("Creature".to_owned()),
    });
    let _ = db.apply(DeckbuilderInput::SetLegalityFilter {
        filter: LegalityFilter::LegalOnly,
    });
    assert!(
        !db.collection_rows()
            .iter()
            .any(|r| r.name == "Lightning Bolt"),
        "blocking filters should initially hide Lightning Bolt"
    );

    let bolt_issue = db
        .legality
        .issues
        .iter()
        .find(|i| i.card_name.as_deref() == Some("Lightning Bolt"))
        .expect("Lightning Bolt diagnostic issue must exist");
    let actions = db.apply(DeckbuilderInput::ClickDiagnosticIssue {
        issue_id: bolt_issue.id,
    });
    assert!(actions.iter().any(|a| matches!(
        a,
        DeckbuilderAction::JumpedToDiagnostic {
            card_name: Some(name),
            ..
        } if name == "Lightning Bolt"
    )));
    assert_eq!(db.focused_card.as_deref(), Some("Lightning Bolt"));
    assert!(
        db.collection_rows()
            .iter()
            .any(|r| r.name == "Lightning Bolt"),
        "diagnostic jump MUST clear blocking filters so offending card is visible"
    );
}

#[test]
fn colorless_commander_enforces_color_identity_in_deckbuilder() {
    let mut cards = default_extended_catalog().cards().to_vec();
    cards.push(CatalogCardEntry {
        id: CardDefId::new("qa-colorless-cmdr"),
        name: "Karn, Colorless Proctor".to_owned(),
        set_code: "QA1".to_owned(),
        collector_number: None,
        color_identity: ColorIdentity::EMPTY,
        colors: ColorIdentity::EMPTY,
        mana_value: 5,
        color_pips: Default::default(),
        rarity: Rarity::Mythic,
        type_line: "Legendary Artifact Creature \u{2014} Golem".to_owned(),
        oracle_text: String::new(),
        path_tag: None,
        land_kind: LandKind::NonLand,
        is_legendary: true,
        commander_legality: CommanderLegality::Single,
    });
    let catalog = CardCatalogSnapshot::new(cards);
    let mut db = DeckbuilderState::new(catalog, DbFormatId::Commander, "qa-pod", LobbyRole::Admin);
    let _ = db.apply(DeckbuilderInput::SetCommander {
        card_name: "Karn, Colorless Proctor".to_owned(),
    });
    let _ = db.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Lightning Bolt".to_owned(),
        quantity: 1,
    });
    let _ = db.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Sol Ring".to_owned(),
        quantity: 1,
    });
    let _ = db.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Wastes".to_owned(),
        quantity: 97,
    });

    assert!(
        !db.legality.is_legal,
        "red card must be illegal under a colorless commander"
    );
    assert_eq!(
        db.legality.badge_for("Lightning Bolt"),
        CardLegalityBadge::ColorIdentityViolation
    );
    assert_eq!(db.legality.badge_for("Sol Ring"), CardLegalityBadge::Legal);
    let bolt_row = db
        .collection_rows()
        .into_iter()
        .find(|r| r.name == "Lightning Bolt")
        .expect("Lightning Bolt in catalog");
    assert_eq!(bolt_row.badge, CardLegalityBadge::ColorIdentityViolation);
}

#[test]
fn format_matrix_standard_vintage_pauper_tiny_leaders_and_sandbox() {
    let catalog = default_extended_catalog();

    // Standard: 60+ min, 4-of allowed, 5-of rejected, 59 rejected, 65 allowed.
    let standard = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Standard));
    let std_60 = make_constructed_deck(&[("Lightning Bolt", 4), ("Mountain", 56)], &[]);
    assert!(validate_deck_against_ruleset(&std_60, &standard, &catalog).is_legal);
    let std_65 = make_constructed_deck(&[("Lightning Bolt", 4), ("Mountain", 61)], &[]);
    assert!(validate_deck_against_ruleset(&std_65, &standard, &catalog).is_legal);
    let std_59 = make_constructed_deck(&[("Lightning Bolt", 4), ("Mountain", 55)], &[]);
    assert!(
        validate_deck_against_ruleset(&std_59, &standard, &catalog)
            .deck_issues
            .iter()
            .any(|i| matches!(
                i,
                DeckIssue::DeckSizeTooSmall {
                    min: 60,
                    actual: 59
                }
            ))
    );
    let std_5of = make_constructed_deck(&[("Lightning Bolt", 5), ("Mountain", 55)], &[]);
    assert!(
        validate_deck_against_ruleset(&std_5of, &standard, &catalog)
            .card_issues
            .iter()
            .any(|i| matches!(
                i,
                CardIssue::CopyLimitExceeded {
                    card_name,
                    max_copies: 4,
                    actual_copies: 5
                } if card_name == "Lightning Bolt"
            ))
    );

    // Vintage: Restricted 1-of allowed; 2-of rejected with RestrictedExceeded.
    let vintage = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Vintage));
    let vin_ok = make_constructed_deck(
        &[
            ("Black Lotus", 1),
            ("Sol Ring", 1),
            ("Mana Crypt", 1),
            ("Lightning Bolt", 4),
            ("Mountain", 53),
        ],
        &[],
    );
    let vin_ok_report = validate_deck_against_ruleset(&vin_ok, &vintage, &catalog);
    assert!(
        vin_ok_report.is_legal,
        "vintage 1-of restricted deck should pass"
    );
    assert!(
        vin_ok_report
            .card_statuses
            .iter()
            .any(|c| c.card_name == "Black Lotus" && c.status == CardLegalityStatus::Restricted)
    );
    let vin_bad = make_constructed_deck(
        &[("Black Lotus", 2), ("Sol Ring", 2), ("Mountain", 56)],
        &[],
    );
    let vin_bad_report = validate_deck_against_ruleset(&vin_bad, &vintage, &catalog);
    assert!(!vin_bad_report.is_legal);
    assert!(vin_bad_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::RestrictedExceeded {
            card_name,
            actual_copies: 2,
            house_rule: false
        } if card_name == "Black Lotus"
    )));
    assert!(vin_bad_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::RestrictedExceeded {
            card_name,
            actual_copies: 2,
            house_rule: false
        } if card_name == "Sol Ring"
    )));

    // Pauper: Commons only; uncommon/rare rejected with RarityDisallowed.
    let pauper = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Pauper));
    let pau_ok = make_constructed_deck(
        &[
            ("Lightning Bolt", 4),
            ("Counterspell", 4),
            ("Gray Merchant of Asphodel", 4),
            ("Island", 24),
            ("Mountain", 12),
            ("Swamp", 12),
        ],
        &[],
    );
    assert!(validate_deck_against_ruleset(&pau_ok, &pauper, &catalog).is_legal);
    let pau_bad = make_constructed_deck(
        &[
            ("Swords to Plowshares", 1),
            ("Rhystic Study", 1),
            ("Plains", 29),
            ("Island", 29),
        ],
        &[],
    );
    let pau_bad_report = validate_deck_against_ruleset(&pau_bad, &pauper, &catalog);
    assert!(!pau_bad_report.is_legal);
    assert!(pau_bad_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::RarityDisallowed {
            card_name,
            rarity: Rarity::Uncommon
        } if card_name == "Swords to Plowshares"
    )));
    assert!(pau_bad_report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::RarityDisallowed {
            card_name,
            rarity: Rarity::Rare
        } if card_name == "Rhystic Study"
    )));

    // Tiny Leaders: 50-card singleton, MV <= 3.
    let tiny = EffectiveRuleset::from_base(builtin_ruleset(FormatId::TinyLeaders));
    let tl_ok = make_commander_deck(
        "Alesha, Who Smiles at Death",
        &[
            ("Lightning Bolt", 1),
            ("Swords to Plowshares", 1),
            ("Dark Ritual", 1),
        ],
        16,
        0,
    );
    // Add Swamp/Mountain to hit exactly 50 cards (1 + 3 + 16 + 15 + 15 = 50).
    let mut tl_ok = tl_ok;
    tl_ok.deck.push(DeckEntry::new(15, "Swamp"));
    tl_ok.deck.push(DeckEntry::new(15, "Mountain"));
    let tl_ok_report = validate_deck_against_ruleset(&tl_ok, &tiny, &catalog);
    assert!(
        tl_ok_report.is_legal,
        "valid Tiny Leaders deck should pass, got: {:?} / {:?}",
        tl_ok_report.deck_issues, tl_ok_report.card_issues
    );

    let mut tl_bad = tl_ok.clone();
    tl_bad.deck.push(DeckEntry::new(1, "Serra Angel")); // MV 5 + size 51
    tl_bad.deck.push(DeckEntry::new(1, "Sol Ring")); // banned in Tiny Leaders + size 52
    let tl_bad_report = validate_deck_against_ruleset(&tl_bad, &tiny, &catalog);
    assert!(
        tl_bad_report
            .deck_issues
            .iter()
            .any(|i| matches!(i, DeckIssue::ManaValueCapExceeded { max_mv: 3, card_name, actual_mv: 5 } if card_name == "Serra Angel"))
    );
    assert!(tl_bad_report.deck_issues.iter().any(|i| matches!(
        i,
        DeckIssue::DeckSizeTooLarge {
            max: 50,
            actual: 52
        }
    )));
    assert!(
        tl_bad_report
            .card_issues
            .iter()
            .any(|i| matches!(i, CardIssue::Banned { card_name } if card_name == "Sol Ring"))
    );

    // Sandbox: completely unrestricted (1 card, 10x Black Lotus, off-color, MV 15).
    let sandbox = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Sandbox));
    let sb_tiny = make_constructed_deck(&[("Black Lotus", 1)], &[]);
    assert!(validate_deck_against_ruleset(&sb_tiny, &sandbox, &catalog).is_legal);
    let sb_chaos = make_commander_deck(
        "Urza, Lord High Artificer",
        &[
            ("Black Lotus", 10),
            ("Mana Crypt", 5),
            ("Lightning Bolt", 7),
            ("Emrakul, the Aeons Torn", 4),
        ],
        0,
        0,
    );
    assert!(validate_deck_against_ruleset(&sb_chaos, &sandbox, &catalog).is_legal);
}

#[test]
fn rule0_override_can_clear_base_copy_limit_deck_size_and_mv_caps() {
    let catalog = build_deckbuilder_catalog();

    // Commander: clear copy_limit (1 -> None) and max_deck_size (100 -> None).
    let mut cmdr_cfg = LobbyRulesetConfig::default_commander();
    cmdr_cfg.copy_limit_override = None;
    cmdr_cfg.max_deck_size = None;
    let effective = apply_config_to_effective_ruleset(0, 0, &cmdr_cfg)
        .expect("clearing commander caps must succeed");
    assert_eq!(effective.ruleset.deck_size.copy_limit, None);
    assert_eq!(effective.ruleset.deck_size.max_deck_size, None);
    assert!(
        effective
            .rule0_diffs
            .iter()
            .any(|d| d.summary.contains("unlimited"))
    );
    let big_multi = make_commander_deck("Sunday, Harmonious Choir", &[("Sol Ring", 5)], 50, 49);
    assert!(
        validate_deck_against_ruleset(&big_multi, &effective, &catalog).is_legal,
        "105-card deck with 5x Sol Ring must pass after clearing Commander caps"
    );

    // Tiny Leaders: clear max_mana_value (3 -> None).
    let mut tl_cfg = LobbyRulesetConfig::default_commander();
    tl_cfg.format_id = "tiny-leaders".to_owned();
    tl_cfg.min_deck_size = 50;
    tl_cfg.max_deck_size = Some(50);
    tl_cfg.starting_life = 25;
    tl_cfg.max_mana_value = None;
    let tl_eff = apply_config_to_effective_ruleset(0, 0, &tl_cfg)
        .expect("clearing Tiny Leaders MV cap must succeed");
    assert_eq!(tl_eff.ruleset.deck_size.max_mana_value, None);
    assert!(
        !is_card_legal_in_ruleset(
            "Serra Angel",
            ColorIdentity::from_color(Color::White),
            &tl_eff,
            &catalog
        )
        .note
        .unwrap_or_default()
        .contains("Mana value")
    );
}

#[test]
fn live_tcp_rule0_multiplayer_flow_admin_gate_custom_deck_reconnect_and_live_turns() {
    // 1. Direct session check for exact typed error variants.
    let mut direct_session =
        CommanderLiveSession::new(four_seat_session_config()).expect("session init");
    let mut direct_cfg = LobbyRulesetConfig::default_commander();
    direct_cfg.unbanned_cards.insert("Mana Crypt".to_owned());
    direct_cfg.enforce_color_identity = false;
    direct_cfg.starting_life = 50;
    direct_cfg.copy_limit_override = Some(2);

    let unauth = direct_session
        .submit_command(
            PlayerId(2),
            ClientCommand::UpdateLobbyRuleset {
                ruleset: direct_cfg.clone(),
            },
        )
        .expect_err("seat 1 must fail UpdateLobbyRuleset");
    assert!(matches!(
        unauth,
        CommandRejectReason::UnauthorizedRulesetAdmin {
            admin_seat: PlayerId(1),
            actor_seat: PlayerId(2)
        }
    ));
    let illegal_deck_err = direct_session
        .submit_command(
            PlayerId(2),
            ClientCommand::SubmitCustomDeck {
                deck: make_illegal_sunday_submission("Double Sol Illegal", true),
            },
        )
        .expect_err("duplicate non-basic must fail under default singleton");
    assert!(matches!(
        illegal_deck_err,
        CommandRejectReason::DeckFormatIllegal { .. }
    ));

    // 2. Full real loopback TCP pod flow (127.0.0.1:0).
    let bind: SocketAddr = "127.0.0.1:0".parse().expect("addr");
    let shared_handler = Arc::new(Mutex::new(LiveSessionPodHandler::new(
        "qa-rule0-pod",
        4,
        0,
        0x54_AA_BB_CC,
    )));
    let mut server = LiveTcpPodServer::bind(
        bind,
        SharedLiveSessionPodHandler(Arc::clone(&shared_handler)),
    )
    .expect("bind tcp pod");
    let addr = server.local_addr();

    // Seat 0 (Admin), Seat 1 (Non-admin), Seat 2 join.
    let mut seat0 = LiveTcpClient::connect(addr).expect("seat0 connect");
    seat0
        .send_join("Admin", "astral-express")
        .expect("seat0 join");
    let _ = wait_for_event(&mut seat0, IO_TIMEOUT, "seat0 welcome", |e| {
        matches!(e, ClientNetEvent::Connected { seat: 0, .. })
    });
    let _ = wait_for_event(&mut seat0, IO_TIMEOUT, "seat0 initial ruleset", |e| {
        matches!(e, ClientNetEvent::RulesetUpdated { .. })
    });

    let mut seat1 = LiveTcpClient::connect(addr).expect("seat1 connect");
    seat1
        .send_join("Guest", "belobog-bastion")
        .expect("seat1 join");
    let _ = wait_for_event(&mut seat1, IO_TIMEOUT, "seat1 welcome", |e| {
        matches!(e, ClientNetEvent::Connected { seat: 1, .. })
    });
    let _ = wait_for_event(&mut seat1, IO_TIMEOUT, "seat1 initial ruleset", |e| {
        matches!(e, ClientNetEvent::RulesetUpdated { .. })
    });

    let mut seat2 = LiveTcpClient::connect(addr).expect("seat2 connect");
    seat2
        .send_join("Third", "xianzhou-vanguard")
        .expect("seat2 join");
    let token2 = match wait_for_event(&mut seat2, IO_TIMEOUT, "seat2 welcome", |e| {
        matches!(e, ClientNetEvent::Connected { seat: 2, .. })
    }) {
        ClientNetEvent::Connected {
            reconnect_token, ..
        } => reconnect_token,
        _ => unreachable!(),
    };
    let _ = wait_for_event(&mut seat2, IO_TIMEOUT, "seat2 initial ruleset", |e| {
        matches!(e, ClientNetEvent::RulesetUpdated { .. })
    });

    // (b) Seat 1 attempts UpdateLobbyRuleset -> REJECTED with unauthorized ruleset update, state unchanged.
    let bad_update_json = serde_json::to_string(&direct_cfg).expect("serialize bad update");
    seat1
        .send_update_lobby_ruleset(bad_update_json)
        .expect("send non-admin update");
    match wait_for_event(&mut seat1, IO_TIMEOUT, "seat1 reject", |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    }) {
        ClientNetEvent::CommandRejected { reason } => {
            assert!(
                reason.contains("unauthorized ruleset update"),
                "expected unauthorized ruleset update, got: {reason}"
            );
        }
        _ => unreachable!(),
    }
    assert_eq!(
        shared_handler
            .lock()
            .expect("lock")
            .active_ruleset()
            .ruleset
            .starting_life,
        40,
        "non-admin attempt must leave server ruleset unchanged"
    );

    // (c) Seat 1 submits illegal Commander deck (Mana Crypt + Lightning Bolt + 2x Sol Ring) -> REJECTED.
    let custom_deck = make_illegal_sunday_submission("Chaos Sunday", true);
    let custom_deck_json = serde_json::to_string(&custom_deck).expect("serialize deck");
    seat1
        .send_submit_custom_deck(custom_deck_json.clone())
        .expect("send illegal deck");
    match wait_for_event(&mut seat1, IO_TIMEOUT, "seat1 deck reject", |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    }) {
        ClientNetEvent::CommandRejected { reason } => {
            assert!(
                reason.contains("Mana Crypt") && reason.contains("Lightning Bolt"),
                "expected banned + off-color reasons, got: {reason}"
            );
        }
        _ => unreachable!(),
    }

    // (d) Seat 0 (Admin) updates ruleset: unban Mana Crypt, disable color identity, 50 life, 2-copy limit.
    let admin_update_json = serde_json::to_string(&direct_cfg).expect("serialize admin update");
    seat0
        .send_update_lobby_ruleset(admin_update_json)
        .expect("send admin update");
    for (idx, client) in [&mut seat0, &mut seat1, &mut seat2].into_iter().enumerate() {
        let ev = wait_for_event(
            client,
            IO_TIMEOUT,
            &format!("seat{idx} RulesetUpdated broadcast"),
            |e| matches!(e, ClientNetEvent::RulesetUpdated { ruleset_json } if ruleset_json.contains("\"starting_life\":50")),
        );
        match ev {
            ClientNetEvent::RulesetUpdated { ruleset_json } => {
                let parsed: LobbyRulesetConfig =
                    serde_json::from_str(&ruleset_json).expect("parse broadcast ruleset");
                assert_eq!(parsed.starting_life, 50);
                assert!(!parsed.enforce_color_identity);
                assert_eq!(parsed.copy_limit_override, Some(2));
                assert!(parsed.unbanned_cards.contains("Mana Crypt"));
            }
            _ => unreachable!(),
        }
    }

    // (e) Seat 1 re-submits the EXACT same deck -> ACCEPTED!
    seat1
        .send_submit_custom_deck(custom_deck_json.clone())
        .expect("resend custom deck");
    for (idx, client) in [&mut seat0, &mut seat1, &mut seat2].into_iter().enumerate() {
        let ev = wait_for_event(
            client,
            IO_TIMEOUT,
            &format!("seat{idx} CustomDeckAccepted"),
            |e| matches!(e, ClientNetEvent::CustomDeckAccepted { seat: 1, .. }),
        );
        assert!(matches!(
            ev,
            ClientNetEvent::CustomDeckAccepted {
                seat: 1,
                deck_name,
                ..
            } if deck_name == "Chaos Sunday"
        ));
    }

    // (f) Seat 2 reconnects mid-lobby (socket takeover) -> receives authoritative RulesetUpdated immediately!
    let mut seat2_takeover = LiveTcpClient::connect(addr).expect("seat2 takeover connect");
    seat2_takeover
        .send_reconnect(2, &token2)
        .expect("seat2 takeover reconnect");
    let _ = wait_for_event(&mut seat2_takeover, IO_TIMEOUT, "seat2 reconnected", |e| {
        matches!(e, ClientNetEvent::Reconnected { seat: 2, .. })
    });
    match wait_for_event(
        &mut seat2_takeover,
        IO_TIMEOUT,
        "seat2 reconnect RulesetUpdated",
        |e| matches!(e, ClientNetEvent::RulesetUpdated { .. }),
    ) {
        ClientNetEvent::RulesetUpdated { ruleset_json } => {
            let parsed: LobbyRulesetConfig =
                serde_json::from_str(&ruleset_json).expect("parse reconnect ruleset");
            assert_eq!(parsed.starting_life, 50);
            assert!(!parsed.enforce_color_identity);
            assert!(parsed.unbanned_cards.contains("Mana Crypt"));
        }
        _ => unreachable!(),
    }

    // Late joiner Seat 3 also receives authoritative RulesetUpdated immediately after Welcome.
    let mut seat3 = LiveTcpClient::connect(addr).expect("seat3 connect");
    seat3
        .send_join("Fourth", "penacony-velvet")
        .expect("seat3 join");
    let _ = wait_for_event(&mut seat3, IO_TIMEOUT, "seat3 welcome", |e| {
        matches!(e, ClientNetEvent::Connected { seat: 3, .. })
    });
    match wait_for_event(&mut seat3, IO_TIMEOUT, "seat3 ruleset sync", |e| {
        matches!(e, ClientNetEvent::RulesetUpdated { .. })
    }) {
        ClientNetEvent::RulesetUpdated { ruleset_json } => {
            assert!(ruleset_json.contains("\"starting_life\":50"));
            assert!(ruleset_json.contains("Mana Crypt"));
        }
        _ => unreachable!(),
    }

    // Start match over TCP -> all seats receive MatchStarted with Rule-0 starting life == 50!
    seat0.send_start_match().expect("start match");
    let mut snapshots: Vec<RedactedTableSnapshot> = Vec::with_capacity(4);
    for (idx, client) in [&mut seat0, &mut seat1, &mut seat2_takeover, &mut seat3]
        .into_iter()
        .enumerate()
    {
        let ev = wait_for_event(
            client,
            IO_TIMEOUT,
            &format!("seat{idx} MatchStarted"),
            |e| matches!(e, ClientNetEvent::MatchStarted { .. }),
        );
        let ClientNetEvent::MatchStarted { snapshot_json } = ev else {
            unreachable!()
        };
        let snap: RedactedTableSnapshot =
            serde_json::from_str(&snapshot_json).expect("parse MatchStarted snapshot");
        assert_eq!(snap.session_phase, SessionPhase::Mulligan);
        assert!(
            snap.seats.iter().all(|s| s.life == 50),
            "all seats must start at Rule-0 life 50"
        );
        snapshots.push(snap);
    }

    // Trying to mutate ruleset or submit custom deck mid-match MUST fail closed!
    seat0
        .send_update_lobby_ruleset(serde_json::to_string(&direct_cfg).expect("ser"))
        .expect("mid-match ruleset update");
    match wait_for_event(&mut seat0, IO_TIMEOUT, "mid-match ruleset reject", |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    }) {
        ClientNetEvent::CommandRejected { reason } => {
            assert!(reason.contains("after match has started"), "got: {reason}");
        }
        _ => unreachable!(),
    }
    seat1
        .send_submit_custom_deck(custom_deck_json)
        .expect("mid-match deck submit");
    match wait_for_event(&mut seat1, IO_TIMEOUT, "mid-match deck reject", |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    }) {
        ClientNetEvent::CommandRejected { reason } => {
            assert!(reason.contains("after match has started"), "got: {reason}");
        }
        _ => unreachable!(),
    }

    // All 4 seats keep opening hands and play a live turn cleanly over TCP.
    let keep_json = serde_json::to_string(&ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("ser keep");
    for client in [&mut seat0, &mut seat1, &mut seat2_takeover, &mut seat3] {
        client.send_command_json(&keep_json).expect("keep hand");
    }

    let mut active_snap: Option<RedactedTableSnapshot> = None;
    for client in [&mut seat0, &mut seat1, &mut seat2_takeover, &mut seat3] {
        let ev = wait_for_event(client, IO_TIMEOUT, "ActiveGame snapshot", |e| match e {
            ClientNetEvent::Snapshot { snapshot_json, .. } => {
                serde_json::from_str::<RedactedTableSnapshot>(snapshot_json)
                    .is_ok_and(|s| s.session_phase == SessionPhase::ActiveGame)
            }
            _ => false,
        });
        if active_snap.is_none()
            && let ClientNetEvent::Snapshot { snapshot_json, .. } = ev
        {
            active_snap = Some(serde_json::from_str(&snapshot_json).expect("parse active snap"));
        }
    }

    // Advance priority cleanly through Turn 1 passes so the game progresses without errors.
    let pass_json = serde_json::to_string(&ClientCommand::PassPriority).expect("ser pass");
    let mut current = active_snap.expect("active snapshot");
    let start_phase = current.phase;
    for _ in 0..8 {
        let Some(prio_pid) = current.priority_player else {
            break;
        };
        let seat_idx = (prio_pid.0 - 1) as usize;
        let actor = match seat_idx {
            0 => &mut seat0,
            1 => &mut seat1,
            2 => &mut seat2_takeover,
            _ => &mut seat3,
        };
        actor.send_command_json(&pass_json).expect("pass priority");
        let ev = wait_for_event(actor, IO_TIMEOUT, "post-pass snapshot", |e| {
            matches!(e, ClientNetEvent::Snapshot { .. })
        });
        if let ClientNetEvent::Snapshot { snapshot_json, .. } = ev {
            current = serde_json::from_str(&snapshot_json).expect("parse snap");
        }
    }
    assert!(
        current.phase != start_phase || current.turn_number >= 1,
        "live match should advance cleanly over TCP"
    );

    seat0.disconnect();
    seat1.disconnect();
    seat2_takeover.disconnect();
    seat2.disconnect();
    seat3.disconnect();
    server.shutdown();
}

#[test]
fn bevy_gui_deckbuilder_formats_mtga_roundtrip_save_load_rule0_and_toasts() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    // Click Deckbuilder button from Main Menu.
    click_button(&mut app, &ArenaButtonAction::OpenDeckbuilder);
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::Deckbuilder
    );

    // Toggle across formats and verify UI updates.
    for (fmt, expected_label) in [
        (DbFormatId::Standard, "[Standard]"),
        (DbFormatId::Vintage, "[Vintage]"),
        (DbFormatId::Pauper, "[Pauper]"),
        (DbFormatId::TinyLeaders, "[Tiny Leaders]"),
        (DbFormatId::Sandbox, "[Sandbox]"),
        (DbFormatId::Commander, "[Commander]"),
    ] {
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .apply_deckbuilder_input(DeckbuilderInput::SelectFormat { format: fmt });
        app.update();
        let text = collect_all_ui_text(&mut app);
        assert!(
            text.iter().any(|t| t.contains(expected_label)),
            "expected Deckbuilder header to include {expected_label}"
        );
    }

    // Import MTGA text -> export -> re-import round-trip.
    let imported_text = "\
Commander
1 Sunday, Harmonious Choir

Deck
1 Sol Ring
1 Counterspell
1 Swords to Plowshares
48 Plains
48 Island";
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.apply_deckbuilder_input(DeckbuilderInput::ImportMtgaText {
            text: imported_text.to_owned(),
        });
        assert_eq!(res.deckbuilder.analytics.total_cards, 100);
        assert!(res.deckbuilder.legality.is_legal);
        res.apply_deckbuilder_input(DeckbuilderInput::ExportMtgaText);
    }
    app.update();
    let exported = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .mtga_export_preview
        .clone();
    assert!(exported.contains("Sunday, Harmonious Choir"));
    assert!(exported.contains("Sol Ring"));
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.apply_deckbuilder_input(DeckbuilderInput::ImportMtgaText { text: exported });
        assert_eq!(res.deckbuilder.analytics.total_cards, 100);
        assert!(res.deckbuilder.legality.is_legal);

        // Save deck, mutate deck, then load saved deck back.
        res.apply_deckbuilder_input(DeckbuilderInput::SaveDeckAs {
            name: "QA UW Control".to_owned(),
        });
        let saved_id = res
            .deckbuilder
            .active_saved_deck_id
            .clone()
            .expect("saved deck id");
        res.apply_deckbuilder_input(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: "Mana Crypt".to_owned(),
            quantity: 1,
        });
        assert!(!res.deckbuilder.legality.is_legal);
        res.apply_deckbuilder_input(DeckbuilderInput::LoadSavedDeck { deck_id: saved_id });
        assert_eq!(res.deckbuilder.analytics.total_cards, 100);
        assert!(res.deckbuilder.legality.is_legal);
    }

    // Toast displays on Deckbuilder screen, clears via Dismiss button, and expires via ticks.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .push_toast_notice(
            "QA_TOAST",
            "QA toast visible in Deckbuilder".to_owned(),
            ToastSeverity::Warning,
        );
    app.update();
    let with_toast = collect_all_ui_text(&mut app);
    assert!(
        with_toast
            .iter()
            .any(|t| t.contains("QA toast visible in Deckbuilder"))
    );
    let toast_id = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .last()
        .expect("toast")
        .id;
    click_button(&mut app, &ArenaButtonAction::DismissToast(toast_id));
    let after_dismiss = collect_all_ui_text(&mut app);
    assert!(
        !after_dismiss
            .iter()
            .any(|t| t.contains("QA toast visible in Deckbuilder"))
    );

    // Expiring toast displays immediately and clears automatically after TTL ticks.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .process_input(ArenaUiInput::PushToast {
            code: "QA_TTL".to_owned(),
            message: "Ephemeral toast".to_owned(),
            severity: ToastSeverity::Info,
            ttl_ticks: Some(2),
        });
    app.update();
    assert!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .toasts
            .iter()
            .any(|t| t.code == "QA_TTL"),
        "ephemeral toast should be active after 1 tick"
    );
    app.update();
    app.update();
    assert!(
        !app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .toasts
            .iter()
            .any(|t| t.code == "QA_TTL"),
        "ephemeral toast should expire cleanly after TTL ticks"
    );
    let after_ttl = collect_all_ui_text(&mut app);
    assert!(
        !after_ttl.iter().any(|t| t.contains("Ephemeral toast")),
        "expired toast must be removed from rendered UI tree"
    );

    // Close Deckbuilder returns to Main Menu.
    click_button(&mut app, &ArenaButtonAction::CloseDeckbuilder);
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MainMenu
    );
    let markers: Vec<ArenaScreen> = {
        let world = app.world_mut();
        let mut q = world.query::<&ArenaScreenMarker>();
        q.iter(world).map(|m| m.0).collect()
    };
    assert_eq!(markers, vec![ArenaScreen::MainMenu]);
}

#[test]
fn bevy_gui_dual_client_rule0_sync_preserves_lobby_badge_and_recomputes_deckbuilder() {
    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: "Host".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    host.update();
    click_button(&mut host, &ArenaButtonAction::HostPod);
    step_until(&mut host, IO_TIMEOUT, "host enters lobby", |r| {
        r.gui.screen == ArenaScreen::MultiplayerLobby && r.gui.lobby.occupied_count() == 1
    });

    let server_addr = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();

    let mut guest = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
        server_addr: server_addr.clone(),
        player_name: "Guest".to_owned(),
        deck_id: "belobog-bastion".to_owned(),
    });
    guest.update();
    click_button(&mut guest, &ArenaButtonAction::JoinPod);
    wait_for_both_apps(
        &mut host,
        &mut guest,
        IO_TIMEOUT,
        "both in lobby",
        |h, g| {
            h.gui.lobby.occupied_count() == 2
                && g.gui.screen == ArenaScreen::MultiplayerLobby
                && g.gui.lobby.local_seat == 1
        },
    );

    // Guest opens Deckbuilder from Lobby, imports deck with Mana Crypt + Lightning Bolt (ILLEGAL under default Commander),
    // and clicks Back -> returns to MultiplayerLobby.
    click_button(&mut guest, &ArenaButtonAction::OpenDeckbuilder);
    assert_eq!(
        guest
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::Deckbuilder
    );
    let illegal_mtga = "\
Commander
1 Sunday, Harmonious Choir

Deck
1 Mana Crypt
1 Lightning Bolt
1 Sol Ring
48 Plains
48 Island";
    guest
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .apply_deckbuilder_input(DeckbuilderInput::ImportMtgaText {
            text: illegal_mtga.to_owned(),
        });
    assert!(
        !guest
            .world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder
            .legality
            .is_legal
    );
    click_button(&mut guest, &ArenaButtonAction::CloseDeckbuilder);
    assert_eq!(
        guest
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MultiplayerLobby
    );

    // Guest opens Rule-0 panel -> MUST be READ-ONLY without Apply Ruleset button.
    click_button(&mut guest, &ArenaButtonAction::ToggleRule0Panel);
    let guest_text = collect_all_ui_text(&mut guest);
    assert!(guest_text.iter().any(|t| t.contains("READ-ONLY")));
    assert!(!guest_text.iter().any(|t| t == "Apply Ruleset"));

    // Guest attempting ApplyLobbyRulesetRequested via ViewModel MUST show RULE0_NOT_ADMIN toast.
    guest
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .process_input(ArenaUiInput::ApplyLobbyRulesetRequested {
            ruleset_json: serde_json::to_string(&LobbyRulesetConfig::default_commander())
                .expect("ser"),
        });
    assert!(
        guest
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .toasts
            .iter()
            .any(|t| t.code == "RULE0_NOT_ADMIN")
    );

    // Host opens Rule-0 panel -> ADMIN EDIT, toggles unban Mana Crypt, disables Color Identity, sets 50 life, applies.
    click_button(&mut host, &ArenaButtonAction::ToggleRule0Panel);
    let host_text = collect_all_ui_text(&mut host);
    assert!(host_text.iter().any(|t| t.contains("ADMIN EDIT")));
    assert!(host_text.iter().any(|t| t == "Apply Ruleset"));

    {
        let mut res = host.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.rule0_draft
            .unbanned_cards
            .insert("Mana Crypt".to_owned());
        res.rule0_draft.enforce_color_identity = false;
        res.rule0_draft.starting_life = 50;
        res.apply_rule0_draft();
    }

    // Wait for BOTH host and guest to receive RulesetUpdated AND the following LobbyUpdated!
    wait_for_both_apps(
        &mut host,
        &mut guest,
        IO_TIMEOUT,
        "host and guest sync Rule-0",
        |h, g| {
            h.active_ruleset.ruleset.starting_life == 50
                && g.active_ruleset.ruleset.starting_life == 50
                && g.active_ruleset.is_explicitly_unbanned("Mana Crypt")
                && !g
                    .active_ruleset
                    .ruleset
                    .commander
                    .color_identity
                    .enforce_color_identity
        },
    );

    // Flush extra frames so trailing LobbyUpdated is guaranteed processed.
    for _ in 0..10 {
        host.update();
        guest.update();
        std::thread::sleep(Duration::from_millis(5));
    }

    // Regression check: trailing LobbyUpdated MUST NOT wipe rule_zero_bracket back to "Core"!
    let host_bracket = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .lobby
        .rule_zero_bracket
        .clone();
    let guest_bracket = guest
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .lobby
        .rule_zero_bracket
        .clone();
    assert!(
        host_bracket.contains("Rule-0"),
        "host rule_zero_bracket was wiped: {host_bracket}"
    );
    assert!(
        guest_bracket.contains("Rule-0"),
        "guest rule_zero_bracket was wiped: {guest_bracket}"
    );

    // Regression check: guest Deckbuilder legality MUST have recomputed automatically on RulesetUpdated!
    assert!(
        guest
            .world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder
            .legality
            .is_legal,
        "guest deckbuilder should automatically mark Mana Crypt + Lightning Bolt deck LEGAL after Rule-0 sync, got issues: {:?}",
        guest
            .world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder
            .legality
            .issues
    );

    guest
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_network();
    host.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_network();
}
