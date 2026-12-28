//! Integration tests for `ef_roguelike_ui::relic_slot_and_choice_bounds`.

use ef_roguelike_ui::{
    DEFAULT_MAX_RELIC_SLOTS, INTEREST_THRESHOLDS, MAX_INTEREST_THRESHOLD_COINS, MAX_RELIC_SLOTS,
    MAX_RUN_CURRENCY, MIN_RELIC_SLOTS, ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT, RelicSlotState,
    RoguelikeUiBoundsError, clamp_equipped_relics, clamp_max_relic_slots, clamp_run_currency,
    spend_currency_checked, spend_currency_saturating, validate_choice_index,
};

#[test]
fn relic_slot_capacity_and_choice_index_bounds_hold() {
    assert_eq!(ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        MAX_INTEREST_THRESHOLD_COINS,
        *INTEREST_THRESHOLDS.last().expect("non-empty thresholds")
    );
    assert_eq!(clamp_max_relic_slots(0), MIN_RELIC_SLOTS);
    assert_eq!(
        clamp_max_relic_slots(DEFAULT_MAX_RELIC_SLOTS),
        DEFAULT_MAX_RELIC_SLOTS
    );
    assert_eq!(clamp_max_relic_slots(u32::MAX), MAX_RELIC_SLOTS);
    assert_eq!(clamp_equipped_relics(99, 6), 6);

    let state = RelicSlotState::new(2);
    assert_eq!(
        state.unequip_one(),
        Err(RoguelikeUiBoundsError::NoRelicToUnequip)
    );
    let s1 = state.equip_one().expect("relic 1");
    let s2 = s1.equip_one().expect("relic 2");
    assert_eq!(
        s2.equip_one(),
        Err(RoguelikeUiBoundsError::RelicSlotsFull {
            equipped: 3,
            max_slots: 2,
        })
    );
    let s1_again = s2.unequip_one().expect("unequip relic");
    assert_eq!(s1_again.equipped, 1);

    assert_eq!(
        validate_choice_index(0, 0),
        Err(RoguelikeUiBoundsError::EmptyChoiceList)
    );
    assert_eq!(validate_choice_index(2, 3), Ok(2));
    assert_eq!(
        validate_choice_index(3, 3),
        Err(RoguelikeUiBoundsError::ChoiceIndexOutOfBounds {
            index: 3,
            choice_count: 3,
        })
    );
}

#[test]
fn run_currency_spend_guard_conserves_balance() {
    assert_eq!(clamp_run_currency(u64::MAX), MAX_RUN_CURRENCY);
    assert_eq!(spend_currency_checked(100, 40), Ok(60));
    assert_eq!(
        spend_currency_checked(30, 40),
        Err(RoguelikeUiBoundsError::InsufficientCurrency {
            balance: 30,
            cost: 40,
        })
    );
    assert_eq!(spend_currency_saturating(100, 40), (60, true));
    assert_eq!(spend_currency_saturating(30, 40), (30, false));
}
