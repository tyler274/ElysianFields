//! Integration tests for Arena smart auto-pass priority and lobby admin decklist privacy.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, LobbyAdminPrivacyConfig, LobbyPrivacyError,
    PriorityDecision, PriorityHoldReason, PriorityPassReason, PriorityPassResolver,
    PriorityRoundOutcome, SeatLegalActionSummary, evaluate_priority_decision,
};
use ef_mtg_deckbuilder::{
    AnteRulesetMode, BanlistPolicy, CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat,
    DeckList, LandKind, Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, PlayerId};

fn pod_four() -> [PlayerId; 4] {
    [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
}

fn empty_legal_map(seats: &[PlayerId]) -> BTreeMap<PlayerId, SeatLegalActionSummary> {
    seats
        .iter()
        .copied()
        .map(|seat| (seat, SeatLegalActionSummary::none()))
        .collect()
}

fn make_catalog_card(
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

fn sample_commander_catalog_and_deck() -> (CardCatalogSnapshot, DeckList) {
    let cards = vec![
        make_catalog_card(
            "cmd-1",
            "Astral Captain",
            "Legendary Creature - Human Pilot",
            &[Color::Blue, Color::Red],
            LandKind::NonLand,
            true,
            CommanderLegality::Single,
        ),
        make_catalog_card(
            "secret-1",
            "SecretCounterspellAlpha",
            "Instant",
            &[Color::Blue],
            LandKind::NonLand,
            false,
            CommanderLegality::NotEligible,
        ),
        make_catalog_card(
            "banned-std",
            "StandardBannedArtifact",
            "Artifact",
            &[],
            LandKind::NonLand,
            false,
            CommanderLegality::NotEligible,
        ),
        make_catalog_card(
            "banned-house",
            "HouseBannedRelic",
            "Artifact",
            &[],
            LandKind::NonLand,
            false,
            CommanderLegality::NotEligible,
        ),
        make_catalog_card(
            "off-color",
            "ForbiddenGreenTitan",
            "Creature - Giant",
            &[Color::Green],
            LandKind::NonLand,
            false,
            CommanderLegality::NotEligible,
        ),
        make_catalog_card(
            "basic-island",
            "Island",
            "Basic Land - Island",
            &[],
            LandKind::BasicLand,
            false,
            CommanderLegality::NotEligible,
        ),
    ];

    let mut deck = DeckList::new();
    deck.name = Some("Astral Tempo Secret".to_owned());
    deck.commander.push(DeckEntry::new(1, "Astral Captain"));
    deck.deck.push(DeckEntry::new(1, "SecretCounterspellAlpha"));
    deck.deck.push(DeckEntry::new(98, "Island"));
    (CardCatalogSnapshot::new(cards), deck)
}

#[test]
fn smart_auto_pass_skips_zero_legal_and_holds_any_legal_zone() {
    let seats = pod_four();
    let mut resolver = PriorityPassResolver::new(&seats);
    let mut legal = empty_legal_map(&seats);

    // Every seat has zero legal plays: full 4-player cycle auto-passes cleanly.
    let trace_all_pass = resolver.resolve_apnap_cycle(PlayerId(1), &legal);
    assert_eq!(trace_all_pass.outcome, PriorityRoundOutcome::AllPassed);
    assert_eq!(trace_all_pass.decisions.len(), 4);
    assert!(trace_all_pass.decisions.iter().all(|d| matches!(
        d,
        PriorityDecision::AutoPass {
            reason: PriorityPassReason::NoLegalActions,
            ..
        }
    )));

    // P3 has a single legal play on board; P1 and P2 auto-pass, P3 retains priority.
    legal.insert(PlayerId(3), SeatLegalActionSummary::new(0, 1));
    let trace_board = resolver.resolve_apnap_cycle(PlayerId(1), &legal);
    assert_eq!(
        trace_board.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: PlayerId(3),
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );
    assert_eq!(trace_board.decisions.len(), 3);
    assert!(trace_board.decisions[0].is_auto_pass());
    assert!(trace_board.decisions[1].is_auto_pass());
    assert!(trace_board.decisions[2].holds_priority());

    // Other-zone legal play (e.g., flashback / commander cast) also prevents auto-pass.
    let other_zone_only = SeatLegalActionSummary::new(0, 0).with_other_zones(1);
    let decision = evaluate_priority_decision(
        PlayerId(4),
        AutoPassPolicy::SmartAutoPassNoLegalMoves,
        other_zone_only,
        false,
    );
    assert_eq!(
        decision,
        PriorityDecision::HoldPriority {
            seat: PlayerId(4),
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );
}

#[test]
fn apnap_order_rotates_around_four_player_table() {
    let seats = pod_four();
    let mut resolver = PriorityPassResolver::new(&seats);
    assert_eq!(
        resolver.apnap_order(PlayerId(3)),
        vec![PlayerId(3), PlayerId(4), PlayerId(1), PlayerId(2)]
    );

    let mut legal = empty_legal_map(&seats);
    legal.insert(PlayerId(2), SeatLegalActionSummary::new(2, 0));
    legal.insert(PlayerId(4), SeatLegalActionSummary::new(1, 0));

    // Starting on P3's turn, P4 must receive priority BEFORE P2.
    let trace = resolver.resolve_apnap_cycle(PlayerId(3), &legal);
    assert_eq!(
        trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: PlayerId(4),
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );
    assert_eq!(trace.decisions[0].seat(), PlayerId(3));
    assert_eq!(trace.decisions[1].seat(), PlayerId(4));
}

#[test]
fn yield_until_end_of_turn_interrupts_on_new_stack_item_and_clears_next_turn() {
    let seats = pod_four();
    let mut resolver = PriorityPassResolver::new(&seats);
    let mut legal = empty_legal_map(&seats);
    legal.insert(PlayerId(2), SeatLegalActionSummary::new(1, 1));

    // With no new stack item, P2 yields through even with legal plays available.
    assert!(resolver.set_policy(PlayerId(2), AutoPassPolicy::YieldUntilEndOfTurn));
    let trace_yield = resolver.resolve_apnap_cycle(PlayerId(1), &legal);
    assert_eq!(trace_yield.outcome, PriorityRoundOutcome::AllPassed);
    assert_eq!(
        trace_yield.decisions[1],
        PriorityDecision::AutoPass {
            seat: PlayerId(2),
            reason: PriorityPassReason::YieldedUntilEndOfTurn,
        }
    );

    // Pushing a new stack item interrupts P2's yield and wakes P2 for a response window.
    let new_rev = resolver.notify_new_stack_item();
    assert_eq!(new_rev, 1);
    assert!(resolver.has_pending_stack_interrupt(PlayerId(2)));

    let trace_interrupt = resolver.resolve_apnap_cycle(PlayerId(1), &legal);
    assert_eq!(
        trace_interrupt.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: PlayerId(2),
            reason: PriorityHoldReason::StackInterrupt,
        }
    );
    assert_eq!(
        resolver.policy(PlayerId(2)),
        Some(AutoPassPolicy::SmartAutoPassNoLegalMoves)
    );
    assert!(!resolver.has_pending_stack_interrupt(PlayerId(2)));

    // Re-yielding clears cleanly on begin_new_turn, while HoldFullControl and Disabled persist.
    assert!(resolver.set_policy(PlayerId(2), AutoPassPolicy::YieldUntilEndOfTurn));
    assert!(resolver.set_policy(PlayerId(3), AutoPassPolicy::HoldFullControl));
    assert!(resolver.set_policy(PlayerId(4), AutoPassPolicy::Disabled));
    resolver.begin_new_turn();
    assert_eq!(
        resolver.policy(PlayerId(2)),
        Some(AutoPassPolicy::SmartAutoPassNoLegalMoves)
    );
    assert_eq!(
        resolver.policy(PlayerId(3)),
        Some(AutoPassPolicy::HoldFullControl)
    );
    assert_eq!(resolver.policy(PlayerId(4)), Some(AutoPassPolicy::Disabled));

    let empty = empty_legal_map(&seats);
    let trace_controls = resolver.resolve_apnap_cycle(PlayerId(3), &empty);
    assert_eq!(
        trace_controls.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: PlayerId(3),
            reason: PriorityHoldReason::FullControlEnabled,
        }
    );
    let trace_disabled = resolver.resolve_apnap_cycle(PlayerId(4), &empty);
    assert_eq!(
        trace_disabled.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: PlayerId(4),
            reason: PriorityHoldReason::AutoPassDisabled,
        }
    );
}

