//! Integration QA tests for multiplayer hidden-info / fog-of-war redaction
//! and Arena-style smart auto-pass priority in `ef-commander-lobby`.

use std::collections::BTreeMap;

use ef_commander_lobby::{
    AutoPassPolicy, DEFAULT_SPECTATOR_DELAY_TICKS, DecklistPrivacyMode, LobbyAdminPrivacyConfig,
    LobbyBoundsError, LobbyLaunchGuardState, LobbyPrivacyError, PriorityDecision,
    PriorityHoldReason, PriorityPassReason, PriorityPassResolver, PriorityRoundOutcome,
    SeatLegalActionSummary, SeatZoneSnapshot, SpectatorFeed, can_viewer_inspect_decklist_pure,
    redact_for_viewer,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckList, DecklistVisibility, LandKind,
    Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, PlayerId};

fn pod_four() -> [PlayerId; 4] {
    [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
}

fn catalog_entry(
    id: &str,
    name: &str,
    colors: &[Color],
    is_legendary: bool,
    commander_legality: CommanderLegality,
) -> CatalogCardEntry {
    let color_identity = colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    });
    CatalogCardEntry {
        id: CardDefId(id.to_owned()),
        name: name.to_owned(),
        set_code: "QA1".to_owned(),
        collector_number: Some(id.to_owned()),
        color_identity,
        colors: color_identity,
        mana_value: 2,
        color_pips: BTreeMap::new(),
        rarity: Rarity::Rare,
        type_line: if is_legendary {
            "Legendary Creature - Pilot".to_owned()
        } else {
            "Instant".to_owned()
        },
        oracle_text: String::new(),
        path_tag: None,
        land_kind: LandKind::NonLand,
        is_legendary,
        commander_legality,
    }
}

fn build_catalog_and_secret_deck() -> (CardCatalogSnapshot, DeckList) {
    let mut cards = vec![
        catalog_entry(
            "cmd-01",
            "VanguardCaptain",
            &[Color::Blue, Color::White],
            true,
            CommanderLegality::Single,
        ),
        catalog_entry(
            "sec-01",
            "SecretComboPieceOne",
            &[Color::Blue],
            false,
            CommanderLegality::NotEligible,
        ),
        catalog_entry(
            "ban-01",
            "ForbiddenRelicTwo",
            &[],
            false,
            CommanderLegality::NotEligible,
        ),
    ];
    let mut deck = DeckList::default();
    deck.commander.push(DeckEntry::new(1, "VanguardCaptain"));
    deck.deck.push(DeckEntry::new(1, "SecretComboPieceOne"));
    deck.deck.push(DeckEntry::new(1, "ForbiddenRelicTwo"));
    for idx in 0..97 {
        let name = format!("FillerCard{idx:02}");
        cards.push(catalog_entry(
            &format!("fill-{idx:02}"),
            &name,
            &[Color::White],
            false,
            CommanderLegality::NotEligible,
        ));
        deck.deck.push(DeckEntry::new(1, name));
    }
    let catalog = CardCatalogSnapshot::new(cards);
    (catalog, deck)
}

