use ef_mtg_politics::{
    DealError, DealStatus, DealTerms, GoadTracker, InitiativeError, InitiativeState, MonarchState,
    PoliticsBoard, RedactedZoneView, UndercityRoom, VoteError, VoteProposal, VoteSession,
    VoteStyle, redact_for_seat,
};
use ef_mtg_rules::{
    CardDefId, FormatRules, GameState, ObjectId, PlayerId, StackItem, StackItemKind, ZoneContents,
    ZoneId, ZoneKind,
};

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);
const P4: PlayerId = PlayerId(4);

#[test]
fn goad_filters_away_from_goader_and_falls_back_in_1v1() {
    let creature = ObjectId(10);
    let mut tracker = GoadTracker::new();

    // P1 goads P2's creature until P1's next turn.
    tracker.goad_creature(creature, P1, P1);
    assert!(tracker.must_attack(creature, P2));

    // In a 4-player pod, P2's creature must attack P3 or P4, never P1.
    let four_player_targets = tracker.valid_attack_targets(creature, P2, &[P1, P2, P3, P4]);
    assert_eq!(four_player_targets, vec![P3, P4]);

    // When only P1 remains (1v1 fallback), P2's creature is allowed to attack P1.
    let duel_targets = tracker.valid_attack_targets(creature, P2, &[P1]);
    assert_eq!(duel_targets, vec![P1]);
}

#[test]
fn goad_handles_multiple_goaders_and_turn_expiration() {
    let creature = ObjectId(22);
    let mut tracker = GoadTracker::new();

    tracker.goad_creature(creature, P1, P1);
    tracker.goad_creature(creature, P3, P3);

    // Only P4 is neither a goader nor the controller.
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &[P1, P3, P4]),
        vec![P4]
    );

    // If P4 is eliminated and only goaders remain, fall back to both goaders.
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &[P1, P3]),
        vec![P1, P3]
    );

    // P1's next turn expires P1's goad; P3's goad stays active.
    tracker.expire_for_turn(P1);
    assert!(tracker.must_attack(creature, P2));
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &[P1, P3, P4]),
        vec![P1, P4]
    );

    // P3's next turn expires the remaining goad.
    tracker.expire_for_turn(P3);
    assert!(!tracker.must_attack(creature, P2));
    assert_eq!(
        tracker.valid_attack_targets(creature, P2, &[P1, P3, P4]),
        vec![P1, P3, P4]
    );
}

#[test]
fn monarch_steal_on_combat_damage_and_end_step_draw() {
    let mut monarch = MonarchState::new();
    assert!(!monarch.draws_on_end_step(P1));

    monarch.claim(P1);
    assert_eq!(monarch.holder, Some(P1));
    assert!(monarch.draws_on_end_step(P1));
    assert!(!monarch.draws_on_end_step(P2));

    // Combat damage to a non-monarch player does not transfer the crown.
    assert!(!monarch.steal_on_combat_damage(P2, P3));
    assert_eq!(monarch.holder, Some(P1));

    // Combat damage to the monarch transfers the crown.
    assert!(monarch.steal_on_combat_damage(P4, P1));
    assert_eq!(monarch.holder, Some(P4));
    assert!(!monarch.draws_on_end_step(P1));
    assert!(monarch.draws_on_end_step(P4));
}

#[test]
fn initiative_steal_and_undercity_room_progression() {
    let mut initiative = InitiativeState::new();

    // Taking the initiative immediately ventures into SecretEntrance.
    let first_room = initiative.take_initiative(P1);
    assert_eq!(first_room, UndercityRoom::SecretEntrance);
    assert_eq!(initiative.holder, Some(P1));

    // Manual branch choice from SecretEntrance -> LostWell -> Arena.
    assert_eq!(
        initiative.venture_to(P1, UndercityRoom::LostWell),
        Ok(UndercityRoom::LostWell)
    );
    assert_eq!(
        initiative.venture_to(P1, UndercityRoom::Forge),
        Err(InitiativeError::InvalidTransition {
            from: UndercityRoom::LostWell,
            to: UndercityRoom::Forge,
        })
    );
    assert_eq!(
        initiative.venture_to(P1, UndercityRoom::Arena),
        Ok(UndercityRoom::Arena)
    );

    // Canonical progression finishes at ThroneOfTheDeadThree, then restarts at SecretEntrance.
    assert_eq!(
        initiative.venture_into_undercity(P1),
        UndercityRoom::Archives
    );
    let throne = initiative.venture_into_undercity(P1);
    assert_eq!(throne, UndercityRoom::ThroneOfTheDeadThree);
    assert!(throne.is_final());
    assert_eq!(
        initiative.venture_into_undercity(P1),
        UndercityRoom::SecretEntrance
    );

    // Stealing via combat damage transfers holder and immediately ventures attacker.
    assert_eq!(initiative.steal_on_combat_damage(P2, P3), None);
    assert_eq!(
        initiative.steal_on_combat_damage(P2, P1),
        Some(UndercityRoom::SecretEntrance)
    );
    assert_eq!(initiative.holder, Some(P2));
    assert_eq!(
        initiative.current_room(P2),
        Some(UndercityRoom::SecretEntrance)
    );
}

