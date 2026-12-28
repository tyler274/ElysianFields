//! MTG Arena-grade interactive stack visualizer, CR 603.3b simultaneous trigger
//! ordering, priority hold/yield modes, and target/modal/X/cost breakdown session.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod controller;
pub mod digest;
pub mod error;
pub mod lifo_chain_and_apnap_reorder;
pub mod lifo_order_and_apnap_trigger_bounds;
pub mod priority;
pub mod selection;
pub mod showcase;
pub mod trigger_queue;
pub mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    StackActionErrorEvent, StackHeaderText, StackItemRow, StackPriorityToggleButton,
    StackPushItemEvent, StackResolveButton, StackResolveTopEvent, StackSetHoldModeEvent,
    StackTowerRoot, StackTriggerHudBevyPlugin, StackTriggerHudState,
};
pub use controller::{
    MAX_RESOLVED_HISTORY, MAX_STACK_CONTROLLER_JSON_BYTES, StackPriorityController,
};
pub use digest::{fnv1a_64, json_digest};
pub use error::StackUxError;
pub use lifo_chain_and_apnap_reorder::{
    ApnapReorderError, ApnapReorderResult, ApnapSeatGroup, AutoPassInterruptBanner,
    InterruptBannerAction, InterruptBannerMode, MAX_PERMUTATION_LEN, STACK_BPS_MAX,
    StackChainCardLayout, StackChainLayout, StackChainNode, StackHighlightEntry,
    StackHighlightState, StackInteractionKind, StackLayoutParams, StackLinkArcKind,
    StackTargetLinkArc, apply_bounded_move_permutation, build_lifo_chain_layout,
    group_triggers_apnap, is_trigger_bijection, lifo_resolves_order,
    preview_stack_interaction_highlights, reorder_seat_trigger, validate_same_seat_drag,
};
pub use lifo_order_and_apnap_trigger_bounds::{
    BoundedLifoStack, BoundedStackEntry, COMMANDER_SEAT_COUNT, MAX_STACK_DEPTH,
    PendingApnapTrigger, STACK_BOUNDS_KANI_HARNESS_COUNT, StackBoundsError,
    apnap_seat_distance_pure, can_push_bounded_pure, can_push_under_split_second_pure,
    push_apnap_triggers_onto_stack, sort_triggers_apnap_push_order,
};
pub use priority::{
    LegalActionAvailability, LegalMovesSummary, PhaseId, PriorityContext, PriorityDecision,
    PriorityHoldMode, PriorityPreferences, PriorityStopReason, SeatPriorityCheck,
    next_seat_needing_priority, should_auto_pass_priority, should_pause_for_player,
};
pub use selection::{
    AlternativeCostOption, ConfirmedSelection, CostBreakdown, CostComponentKind, CostConfig,
    CostLineItem, ModalOption, ModalRequirements, TargetCandidate, TargetRequirements,
    TargetSelectionSession,
};
pub use showcase::{
    StackTriggerUxShowcase, showcase_stack_trigger_ux, showcase_stack_trigger_ux_json,
};
pub use trigger_queue::{
    PendingTrigger, TriggerHeuristicRole, TriggerOrderQueue, apnap_interleave,
};
pub use types::{
    SeatId, StackItemEntry, StackItemId, StackItemInput, StackItemKind, StackItemSummary,
    StackItemView, StackTowerSnapshot, TargetArrow, TargetZone,
};