#[test]
fn closed_decklists_prevent_cross_seat_leak_and_preserve_host_validation() {
    let [p1, p2, p3, p4] = pod_four();
    let (catalog, secret_deck) = build_catalog_and_secret_deck();

    let mut cfg = LobbyAdminPrivacyConfig::default();
    assert_eq!(cfg.privacy_mode, DecklistPrivacyMode::HostValidationOnly);
    assert_eq!(
        cfg.privacy_mode.to_decklist_visibility(),
        DecklistVisibility::Closed
    );
    cfg.banlist
        .house_banned_cards
        .insert("ForbiddenRelicTwo".to_owned());

    // Non-host cannot weaken privacy mode.
    let err = cfg
        .set_privacy_mode_as_admin(p2, Some(p1), DecklistPrivacyMode::FullOpenDecklists)
        .expect_err("non-host must not toggle privacy");
    assert_eq!(
        err,
        LobbyPrivacyError::UnauthorizedAdmin {
            actor: p2,
            host: Some(p1),
        }
    );
    assert_eq!(cfg.privacy_mode, DecklistPrivacyMode::HostValidationOnly);

    // Host ALWAYS validates legality even while decklists are Closed.
    let validation = cfg.validate_deck_as_host(p1, &secret_deck, &catalog, false, false);
    assert!(!validation.is_legal);
    assert!(validation.total_error_count() > 0);
    assert_eq!(validation.total_card_count, 100);

    let entries = [(&secret_deck, &validation)];
    let secret_names = [
        "VanguardCaptain",
        "SecretComboPieceOne",
        "ForbiddenRelicTwo",
    ];

    // Owner sees own decklist and diagnostic details.
    let owner_view = &cfg.project_all_for_viewer(&entries, Some(p1))[0];
    assert!(owner_view.is_self);
    assert!(!owner_view.decklist_redacted);
    assert!(owner_view.visible_commanders.is_some());
    assert!(owner_view.visible_decklist.is_some());
    assert!(owner_view.validation_messages.is_some());
    for name in secret_names {
        assert!(owner_view.exposes_card_name(name));
    }

    // Opponents and spectators see status + counts only, zero card names.
    for viewer in [Some(p2), Some(p3), Some(p4), None] {
        let view = &cfg.project_all_for_viewer(&entries, viewer)[0];
        assert!(!view.is_self);
        assert!(view.decklist_redacted);
        assert!(!view.is_validated_legal);
        assert_eq!(view.validation_error_count, validation.total_error_count());
        assert_eq!(view.total_card_count, 100);
        assert!(view.visible_commanders.is_none());
        assert!(view.visible_decklist.is_none());
        assert!(view.validation_messages.is_none());
        for name in secret_names {
            assert!(
                !view.exposes_card_name(name),
                "viewer {viewer:?} leaked hidden card {name}"
            );
        }
    }

    // Launch guard also enforces Closed visibility and host-only authority.
    let mut guard = LobbyLaunchGuardState::new(4, 0).expect("valid 4-seat guard");
    assert_eq!(guard.visibility, DecklistVisibility::Closed);
    assert!(can_viewer_inspect_decklist_pure(
        guard.visibility,
        Some(1),
        0,
        true
    ));
    assert!(can_viewer_inspect_decklist_pure(
        guard.visibility,
        Some(0),
        0,
        false
    ));
    assert!(!can_viewer_inspect_decklist_pure(
        guard.visibility,
        Some(1),
        0,
        false
    ));
    assert!(!can_viewer_inspect_decklist_pure(
        guard.visibility,
        None,
        0,
        false
    ));

    guard.rule0_consensus = true;
    for seat in 0..4 {
        guard.set_seat_ready(seat, true).expect("seat ready");
        guard
            .mark_deck_validated(0, seat)
            .expect("host validates seat under Closed");
    }
    assert_eq!(
        guard.verify_launch_ready(0),
        Err(LobbyBoundsError::ReadyCheckNotLocked)
    );
    guard.lock_ready_check(0).expect("host locks ready check");
    assert!(guard.verify_launch_ready(0).is_ok());
}

#[test]
fn fog_of_war_redaction_and_spectator_delay_buffer() {
    let seats = pod_four();
    let full_seats: Vec<SeatZoneSnapshot> = seats
        .iter()
        .copied()
        .map(|pid| SeatZoneSnapshot {
            player_id: pid,
            battlefield: vec![format!("PublicLandP{}", pid.0)],
            graveyard: Vec::new(),
            exile_face_up: Vec::new(),
            command_zone: vec![format!("CommanderP{}", pid.0)],
            stack: Vec::new(),
            hand: vec![format!("PrivateHandP{}", pid.0)],
            library_order: vec![format!("SecretTopLibP{}", pid.0)],
            exile_face_down: vec![format!("SecretFaceDownP{}", pid.0)],
        })
        .collect();

    for &viewer in &seats {
        let views = redact_for_viewer(&full_seats, Some(viewer));
        for view in &views {
            let own_hand = format!("PrivateHandP{}", view.player_id.0);
            let top_lib = format!("SecretTopLibP{}", view.player_id.0);
            let face_down = format!("SecretFaceDownP{}", view.player_id.0);
            assert!(!view.exposes_card_name(&top_lib));
            assert!(!view.exposes_card_name(&face_down));
            if view.player_id == viewer {
                assert!(view.exposes_card_name(&own_hand));
            } else {
                assert!(view.own_hand.is_none());
                assert!(!view.exposes_card_name(&own_hand));
            }
        }
    }

    let mut feed = SpectatorFeed::new(DEFAULT_SPECTATOR_DELAY_TICKS);
    feed.push_frame(10, &full_seats);
    assert!(
        feed.latest_visible(10 + u64::from(DEFAULT_SPECTATOR_DELAY_TICKS) - 1)
            .is_none()
    );
    let frame = feed
        .latest_visible(10 + u64::from(DEFAULT_SPECTATOR_DELAY_TICKS))
        .expect("frame visible exactly at delay expiry");
    for view in &frame.views {
        assert!(view.own_hand.is_none());
        assert!(!view.exposes_card_name(&format!("PrivateHandP{}", view.player_id.0)));
        assert!(!view.exposes_card_name(&format!("SecretTopLibP{}", view.player_id.0)));
        assert!(!view.exposes_card_name(&format!("SecretFaceDownP{}", view.player_id.0)));
    }
}

