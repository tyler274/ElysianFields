//! MTG Arena-grade interactive stack visualizer, CR 603.3b simultaneous trigger
//! ordering, priority hold/yield modes, and target/modal/X/cost breakdown session.

#![forbid(unsafe_code)]

pub mod controller;
pub mod digest;
pub mod error;
pub mod lifo_order_and_apnap_trigger_bounds;
pub mod priority;
pub mod selection;
pub mod showcase;
pub mod trigger_queue;
pub mod types;

pub use controller::StackPriorityController;
pub use digest::{fnv1a_64, json_digest};
pub use error::StackUxError;
pub use lifo_order_and_apnap_trigger_bounds::{
    BoundedLifoStack, BoundedStackEntry, COMMANDER_SEAT_COUNT, MAX_STACK_DEPTH,
    PendingApnapTrigger, STACK_BOUNDS_KANI_HARNESS_COUNT, StackBoundsError,
    apnap_seat_distance_pure, can_push_bounded_pure, can_push_under_split_second_pure,
    push_apnap_triggers_onto_stack, sort_triggers_apnap_push_order,
};
pub use priority::{
    LegalActionAvailability, PhaseId, PriorityContext, PriorityDecision, PriorityHoldMode,
    PriorityPreferences, PriorityStopReason, should_pause_for_player,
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
