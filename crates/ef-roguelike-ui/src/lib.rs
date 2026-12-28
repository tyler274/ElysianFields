//! Headless Bevy `0.20.1` UI presenter and AccessKit bridge for Divergent Universe,
//! Currency Wars, and PvPvE Trashy Raccoon raids.

#![forbid(unsafe_code)]

pub mod models;
pub mod plugin;
pub mod relic_slot_and_choice_bounds;

pub use models::{
    ActionAvailability, BetrayalStingerState, BondTrackerEntry, BoonCardModel, CurioBadgeModel,
    CurrencyShopViewModel, DivergentHudModel, EquationCardModel, ExtractionBarStatus,
    ExtractionProgressModel, HintTopic, HintVisibility, INTEREST_THRESHOLDS, InterestBreakpoint,
    InterestCapState, LobbyRuleBadge, NodeReachability, OnboardingHintCard, PlaneMapViewModel,
    PlaneNodeCard, ProtocolBadgeModel, RaccoonActionLabel, RoguelikeOnboardingHints,
    SeatAllegianceCard, SeatDisplayRole, SeatViewerRelation, ShopOfferCard, StarMergeBadge,
    StreakLadderEntry, StreakLadderView, StreakStepState, SynthesisAnvilPreview,
    TrashyRaccoonHudModel, VoteLeaderState,
};
pub use plugin::{
    BondDisplayScope, CurrencyRaidResource, CurrencyShopPanelNode, DivergentHudPanelNode,
    MapVoteTallyResource, OnboardingHintsPanelNode, PlaneMapPanelNode, PvPvERaidResource,
    RoguelikeRunResource, RoguelikeUiConfig, RoguelikeUiPlugin, RoguelikeUiState,
    TrashyRaccoonPanelNode, build_headless_roguelike_ui_app,
};
pub use relic_slot_and_choice_bounds::{
    DEFAULT_MAX_RELIC_SLOTS, MAX_INTEREST_THRESHOLD_COINS, MAX_RELIC_SLOTS, MAX_RUN_CURRENCY,
    MIN_RELIC_SLOTS, ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT, RelicSlotState,
    RoguelikeUiBoundsError, clamp_equipped_relics, clamp_max_relic_slots, clamp_run_currency,
    clamp_u32, clamp_u64, spend_currency_checked, spend_currency_saturating, validate_choice_index,
};
