//! Targeted regression tests for `ef_pvpve_betrayal_engine` audit hardening.

#![forbid(unsafe_code)]

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    BetrayalPlan, ESCROW_SEAT_COUNT, EscrowSettlementError, PvPvERaidSession, RaidError,
    SeatEscrowLedger, arm_betrayal_plan, settle_pod_betrayal_escrow,
};
use ef_roguelike_pvpve::{BetrayalLobbyRule, DEFAULT_EXTRACTION_STASH_TARGET};

fn enabled_rule() -> BetrayalLobbyRule {
    BetrayalLobbyRule::PvPvEBetrayalEnabled {
        extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
        max_syndicate_size: 2,
    }
}

#[test]
fn new_raid_rejects_u32_gold_pool_overflow_fail_closed() {
    let err = PvPvERaidSession::new(
        "overflow-pod",
        vec![PlayerId(1), PlayerId(2)],
        enabled_rule(),
        "Boss",
        100,
        u32::MAX / 2,
        200,
    )
    .expect_err("overflowing starting gold pool must fail closed");
    assert!(matches!(
        err,
        RaidError::EconomyConservationViolation {
            resource: "gold",
            ..
        }
    ));
    assert!(err.to_string().is_ascii());
}

#[test]
fn arm_betrayal_rejects_whitespace_only_secret_token() {
    let mut session = PvPvERaidSession::new(
        "ws-token-pod",
        vec![PlayerId(1), PlayerId(2), PlayerId(3)],
        enabled_rule(),
        "Boss",
        120,
        50,
        100,
    )
    .expect("valid session");
    session.start_boss_fight().expect("start");
    let plan = BetrayalPlan::new(PlayerId(1), 50, "aha-cue").expect("valid plan");
    let err = arm_betrayal_plan(&mut session, plan, "   \t\n")
        .expect_err("whitespace-only secret token must fail closed");
    assert!(matches!(
        err,
        RaidError::InvalidSecretToken {
            player_id: PlayerId(1)
        }
    ));
}

#[test]
fn escrow_settlement_enforces_unanimous_ante_and_protects_starter_assets() {
    let mut seats = [
        SeatEscrowLedger::new(0),
        SeatEscrowLedger::new(1),
        SeatEscrowLedger::new(2),
        SeatEscrowLedger::new(3),
    ];
    for seat in &mut seats {
        seat.ante_opt_in = true;
        seat.pending_satchel_units = 25;
        seat.learned_designs_count = 4;
    }
    seats[3].ante_opt_in = false;

    let err = settle_pod_betrayal_escrow("escrow-1", true, Some(0), 0, seats)
        .expect_err("non-unanimous ante must fail closed");
    assert!(matches!(
        err,
        EscrowSettlementError::NonUnanimousAnteOptIn {
            opted_in_seats: 3,
            required_seats: 4
        }
    ));

    seats[3].ante_opt_in = true;
    let receipt =
        settle_pod_betrayal_escrow("escrow-1", true, Some(0), 0, seats).expect("settle succeeds");
    assert!(receipt.loot_conserved);
    assert_eq!(receipt.total_starter_cards_lost, 0);
    assert_eq!(receipt.total_banked_stash_lost, 0);
    assert_eq!(receipt.total_learned_designs_lost, 0);
    assert_eq!(receipt.post_seats.len(), ESCROW_SEAT_COUNT);
    assert!(receipt.settlement_digest.is_ascii());
}
