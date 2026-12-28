#![forbid(unsafe_code)]

use accesskit::Node as AccessKitNode;
use ef_currency_wars::{
    CurrencyBoard, EconomyWallet, EquipmentComponent, OfferState, ShopLockState, ShopOffer,
    StarRank, StreakState, UnitPosition, default_unit_pool,
};
use ef_mtg_tutorial::GuidanceLevel;
use ef_roguelike_core::{
    DivergentEquation, EquationTier, ExpeditionMode, HsrPath, RoguelikeRunState, ThresholdProtocol,
};
use ef_roguelike_pvpve::{BetrayalLobbyRule, PvPvERaidState};
use ef_roguelike_ui::{
    CurrencyShopViewModel, DivergentHudModel, PlaneMapViewModel, RoguelikeOnboardingHints,
    TrashyRaccoonHudModel,
};
use serde::de::DeserializeOwned;

fn assert_ascii_safe(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "{label} must be pure ASCII for Bevy default_font (got {text:?})"
    );
}

fn assert_accesskit_ascii(label: &str, node: &AccessKitNode) {
    if let Some(text) = node.label() {
        assert_ascii_safe(&format!("{label}.label"), text);
    }
    if let Some(text) = node.description() {
        assert_ascii_safe(&format!("{label}.description"), text);
    }
    if let Some(text) = node.value() {
        assert_ascii_safe(&format!("{label}.value"), text);
    }
}

fn seat_id<T: DeserializeOwned>(raw: u32) -> T {
    serde_json::from_value(serde_json::Value::from(raw))
        .expect("PlayerId deserializes from integer seat ID")
}

fn sample_run() -> RoguelikeRunState {
    let eq = DivergentEquation {
        id: "eq-silver-trail".to_owned(),
        name: "Silver Trail".to_owned(),
        tier: EquationTier::TwoStar,
        primary_path: HsrPath::Hunt,
        primary_required: 2,
        secondary_path: HsrPath::Preservation,
        secondary_required: 1,
        effect_summary: "Advance allies when shields break.".to_owned(),
    };
    let mode = ExpeditionMode::co_op(vec![seat_id(0), seat_id(1)], seat_id(0))
        .expect("valid 2-player co-op expedition");
    let protocol = ThresholdProtocol::new(4).expect("valid threshold protocol 4");
    RoguelikeRunState::new(42, mode, protocol, 120, vec![eq]).expect("valid run state")
}

fn sample_shop() -> CurrencyShopViewModel {
    let pool = default_unit_pool();
    let march = pool.iter().find(|u| u.unit_id == "march_7th").unwrap();
    let mut wallet = EconomyWallet::new(27);
    wallet.shop_locked = ShopLockState::Locked;
    wallet.streak = StreakState::WinStreak(4);

    let mut board = CurrencyBoard::new(99);
    board.add_unit_direct(march, StarRank::One, UnitPosition::OnField);
    board.add_unit_direct(march, StarRank::One, UnitPosition::Bench);
    board.shop = vec![ShopOffer {
        slot: 0,
        unit: march.clone(),
        purchased: OfferState::Available,
    }];

    CurrencyShopViewModel::from_wallet_and_board(
        0,
        &wallet,
        &board,
        &[
            EquipmentComponent::StarlightCore,
            EquipmentComponent::AmberPlate,
        ],
        Some([
            EquipmentComponent::AmberPlate,
            EquipmentComponent::StarlightCore,
        ]),
    )
}