#[test]
fn lobby_privacy_modes_redact_non_owners_and_enforce_admin_auth() {
    let (catalog, deck) = sample_commander_catalog_and_deck();
    let owner = PlayerId(1);
    let opponent = PlayerId(2);

    let mut config = LobbyAdminPrivacyConfig::default();
    assert_eq!(config.privacy_mode, DecklistPrivacyMode::HostValidationOnly);

    // Non-host cannot toggle privacy mode.
    assert_eq!(
        config.set_privacy_mode_as_admin(
            opponent,
            Some(owner),
            DecklistPrivacyMode::FullOpenDecklists
        ),
        Err(LobbyPrivacyError::UnauthorizedAdmin {
            actor: opponent,
            host: Some(owner),
        })
    );

    let validation = config.validate_deck_as_host(owner, &deck, &catalog, false, false);
    assert!(validation.is_legal);
    assert_eq!(validation.total_card_count, 100);

    // 1. HostValidationOnly: owner sees all; opponent and spectator see zero cards/commanders.
    let owner_view = config.project_for_viewer(&deck, &validation, Some(owner));
    assert!(!owner_view.decklist_redacted);
    assert!(owner_view.exposes_card_name("SecretCounterspellAlpha"));
    assert!(owner_view.exposes_card_name("Astral Captain"));

    let opp_view = config.project_for_viewer(&deck, &validation, Some(opponent));
    assert!(opp_view.decklist_redacted);
    assert!(opp_view.is_validated_legal);
    assert_eq!(opp_view.total_card_count, 100);
    assert!(opp_view.visible_commanders.is_none());
    assert!(opp_view.visible_decklist.is_none());
    assert!(opp_view.validation_messages.is_none());
    assert!(!opp_view.exposes_card_name("SecretCounterspellAlpha"));
    assert!(!opp_view.exposes_card_name("Astral Captain"));

    let spec_view = config.project_for_viewer(&deck, &validation, None);
    assert!(spec_view.decklist_redacted);
    assert!(!spec_view.exposes_card_name("SecretCounterspellAlpha"));
    assert!(!spec_view.exposes_card_name("Astral Captain"));

    // 2. RevealCommandersOnly: opponent sees commander, NOT hidden 99 or diagnostics.
    config
        .set_privacy_mode_as_admin(
            owner,
            Some(owner),
            DecklistPrivacyMode::RevealCommandersOnly,
        )
        .unwrap();
    let opp_cmd_view = config.project_for_viewer(&deck, &validation, Some(opponent));
    assert!(opp_cmd_view.decklist_redacted);
    assert!(opp_cmd_view.exposes_card_name("Astral Captain"));
    assert!(!opp_cmd_view.exposes_card_name("SecretCounterspellAlpha"));
    assert!(opp_cmd_view.visible_decklist.is_none());
    assert!(opp_cmd_view.validation_messages.is_none());

    // 3. FullOpenDecklists: opponent and spectator see full validated decklist.
    config
        .set_privacy_mode_as_admin(owner, Some(owner), DecklistPrivacyMode::FullOpenDecklists)
        .unwrap();
    let opp_open_view = config.project_for_viewer(&deck, &validation, Some(opponent));
    assert!(!opp_open_view.decklist_redacted);
    assert!(opp_open_view.exposes_card_name("Astral Captain"));
    assert!(opp_open_view.exposes_card_name("SecretCounterspellAlpha"));
}

