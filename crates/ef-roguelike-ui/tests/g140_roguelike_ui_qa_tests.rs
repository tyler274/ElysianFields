//! Integration QA tests for `ef-roguelike-ui` covering relic slot caps,
//! choice index bounds, currency spend conservation, and pure-ASCII HUD
//! snapshot invariants.

#![forbid(unsafe_code)]

use accesskit::Node as AccessKitNode;
use ef_currency_wars::{
    CurrencyBoard, EconomyWallet, OfferState, ShopLockState, ShopOffer, StarRank, StreakState,
    UnitPosition, default_unit_pool,
};
use ef_mtg_tutorial::GuidanceLevel;
use ef_roguelike_ui::{
    CurrencyShopViewModel, DEFAULT_MAX_RELIC_SLOTS, INTEREST_THRESHOLDS,
    MAX_INTEREST_THRESHOLD_COINS, MAX_RELIC_SLOTS, MAX_RUN_CURRENCY, MIN_RELIC_SLOTS,
    ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT, RelicSlotState, RoguelikeOnboardingHints,
    RoguelikeUiBoundsError, RoguelikeUiConfig, RoguelikeUiState, build_headless_roguelike_ui_app,
    clamp_equipped_relics, clamp_max_relic_slots, clamp_run_currency, clamp_u32, clamp_u64,
    spend_currency_checked, spend_currency_saturating, validate_choice_index,
};

fn assert_accesskit_ascii(label: &str, node: &AccessKitNode) {
    if let Some(text) = node.label() {
        assert!(text.is_ascii(), "{label}.label must be pure ASCII");
    }
    if let Some(text) = node.description() {
        assert!(text.is_ascii(), "{label}.description must be pure ASCII");
    }
    if let Some(text) = node.value() {
        assert!(text.is_ascii(), "{label}.value must be pure ASCII");
    }
}

#[test]
fn relic_slot_full_equip_unequip_cycle_and_choice_boundaries() {
    const {
        assert!(ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT == 2);
        assert!(MIN_RELIC_SLOTS >= 1);
        assert!(DEFAULT_MAX_RELIC_SLOTS >= MIN_RELIC_SLOTS);
        assert!(MAX_RELIC_SLOTS >= DEFAULT_MAX_RELIC_SLOTS);
        assert!(!INTEREST_THRESHOLDS.is_empty());
        assert!(MAX_INTEREST_THRESHOLD_COINS == INTEREST_THRESHOLDS[INTEREST_THRESHOLDS.len() - 1]);
    }

    assert_eq!(clamp_u32(5, 10, 20), 10);
    assert_eq!(clamp_u32(15, 10, 20), 15);
    assert_eq!(clamp_u32(25, 10, 20), 20);
    assert_eq!(clamp_u64(5, 10, 20), 10);
    assert_eq!(clamp_u64(15, 10, 20), 15);
    assert_eq!(clamp_u64(25, 10, 20), 20);

    for raw in [0, 1, DEFAULT_MAX_RELIC_SLOTS, MAX_RELIC_SLOTS, u32::MAX] {
        let clamped = clamp_max_relic_slots(raw);
        assert!((MIN_RELIC_SLOTS..=MAX_RELIC_SLOTS).contains(&clamped));
        assert_eq!(clamp_max_relic_slots(clamped), clamped);
        assert_eq!(clamp_equipped_relics(0, raw), 0);
        assert_eq!(clamp_equipped_relics(clamped, raw), clamped);
        assert_eq!(clamp_equipped_relics(u32::MAX, raw), clamped);
    }

    let default_state = RelicSlotState::default();
    assert_eq!(default_state.equipped, 0);
    assert_eq!(default_state.max_slots, DEFAULT_MAX_RELIC_SLOTS);

    let mut state = RelicSlotState::new(MAX_RELIC_SLOTS + 99);
    assert_eq!(state.max_slots, MAX_RELIC_SLOTS);
    for expected in 1..=MAX_RELIC_SLOTS {
        state = state.equip_one().expect("equip within capacity");
        assert_eq!(state.equipped, expected);
    }
    assert_eq!(
        state.equip_one(),
        Err(RoguelikeUiBoundsError::RelicSlotsFull {
            equipped: MAX_RELIC_SLOTS + 1,
            max_slots: MAX_RELIC_SLOTS,
        })
    );
    for expected in (0..MAX_RELIC_SLOTS).rev() {
        state = state.unequip_one().expect("unequip non-empty");
        assert_eq!(state.equipped, expected);
    }
    assert_eq!(
        state.unequip_one(),
        Err(RoguelikeUiBoundsError::NoRelicToUnequip)
    );

    assert_eq!(
        validate_choice_index(0, 0),
        Err(RoguelikeUiBoundsError::EmptyChoiceList)
    );
    assert_eq!(validate_choice_index(0, 1), Ok(0));
    assert_eq!(
        validate_choice_index(1, 1),
        Err(RoguelikeUiBoundsError::ChoiceIndexOutOfBounds {
            index: 1,
            choice_count: 1,
        })
    );
    assert_eq!(validate_choice_index(4, 5), Ok(4));
    assert_eq!(
        validate_choice_index(usize::MAX, 5),
        Err(RoguelikeUiBoundsError::ChoiceIndexOutOfBounds {
            index: usize::MAX,
            choice_count: 5,
        })
    );
}