#[test]
fn will_of_the_council_tie_and_apnap_enforcement() {
    let proposal = VoteProposal {
        id: "vote-1".to_owned(),
        title: "Council's Judgment".to_owned(),
        style: VoteStyle::WillOfTheCouncil,
        options: vec!["Grace".to_owned(), "Condemnation".to_owned()],
    };
    let mut session = VoteSession::new(proposal, vec![P1, P2, P3, P4]).expect("valid session");

    // Out-of-turn vote is rejected.
    assert_eq!(
        session.cast_ballot(P2, 0, 0),
        Err(VoteError::OutOfTurnOrder {
            expected: P1,
            got: P2,
        })
    );

    session.cast_ballot(P1, 0, 0).expect("P1 votes Grace");
    session
        .cast_ballot(P2, 1, 0)
        .expect("P2 votes Condemnation");
    session.cast_ballot(P3, 0, 0).expect("P3 votes Grace");
    session
        .cast_ballot(P4, 1, 0)
        .expect("P4 votes Condemnation");
    assert!(session.is_complete());

    let outcome = session.tally();
    assert_eq!(outcome.counts, vec![2, 2]);
    assert_eq!(outcome.winners, vec![0, 1]);
    assert!(outcome.is_tie);
}

#[test]
fn councils_dilemma_counts_extra_votes() {
    let proposal = VoteProposal {
        id: "vote-2".to_owned(),
        title: "Expropriate".to_owned(),
        style: VoteStyle::CouncilsDilemma,
        options: vec!["Time".to_owned(), "Money".to_owned()],
    };
    let mut session = VoteSession::new(proposal, vec![P1, P2, P3]).expect("valid session");

    // P1 casts 1 base vote + 2 extra votes for Time.
    session.cast_ballot(P1, 0, 2).expect("P1 votes Time x3");
    session.cast_ballot(P2, 1, 0).expect("P2 votes Money");
    session.cast_ballot(P3, 1, 1).expect("P3 votes Money x2");

    let outcome = session.tally();
    assert_eq!(outcome.counts, vec![3, 3]);
    assert!(outcome.is_tie);

    // Separate test case for a decisive winner.
    let mut decisive = VoteSession::new(session.proposal.clone(), vec![P1, P2, P3])
        .expect("valid decisive session");
    decisive.cast_ballot(P1, 0, 1).expect("P1 Time x2");
    decisive.cast_ballot(P2, 0, 0).expect("P2 Time");
    decisive.cast_ballot(P3, 1, 0).expect("P3 Money");

    let decisive_outcome = decisive.tally();
    assert_eq!(decisive_outcome.counts, vec![3, 1]);
    assert_eq!(decisive_outcome.winners, vec![0]);
    assert!(!decisive_outcome.is_tie);
    assert_eq!(decisive_outcome.count_for(0), 3);
}

#[test]
fn deals_lifecycle_propose_accept_fulfill_and_break() {
    let mut board = PoliticsBoard::new();

    // Self-deals are forbidden.
    assert_eq!(
        board.propose_deal(P1, P1, DealTerms::NoAttackUntilTurn { until_turn: 5 }, 3),
        Err(DealError::SelfDeal { player: P1 })
    );

    let truce = board
        .propose_deal(P1, P2, DealTerms::NoAttackUntilTurn { until_turn: 6 }, 3)
        .expect("truce proposed");
    assert_eq!(
        board.get(truce).expect("deal exists").status,
        DealStatus::Proposed
    );

    // Only the counterparty may accept.
    assert_eq!(
        board.accept_deal(truce, P1),
        Err(DealError::NotCounterparty {
            id: truce,
            expected: P2,
            got: P1,
        })
    );
    board.accept_deal(truce, P2).expect("P2 accepts");
    assert_eq!(board.active_deals().len(), 1);

    board.fulfill_deal(truce).expect("truce fulfilled");
    assert_eq!(
        board.get(truce).expect("deal exists").status,
        DealStatus::Fulfilled
    );
    assert!(board.active_deals().is_empty());

    // Mutual vote deal that gets broken by the proposer.
    let pact = board
        .propose_deal(
            P1,
            P3,
            DealTerms::MutualVote {
                proposal_id: "vote-1".to_owned(),
                option_index: 0,
            },
            4,
        )
        .expect("pact proposed");
    board.accept_deal(pact, P3).expect("P3 accepts");
    board
        .report_breach(pact, P1, Some("voted option 1 instead".to_owned()))
        .expect("breach recorded");

    let broken = board.get(pact).expect("broken deal exists");
    assert_eq!(broken.status, DealStatus::Broken);
    assert_eq!(broken.breached_by, Some(P1));
    assert_eq!(board.breach_count(P1), 1);
    assert_eq!(board.breach_count(P3), 0);
}

