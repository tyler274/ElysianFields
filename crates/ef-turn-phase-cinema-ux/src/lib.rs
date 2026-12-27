//! MTG Arena-grade Turn Banner, 11-Step Phase Rail, Card-Flight Tween & Emote Wheel Engine.
//!
//! Pure-integer, deterministic, `wasm32`-clean state machine with `#![forbid(unsafe_code)]`.
//! Covers:
//! - 11-step interactive MTG Arena phase rail with own/opponent stop pins and F2/F6 auto-pass
//! - Timed turn & phase transition cinema banners with `reduced_motion` 0 ms instant-skip
//! - Integer `0..=10_000` bps ease-out-cubic arc card-flight tweens and trigger popout strip
//! - 10-emote HSR & Commander wheel with per-seat mute toggles and 3-per-10s anti-spam limiter

#![forbid(unsafe_code)]

pub mod banner;
pub mod digest;
pub mod emote;
pub mod error;
pub mod flight;
pub mod phase_rail;
pub mod phase_transition_and_stop_clock_bounds;
pub mod showcase;
pub mod state;

pub use banner::{BannerKind, BannerQueue, BannerVisualState, CinemaBanner};
pub use digest::{fnv1a_64, json_digest};
pub use emote::{
    EMOTE_RATE_LIMIT_MAX, EMOTE_RATE_LIMIT_WINDOW_MS, EmoteDispatchOutcome, EmoteEvent, EmoteKind,
    EmoteWheelController, TokenBucket,
};
pub use error::CinemaUxError;
pub use flight::{
    BPS_SCALE, CardFlightTween, FlightAndPopoutTrack, FlightKind, ScreenPoint,
    TriggeredAbilityPopout, default_zone_endpoints, ease_out_cubic_bps,
};
pub use phase_rail::{
    AutoPassMode, NextStop, PhaseRailSlotView, PhaseRailState, PhaseRailStep, SeatId,
    SeatPhaseStops, SlotStopPin, SlotTimeline, StopPinScope, StopReason,
};
pub use phase_transition_and_stop_clock_bounds::{
    MAX_EXTRA_TURN_QUEUE, MAX_STANDARD_TRANSITION_MS, MTG_TURN_STEP_COUNT, MtgTurnStep12,
    REDUCED_MOTION_TRANSITION_MS, SkipPhaseFlags, TURN_PHASE_BOUNDS_KANI_HARNESS_COUNT,
    TurnFsmState, TurnTransitionClockError, TurnTransitionSpec, advance_turn_step_pure,
    effective_transition_duration_ms_pure, enqueue_extra_turn_pure, new_turn_fsm_state,
    turn_transition_digest,
};
pub use showcase::{
    TurnPhaseCinemaShowcase, showcase_turn_phase_cinema_ux, showcase_turn_phase_cinema_ux_json,
};
pub use state::{CinemaTickReport, TurnPhaseCinemaState};
