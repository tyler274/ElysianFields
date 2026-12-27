//! Deterministic end-to-end showcase report and JSON export for `ef-audiobook-cast-export`.

use ef_audio_playback_bridge::{CastManifestEntry, HsrAudioManifestBundle};
use ef_release_packager::verify_nist_vectors;
use serde::{Deserialize, Serialize};

use crate::lexicon::{ExportPronunciationLexicon, PronunciationGapReport};
use crate::licensing::{
    CANONICAL_NARRATOR_NAME, CANONICAL_NARRATOR_UUID, DistributionProfile, enforce_cast_licensing,
};
use crate::snapshot::{StudioSnapshotV1, export_studio_snapshot};

/// Schema identifier emitted inside [`AudiobookCastExportReport::schema_version`].
pub const REPORT_SCHEMA_VERSION: &str = "audiobook_cast_export_report.v1";

/// Named invariant outcome recorded inside [`AudiobookCastExportReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportInvariantCheck {
    /// Stable snake-case invariant identifier.
    pub name: String,
    /// `true` when the invariant held.
    pub passed: bool,
    /// Human-readable measurement detail.
    pub detail: String,
}

/// Outcome status for an export gate check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateCheckStatus {
    /// Gate passed all fail-closed checks.
    Passed,
    /// Gate rejected one or more inputs.
    Failed,
}

impl GateCheckStatus {
    /// Returns `true` if the check passed.
    #[must_use]
    pub const fn is_passed(self) -> bool {
        matches!(self, Self::Passed)
    }
}

/// Complete deterministic verification report emitted by [`run_audiobook_cast_export_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudiobookCastExportReport {
    /// Report schema version.
    pub schema_version: String,
    /// Locked canonical frame narrator label.
    pub narrator_name: String,
    /// Locked canonical frame narrator UUID.
    pub narrator_voice_id: String,
    /// Exported `calibre-studio` snapshot under `DistributionProfile::Commercial`.
    pub commercial_snapshot: StudioSnapshotV1,
    /// Exported `calibre-studio` snapshot under `DistributionProfile::NonCommercial`.
    pub non_commercial_snapshot: StudioSnapshotV1,
    /// Outcome of Commercial export isolation (zero leaked cloned voice IDs/paths).
    pub commercial_gate_status: GateCheckStatus,
    /// Outcome of the fail-closed probe against an unbacked wiki `.ogg`-cloned voice.
    pub commercial_blocked_probe_status: GateCheckStatus,
    /// Count of cloned voices rerouted to OmniVoice `design_prompt` + narrator fallback.
    pub commercial_fallback_count: usize,
    /// Count of wiki `.ogg`-cloned voices preserved under `NonCommercial`.
    pub non_commercial_cloned_count: usize,
    /// Pronunciation gap audit across the showcase act cues.
    pub pronunciation_gap_report: PronunciationGapReport,
    /// FIPS 180-4 SHA-256 hex digest of the Commercial snapshot.
    pub manifest_sha256_commercial: String,
    /// FIPS 180-4 SHA-256 hex digest of the NonCommercial snapshot.
    pub manifest_sha256_non_commercial: String,
    /// Outcome of `ef-release-packager` NIST FIPS 180-4 vector verification.
    pub sha256_nist_vectors_status: GateCheckStatus,
    /// `true` iff every invariant check passed.
    pub all_invariants_passed: bool,
    /// Ordered list of invariant checks.
    pub invariant_checks: Vec<ExportInvariantCheck>,
}