#[test]
fn redaction_hides_opponent_hands_and_all_libraries_without_leaking_ids() {
    let mut state = GameState::new_game(FormatRules::Commander, vec![P1, P2, P3, P4])
        .expect("valid game state");

    let p1_hand_card = ObjectId(101);
    let p1_lib_card = ObjectId(102);
    let p2_hand_card = ObjectId(201);
    let p2_hand_card_2 = ObjectId(202);
    let p2_lib_card = ObjectId(203);
    let p2_grave_card = ObjectId(204);
    let shared_bf_card = ObjectId(301);
    let shared_exile_card = ObjectId(401);
    let p1_commander = ObjectId(501);
    let stack_spell = ObjectId(601);

    let mut p1_hand = ZoneContents::new(ZoneId(1), ZoneKind::Hand, Some(P1));
    p1_hand.push_top(p1_hand_card);
    let mut p1_lib = ZoneContents::new(ZoneId(2), ZoneKind::Library, Some(P1));
    p1_lib.push_top(p1_lib_card);
    let mut p1_cmd = ZoneContents::new(ZoneId(3), ZoneKind::Command, Some(P1));
    p1_cmd.push_top(p1_commander);

    let mut p2_hand = ZoneContents::new(ZoneId(4), ZoneKind::Hand, Some(P2));
    p2_hand.push_top(p2_hand_card);
    p2_hand.push_top(p2_hand_card_2);
    let mut p2_lib = ZoneContents::new(ZoneId(5), ZoneKind::Library, Some(P2));
    p2_lib.push_top(p2_lib_card);
    let mut p2_grave = ZoneContents::new(ZoneId(6), ZoneKind::Graveyard, Some(P2));
    p2_grave.push_top(p2_grave_card);

    let mut battlefield = ZoneContents::new(ZoneId(7), ZoneKind::Battlefield, None);
    battlefield.push_top(shared_bf_card);
    let mut exile = ZoneContents::new(ZoneId(8), ZoneKind::Exile, None);
    exile.push_top(shared_exile_card);

    for zone in [
        p1_hand,
        p1_lib,
        p1_cmd,
        p2_hand,
        p2_lib,
        p2_grave,
        battlefield,
        exile,
    ] {
        let _ = state.zones.insert(zone.id(), zone);
    }

    state.stack.push(StackItem {
        id: stack_spell,
        kind: StackItemKind::Spell {
            object_id: stack_spell,
            controller: P1,
            card_def_id: CardDefId::new("sol_ring"),
        },
    });

    let view = redact_for_seat(&state, P1);
    assert_eq!(view.viewer, P1);
    assert_eq!(view.active_player, P1);
    assert_eq!(view.priority_player, Some(P1));
    assert_eq!(view.stack, vec![stack_spell]);
    assert_eq!(view.battlefield, vec![shared_bf_card]);

    let p1_view = view
        .players
        .iter()
        .find(|p| p.player == P1)
        .expect("P1 view present");
    assert_eq!(p1_view.hand, RedactedZoneView::Public(vec![p1_hand_card]));
    assert_eq!(p1_view.library, RedactedZoneView::HiddenCount(1));
    assert_eq!(
        p1_view.command,
        RedactedZoneView::Public(vec![p1_commander])
    );
    assert_eq!(
        p1_view.exile,
        RedactedZoneView::Public(vec![shared_exile_card])
    );

    let p2_view = view
        .players
        .iter()
        .find(|p| p.player == P2)
        .expect("P2 view present");
    assert_eq!(p2_view.hand, RedactedZoneView::HiddenCount(2));
    assert_eq!(p2_view.library, RedactedZoneView::HiddenCount(1));
    assert_eq!(
        p2_view.graveyard,
        RedactedZoneView::Public(vec![p2_grave_card])
    );

    // Ensure secret IDs never appear anywhere in the serialized payload sent to P1.
    let serialized = serde_json::to_string(&view).expect("serialize redacted view");
    assert!(!serialized.contains("201"));
    assert!(!serialized.contains("202"));
    assert!(!serialized.contains("203"));
    assert!(!serialized.contains("102"));
    assert!(serialized.contains("101"));
}

#[test]
fn deterministic_serde_json_round_trip() {
    let mut goad = GoadTracker::new();
    goad.goad_creature(ObjectId(5), P1, P1);
    let goad_json = serde_json::to_string(&goad).expect("serialize goad");
    let goad_back: GoadTracker = serde_json::from_str(&goad_json).expect("deserialize goad");
    assert_eq!(goad, goad_back);

    let mut initiative = InitiativeState::new();
    let _ = initiative.take_initiative(P2);
    let init_json = serde_json::to_string(&initiative).expect("serialize initiative");
    let init_back: InitiativeState =
        serde_json::from_str(&init_json).expect("deserialize initiative");
    assert_eq!(initiative, init_back);

    let mut board = PoliticsBoard::new();
    let id = board
        .propose_deal(
            P1,
            P2,
            DealTerms::SparePermanent {
                permanent: ObjectId(99),
            },
            2,
        )
        .expect("propose deal");
    board.accept_deal(id, P2).expect("accept deal");
    let board_json = serde_json::to_string(&board).expect("serialize board");
    let board_back: PoliticsBoard = serde_json::from_str(&board_json).expect("deserialize board");
    assert_eq!(board, board_back);
    assert_eq!(
        serde_json::to_string(&board_back).expect("re-serialize"),
        board_json
    );
}
