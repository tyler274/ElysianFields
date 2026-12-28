#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-pvpve-betrayal-engine`:
//! starter-deck and learned-design immunity during betrayal/extraction,
//! unanimous 4-seat Ante opt-in gate, and control/C1/BiDi rejection on
//! betrayal secret tokens.

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    BetrayalPlan, EscrowSlotClass, PvPvERaidSession, RaidError, SeatEscrowLedger,
    arm_betrayal_plan, check_unanimous_ante_gate, resolve_loot_attempt_pure,
};
use ef_roguelike_pvpve::BetrayalLobbyRule;

#[test]
fn betrayal_escrow_protects_starters_designs_and_enforces_unanimous_ante() {
    assert!(!EscrowSlotClass::StarterDeckProtected.can_be_looted());
    assert!(!EscrowSlotClass::BankedStashProtected.can_be_looted());
    assert!(!EscrowSlotClass::LearnedDesignProtected.can_be_looted());
    assert!(EscrowSlotClass::RaidSatchelPending.can_be_looted());

    let starter_res = resolve_loot_attempt_pure(EscrowSlotClass::StarterDeckProtected, 100, 100);
    assert!(starter_res.blocked_by_protection);
    assert_eq!(starter_res.units_looted, 0);

    let design_res = resolve_loot_attempt_pure(EscrowSlotClass::LearnedDesignProtected, 5, 5);
    assert!(design_res.blocked_by_protection);
    assert_eq!(design_res.units_looted, 0);

    let pending_res = resolve_loot_attempt_pure(EscrowSlotClass::RaidSatchelPending, 42, 30);
    assert!(!pending_res.blocked_by_protection);
    assert_eq!(pending_res.units_looted, 30);

    let mut partial = [
        SeatEscrowLedger::new(0),
        SeatEscrowLedger::new(1),
        SeatEscrowLedger::new(2),
        SeatEscrowLedger::new(3),
    ];
    for s in partial.iter_mut().take(3) {
        s.ante_opt_in = true;
    }
    assert!(!check_unanimous_ante_gate(&partial));
    partial[3].ante_opt_in = true;
    assert!(check_unanimous_ante_gate(&partial));
}

#[test]
fn arm_betrayal_plan_rejects_control_c1_and_bidi_tokens() {
    let seats = vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut session = PvPvERaidSession::new(
        "g146-betrayal",
        seats,
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: 500,
            max_syndicate_size: 2,
        },
        "Cocolia, Mother of Deception",
        100,
        20,
        200,
    )
    .expect("create session");

    for bad in [
        "",
        "   ",
        "tok\x00x",
        "tok\nx",
        "tok\u{0085}x",
        "tok\u{00AD}x",
        "tok\u{200B}x",
        "tok\u{202E}x",
        "tok\u{2066}x",
        "tok\u{FEFF}x",
    ] {
        let plan = BetrayalPlan::new(PlayerId(1), 40, "ambush").expect("valid plan");
        let err = arm_betrayal_plan(&mut session, plan, bad)
            .expect_err("invalid secret token must fail closed");
        assert!(matches!(err, RaidError::InvalidSecretToken { .. }));
    }
}
