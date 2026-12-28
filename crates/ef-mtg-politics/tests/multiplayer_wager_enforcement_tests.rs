//! Integration tests for multiplayer wager enforcement, starter/design immunity,
//! unanimous 4-seat consent quorum, NPC vs player-negotiated settlement conservation,
//! and bounded escrow capacity.

use ef_mtg_politics::{
    WagerEnforcementKind,
    multiplayer_wager_enforcement::{
        FOUR_SEAT_MASK, MAX_WAGER_ESCROW_SLOTS, MultiplayerWagerError, MultiplayerWagerLedger,
        WagerEscrowState, WagerStakeItem,
    },
};

fn stake(item_id: u64, owner_seat: u8, quantity: u32) -> WagerStakeItem {
    WagerStakeItem {
        item_id,
        owner_seat,
        is_starter_card: false,
        is_learned_design: false,
        quantity,
    }
}

#[test]
fn rejects_starter_cards_learned_designs_and_missing_unanimous_consent() {
    let mut ledger = MultiplayerWagerLedger::new();

    let mut starter = stake(1, 0, 1);
    starter.is_starter_card = true;
    assert_eq!(
        ledger.lock_escrow(
            1,
            WagerEnforcementKind::PlayerNegotiated,
            FOUR_SEAT_MASK,
            FOUR_SEAT_MASK,
            &[starter]
        ),
        Err(MultiplayerWagerError::StarterCardImmune { item_id: 1 })
    );

    let mut design = stake(2, 1, 1);
    design.is_learned_design = true;
    assert_eq!(
        ledger.lock_escrow(
            2,
            WagerEnforcementKind::NpcEnforced,
            FOUR_SEAT_MASK,
            FOUR_SEAT_MASK,
            &[design]
        ),
        Err(MultiplayerWagerError::LearnedDesignImmune { item_id: 2 })
    );

    // Seat 3 missing consent must fail closed.
    assert_eq!(
        ledger.lock_escrow(
            3,
            WagerEnforcementKind::PlayerNegotiated,
            FOUR_SEAT_MASK,
            0b0111,
            &[stake(3, 0, 10)]
        ),
        Err(MultiplayerWagerError::MissingUnanimousConsent)
    );
    assert!(ledger.is_empty());
}

#[test]
fn npc_vs_player_negotiated_settlement_conserves_items_and_prevents_double_settle() {
    let mut ledger = MultiplayerWagerLedger::new();
    let items = [stake(10, 0, 400), stake(11, 2, 603)];

    ledger
        .lock_escrow(
            100,
            WagerEnforcementKind::PlayerNegotiated,
            0b0101,
            0b0101,
            &items,
        )
        .expect("lock player negotiated");
    let (fee_p, pay_p) = ledger.settle_escrow(100, 0, 900).expect("settle player");
    assert_eq!(fee_p, 0);
    assert_eq!(pay_p, 1_003);
    assert_eq!(
        ledger.settle_escrow(100, 0, 0),
        Err(MultiplayerWagerError::AlreadySettled { escrow_id: 100 })
    );

    ledger
        .lock_escrow(
            101,
            WagerEnforcementKind::NpcEnforced,
            FOUR_SEAT_MASK,
            FOUR_SEAT_MASK,
            &items,
        )
        .expect("lock npc enforced");
    let (fee_n, pay_n) = ledger.settle_escrow(101, 2, 500).expect("settle npc");
    assert_eq!(fee_n + pay_n, 1_003);
    assert_eq!(fee_n, 50);
    assert_eq!(
        ledger.get(101).expect("slot").state,
        WagerEscrowState::Settled
    );
    assert_ne!(ledger.ledger_digest_64(), 0);
}

#[test]
fn enforces_escrow_capacity_cap_and_deterministic_ledger_digest() {
    let mut a = MultiplayerWagerLedger::new();
    let mut b = MultiplayerWagerLedger::new();

    for i in 0..(MAX_WAGER_ESCROW_SLOTS as u64) {
        a.lock_escrow(
            i,
            WagerEnforcementKind::EnvironmentalEnforced,
            0b0011,
            0b0011,
            &[stake(i, 0, 1)],
        )
        .expect("within cap");
    }
    for i in (0..(MAX_WAGER_ESCROW_SLOTS as u64)).rev() {
        b.lock_escrow(
            i,
            WagerEnforcementKind::EnvironmentalEnforced,
            0b0011,
            0b0011,
            &[stake(i, 0, 1)],
        )
        .expect("within cap");
    }

    assert_eq!(a.ledger_digest_64(), b.ledger_digest_64());
    assert_eq!(
        a.lock_escrow(
            999,
            WagerEnforcementKind::PlayerNegotiated,
            0b0011,
            0b0011,
            &[stake(999, 0, 1)]
        ),
        Err(MultiplayerWagerError::EscrowCapacityExceeded)
    );
}