#[test]
fn all_view_models_and_accesskit_nodes_are_pure_ascii_with_stable_snapshots() {
    let run = sample_run();
    let plane_map_a = PlaneMapViewModel::from_run(&run, None);
    let plane_map_b = PlaneMapViewModel::from_run(&run, None);
    let plane_json_a = serde_json::to_string_pretty(&plane_map_a).expect("serialize plane map");
    let plane_json_b = serde_json::to_string_pretty(&plane_map_b).expect("serialize plane map");
    assert_eq!(plane_json_a, plane_json_b);
    assert_ascii_safe("plane_map.json", &plane_json_a);
    assert_accesskit_ascii("plane_map", &plane_map_a.to_accesskit_node());

    let hud_a = DivergentHudModel::from_run(&run);
    let hud_b = DivergentHudModel::from_run(&run);
    let hud_json_a = serde_json::to_string_pretty(&hud_a).expect("serialize divergent hud");
    let hud_json_b = serde_json::to_string_pretty(&hud_b).expect("serialize divergent hud");
    assert_eq!(hud_json_a, hud_json_b);
    assert_ascii_safe("divergent_hud.json", &hud_json_a);
    let hud_a11y = hud_a.to_accesskit_node();
    assert_accesskit_ascii("divergent_hud", &hud_a11y);
    assert_eq!(
        hud_a11y.label(),
        Some("Divergent HUD - Protocol 4 - Golden Blood: Day")
    );
    assert_eq!(
        hud_a11y.description(),
        Some(
            "Squad HP 120/120. Equations: 1 dormant, 0 active, 0 expanded. 0 boon(s), 0 curio(s)."
        )
    );

    let shop_a = sample_shop();
    let shop_b = sample_shop();
    let shop_json_a = serde_json::to_string_pretty(&shop_a).expect("serialize shop");
    let shop_json_b = serde_json::to_string_pretty(&shop_b).expect("serialize shop");
    assert_eq!(shop_json_a, shop_json_b);
    assert_ascii_safe("currency_shop.json", &shop_json_a);
    let shop_a11y = shop_a.to_accesskit_node();
    assert_accesskit_ascii("currency_shop", &shop_a11y);
    assert_eq!(shop_a11y.label(), Some("Currency Wars Shop - 27g - Locked"));

    let raid = PvPvERaidState::new(
        BetrayalLobbyRule::PureCoOpOnly,
        [seat_id(0), seat_id(1)],
        100,
        100,
    );
    let raccoon_a = TrashyRaccoonHudModel::from_raid_state(&raid, 0).expect("raccoon hud");
    let raccoon_b = TrashyRaccoonHudModel::from_raid_state(&raid, 0).expect("raccoon hud");
    let raccoon_json_a = serde_json::to_string_pretty(&raccoon_a).expect("serialize raccoon hud");
    let raccoon_json_b = serde_json::to_string_pretty(&raccoon_b).expect("serialize raccoon hud");
    assert_eq!(raccoon_json_a, raccoon_json_b);
    assert_ascii_safe("trashy_raccoon_hud.json", &raccoon_json_a);
    let raccoon_a11y = raccoon_a.to_accesskit_node();
    assert_accesskit_ascii("trashy_raccoon_hud", &raccoon_a11y);
    assert_eq!(
        raccoon_a11y.label(),
        Some("Trashy Raccoon Raid HUD - Pure Co-Op Only (Betrayal Disabled)")
    );
}

#[test]
fn onboarding_hints_all_guidance_levels_are_ascii_safe_and_snapshot_locked() {
    for level in [
        GuidanceLevel::HandHeld,
        GuidanceLevel::ContextualHints,
        GuidanceLevel::CoachOnDemand,
        GuidanceLevel::Experienced,
    ] {
        let hints_a = RoguelikeOnboardingHints::for_level(level);
        let hints_b = RoguelikeOnboardingHints::for_level(level);
        let json_a = serde_json::to_string_pretty(&hints_a).expect("serialize hints");
        let json_b = serde_json::to_string_pretty(&hints_b).expect("serialize hints");
        assert_eq!(json_a, json_b);
        assert_ascii_safe(&format!("onboarding_hints.{level:?}.json"), &json_a);
        assert_accesskit_ascii(
            &format!("onboarding_hints.{level:?}"),
            &hints_a.to_accesskit_node(),
        );
    }

    let on_demand = RoguelikeOnboardingHints::for_level(GuidanceLevel::CoachOnDemand);
    let star_merge = on_demand
        .hints
        .iter()
        .find(|h| h.headline == "Star-Merge (Tip)")
        .expect("star-merge tip present");
    assert_eq!(star_merge.body, "3x 1-star -> 2-star; 3x 2-star -> 3-star.");
}