#[test]
fn autopass_priority_skips_zero_legal_seats_and_pauses_for_legal_moves() {
    let [p1, p2, p3, p4] = pod_four();
    let seats = [p1, p2, p3, p4];
    let mut resolver = PriorityPassResolver::new(&seats);

    // Default SmartAutoPassNoLegalMoves skips seats with zero legal actions and pauses on seat 3.
    let mut legal = BTreeMap::new();
    legal.insert(p1, SeatLegalActionSummary::none());
    legal.insert(p2, SeatLegalActionSummary::none());
    legal.insert(p3, SeatLegalActionSummary::new(0, 1));
    legal.insert(p4, SeatLegalActionSummary::new(1, 0));

    let trace = resolver.resolve_apnap_cycle(p1, &legal);
    assert_eq!(trace.decisions.len(), 3);
    assert_eq!(
        trace.decisions[0],
        PriorityDecision::AutoPass {
            seat: p1,
            reason: PriorityPassReason::NoLegalActions,
        }
    );
    assert_eq!(
        trace.decisions[1],
        PriorityDecision::AutoPass {
            seat: p2,
            reason: PriorityPassReason::NoLegalActions,
        }
    );
    assert_eq!(
        trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p3,
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );

    // APNAP wraparound pauses on seat 1 when only other_zone_legal_actions > 0.
    let mut wrap_legal = BTreeMap::new();
    wrap_legal.insert(p4, SeatLegalActionSummary::none());
    wrap_legal.insert(p1, SeatLegalActionSummary::none().with_other_zones(1));
    let wrap_trace = resolver.resolve_apnap_cycle(p4, &wrap_legal);
    assert_eq!(wrap_trace.decisions.len(), 2);
    assert_eq!(
        wrap_trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p1,
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );

    // Zero legal actions across all seats resolves as AllPassed.
    let none_legal: BTreeMap<PlayerId, SeatLegalActionSummary> = seats
        .iter()
        .copied()
        .map(|seat| (seat, SeatLegalActionSummary::none()))
        .collect();
    let all_passed = resolver.resolve_apnap_cycle(p1, &none_legal);
    assert_eq!(all_passed.outcome, PriorityRoundOutcome::AllPassed);
    assert_eq!(all_passed.decisions.len(), 4);

    // YieldUntilEndOfTurn passes until interrupted by a new stack item.
    assert!(resolver.set_policy(p3, AutoPassPolicy::YieldUntilEndOfTurn));
    let yield_trace = resolver.resolve_apnap_cycle(p3, &legal);
    assert_eq!(
        yield_trace.decisions[0],
        PriorityDecision::AutoPass {
            seat: p3,
            reason: PriorityPassReason::YieldedUntilEndOfTurn,
        }
    );
    let _ = resolver.notify_new_stack_item();
    assert!(resolver.has_pending_stack_interrupt(p3));
    let interrupt_trace = resolver.resolve_apnap_cycle(p3, &legal);
    assert_eq!(
        interrupt_trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p3,
            reason: PriorityHoldReason::StackInterrupt,
        }
    );
    assert_eq!(
        resolver.policy(p3),
        Some(AutoPassPolicy::SmartAutoPassNoLegalMoves)
    );

    // HoldFullControl and Disabled pause even with zero legal actions.
    assert!(resolver.set_policy(p1, AutoPassPolicy::HoldFullControl));
    assert_eq!(
        resolver.resolve_apnap_cycle(p1, &none_legal).outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p1,
            reason: PriorityHoldReason::FullControlEnabled,
        }
    );
    assert!(resolver.set_policy(p2, AutoPassPolicy::Disabled));
    assert_eq!(
        resolver.resolve_apnap_cycle(p2, &none_legal).outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: p2,
            reason: PriorityHoldReason::AutoPassDisabled,
        }
    );
}
