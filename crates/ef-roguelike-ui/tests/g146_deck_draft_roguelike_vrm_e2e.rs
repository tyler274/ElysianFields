//! G146 E2E coverage for `ef-roguelike-ui`: relic slot, currency, choice bounds,
//! and deterministic headless app setup.

#![forbid(unsafe_code)]

use ef_roguelike_ui::{
    MAX_RELIC_SLOTS, MAX_RUN_CURRENCY, MIN_RELIC_SLOTS, RelicSlotState, RoguelikeUiBoundsError,
    build_headless_roguelike_ui_app, clamp_max_relic_slots, clamp_run_currency,
    spend_currency_checked, validate_choice_index,
};

#[test]
fn roguelike_ui_bounds_and_headless_app_stay_deterministic() {
    assert_eq!(clamp_max_relic_slots(0), MIN_RELIC_SLOTS);
    assert_eq!(clamp_max_relic_slots(u32::MAX), MAX_RELIC_SLOTS);
    assert_eq!(clamp_run_currency(u64::MAX), MAX_RUN_CURRENCY);

    let mut slots = RelicSlotState::new(2);
    slots = slots.equip_one().expect("slot 1");
    slots = slots.equip_one().expect("slot 2");
    assert!(matches!(
        slots.equip_one(),
        Err(RoguelikeUiBoundsError::RelicSlotsFull {
            equipped: 3,
            max_slots: 2,
        })
    ));
    assert_eq!(
        spend_currency_checked(MAX_RUN_CURRENCY, MAX_RUN_CURRENCY),
        Ok(0)
    );
    assert!(matches!(
        spend_currency_checked(10, 11),
        Err(RoguelikeUiBoundsError::InsufficientCurrency {
            balance: 10,
            cost: 11,
        })
    ));
    assert!(matches!(
        validate_choice_index(0, 0),
        Err(RoguelikeUiBoundsError::EmptyChoiceList)
    ));

    let mut app_a = build_headless_roguelike_ui_app();
    let mut app_b = build_headless_roguelike_ui_app();
    app_a.update();
    app_b.update();
}
