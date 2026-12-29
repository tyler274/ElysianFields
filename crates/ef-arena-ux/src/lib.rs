#![forbid(unsafe_code)]
//! Headless Arena-grade UX brain: auto-tapper, priority stops, previews, and tooltips.

pub mod auto_tap;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod card_anatomy;
pub mod mulligan_and_turn_stop_ux;
pub mod preview;
pub mod priority_stops;
pub mod tooltips;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::ArenaUxBevyPlugin;

pub use auto_tap::{AutoTapError, ManaSourceSpec, SourcePriority, TapPlan, auto_tap_for_cost};
pub use card_anatomy::{
    ALL_MECHANICS, ArtFrameSlot, BPS_SCALE, CARD_LOGICAL_HEIGHT_PX, CARD_LOGICAL_WIDTH_PX,
    CardAnatomyInput, CardFrameBounds, CardRarity, CardRenderSpec, CardSurfaceFlags, CardTitleBar,
    FlavorDividerSpec, FoilFinish, InlineTextToken, IntaglioGemTier, MAX_EXPLAINER_CARDS,
    MAX_EXPLAINER_DEPTH, ManaGlyphSpec, ManaPipColor, ManaTokenKind, MechanicExplainerCard,
    MechanicKind, OracleTextBoxParams, OracleTextBoxSpec, OracleTextFit, RarityBadgeSpec,
    StatBoxSpec, TypeBarSpec, build_card_render_spec, build_explainer_stack,
    build_explainer_stack_bounded, card_render_spec_from_def, compute_layout_height_clamped,
    extract_mechanics_from_text, fit_oracle_text, mana_cost_strip_from_rule_cost,
    mana_glyph_for_symbol, mana_glyph_from_rule_symbol, tokenize_ascii_stats, tokenize_inline_text,
    tokenize_mana_cost,
};
pub use mulligan_and_turn_stop_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINDECK_CARDS, BO3_TOTAL_POOL_CARDS, Bo3DecklistPool,
    Bo3PoolCounts, LONDON_STARTING_HAND_SIZE, LondonMulliganOutcome, LondonMulliganPlan,
    MAX_LONDON_MULLIGANS, MULLIGAN_TURN_STOP_KANI_HARNESS_COUNT, MulliganSideboardError,
    TurnStopOverrideDecision, apply_bo3_swap_pure, apply_london_mulligan_partition,
    compute_london_mulligan_pure, evaluate_phase_stop_with_config,
    evaluate_turn_stop_override_pure,
};
pub use preview::{
    CombatPreviewCreature, CombatPreviewSummary, StackPreviewEntry, preview_combat_outcome,
    preview_stack,
};
pub use priority_stops::{
    ControlMode, PauseDecision, PriorityStopConfig, StackStopPolicy, should_pause_for_player,
};
pub use tooltips::{RewindOffer, TooltipTone, UiTooltipCard, build_action_tooltip};
