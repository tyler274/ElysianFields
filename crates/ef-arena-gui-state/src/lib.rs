//! Pure-Rust headless MTG Arena GUI ViewModel and interaction reducer for lobby, mulligan,
//! 4-player Commander tabletop, card inspector, combat assignments, phase stops, and LIFO stack.

#![forbid(unsafe_code)]

pub mod error;
pub mod gui_screen_transition_and_focus_bounds;
pub mod showcase;
pub mod state;
pub mod view;

pub use error::ArenaGuiError;
pub use gui_screen_transition_and_focus_bounds::{
    ARENA_GUI_BOUNDS_KANI_HARNESS_COUNT, BoundedNavHistory, DEFAULT_NAV_HISTORY_CAP,
    GuiBoundsError, GuiModalKind, GuiModalMutexState, MAX_NAV_HISTORY_CAP, VALID_MODAL_MASK,
    bounded_push_len_pure, focus_ring_step_checked, focus_ring_step_pure,
    is_modal_mask_exclusive_pure, modal_bit_pure, transition_modal_exclusive_pure,
};
pub use showcase::{
    ArenaGuiShowcaseReport, SHOWCASE_TOKEN_STACK_COUNT, run_arena_gui_state_showcase,
    run_arena_gui_state_showcase_json,
};
pub use state::{
    ArenaGuiState, ArenaUiAction, ArenaUiInput, DEFAULT_HAND_SIZE, DEFAULT_TOAST_TTL_TICKS,
    ErrorToast, InspectorState, JoinFormState, MAX_ACTION_LOG_ENTRIES, MAX_EXPANDED_TOKEN_BADGES,
    MAX_TOASTS, PrimaryActionKind, PrimaryActionView, TargetMode, TargetOrigin,
    TargetSelectionContext, ToastSeverity,
};
pub use view::{
    ArenaScreen, CardBadgeKind, CardKindFlag, CardZone, CombatStepMode, DeckChoice,
    GuiActionIntent, GuiCardView, GuiTableView, LegalityStatus, LobbySeatStatus, LobbySeatView,
    LobbyView, LocalPlayerView, MatchSummaryView, MulliganView, OpponentPanelView, PhaseStop,
    SeatKind, SeatTurnState, StackItemView, StandingEntry, TokenClusterView, default_decks,
};