#[test]
fn host_validates_banlist_allowlist_color_identity_and_ante_even_when_hidden() {
    let (catalog, mut deck) = sample_commander_catalog_and_deck();
    let owner = PlayerId(1);
    let opponent = PlayerId(2);

    // Swap two Islands out for a standard-banned card, a house-banned card, and an off-color card.
    deck.deck.pop();
    deck.deck.push(DeckEntry::new(95, "Island"));
    deck.deck.push(DeckEntry::new(1, "StandardBannedArtifact"));
    deck.deck.push(DeckEntry::new(1, "HouseBannedRelic"));
    deck.deck.push(DeckEntry::new(1, "ForbiddenGreenTitan"));

    let mut standard_banned = BTreeSet::new();
    standard_banned.insert("StandardBannedArtifact".to_owned());
    let mut house_banned = BTreeSet::new();
    house_banned.insert("HouseBannedRelic".to_owned());
    let mut allowlist = BTreeSet::new();
    allowlist.insert("StandardBannedArtifact".to_owned());
    // House ban must still override allowlist (fail-closed precedence).
    allowlist.insert("HouseBannedRelic".to_owned());

    let allowed_id =
        ColorIdentity::from_color(Color::Blue).union(ColorIdentity::from_color(Color::Red));
    let config = LobbyAdminPrivacyConfig {
        privacy_mode: DecklistPrivacyMode::HostValidationOnly,
        format: DeckFormat::Commander100,
        banlist: BanlistPolicy {
            standard_banned_cards: standard_banned,
            disable_banlist: false,
            unbanned_cards: BTreeSet::new(),
            house_banned_cards: house_banned,
        },
        custom_allowlist: allowlist,
        color_identity_override: Some(allowed_id),
        ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
        forged_variant_policy: ef_mtg_deckbuilder::ForgedVariantPolicy::TournamentNormalized,
    };

    // Starter deck staking under Ante must also be blocked fail-closed by host validation.
    let validation = config.validate_deck_as_host(owner, &deck, &catalog, true, true);
    assert!(!validation.is_legal);
    assert!(validation.total_error_count() >= 3);
    assert_eq!(
        validation.allowlisted_cards_used,
        vec!["StandardBannedArtifact".to_owned()]
    );
    assert_eq!(validation.color_identity_override_violations.len(), 1);

    // Owner sees full error diagnostics explaining which cards failed.
    let owner_view = config.project_for_viewer(&deck, &validation, Some(owner));
    assert!(!owner_view.is_validated_legal);
    assert!(owner_view.exposes_card_name("HouseBannedRelic"));
    assert!(owner_view.exposes_card_name("ForbiddenGreenTitan"));

    // Opponent learns ONLY validity flag + error count; ZERO card names leak via diagnostics.
    let opp_view = config.project_for_viewer(&deck, &validation, Some(opponent));
    assert!(!opp_view.is_validated_legal);
    assert!(opp_view.validation_error_count >= 3);
    assert!(opp_view.validation_messages.is_none());
    assert!(!opp_view.exposes_card_name("HouseBannedRelic"));
    assert!(!opp_view.exposes_card_name("StandardBannedArtifact"));
    assert!(!opp_view.exposes_card_name("ForbiddenGreenTitan"));
    assert!(!opp_view.exposes_card_name("SecretCounterspellAlpha"));
}
