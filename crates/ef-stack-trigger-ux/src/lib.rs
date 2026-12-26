//! MTG Arena-grade interactive stack visualizer, CR 603.3b simultaneous trigger
//! ordering, priority hold/yield modes, and target/modal/X/cost breakdown session.

#![forbid(unsafe_code)]

pub mod controller;
pub mod digest;
pub mod error;
pub mod priority;
pub mod selection;
pub mod showcase;
pub mod trigger_queue;
pub mod types;

pub use controller::StackPriorityController;
pub use digest::{fnv1a_64, json_digest};
pub use error::StackUxError;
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
