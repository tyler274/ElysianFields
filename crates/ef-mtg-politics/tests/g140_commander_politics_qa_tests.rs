//! Integration QA for Commander politics: single-holder Monarch transfer,
//! Goad forced-attack restrictions, turn-bounded truce deals, and deterministic
//! 4-seat voting tie resolution.

use ef_mtg_politics::{
    DealError, DealStatus, DealTerms, GoadTracker, MonarchState, PoliticsBoard, VoteError,
    VoteProposal, VoteSession, VoteStyle,
};
use ef_mtg_rules::{ObjectId, PlayerId};

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);
const P4: PlayerId = PlayerId(4);
const POD: [PlayerId; 4] = [P1, P2, P3, P4];

fn count_monarch_holders(state: &MonarchState, seats: &[PlayerId]) -> usize {
    seats
        .iter()
        .filter(|&&seat| state.draws_on_end_step(seat))
        .count()
}

#[test]
fn monarch_crown_maintains_at_most_one_holder_across_transfers_and_clear() {
    let mut monarch = MonarchState::new();
    assert_eq!(count_monarch_holders(&monarch, &POD), 0);
    assert_eq!(monarch.holder, None);

    monarch.claim(P1);
    assert_eq!(count_monarch_holders(&monarch, &POD), 1);
    assert_eq!(monarch.holder, Some(P1));

    // Damaging non-monarch seats must not transfer or duplicate the crown.
    assert!(!monarch.steal_on_combat_damage(P2, P3));
    assert!(!monarch.steal_on_combat_damage(P4, P2));
    assert_eq!(monarch.holder, Some(P1));
    assert_eq!(count_monarch_holders(&monarch, &POD), 1);

    // Sequential steals around the entire 4-seat pod preserve strict single-holder invariant.
    for (attacker, expected_defender) in [(P2, P1), (P3, P2), (P4, P3), (P1, P4)] {
        assert!(monarch.steal_on_combat_damage(attacker, expected_defender));
        assert_eq!(monarch.holder, Some(attacker));
        assert_eq!(count_monarch_holders(&monarch, &POD), 1);
    }

    // Re-claiming transfers cleanly without duplicating holders.
    monarch.claim(P3);
    assert_eq!(monarch.holder, Some(P3));
    assert_eq!(count_monarch_holders(&monarch, &POD), 1);

    monarch.clear();
    assert_eq!(monarch.holder, None);
    assert_eq!(count_monarch_holders(&monarch, &POD), 0);
}

#[test]
fn goad_enforces_forced_attack_excludes_goader_and_expires_cleanly() {
    let creature = ObjectId(77);
    let mut tracker = GoadTracker::new();

    // Self-goad does not compel attacking.
    tracker.goad_creature(creature, P2, P2);
    assert!(!tracker.must_attack(creature, P2));
    tracker.expire_for_turn(P2);

    // P1 goads P2's creature: must attack P3 or P4, never P1 (or self P2).
    tracker.goad_creature(creature, P1, P1);
    // Duplicate goad entry is idempotent.
    tracker.goad_creature(creature, P1, P1);
    assert_eq!(tracker.entries_for(creature).len(), 1);
    assert!(tracker.must_attack(creature, P2));
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &POD),
        vec![P3, P4]
    );

    // P3 also goads: only P4 remains valid while P4 is alive.
    tracker.goad_creature(creature, P3, P3);
    assert_eq!(tracker.valid_attack_targets(creature, P2, &POD), vec![P4]);
    // 1v1 fallback when only goaders remain.
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &[P1, P2, P3]),
        vec![P1, P3]
    );

    // Expiring P1 restores P1 as legal while P3 remains excluded.
    tracker.expire_for_turn(P1);
    assert!(tracker.must_attack(creature, P2));
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &POD),
        vec![P1, P4]
    );

    // Expiring P3 clears goad entirely.
    tracker.expire_for_turn(P3);
    assert!(!tracker.must_attack(creature, P2));
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &POD),
        vec![P1, P3, P4]
    );
}

