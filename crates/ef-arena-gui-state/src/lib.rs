//! Pure-Rust headless MTG Arena GUI ViewModel and interaction reducer for lobby, mulligan,
//! 4-player Commander tabletop, card inspector, combat assignments, phase stops, and LIFO stack.

#![forbid(unsafe_code)]

pub mod error;
pub mod showcase;
pub mod state;
pub mod view;

pub use error::ArenaGuiError;
pub use showcase::{
    ArenaGuiShowcaseReport, SHOWCASE_TOKEN_STACK_COUNT, run_arena_gui_state_showcase,
    run_arena_gui_state_showcase_json,
};
pub use state::{
    ArenaGuiState, ArenaUiAction, ArenaUiInput, DEFAULT_HAND_SIZE, DEFAULT_TOAST_TTL_TICKS,
    ErrorToast, InspectorState, JoinFormState, MAX_ACTION_LOG_ENTRIES, MAX_TOASTS,
    PrimaryActionKind, PrimaryActionView, TargetMode, TargetOrigin, TargetSelectionContext,
    ToastSeverity,
};
pub use view::{
    ArenaScreen, CardBadgeKind, CardKindFlag, CardZone, CombatStepMode, DeckChoice,
    GuiActionIntent, GuiCardView, GuiTableView, LegalityStatus, LobbySeatStatus, LobbySeatView,
    LobbyView, LocalPlayerView, MatchSummaryView, MulliganView, OpponentPanelView, PhaseStop,
    SeatKind, SeatTurnState, StackItemView, StandingEntry, TokenClusterView, default_decks,
};
