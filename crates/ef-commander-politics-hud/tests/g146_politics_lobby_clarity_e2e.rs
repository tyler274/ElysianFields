#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-commander-politics-hud`:
//! control/C1/invisible/BiDi rejection in custom Rule-0 deal summaries,
//! deal duration bounds, and single-holder crown conservation.

use ef_commander_politics_hud::{
    DealKind, DealLedger, MAX_DEAL_DURATION_TURNS, PoliticsHudError, assign_crown_exclusive_pure,
    count_crown_holders_pure, validate_deal_duration_pure,
};

#[test]
fn custom_rule0_deal_rejects_control_c1_and_bidi_summaries() {
    let mut ledger = DealLedger::new(4);
    let ok = ledger.propose(
        0,
        1,
        DealKind::CustomRule0Deal {
            summary: "No fast mana before turn 4".to_owned(),
        },
        1,
    );
    assert!(ok.is_ok());

    for bad in [
        "",
        "   ",
        "bad\x00summary",
        "bad\nsummary",
        "bad\u{0085}summary",
        "bad\u{00AD}summary",
        "bad\u{200B}summary",
        "bad\u{202E}summary",
        "bad\u{2066}summary",
        "bad\u{FEFF}summary",
    ] {
        let err = ledger
            .propose(
                0,
                1,
                DealKind::CustomRule0Deal {
                    summary: bad.to_owned(),
                },
                1,
            )
            .expect_err("invalid summary must fail closed");
        assert_eq!(err, PoliticsHudError::EmptySummary);
    }
}

#[test]
fn deal_duration_and_crown_holder_conservation_hold() {
    assert!(validate_deal_duration_pure(0).is_err());
    assert!(validate_deal_duration_pure(1).is_ok());
    assert!(validate_deal_duration_pure(MAX_DEAL_DURATION_TURNS).is_ok());
    assert!(validate_deal_duration_pure(MAX_DEAL_DURATION_TURNS + 1).is_err());

    let mask = assign_crown_exclusive_pure(2, 4).expect("assign crown seat 2");
    assert_eq!(count_crown_holders_pure(mask), 1);
    assert_eq!(mask, 1u8 << 2);
}