#[test]
fn truce_deals_enforce_lifecycle_fulfillment_expiry_and_breach_tracking() {
    let mut board = PoliticsBoard::new();

    // Self-deals fail closed.
    assert_eq!(
        board.propose_deal(P1, P1, DealTerms::NoAttackUntilTurn { until_turn: 4 }, 1),
        Err(DealError::SelfDeal { player: P1 })
    );

    let truce_id = board
        .propose_deal(P1, P2, DealTerms::NoAttackUntilTurn { until_turn: 5 }, 2)
        .expect("truce proposal");
    assert_eq!(
        board.get(truce_id).expect("deal exists").status,
        DealStatus::Proposed
    );

    // Only the counterparty may accept.
    assert!(board.accept_deal(truce_id, P3).is_err());
    board.accept_deal(truce_id, P2).expect("P2 accepts truce");
    assert_eq!(board.active_deals().len(), 1);
    assert_eq!(
        board.get(truce_id).expect("deal exists").status,
        DealStatus::Active
    );

    // Simulate truce expiry at end of turn 5 by fulfilling the deal.
    board.fulfill_deal(truce_id).expect("truce fulfilled");
    assert!(board.active_deals().is_empty());
    assert_eq!(
        board.get(truce_id).expect("deal exists").status,
        DealStatus::Fulfilled
    );
    assert_eq!(board.breach_count(P1), 0);

    // Second truce breached by P3 records breach attribution accurately.
    let pact_id = board
        .propose_deal(P3, P4, DealTerms::NoAttackUntilTurn { until_turn: 8 }, 5)
        .expect("second truce");
    board.accept_deal(pact_id, P4).expect("P4 accepts pact");
    board
        .report_breach(pact_id, P3, Some("attacked through truce".to_owned()))
        .expect("breach recorded");
    assert_eq!(
        board.get(pact_id).expect("deal exists").status,
        DealStatus::Broken
    );
    assert_eq!(board.breach_count(P3), 1);
    assert_eq!(board.breach_count(P4), 0);
}

#[test]
fn four_seat_voting_resolves_ties_and_extra_votes_deterministically() {
    let proposal = VoteProposal {
        id: "council_time_or_money".to_owned(),
        title: "Expropriate".to_owned(),
        style: VoteStyle::WillOfTheCouncil,
        options: vec!["Time".to_owned(), "Money".to_owned()],
    };

    // Strict APNAP order and exact 2-2 tie detection.
    let mut tie_session =
        VoteSession::new(proposal.clone(), POD.to_vec()).expect("valid 4-seat vote");
    assert_eq!(tie_session.next_voter(), Some(P1));
    assert_eq!(
        tie_session.cast_ballot(P2, 0, 0),
        Err(VoteError::OutOfTurnOrder {
            expected: P1,
            got: P2,
        })
    );
    assert_eq!(
        tie_session.cast_ballot(P1, 2, 0),
        Err(VoteError::InvalidOptionIndex {
            index: 2,
            option_count: 2,
        })
    );

    tie_session.cast_ballot(P1, 0, 0).expect("P1 votes 0");
    tie_session.cast_ballot(P2, 1, 0).expect("P2 votes 1");
    tie_session.cast_ballot(P3, 0, 0).expect("P3 votes 0");
    tie_session.cast_ballot(P4, 1, 0).expect("P4 votes 1");
    assert!(tie_session.is_complete());

    let outcome = tie_session.tally();
    assert_eq!(outcome.counts, vec![2, 2]);
    assert_eq!(outcome.count_for(0), 2);
    assert_eq!(outcome.count_for(1), 2);
    assert_eq!(outcome.count_for(99), 0);
    assert!(outcome.is_tie);
    assert_eq!(outcome.winners, vec![0, 1]);

    // Extra ballot weight breaks the tie deterministically for option 1.
    let mut weighted = VoteSession::new(proposal, POD.to_vec()).expect("valid weighted vote");
    weighted.cast_ballot(P1, 0, 0).expect("P1 votes 0");
    weighted.cast_ballot(P2, 1, 1).expect("P2 votes 1 (+1)");
    weighted.cast_ballot(P3, 0, 0).expect("P3 votes 0");
    weighted.cast_ballot(P4, 1, 0).expect("P4 votes 1");
    let weighted_outcome = weighted.tally();
    assert_eq!(weighted_outcome.counts, vec![2, 3]);
    assert!(!weighted_outcome.is_tie);
    assert_eq!(weighted_outcome.winners, vec![1]);
}
