//! Extended QA tests for `ef-mtg-politics` covering CR 701.38 voting invariants,
//! turn-bounded deals and breach tracking, wager escrow quorum/fee bounds, and
//! deterministic settlement conservation.

#![forbid(unsafe_code)]

use ef_mtg_politics::{
    DealError, DealTerms, MAX_ENFORCEMENT_FEE_BPS, PoliticsBoard, VoteError, VoteProposal,
    VoteSession, VoteStyle, WAGER_BPS_DENOM, can_lock_escrow_quorum_pure,
    compute_enforcement_settlement_pure,
};
use ef_mtg_rules::PlayerId;

#[test]
fn apnap_voting_enforces_order_duplicates_ties_and_extra_votes() {
    let order = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let empty_prop = VoteProposal {
        id: "v0".to_owned(),
        title: "Empty".to_owned(),
        style: VoteStyle::WillOfTheCouncil,
        options: vec![],
    };
    assert!(matches!(
        VoteSession::new(empty_prop, order.clone()),
        Err(VoteError::EmptyOptions)
    ));

    let prop = VoteProposal {
        id: "v1".to_owned(),
        title: "Council's Judgment".to_owned(),
        style: VoteStyle::WillOfTheCouncil,
        options: vec!["Grace".to_owned(), "Condemnation".to_owned()],
    };
    assert!(matches!(
        VoteSession::new(prop.clone(), vec![]),
        Err(VoteError::EmptyTurnOrder)
    ));

    let mut session = VoteSession::new(prop, order).expect("valid vote session");
    assert!(matches!(
        session.cast_ballot(PlayerId(2), 0, 0),
        Err(VoteError::OutOfTurnOrder { .. })
    ));
    assert!(matches!(
        session.cast_ballot(PlayerId(1), 9, 0),
        Err(VoteError::InvalidOptionIndex { .. })
    ));

    // Player 1 casts 2 votes for option 0; players 2 and 3 vote option 1; player 4 votes 0.
    session.cast_ballot(PlayerId(1), 0, 1).expect("p1 ballot");
    assert!(matches!(
        session.cast_ballot(PlayerId(1), 0, 0),
        Err(VoteError::DuplicateBallot { .. })
    ));
    session.cast_ballot(PlayerId(2), 1, 0).expect("p2 ballot");
    session.cast_ballot(PlayerId(3), 1, 0).expect("p3 ballot");
    session.cast_ballot(PlayerId(4), 0, 0).expect("p4 ballot");

    let outcome = session.tally();
    assert_eq!(outcome.counts, vec![3, 2]);
    assert_eq!(outcome.winners, vec![0]);
    assert!(!outcome.is_tie);
}

#[test]
fn deals_enforce_self_deal_counterparty_and_party_guards() {
    let mut board = PoliticsBoard::new();
    assert!(matches!(
        board.propose_deal(
            PlayerId(1),
            PlayerId(1),
            DealTerms::NoAttackUntilTurn { until_turn: 4 },
            1,
        ),
        Err(DealError::SelfDeal { .. })
    ));

    let id = board
        .propose_deal(
            PlayerId(1),
            PlayerId(2),
            DealTerms::NoAttackUntilTurn { until_turn: 5 },
            2,
        )
        .expect("valid deal proposal");
    assert!(matches!(
        board.accept_deal(id, PlayerId(3)),
        Err(DealError::NotCounterparty { .. })
    ));
    board
        .accept_deal(id, PlayerId(2))
        .expect("counterparty accepts");
    assert!(matches!(
        board.report_breach(id, PlayerId(4), Some("bystander".to_owned())),
        Err(DealError::NotParty { .. })
    ));
    board
        .report_breach(id, PlayerId(1), Some("attacked early".to_owned()))
        .expect("party breach recorded");
    assert_eq!(board.breach_count(PlayerId(1)), 1);
}

#[test]
fn wager_quorum_and_fee_settlement_conserve_units() {
    // Participants mask is first arg, consent mask is second arg.
    assert!(!can_lock_escrow_quorum_pure(0b1111, 0b0111));
    assert!(can_lock_escrow_quorum_pure(0b1111, 0b1111));
    assert!(!can_lock_escrow_quorum_pure(0, 0));
    assert!(!can_lock_escrow_quorum_pure(0b0001, 0b0001));

    let (p2p_fee, p2p_payout) =
        compute_enforcement_settlement_pure(1_000, MAX_ENFORCEMENT_FEE_BPS, false);
    assert_eq!((p2p_fee, p2p_payout), (0, 1_000));

    let (fee, payout) = compute_enforcement_settlement_pure(1_000, MAX_ENFORCEMENT_FEE_BPS, true);
    assert_eq!(payout.saturating_add(fee), 1_000);

    let (clamped_fee, clamped_payout) =
        compute_enforcement_settlement_pure(1_000, WAGER_BPS_DENOM, true);
    assert_eq!(clamped_fee, fee);
    assert_eq!(clamped_payout.saturating_add(clamped_fee), 1_000);
}
