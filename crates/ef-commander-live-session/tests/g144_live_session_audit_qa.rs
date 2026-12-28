#![forbid(unsafe_code)]

use ef_commander_live_session::{
    ClientCommand, CommandRejectReason, CommanderLiveSession, CustomDeckCardEntry,
    CustomDeckSubmission, DeckId, LiveAutoPassMode, LiveHoldReason, LivePassReason,
    LivePriorityCoordinator, LivePriorityOutcome, LiveSafetyTransitionState, LobbyRulesetConfig,
    SeatConfig, SeatRole, SessionConfig, can_inspect_live_decklist, project_live_decklist_view,
    settle_live_extraction_transition, validate_custom_deck_against_policy,
    validate_ruleset_update,
};
use ef_mtg_rules::PlayerId;

fn two_human_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Alice".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Bob".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
    ]
}

fn keep_both(session: &mut CommanderLiveSession) {
    for pid in [PlayerId(1), PlayerId(2)] {
        session
            .submit_command(
                pid,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .expect("keep hand");
    }
}

#[test]
fn emote_sanitizes_control_and_bidi_chars_and_bounds_length() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(42, two_human_seats())).expect("session init");
    keep_both(&mut session);

    let invisible_only = session
        .submit_command(
            PlayerId(1),
            ClientCommand::ChatEmote {
                emote_id: "\u{200B}\u{202E}\u{FEFF}\x00".to_owned(),
                message: "hello".to_owned(),
            },
        )
        .unwrap_err();
    assert_eq!(invisible_only, CommandRejectReason::EmptyEmote);

    let long_msg = format!("G\u{200B}G\u{202E}\x07 {}", "x".repeat(400));
    session
        .submit_command(
            PlayerId(1),
            ClientCommand::ChatEmote {
                emote_id: "g\u{00AD}g\u{2060}".to_owned(),
                message: long_msg,
            },
        )
        .expect("sanitized emote accepted");

    let snap = session.snapshot_for(PlayerId(1)).expect("snapshot");
    let emote = snap.recent_emotes.last().expect("emote logged");
    assert_eq!(emote.emote_id, "gg");
    assert!(emote.message.starts_with("GG "));
    assert!(emote.message.len() <= 280);
    assert!(!emote.message.chars().any(|c| c.is_control()));
    assert!(!emote.message.contains('\u{200B}'));
    assert!(!emote.message.contains('\u{202E}'));
}

#[test]
fn custom_deck_policy_normalizes_invisible_and_bidi_chars_against_house_bans() {
    let mut ruleset = LobbyRulesetConfig::default_commander();
    ruleset.min_deck_size = 2;
    ruleset.max_deck_size = Some(4);
    ruleset.house_banned_cards.insert("Sol Ring".to_owned());
    ruleset
        .house_restricted_cards
        .insert("Command Tower".to_owned());
    ruleset.copy_limit_override = Some(2);

    let deck = CustomDeckSubmission {
        name: "Bypass Attempt".to_owned(),
        commander_name: Some("Astra".to_owned()),
        partner_name: None,
        main_deck: vec![
            CustomDeckCardEntry {
                name: "Sol\u{200B}\u{202E} Ring\u{00AD}".to_owned(),
                quantity: 1,
            },
            CustomDeckCardEntry {
                name: "Command\u{FEFF} Tower\u{2060}".to_owned(),
                quantity: 2,
            },
        ],
        sideboard: Vec::new(),
        mtga_text: None,
    };

    let err = validate_custom_deck_against_policy(&deck, &ruleset).unwrap_err();
    match err {
        CommandRejectReason::DeckFormatIllegal { reasons, .. } => {
            assert!(reasons.iter().any(|r| r.contains("house-banned")));
            assert!(reasons.iter().any(|r| r.contains("house-restricted")));
        }
        other => panic!("expected DeckFormatIllegal, got {other:?}"),
    }

    let mut bad_ruleset = LobbyRulesetConfig::default_commander();
    bad_ruleset.format_id = "\u{200B}\u{061C}\u{FEFF}".to_owned();
    assert!(validate_ruleset_update(PlayerId(1), PlayerId(1), &bad_ruleset).is_err());
}

#[test]
fn priority_coordinator_and_decklist_privacy_fail_closed() {
    let mut coord = LivePriorityCoordinator::new();
    assert!(coord.set_mode(1, LiveAutoPassMode::YieldUntilEndOfTurn));
    let report = coord.resolve_apnap_priority_pass(0, [0, 0, 1, 0]);
    assert_eq!(report.waiting_seat, Some(2));
    assert_eq!(report.hold_reason, Some(LiveHoldReason::HasLegalActions));
    assert!(matches!(
        report.decisions[0],
        LivePriorityOutcome::AutoPass {
            seat_id: 0,
            reason: LivePassReason::NoLegalActions
        }
    ));

    let rev = coord.notify_stack_push(2);
    assert_eq!(rev, 1);
    let interrupt_report = coord.resolve_apnap_priority_pass(1, [0, 0, 0, 0]);
    assert_eq!(interrupt_report.waiting_seat, Some(1));
    assert_eq!(
        interrupt_report.hold_reason,
        Some(LiveHoldReason::StackInterrupt)
    );

    assert!(!can_inspect_live_decklist(false, false, false));
    let hidden = project_live_decklist_view(
        0,
        Some(1),
        false,
        false,
        true,
        &["SECRET_CANARY".to_owned()],
    );
    assert!(hidden.decklist_redacted);
    assert!(hidden.visible_card_names.is_none());

    let host =
        project_live_decklist_view(0, None, true, false, true, &["SECRET_CANARY".to_owned()]);
    assert!(!host.decklist_redacted);
    assert_eq!(
        host.visible_card_names.as_deref(),
        Some(&["SECRET_CANARY".to_owned()][..])
    );

    let failed = settle_live_extraction_transition(
        LiveSafetyTransitionState {
            starter_decks_intact: 3,
            permanent_designs_count: 7,
            banked_shards: 50,
            pending_raid_shards: 90,
        },
        true,
    );
    assert_eq!(failed.starter_decks_intact, 3);
    assert_eq!(failed.permanent_designs_count, 7);
    assert_eq!(failed.banked_shards, 50);
    assert_eq!(failed.pending_raid_shards, 0);
}
