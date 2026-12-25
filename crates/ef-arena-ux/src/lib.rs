//! Headless Arena-grade UX brain: auto-tapper, priority stops, previews, and tooltips.

pub mod auto_tap;
pub mod preview;
pub mod priority_stops;
pub mod tooltips;

pub use auto_tap::{AutoTapError, ManaSourceSpec, SourcePriority, TapPlan, auto_tap_for_cost};
pub use preview::{
    CombatPreviewCreature, CombatPreviewSummary, StackPreviewEntry, preview_combat_outcome,
    preview_stack,
};
pub use priority_stops::{
    ControlMode, PauseDecision, PriorityStopConfig, StackStopPolicy, should_pause_for_player,
};
pub use tooltips::{RewindOffer, TooltipTone, UiTooltipCard, build_action_tooltip};