/// Runs the deterministic end-to-end `calibre-studio` audiobook cast export showcase.
///
/// # Panics
/// Never panics for the embedded deterministic showcase bundle.
#[must_use]
pub fn run_audiobook_cast_export_showcase() -> AudiobookCastExportReport {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let lexicon = ExportPronunciationLexicon::from_bundle(&bundle);

    let commercial_snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        Some(&lexicon),
    )
    .expect("embedded Commercial snapshot export must succeed");
    let non_commercial_snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::NonCommercial,
        Some(&lexicon),
    )
    .expect("embedded NonCommercial snapshot export must succeed");

    // Verify fail-closed rejection on an unbacked wiki `.ogg`-cloned voice.
    let mut blocked_probe_cast: Vec<CastManifestEntry> = bundle.cast.values().cloned().collect();
    blocked_probe_cast.push(CastManifestEntry {
        id: "unbacked_clone".to_owned(),
        canonical_name: "Unbacked Clone".to_owned(),
        voice_id: "deadbeef-0000-0000-0000-000000000001".to_owned(),
        voice_type: "cloned".to_owned(),
        non_commercial_only: true,
        design_prompt: String::new(),
        fallback_voice_id: CANONICAL_NARRATOR_UUID.to_owned(),
        fallback_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
        style: "probe".to_owned(),
        avatar_path: None,
    });
    let commercial_blocked_probe_passed =
        enforce_cast_licensing(&blocked_probe_cast, DistributionProfile::Commercial).is_err();

    let cue_texts: Vec<&str> = commercial_snapshot
        .chapter_cues
        .iter()
        .map(|cue| cue.plain_text.as_str())
        .collect();
    let pronunciation_gap_report =
        lexicon.detect_gaps(&cue_texts, &["Aeon", "Stellaron", "Qlipoth"]);

    let commercial_fallback_count = commercial_snapshot
        .cast_manifest
        .iter()
        .filter(|member| member.fallback_applied)
        .count();
    let non_commercial_cloned_count = non_commercial_snapshot
        .cast_manifest
        .iter()
        .filter(|member| member.non_commercial_only && !member.fallback_applied)
        .count();

    let commercial_gate_passed = commercial_snapshot.cast_manifest.iter().all(|member| {
        !member.non_commercial_only
            || (member.fallback_applied
                && member.voice_id == CANONICAL_NARRATOR_UUID
                && member.offline_asset_path.is_none()
                && member
                    .omnivoice_design_prompt
                    .as_deref()
                    .is_some_and(|p| !p.trim().is_empty()))
    });

    let narrator_lock_ok = commercial_snapshot.narrator_voice_id == CANONICAL_NARRATOR_UUID
        && non_commercial_snapshot.narrator_voice_id == CANONICAL_NARRATOR_UUID
        && commercial_snapshot.narrator_name == CANONICAL_NARRATOR_NAME;
    let sha256_nist_vectors_ok = verify_nist_vectors();
    let checksums_ok = commercial_snapshot.verify_checksum().is_ok()
        && non_commercial_snapshot.verify_checksum().is_ok()
        && commercial_snapshot.manifest_sha256 != non_commercial_snapshot.manifest_sha256;
    let stems_ok = commercial_snapshot.stem_track_cues.len() >= 2
        && commercial_snapshot
            .stem_track_cues
            .iter()
            .all(|stem| stem.duck_db <= 0.0 && stem.duck_linear_gain <= 1.0);

    let invariant_checks = vec![
        ExportInvariantCheck {
            name: "narrator_uuid_lock".to_owned(),
            passed: narrator_lock_ok,
            detail: format!("{CANONICAL_NARRATOR_NAME} ({CANONICAL_NARRATOR_UUID})"),
        },
        ExportInvariantCheck {
            name: "commercial_fallback_isolation".to_owned(),
            passed: commercial_gate_passed,
            detail: format!(
                "{commercial_fallback_count} cloned voice(s) rerouted to OmniVoice + narrator fallback"
            ),
        },
        ExportInvariantCheck {
            name: "commercial_fail_closed_probe".to_owned(),
            passed: commercial_blocked_probe_passed,
            detail: "unbacked wiki .ogg clone rejected under Commercial".to_owned(),
        },
        ExportInvariantCheck {
            name: "pronunciation_lexicon_complete".to_owned(),
            passed: pronunciation_gap_report.passed,
            detail: format!(
                "{}/{} complete entries, {} missing term(s)",
                pronunciation_gap_report.complete_entry_count,
                pronunciation_gap_report.entry_count,
                pronunciation_gap_report.missing_terms.len()
            ),
        },
        ExportInvariantCheck {
            name: "hoyo_mix_boss_stem_sheet".to_owned(),
            passed: stems_ok,
            detail: format!(
                "{} boss-phase StemTrack cue(s) exported",
                commercial_snapshot.stem_track_cues.len()
            ),
        },
        ExportInvariantCheck {
            name: "fips_180_4_sha256_integrity".to_owned(),
            passed: sha256_nist_vectors_ok && checksums_ok,
            detail: format!(
                "commercial={}.. non_commercial={}..",
                commercial_snapshot
                    .manifest_sha256
                    .get(..12)
                    .unwrap_or(commercial_snapshot.manifest_sha256.as_str()),
                non_commercial_snapshot
                    .manifest_sha256
                    .get(..12)
                    .unwrap_or(non_commercial_snapshot.manifest_sha256.as_str()),
            ),
        },
    ];
    let all_invariants_passed = invariant_checks.iter().all(|check| check.passed);

    let manifest_sha256_commercial = commercial_snapshot.manifest_sha256.clone();
    let manifest_sha256_non_commercial = non_commercial_snapshot.manifest_sha256.clone();

    let gate_status = |ok: bool| {
        if ok {
            GateCheckStatus::Passed
        } else {
            GateCheckStatus::Failed
        }
    };

    AudiobookCastExportReport {
        schema_version: REPORT_SCHEMA_VERSION.to_owned(),
        narrator_name: CANONICAL_NARRATOR_NAME.to_owned(),
        narrator_voice_id: CANONICAL_NARRATOR_UUID.to_owned(),
        commercial_snapshot,
        non_commercial_snapshot,
        commercial_gate_status: gate_status(commercial_gate_passed),
        commercial_blocked_probe_status: gate_status(commercial_blocked_probe_passed),
        commercial_fallback_count,
        non_commercial_cloned_count,
        pronunciation_gap_report,
        manifest_sha256_commercial,
        manifest_sha256_non_commercial,
        sha256_nist_vectors_status: gate_status(sha256_nist_vectors_ok),
        all_invariants_passed,
        invariant_checks,
    }
}

/// Serializes [`run_audiobook_cast_export_showcase`] as deterministic pretty JSON.
///
/// # Panics
/// Never panics for the valid serializable showcase report.
#[must_use]
pub fn run_audiobook_cast_export_showcase_json() -> String {
    serde_json::to_string_pretty(&run_audiobook_cast_export_showcase())
        .expect("AudiobookCastExportReport must serialize to JSON")
}
