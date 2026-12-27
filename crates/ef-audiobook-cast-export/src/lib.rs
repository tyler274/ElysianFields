//! `calibre-studio` `StudioSnapshotV1` JSON exporter, pronunciation lexicons with
//! proper-noun gap detection, HOYO-MiX boss-phase `StemTrack` cue sheets, and
//! fail-closed `Commercial`/`NonCommercial` voice licensing gates.

#![forbid(unsafe_code)]

pub mod error;
pub mod lexicon;
pub mod licensing;
pub mod report;
pub mod snapshot;
pub mod voice_profile_commercial_gate_and_cue_bounds;

pub use error::AudiobookExportError;
pub use lexicon::{
    DEFAULT_HSR_PROPER_NOUN_WATCHLIST, ExportPronunciationLexicon, LexiconGap, LexiconGapKind,
    PronunciationGapReport,
};
pub use licensing::{
    CANONICAL_NARRATOR_NAME, CANONICAL_NARRATOR_SPEAKER_ID, CANONICAL_NARRATOR_UUID,
    DistributionProfile, LicensedCastDecision, VoiceLicensingAudit, enforce_cast_licensing,
    inspect_cast_licenses, validate_narrator_lock,
};
pub use report::{
    AudiobookCastExportReport, ExportInvariantCheck, GateCheckStatus, REPORT_SCHEMA_VERSION,
    run_audiobook_cast_export_showcase, run_audiobook_cast_export_showcase_json,
};
pub use snapshot::{
    STUDIO_SNAPSHOT_FORMAT_ID, STUDIO_SNAPSHOT_SCHEMA_VERSION, SnapshotCastMember,
    SnapshotChapterCue, StemTrackCue, StudioSnapshotV1, export_studio_snapshot,
};
pub use voice_profile_commercial_gate_and_cue_bounds::{
    AUDIO_CAST_BOUNDS_KANI_HARNESS_COUNT, ClampedAudioCue, DEFAULT_CUE_GAIN_BPS, MAX_CUE_GAIN_BPS,
    MIN_CUE_GAIN_BPS, VoiceRouteDecision, clamp_audio_cue_window_pure, clamp_cue_gain_bps_pure,
    is_valid_uuid_shape, resolve_voice_route_pure, resolve_voice_uuid,
};
