use ef_mtg_politics::{
    BPS_SCALE, BindingTreatyWager, DealTerms, EscrowStakeRef, PoliticsBoard, TreatyWagerError,
    TreatyWagerStatus, WagerEnforcementKind, WagerEnforcementMode,
};
use ef_mtg_rules::PlayerId;

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

fn setup_active_deal(board: &mut PoliticsBoard) -> ef_mtg_politics::DealId {
    let deal_id = board
        .propose_deal(P1, P2, DealTerms::NoAttackUntilTurn { until_turn: 6 }, 2)
        .expect("propose deal");
    board.accept_deal(deal_id, P2).expect("accept deal");
    deal_id
}

#[test]
fn player_negotiated_wager_lock_breach_and_single_shot_guard() {
    let mut board = PoliticsBoard::new();
    let deal_id = setup_active_deal(&mut board);

    let mut wager = BindingTreatyWager::new(
        10,
        deal_id,
        WagerEnforcementMode::PlayerNegotiated,
        [
            EscrowStakeRef::new(100, P1, vec![1], vec![], false),
            EscrowStakeRef::new(100, P2, vec![2], vec![], true),
        ],
    );
    assert!(!wager.all_seats_opted_in());
    assert_eq!(
        wager.lock_escrow(&board),
        Err(TreatyWagerError::NonUnanimousConsent { seat: P1 })
    );

    wager.stakes.get_mut(&P1).expect("p1 stake").opted_in = true;
    assert!(wager.all_seats_opted_in());
    wager.lock_escrow(&board).expect("lock ok");
    assert_eq!(wager.status, TreatyWagerStatus::EscrowLocked);
    assert_eq!(
        wager.enforcement.kind(),
        WagerEnforcementKind::PlayerNegotiated
    );
    assert_eq!(wager.enforcement.broker_fee_bps(), 0);

    // Non-party cannot be penalized.
    assert_eq!(
        wager.enforce_breach(&mut board, P3, "intruder", 3),
        Err(TreatyWagerError::NotParty {
            deal_id,
            player: P3,
        })
    );

    let penalty = wager
        .enforce_breach(&mut board, P1, "attacked on turn 3", 3)
        .expect("breach penalty");
    assert_eq!(penalty.offender, P1);
    assert_eq!(penalty.beneficiary, Some(P2));
    assert_eq!(penalty.forfeited_card_ids, vec![1]);
    assert_eq!(penalty.broker_fee_bps, 0);
    assert_eq!(wager.status, TreatyWagerStatus::Breached);
    assert_eq!(board.breach_count(P1), 1);

    // Single-shot enforcement: second breach, fulfill, or refund fails closed.
    assert_eq!(
        wager.enforce_breach(&mut board, P2, "second breach", 4),
        Err(TreatyWagerError::AlreadySettled { wager_id: 10 })
    );
    assert_eq!(
        wager.refund(),
        Err(TreatyWagerError::AlreadySettled { wager_id: 10 })
    );
}

#[test]
fn npc_enforced_wager_clamps_broker_fee_and_fulfills_cleanly() {
    let mut board = PoliticsBoard::new();
    let deal_id = setup_active_deal(&mut board);

    let mode = WagerEnforcementMode::NpcEnforced {
        broker_id: "broker-jade".to_owned(),
        fee_bps: 15_000,
    };
    assert_eq!(mode.kind(), WagerEnforcementKind::NpcEnforced);
    assert_eq!(mode.broker_fee_bps(), BPS_SCALE);

    let mut wager = BindingTreatyWager::new(
        20,
        deal_id,
        mode,
        [
            EscrowStakeRef::new(200, P1, vec![11], vec![5], true),
            EscrowStakeRef::new(200, P2, vec![12], vec![6], true),
        ],
    );
    wager.lock_escrow(&board).expect("npc lock");
    let penalty = wager
        .enforce_breach(&mut board, P2, "broke spare permanent oath", 5)
        .expect("npc breach");
    assert_eq!(penalty.broker_fee_bps, BPS_SCALE);
    assert_eq!(penalty.beneficiary, Some(P1));
    assert_eq!(penalty.forfeited_card_ids, vec![12]);
    assert_eq!(penalty.forfeited_mineral_lot_ids, vec![6]);

    // Fulfill path on a separate active deal.
    let deal2 = board
        .propose_deal(P1, P2, DealTerms::NoAttackUntilTurn { until_turn: 9 }, 6)
        .expect("deal2");
    board.accept_deal(deal2, P2).expect("accept deal2");
    let mut clean = BindingTreatyWager::new(
        21,
        deal2,
        WagerEnforcementMode::NpcEnforced {
            broker_id: "broker-silver".to_owned(),
            fee_bps: 250,
        },
        [
            EscrowStakeRef::new(201, P1, vec![21], vec![], true),
            EscrowStakeRef::new(201, P2, vec![22], vec![], true),
        ],
    );
    clean.lock_escrow(&board).expect("lock clean");
    clean.fulfill(&mut board).expect("fulfill clean");
    assert_eq!(clean.status, TreatyWagerStatus::Fulfilled);
    assert_eq!(
        clean.fulfill(&mut board),
        Err(TreatyWagerError::AlreadySettled { wager_id: 21 })
    );
}

#[test]
fn environmental_enforced_wager_allows_single_seat_and_hazard_forfeiture() {
    let mut board = PoliticsBoard::new();
    let deal_id = setup_active_deal(&mut board);

    let mode = WagerEnforcementMode::EnvironmentalEnforced {
        hazard_id: "rift-storm".to_owned(),
        toll_label: "Planar Toll".to_owned(),
    };
    assert_eq!(mode.kind(), WagerEnforcementKind::EnvironmentalEnforced);
    assert_eq!(mode.required_seat_count(), 1);
    assert_eq!(mode.broker_fee_bps(), 0);

    let mut wager = BindingTreatyWager::new(
        30,
        deal_id,
        mode,
        [EscrowStakeRef::new(300, P1, vec![31], vec![9], true)],
    );
    wager.lock_escrow(&board).expect("environmental lock");

    let penalty = wager
        .enforce_breach(&mut board, P1, "failed environmental toll", 4)
        .expect("environmental breach");
    assert_eq!(penalty.beneficiary, None);
    assert_eq!(penalty.forfeited_card_ids, vec![31]);
    assert_eq!(penalty.forfeited_mineral_lot_ids, vec![9]);
    assert_eq!(penalty.broker_fee_bps, 0);

    let json = serde_json::to_string(&wager).expect("serialize wager");
    let decoded: BindingTreatyWager = serde_json::from_str(&json).expect("deserialize wager");
    assert_eq!(decoded, wager);
}
