#![forbid(unsafe_code)]
//! Security, fog-of-war redaction, overflow, and bounds audit tests for `ef-roguelike-ui`.

use ef_roguelike_pvpve::{
    BetrayalLobbyRule, PvPvERaidState, RedactedAllegianceView, SuspicionTier, redact_pvpve_for_seat,
};
use ef_roguelike_ui::{
    ExtractionBarStatus, InterestBreakpoint, InterestCapState, MAX_RELIC_SLOTS, MIN_RELIC_SLOTS,
    RelicSlotState, RoguelikeUiBoundsError, SeatDisplayRole, TrashyRaccoonHudModel,
    clamp_max_relic_slots,
};
use serde::de::DeserializeOwned;

fn seat_id<T: DeserializeOwned>(raw: u32) -> T {
    serde_json::from_value(serde_json::Value::from(raw))
        .expect("PlayerId deserializes from integer seat ID")
}

#[test]
fn tampered_cross_seat_covert_view_is_downgraded_and_never_leaks() {
    let raid = PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: 100,
            max_syndicate_size: 2,
        },
        [seat_id(0), seat_id(1)],
        80,
        100,
    );
    let viewer = seat_id(0);
    let mut tampered = redact_pvpve_for_seat(&raid, viewer);
    let opponent_key = *tampered
        .seats
        .keys()
        .find(|p| p.0 == 1)
        .expect("opponent seat present");

    // Simulate a tampered/misconstructed RedactedPvPvEView carrying opponent covert secrets.
    tampered.seats.insert(
        opponent_key,
        RedactedAllegianceView::SelfCovertRaccoon {
            suspicion: 77,
            suspicion_tier: SuspicionTier::Shifty,
            stolen_gold: 42,
            contraband_curios: vec!["secret-crowbar".to_owned()],
        },
    );

    let hud = TrashyRaccoonHudModel::from_redacted_view(&tampered);
    let seat_1 = hud
        .seats
        .iter()
        .find(|seat| seat.seat_id == 1)
        .expect("seat 1 card present");
    assert_eq!(
        seat_1.role,
        SeatDisplayRole::LoyalistOrUnproven {
            suspicion_tier: SuspicionTier::Shifty
        }
    );
    assert_eq!(hud.extraction_progress.current_stash, 0);
    assert_eq!(hud.extraction_progress.percent_complete, 0);

    let node = hud.to_accesskit_node();
    let description = node.description().unwrap_or_default();
    assert!(!description.contains("covert"));
    assert!(!description.contains("77"));
    assert!(!description.contains("42g"));
    assert!(!description.contains("secret-crowbar"));
}

#[test]
fn self_covert_view_remains_intact_and_extraction_progress_saturates_without_overflow() {
    let raid = PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: 100,
            max_syndicate_size: 2,
        },
        [seat_id(0), seat_id(1)],
        80,
        100,
    );
    let viewer = seat_id(0);
    let mut view = redact_pvpve_for_seat(&raid, viewer);
    let self_key = *view
        .seats
        .keys()
        .find(|p| p.0 == 0)
        .expect("viewer seat present");

    view.seats.insert(
        self_key,
        RedactedAllegianceView::SelfCovertRaccoon {
            suspicion: 55,
            suspicion_tier: SuspicionTier::Shifty,
            stolen_gold: u32::MAX - 5,
            contraband_curios: vec!["curio-a".to_owned(), "curio-b".to_owned()],
        },
    );

    let hud = TrashyRaccoonHudModel::from_redacted_view(&view);
    let seat_0 = hud
        .seats
        .iter()
        .find(|seat| seat.seat_id == 0)
        .expect("seat 0 card present");
    assert!(matches!(
        seat_0.role,
        SeatDisplayRole::SelfCovertRaccoon {
            suspicion: 55,
            stolen_gold,
            ..
        } if stolen_gold == u32::MAX - 5
    ));
    assert_eq!(hud.extraction_progress.current_stash, u32::MAX);
    assert_eq!(hud.extraction_progress.percent_complete, 100);
    assert_eq!(
        hud.extraction_progress.status,
        ExtractionBarStatus::ReadyToExtract
    );
}

#[test]
fn interest_breakpoint_and_relic_slot_boundaries_never_overflow() {
    let zero_cap = InterestBreakpoint::compute(100, 0);
    assert_eq!(zero_cap.interest_earned, 0);
    assert_eq!(zero_cap.cap_state, InterestCapState::AtCap);
    assert_eq!(zero_cap.next_breakpoint_gold, None);
    assert_eq!(zero_cap.gold_to_next_breakpoint, None);

    let max_gold = InterestBreakpoint::compute(u32::MAX, u32::MAX);
    assert_eq!(max_gold.interest_earned, u32::MAX / 10);
    assert_eq!(max_gold.cap_state, InterestCapState::BelowCap);
    assert!(max_gold.next_breakpoint_gold.is_some());

    assert_eq!(clamp_max_relic_slots(0), MIN_RELIC_SLOTS);
    assert_eq!(clamp_max_relic_slots(u32::MAX), MAX_RELIC_SLOTS);

    let single_slot = RelicSlotState::new(0);
    assert_eq!(single_slot.max_slots, MIN_RELIC_SLOTS);
    assert_eq!(
        single_slot.unequip_one(),
        Err(RoguelikeUiBoundsError::NoRelicToUnequip)
    );
    let full = single_slot.equip_one().expect("equip slot 1");
    assert_eq!(
        full.equip_one(),
        Err(RoguelikeUiBoundsError::RelicSlotsFull {
            equipped: 2,
            max_slots: 1,
        })
    );
}
