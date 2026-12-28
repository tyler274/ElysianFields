//! G148.9 E2E tests for `ef-mtg-politics`: APNAP Will of the Council and
//! Council's Dilemma voting tally resolver with extra-vote modifiers,
//! controller override, tie-breaking, and deterministic FNV-1a digest.

#![forbid(unsafe_code)]

use ef_mtg_politics::voting::{VoteError, VoteProposal, VoteStyle, resolve_vote_with_modifiers};
use ef_mtg_rules::PlayerId;

#[test]
fn voting_resolver_enforces_apnap_extra_votes_ties_and_deterministic_digest() {
    let order = vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
    let prop_wotc = VoteProposal {
        id: "vote-wotc-1".to_owned(),
        title: "Time or Money".to_owned(),
        style: VoteStyle::WillOfTheCouncil,
        options: vec!["Time".to_owned(), "Money".to_owned()],
    };

    // Tie with extra vote modifier (0:1, 1:1+1=2, 2:0, 3:0 -> 2 vs 2 tie).
    let r1 = resolve_vote_with_modifiers(
        prop_wotc.clone(),
        order.clone(),
        &[
            (PlayerId(0), 0),
            (PlayerId(1), 0),
            (PlayerId(2), 1),
            (PlayerId(3), 1),
        ],
        &[(PlayerId(2), 1)],
        None,
    )
    .expect("wotc vote");
    let r2 = resolve_vote_with_modifiers(
        prop_wotc.clone(),
        order.clone(),
        &[
            (PlayerId(0), 0),
            (PlayerId(1), 0),
            (PlayerId(2), 1),
            (PlayerId(3), 1),
        ],
        &[(PlayerId(2), 1)],
        None,
    )
    .expect("wotc vote repeat");
    assert_eq!(r1.vote_digest_fnv1a, r2.vote_digest_fnv1a);
    assert_eq!(r1.outcome.counts, vec![2, 3]);
    assert_eq!(r1.outcome.winners, vec![1]);
    assert_eq!(r1.resolved_winner, Some(1));
    assert_eq!(r1.total_votes, 5);

    // Will of the Council exact tie keeps resolved_winner == None and both winners.
    let tie = resolve_vote_with_modifiers(
        prop_wotc.clone(),
        order.clone(),
        &[
            (PlayerId(0), 0),
            (PlayerId(1), 0),
            (PlayerId(2), 1),
            (PlayerId(3), 1),
        ],
        &[],
        None,
    )
    .expect("wotc tie");
    assert!(tie.outcome.is_tie);
    assert_eq!(tie.outcome.winners, vec![0, 1]);
    assert_eq!(tie.resolved_winner, None);

    // Council's Dilemma tie deterministically breaks to lowest option index.
    let prop_cd = VoteProposal {
        id: "vote-cd-1".to_owned(),
        title: "Treasure or Clue".to_owned(),
        style: VoteStyle::CouncilsDilemma,
        options: vec!["Treasure".to_owned(), "Clue".to_owned()],
    };
    let cd_tie = resolve_vote_with_modifiers(
        prop_cd,
        order.clone(),
        &[
            (PlayerId(0), 0),
            (PlayerId(1), 1),
            (PlayerId(2), 0),
            (PlayerId(3), 1),
        ],
        &[],
        None,
    )
    .expect("cd tie");
    assert!(cd_tie.outcome.is_tie);
    assert_eq!(cd_tie.resolved_winner, Some(0));

    // Illusion of Choice override directs all ballots to option 1.
    let overridden = resolve_vote_with_modifiers(
        prop_wotc.clone(),
        order.clone(),
        &[
            (PlayerId(0), 0),
            (PlayerId(1), 0),
            (PlayerId(2), 0),
            (PlayerId(3), 0),
        ],
        &[],
        Some(1),
    )
    .expect("override vote");
    assert_eq!(overridden.outcome.counts, vec![0, 4]);
    assert_eq!(overridden.resolved_winner, Some(1));

    // Out-of-order APNAP submission fails closed.
    let err = resolve_vote_with_modifiers(
        prop_wotc,
        order,
        &[(PlayerId(1), 0), (PlayerId(0), 1)],
        &[],
        None,
    );
    assert!(matches!(err, Err(VoteError::OutOfTurnOrder { .. })));
}
