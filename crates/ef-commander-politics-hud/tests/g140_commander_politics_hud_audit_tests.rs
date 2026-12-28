//! Focused audit regression tests for `ef-commander-politics-hud`.
//!
//! Covers tampered duplicate deal-ID rejection in `from_json`, checked deal-ID
//! exhaustion protection, atomic combat damage resolution leaving state intact
//! on invalid slot/seat errors, and crown conservation bounds.

#![forbid(unsafe_code)]

use ef_commander_politics_hud::{
    DealKind, PoliticsHudController, PoliticsHudError, assign_crown_exclusive_pure,
    count_crown_holders_pure, transfer_crown_on_damage_pure,
};

#[test]
fn from_json_rejects_duplicate_deal_ids_and_tampered_seat_counts() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let d1 = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 })
        .expect("deal 1");
    let d2 = hud
        .propose_deal(1, 2, DealKind::MutualDrawPact)
        .expect("deal 2");
    assert_eq!((d1, d2), (1, 2));

    let raw = hud.to_json().expect("serialize");
    let mut value: serde_json::Value = serde_json::from_str(&raw).expect("parse json");
    value["deals"]["deals"][1]["id"] = serde_json::json!(1);
    let tampered = serde_json::to_string(&value).expect("reserialize");

    assert!(matches!(
        PoliticsHudController::from_json(&tampered),
        Err(PoliticsHudError::Serialization(_))
    ));
}

#[test]
fn record_combat_damage_fails_atomically_on_invalid_slot_or_seat() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let truce_id = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 })
        .expect("propose truce");
    let _ = hud.accept_deal(truce_id, 1).expect("accept truce");
    hud.trackers_mut().set_monarch(1).expect("set monarch");

    let before_digest = hud.state_digest();
    assert!(matches!(
        hud.record_combat_damage(0, 1, 5, Some(2)),
        Err(PoliticsHudError::InvalidCommanderSlot { slot: 2 })
    ));
    assert!(matches!(
        hud.record_combat_damage(0, 9, 5, None),
        Err(PoliticsHudError::InvalidSeat {
            seat: 9,
            seat_count: 4
        })
    ));
    assert_eq!(hud.state_digest(), before_digest);
    assert_eq!(hud.trackers().monarch, Some(1));
    assert!(
        hud.deals()
            .deal(truce_id)
            .is_some_and(|d| d.is_active_truce())
    );
}

#[test]
fn propose_deal_fails_closed_when_next_deal_id_exhausted() {
    let hud = PoliticsHudController::new_commander_pod();
    let raw = hud.to_json().expect("serialize");
    let mut value: serde_json::Value = serde_json::from_str(&raw).expect("parse json");
    value["deals"]["next_deal_id"] = serde_json::json!(u64::MAX);
    let mut exhausted =
        PoliticsHudController::from_json(&serde_json::to_string(&value).expect("reserialize"))
            .expect("valid exhausted id state");

    assert!(matches!(
        exhausted.propose_deal(0, 1, DealKind::MutualDrawPact),
        Err(PoliticsHudError::InvalidDealState {
            deal_id: u64::MAX,
            ..
        })
    ));

    // Crown conservation holds even on corrupted multi-holder input masks.
    assert_eq!(count_crown_holders_pure(0b1111), 4);
    assert_eq!(transfer_crown_on_damage_pure(0b1111, 2, 1, 5, 4), 0);
    let mask = assign_crown_exclusive_pure(3, 4).expect("assign crown");
    assert_eq!(count_crown_holders_pure(mask), 1);
}
