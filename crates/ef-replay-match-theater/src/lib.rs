//! Interactive Match Replay Theater & Post-Game Commander Analytics Engine.
//!
//! Designed to be completely `wasm32-unknown-unknown`-clean (zero `std::net`, zero filesystem
//! I/O, zero unsafe code) while staying wire-compatible with `.efreplay` JSONL transcripts
//! produced by the dedicated Commander server.

#![forbid(unsafe_code)]

pub mod analytics;
pub mod anti_tamper_and_privacy_guard;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod commander_bookmarks_and_fow;
pub mod commander_gauntlet_replay;
pub mod highlights;
pub mod perspective;
pub mod player;
pub mod replay_scrub_and_fow_perspective;
pub mod schema;
pub mod showcase;

pub use analytics::{
    CommanderDamageMatrix, CommanderDamageMatrixEntry, MAX_MATRIX_SEATS, MvpCardHighlight,
    PostGameAnalytics, SeatAnalytics, SeatLifePoint, TurnLifePoint, compute_analytics_digest,
};
pub use anti_tamper_and_privacy_guard::{
    GuardedTheaterSeatView, PlaybackCursor, THEATER_ARCHIVE_MAGIC, THEATER_ARCHIVE_VERSION,
    THEATER_HEADER_LEN, TheaterGuardError, TheaterSeatRecord, clamp_scrub_index,
    constant_time_eq_bytes, constant_time_eq_u64, encode_signed_theater_payload,
    project_guarded_theater_seat, resolve_seek_index, theater_perspective_exposure,
    verify_signed_theater_payload,
};
#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    ReplayActionErrorEvent, ReplayAnimationBridge, ReplayControlEvent, ReplayHeaderText,
    ReplayHighlightRow, ReplayLoadJsonlEvent, ReplayMatchTheaterBevyPlugin,
    ReplayMatchTheaterState, ReplaySetPerspectiveEvent, ReplayTheaterRoot, ReplayTimelineText,
};
pub use commander_bookmarks_and_fow::{
    CommanderReplayBookmarkBundle, MAX_BOOKMARK_LABEL_LEN, REPLAY_BOOK_5A_INDEX,
    REPLAY_BOOKMARK_SPOILER_MARKER, REPLAY_POD_SEATS, ReplayAnteIntegrityHeader,
    ReplayAuthoritativeSeat, ReplayProjectedSeat, ReplaySpoilerSafeBookmark,
    build_commander_replay_bookmark_bundle, build_replay_ante_integrity_header,
    project_replay_seat, scrub_replay_bookmark_label, should_expose_replay_decklist,
    should_expose_replay_hidden_zone,
};
pub use commander_gauntlet_replay::{
    CommanderGauntletReplay, FogOfWarAuditReport, FogOfWarViolation, GauntletHighlightBookmark,
    GauntletHighlightKind, GauntletMetaEvent, ReplayIntegrityProof, audit_fog_of_war,
    build_gauntlet_highlights, default_four_player_seats, run_and_verify_commander_gauntlet,
    verify_commander_gauntlet_archive,
};
pub use highlights::{HighlightKind, HighlightMarker};
pub use perspective::{
    PerspectiveMode, TheaterCardView, TheaterFrameView, TheaterSeatView, build_theater_frame_view,
};
pub use player::{
    DEFAULT_CHECKPOINT_INTERVAL, PlaybackControl, PlaybackSpeed, PlaybackState,
    ReplayControlOutcome, ReplayKeyframe, ReplayTheaterPlayer,
};
pub use replay_scrub_and_fow_perspective::{
    AutoBookmarkKind, AutoHighlightBookmark, BOOKMARK_DEEP_STACK_THRESHOLD,
    BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD, BOOKMARK_TOKEN_WIPE_THRESHOLD, BoundedScrubCursor,
    FowFrameProjection, FowProjectedSeat, REPLAY_SCRUB_FOW_KANI_HARNESS_COUNT, SCRUB_POD_SEATS,
    ScrubFowError, ScrubReplayFrame, ScrubSeatSnapshot, can_view_seat_hand_pure,
    collect_auto_bookmarks, is_omniscient_allowed_pure, project_frame_fow,
    triggers_deep_stack_bookmark, triggers_lethal_cmdr_bookmark, triggers_token_wipe_bookmark,
};
pub use schema::{
    ParsedReplay, REPLAY_FORMAT_VERSION, ReplayCommandRecord, ReplayFooter, ReplayHeader,
    ReplayLine, ReplayTheaterError, apply_starting_life, export_efreplay_jsonl,
    parse_efreplay_jsonl,
};
pub use showcase::{
    ReplayMatchTheaterShowcase, showcase_replay_match_theater, showcase_replay_match_theater_json,
};
