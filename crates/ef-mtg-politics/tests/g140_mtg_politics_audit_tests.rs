#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-mtg-politics`.

use ef_mtg_politics::{
    AnteEscrowSession, AnteExtractionError, CardAsset, EscrowSessionStatus, ExtractionOutcome,
    PodSettlementOutcome, PoliticsBoard, RawGemLot, SeatInventory, VoteError, VoteProposal,
    VoteSession, VoteStyle, WagerEnforcementMode,
};
use ef_mtg_rules::PlayerId;

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

#[test]
fn vote_session_rejects_duplicate_players_in_apnap_order() {
    let proposal = VoteProposal {
        id: "dup-apnap".to_owned(),
        title: "Council Vote".to_owned(),
        style: VoteStyle::WillOfTheCouncil,
        options: vec!["A".to_owned(), "B".to_owned()],
    };
    let err = VoteSession::new(proposal, vec![P1, P2, P1])
        .expect_err("duplicate voter in APNAP order must fail");
    assert_eq!(err, VoteError::DuplicateBallot { player: P1 });
}

#[test]
fn escrow_add_seat_replacement_clears_consent_preventing_bait_and_switch() {
    let mut session = AnteEscrowSession::new(10, WagerEnforcementMode::PlayerNegotiated);

    let mut inv1 = SeatInventory::new(P1);
    inv1.add_gem_lot(RawGemLot::new_unextracted(1, "ruby", 1_000))
        .expect("add lot 1");
    let mut inv2 = SeatInventory::new(P2);
    inv2.add_card(CardAsset::new(2, "card-b", false, None))
        .expect("add card 2");

    session.add_seat(inv1).expect("add p1");
    session.add_seat(inv2).expect("add p2");
    session.pledge_stake(P1, [], [1], true).expect("pledge p1");
    session.pledge_stake(P2, [2], [], true).expect("pledge p2");
    session.set_seat_consent(P1, true).expect("re-consent p1");

    // Replacing P1's inventory with a lower-value lot clears everyone's consent.
    let mut swapped = SeatInventory::new(P1);
    swapped
        .add_gem_lot(RawGemLot::new_unextracted(1, "ruby", 1))
        .expect("add swapped lot");
    session.add_seat(swapped).expect("replace p1");
    assert!(session.opted_in_seats.is_empty());
    assert!(matches!(
        session.lock(),
        Err(AnteExtractionError::NonUnanimousConsent { .. })
    ));
}

#[test]
fn extraction_run_rejects_duplicate_outcome_entries_for_same_seat() {
    let mut session = AnteEscrowSession::new(11, WagerEnforcementMode::PlayerNegotiated);
    let mut inv1 = SeatInventory::new(P1);
    inv1.add_card(CardAsset::new(10, "card-a", false, None))
        .expect("add card 10");
    let mut inv2 = SeatInventory::new(P2);
    inv2.add_card(CardAsset::new(20, "card-b", false, None))
        .expect("add card 20");
    session.add_seat(inv1).expect("add p1");
    session.add_seat(inv2).expect("add p2");
    session.pledge_stake(P1, [10], [], true).expect("pledge p1");
    session.pledge_stake(P2, [20], [], true).expect("pledge p2");
    session.set_seat_consent(P1, true).expect("re-consent p1");
    session.lock().expect("lock");

    let mut board = PoliticsBoard::new();
    let err = session
        .settle_atomic(
            &mut board,
            PodSettlementOutcome::ExtractionRun {
                outcomes: vec![
                    ExtractionOutcome::Betrayal {
                        offender: P1,
                        salvage_to: Some(P2),
                        reason: "first".to_owned(),
                    },
                    ExtractionOutcome::Betrayal {
                        offender: P1,
                        salvage_to: Some(P2),
                        reason: "duplicate".to_owned(),
                    },
                ],
                salvage_recipient: Some(P2),
                turn_number: 5,
            },
        )
        .expect_err("duplicate seat outcome must fail atomically");

    assert!(matches!(
        err,
        AnteExtractionError::InvalidParticipant { player: P1, .. }
    ));
    assert_eq!(session.status, EscrowSessionStatus::Locked);
    assert_eq!(session.betrayal_score(P1), 0);
}
