//! Deterministic Best-of-3 sideboarding UX controller.
//!
//! Provides a `wasm32`-clean, `#![forbid(unsafe_code)]` engine for:
//! - Atomic mainboard <-> sideboard transactions (`swap_in`, `swap_out`, `swap_pair`, `set_companion`)
//! - Exact undo history, reset to registered Game-1 decklist, and Game-2/3 revert auditing
//! - Legality validation (>=60 main, <=15 side, 4-copy limit except basics, registered multiset
//!   conservation) and Companion restriction re-checks (Lurrus, Keruga, Jegantha, Yorion, Zirda,
//!   Kaheera, Obosh, Gyruda, Lutri, Umori)
//! - Deterministic 120s countdown timer with automatic submit (and legal-fallback revert) on expiry
//! - Loser Play/Draw chooser enforcement and Game 1/2/3 match score tracking
//! - Lossless JSON round-trip and FNV-1a 64-bit state digests

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod bo3_match_timer_and_swap_audit;
pub mod companion;
pub mod controller;
pub mod digest;
pub mod error;
pub mod legality;
pub mod showcase;
pub mod tournament_clock_and_wishboard;
pub mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    SideboardBo3BevyPlugin, SideboardBo3HudState, SideboardCardButton,
    SideboardChoosePlayDrawEvent, SideboardHudRoot, SideboardInitMatchEvent,
    SideboardRecordGameResultEvent, SideboardResetButton, SideboardResetEvent, SideboardScoreText,
    SideboardSetCompanionEvent, SideboardSubmitButton, SideboardSubmitEvent, SideboardSwapInEvent,
    SideboardSwapOutEvent, SideboardSwapPairEvent, SideboardTickTimerEvent, SideboardTimerText,
    SideboardUndoButton, SideboardUndoEvent,
};
pub use bo3_match_timer_and_swap_audit::{
    BO3_AUDIT_KANI_HARNESS_COUNT, BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINBOARD_CARDS,
    BO3_TOTAL_POOL_MAX_CARDS, Bo3AuditError, Bo3SwapCounts, PostSideboardAuditReport,
    PostSideboardVerdict, SideboardTimerAuditState, SideboardTimerStatus, apply_bo3_swap_in_pure,
    apply_bo3_swap_out_pure, apply_bo3_swap_pair_pure, audit_post_sideboard_deck,
    bo3_counts_digest, is_editing_allowed_pure, manual_lock_timer_pure, tick_sideboard_timer_pure,
    validate_bo3_pool_counts_pure,
};
pub use companion::{
    CompanionCheckResult, CompanionKind, CompanionViolation, check_companion,
    find_duplicate_mana_symbol, parse_mana_symbols,
};
pub use controller::{
    Bo3SideboardController, SIDEBOARD_TIMER_MS, SIDEBOARD_TIMER_SECS, SeatSideboardState,
};
pub use digest::{fnv1a_64, json_digest};
pub use error::SideboardError;
pub use legality::{
    LegalityConfig, LegalityIssue, LegalityReport, diff_against_registered, validate_deck,
};
pub use showcase::{
    SideboardBo3Showcase, showcase_sideboard_bo3_ux, showcase_sideboard_bo3_ux_json,
};
pub use tournament_clock_and_wishboard::{
    AntiSlowPlayTracker, Bo3MatchClock, COMMANDER_WISHBOARD_MAX_CARDS, ClockResolution,
    CommanderWishboard, DEFAULT_PLAYER_CHESS_CLOCK_MS, DEFAULT_ROUND_CLOCK_MS,
    DEFAULT_SLOW_PLAY_THRESHOLD_MS, EXTRA_OVERTIME_TURNS, SideboardGuide, SideboardSwapEntry,
    SlowPlayEscalation, TournamentClockError, WishboardMode, WishboardSwapSummary,
    execute_wish_swap, validate_and_apply_guide,
};
pub use types::{
    Bo3Phase, CardDelta, CardMeta, CardSupertype, CardType, DeckDiffReport, DeckPool,
    GameOutcomeKind, GameResult, MatchScoreSnapshot, PlayDrawChoice, SeatId, SideboardEvent,
    SideboardOp,
};
