//! `calibre-studio` `StudioSnapshotV1` JSON exporter, pronunciation lexicons with
//! proper-noun gap detection, HOYO-MiX boss-phase `StemTrack` cue sheets, and
//! fail-closed `Commercial`/`NonCommercial` voice licensing gates.

#![forbid(unsafe_code)]

pub mod error;
pub mod lexicon;
pub mod licensing;
pub mod report;
pub mod snapshot;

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
