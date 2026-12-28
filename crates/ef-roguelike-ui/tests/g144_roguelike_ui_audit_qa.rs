#![forbid(unsafe_code)]

use ef_roguelike_ui::{
    MAX_RELIC_SLOTS, MAX_RUN_CURRENCY, MIN_RELIC_SLOTS, RelicSlotState, RoguelikeUiBoundsError,
    clamp_max_relic_slots, clamp_run_currency, spend_currency_checked, validate_choice_index,
};

#[test]
fn roguelike_ui_relic_slots_and_choice_indices_fail_closed() {
    assert_eq!(clamp_max_relic_slots(0), MIN_RELIC_SLOTS);
    assert_eq!(clamp_max_relic_slots(u32::MAX), MAX_RELIC_SLOTS);

    let full = RelicSlotState::new(1).equip_one().unwrap();
    assert!(matches!(
        full.equip_one(),
        Err(RoguelikeUiBoundsError::RelicSlotsFull {
            equipped: 2,
            max_slots: 1,
        })
    ));
    assert_eq!(
        validate_choice_index(0, 0),
        Err(RoguelikeUiBoundsError::EmptyChoiceList)
    );
    assert_eq!(
        validate_choice_index(3, 3),
        Err(RoguelikeUiBoundsError::ChoiceIndexOutOfBounds {
            index: 3,
            choice_count: 3,
        })
    );
}

#[test]
fn roguelike_ui_currency_spend_clamps_and_prevents_underflow() {
    assert_eq!(clamp_run_currency(u64::MAX), MAX_RUN_CURRENCY);
    assert_eq!(
        spend_currency_checked(50, 51),
        Err(RoguelikeUiBoundsError::InsufficientCurrency {
            balance: 50,
            cost: 51,
        })
    );
    assert_eq!(spend_currency_checked(120, 45), Ok(75));
}