#[test]
fn currency_spend_conservation_and_interest_breakpoints() {
    for pair in INTEREST_THRESHOLDS.windows(2) {
        assert!(pair[0] < pair[1], "interest thresholds must increase");
    }

    for raw in [0, 1, MAX_RUN_CURRENCY, MAX_RUN_CURRENCY + 1, u64::MAX] {
        let clamped = clamp_run_currency(raw);
        assert!(clamped <= MAX_RUN_CURRENCY);
        assert_eq!(clamp_run_currency(clamped), clamped);
    }

    let initial = 250_u64;
    let costs = [0_u64, 30, 300, 120, 101, 100, 1];
    let mut bal = initial;
    let mut total_paid = 0_u64;
    for cost in costs {
        let (next, paid) = spend_currency_saturating(bal, cost);
        let checked = spend_currency_checked(bal, cost);
        if paid {
            assert_eq!(checked, Ok(next));
            total_paid += cost;
        } else {
            assert_eq!(
                checked,
                Err(RoguelikeUiBoundsError::InsufficientCurrency { balance: bal, cost })
            );
            assert_eq!(next, bal);
        }
        bal = next;
        assert_eq!(bal + total_paid, initial);
    }
    assert_eq!(bal, 0);
    assert_eq!(total_paid, initial);

    for (b, c) in [
        (0_u64, 0_u64),
        (0, 1),
        (1, 1),
        (MAX_RUN_CURRENCY, MAX_RUN_CURRENCY),
        (MAX_RUN_CURRENCY, MAX_RUN_CURRENCY + 1),
        (u64::MAX, u64::MAX),
    ] {
        let (rem, paid) = spend_currency_saturating(b, c);
        assert_eq!(paid, b >= c);
        assert_eq!(rem + if paid { c } else { 0 }, b);
        assert_eq!(spend_currency_checked(b, c).is_ok(), paid);
    }
}

#[test]
fn headless_app_and_ascii_hud_snapshot_invariants() {
    let mut app = build_headless_roguelike_ui_app();
    app.update();
    assert!(app.world().contains_resource::<RoguelikeUiConfig>());
    assert!(app.world().contains_resource::<RoguelikeUiState>());

    let pool = default_unit_pool();
    let march = pool
        .iter()
        .find(|u| u.unit_id == "march_7th")
        .expect("unit");
    for coins in INTEREST_THRESHOLDS {
        let mut wallet = EconomyWallet::new(coins);
        wallet.shop_locked = ShopLockState::Unlocked;
        wallet.streak = StreakState::Neutral;
        let mut board = CurrencyBoard::new(coins as u64 + 7);
        board.add_unit_direct(march, StarRank::One, UnitPosition::OnField);
        board.shop = vec![ShopOffer {
            slot: 0,
            unit: march.clone(),
            purchased: OfferState::Available,
        }];
        let vm_a = CurrencyShopViewModel::from_wallet_and_board(0, &wallet, &board, &[], None);
        let vm_b = CurrencyShopViewModel::from_wallet_and_board(0, &wallet, &board, &[], None);
        let json_a = serde_json::to_string_pretty(&vm_a).expect("serialize shop A");
        let json_b = serde_json::to_string_pretty(&vm_b).expect("serialize shop B");
        assert_eq!(json_a, json_b);
        assert!(json_a.is_ascii(), "shop JSON for {coins}g must be ASCII");
        assert_accesskit_ascii(&format!("shop_{coins}g"), &vm_a.to_accesskit_node());
    }

    for level in [
        GuidanceLevel::HandHeld,
        GuidanceLevel::ContextualHints,
        GuidanceLevel::CoachOnDemand,
        GuidanceLevel::Experienced,
    ] {
        let hints = RoguelikeOnboardingHints::for_level(level);
        for card in &hints.hints {
            assert!(card.headline.is_ascii());
            assert!(card.body.is_ascii());
        }
        let json = serde_json::to_string(&hints).expect("serialize hints");
        assert!(json.is_ascii());
        let decoded: RoguelikeOnboardingHints =
            serde_json::from_str(&json).expect("deserialize hints");
        assert_eq!(decoded.hints.len(), hints.hints.len());
    }
}
