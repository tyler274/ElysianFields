//! Integration tests for lobby privacy masking, Bracket 1-5 advisory, and Ante consent.

use ef_commander_lobby::{
    DecklistPrivacyMode, LOBBY_AUDIT_KANI_HARNESS_COUNT, LobbyAuditError, LobbySeatAnteEntry,
    PowerBracket, SeatBracketEntry, bracket_rank_pure, evaluate_lobby_ante_consensus,
    evaluate_lobby_bracket_advisory, evaluate_lobby_privacy_mask_for_viewer,
};

#[test]
fn privacy_mask_reuses_canonical_enum_and_redacts_non_owner_non_host() {
    let opp = evaluate_lobby_privacy_mask_for_viewer(
        DecklistPrivacyMode::HostValidationOnly,
        1,
        Some(2),
        false,
    );
    assert!(!opp.exposes_decklist_cards());
    assert!(!opp.exposes_commanders());

    let spectator = evaluate_lobby_privacy_mask_for_viewer(
        DecklistPrivacyMode::HostValidationOnly,
        1,
        None,
        false,
    );
    assert!(!spectator.exposes_decklist_cards());
    assert!(!spectator.exposes_commanders());

    let host = evaluate_lobby_privacy_mask_for_viewer(
        DecklistPrivacyMode::HostValidationOnly,
        1,
        Some(0),
        true,
    );
    assert!(host.exposes_decklist_cards());
    assert!(host.exposes_commanders());

    let owner = evaluate_lobby_privacy_mask_for_viewer(
        DecklistPrivacyMode::HostValidationOnly,
        1,
        Some(1),
        false,
    );
    assert!(owner.exposes_decklist_cards());
    assert_eq!(LOBBY_AUDIT_KANI_HARNESS_COUNT, 2);
}

#[test]
fn bracket_advisory_and_unanimous_ante_gate_behave_safely() {
    assert_eq!(bracket_rank_pure(PowerBracket::Exhibition1), 1);
    assert_eq!(bracket_rank_pure(PowerBracket::Competitive5), 5);

    let seats = [
        SeatBracketEntry {
            seat_index: 0,
            bracket: Some(3),
        },
        SeatBracketEntry {
            seat_index: 1,
            bracket: None,
        },
        SeatBracketEntry {
            seat_index: 2,
            bracket: Some(5),
        },
        SeatBracketEntry {
            seat_index: 3,
            bracket: Some(2),
        },
    ];
    let advisory = evaluate_lobby_bracket_advisory(3, &seats).expect("valid brackets");
    assert_eq!(advisory.min_ranked, Some(2));
    assert_eq!(advisory.max_ranked, Some(5));
    assert_eq!(advisory.max_spread, 3);
    assert_eq!(advisory.unranked_seats, vec![1]);
    assert_eq!(advisory.mismatched_seats, vec![2]);

    let bad_bracket =
        evaluate_lobby_bracket_advisory(6, &seats).expect_err("bracket > 5 must fail closed");
    assert_eq!(
        bad_bracket,
        LobbyAuditError::InvalidBracket {
            seat_index: u8::MAX,
            bracket: 6,
        }
    );

    let mut ante_seats = [0u8, 1, 2, 3].map(|seat_index| LobbySeatAnteEntry {
        seat_index,
        ante_opt_in: true,
    });
    let ok = evaluate_lobby_ante_consensus(true, &ante_seats).expect("valid seats");
    assert!(ok.ante_enabled);
    assert_eq!(ok.opted_in_count, 4);
    assert!(ok.starters_unloseable);
    assert!(ok.designs_unloseable);

    ante_seats[2].ante_opt_in = false;
    let declined = evaluate_lobby_ante_consensus(true, &ante_seats).expect("valid seats");
    assert!(!declined.ante_enabled);
    assert_eq!(declined.opted_in_count, 3);
    assert!(declined.starters_unloseable);
    assert!(declined.designs_unloseable);

    ante_seats[3].seat_index = 0;
    assert_eq!(
        evaluate_lobby_ante_consensus(true, &ante_seats),
        Err(LobbyAuditError::DuplicateSeat { seat_index: 0 })
    );
}
