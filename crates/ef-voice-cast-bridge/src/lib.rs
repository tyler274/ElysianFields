//! Offline Voicebox cue bridge, OmniVoice/Qwen non-verbal tags, pronunciation overrides, and subtitles.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod commercial_cast_fallback;
pub mod commercial_fallback_and_spoiler_audit;
pub mod manifest;
pub mod subtitles;
pub mod tags;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    VoiceCastBridgeBevyPlugin, VoiceCastBridgeResource, VoiceCastCueEmission,
    VoiceCastProfileCommand, VoiceCastResolveCommand, VoiceCastSystemSet, VoiceCastVolumeCommand,
};

pub use commercial_cast_fallback::{
    CAST_FALLBACK_KANI_HARNESS_COUNT, CAST_SPOILER_BOOK_5A_INDEX, CAST_SPOILER_MARKER,
    CastGateFlags, CastRouteKind, CommercialCastInput, CommercialCastResolution,
    DEFAULT_CAST_DESIGN_PROMPT, evaluate_cast_gate_pure, resolve_commercial_cast_member,
    scrub_cast_metadata_spoiler,
};
pub use commercial_fallback_and_spoiler_audit::{
    CAST_AUDIT_KANI_HARNESS_COUNT, CastAuditEntry, CastAuditError, CastEntryAuditOutcome,
    MAX_DESIGN_PROMPT_BYTES, MIN_DESIGN_PROMPT_BYTES, audit_cast_batch,
    audit_cast_entry_commercial_and_spoiler, check_commercial_fallback_allowed_pure,
    is_design_prompt_len_valid_pure, is_valid_narrator_uuid_exact, validate_design_prompt,
};
pub use ef_stage3d_core::DistributionProfile;
pub use manifest::{
    DEFAULT_FALLBACK_NARRATOR_ID, OfflineVoiceManifest, ResolvedVoiceCue, VoiceBridgeError,
    VoiceProfileRef, VoiceResolutionMode, resolve_baked_voicebox_cue, resolve_voice_cue,
    resolve_voice_cue_for_profile,
};
use serde::{Deserialize, Serialize};
pub use subtitles::{
    SubtitleCueInput, SubtitleSpan, build_subtitle_timeline, validate_subtitle_timeline,
};
pub use tags::{
    LexiconSubstitution, NonVerbalTag, PronunciationLexicon, TaggedPerformanceLine,
    extract_inline_tags, format_non_verbal_caption, format_tagged_line, parse_nv_tags,
    strip_performance_tags,
};

/// Summary report emitted by [`resolve_voice_cast_cue_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCastBridgeReport {
    /// Total canonical speaker profiles registered in the manifest.
    pub canonical_profile_count: usize,
    /// Showcase cues resolved under `NonCommercial` mode.
    pub non_commercial_resolutions: Vec<ResolvedVoiceCue>,
    /// Showcase cues resolved under `Commercial` mode (cloned voices rerouted to fallback).
    pub commercial_resolutions: Vec<ResolvedVoiceCue>,
    /// Count of commercial resolutions where OmniVoice narrator fallback applied.
    pub commercial_fallback_count: usize,
    /// Formatted performance lines demonstrating tags and pronunciation lexicon overrides.
    pub tagged_lines: Vec<TaggedPerformanceLine>,
    /// Total entries in the canonical pronunciation lexicon.
    pub lexicon_term_count: usize,
    /// Deterministic monotonic subtitle timeline generated from showcase cues.
    pub subtitle_timeline: Vec<SubtitleSpan>,
    /// End timestamp of the final subtitle span in milliseconds.
    pub timeline_end_ms: u64,
    /// `true` when [`validate_subtitle_timeline`] passed without error.
    pub timeline_monotonic: bool,
}

/// Runs a deterministic end-to-end showcase across the canonical voice manifest,
/// pronunciation lexicon, non-verbal tag formatter, and subtitle timeline builder.
pub fn resolve_voice_cast_cue_showcase() -> VoiceCastBridgeReport {
    let manifest = OfflineVoiceManifest::canonical();
    let lexicon = PronunciationLexicon::canonical();
    let showcase_speakers = ["narrator", "stelle", "dan_heng", "march_7th"];

    let non_commercial_resolutions: Vec<ResolvedVoiceCue> = showcase_speakers
        .iter()
        .filter_map(|speaker| resolve_voice_cue(&manifest, speaker, false).ok())
        .collect();
    let commercial_resolutions: Vec<ResolvedVoiceCue> = showcase_speakers
        .iter()
        .filter_map(|speaker| resolve_voice_cue(&manifest, speaker, true).ok())
        .collect();

    let commercial_fallback_count = commercial_resolutions
        .iter()
        .filter(|cue| cue.fallback_applied)
        .count();

    let line_narrator = format_tagged_line(
        "The Stellaron hums between Jarilo and Penacony.",
        &[NonVerbalTag::ToneShift("wry".to_owned())],
        &lexicon,
    );
    let line_stelle = format_tagged_line(
        "[sigh] Another Aeon gazes across the Xianzhou.",
        &[NonVerbalTag::PauseMs(250)],
        &lexicon,
    );
    let line_dan_heng = format_tagged_line(
        "Amphoreus answers to Qlipoth's silence [whisper] for now.",
        &[],
        &lexicon,
    );
    let tagged_lines = vec![line_narrator, line_stelle, line_dan_heng];

    let subtitle_inputs = vec![
        SubtitleCueInput::new(
            "cue-001",
            "Aha Narrator",
            "The Stellaron hums between Jarilo and Penacony.",
        )
        .with_tags(vec![NonVerbalTag::ToneShift("wry".to_owned())])
        .with_pause_after_ms(200),
        SubtitleCueInput::new(
            "cue-002",
            "Stelle",
            "[sigh] Another Aeon gazes across the Xianzhou.",
        )
        .with_tags(vec![NonVerbalTag::PauseMs(250)])
        .with_pause_after_ms(150),
        SubtitleCueInput::new(
            "cue-003",
            "Dan Heng",
            "Amphoreus answers to Qlipoth's silence [whisper] for now.",
        ),
    ];

    let subtitle_timeline = build_subtitle_timeline(&subtitle_inputs, 500);
    let timeline_monotonic = validate_subtitle_timeline(&subtitle_timeline).is_ok();
    let timeline_end_ms = subtitle_timeline.last().map_or(0, |span| span.end_ms);

    VoiceCastBridgeReport {
        canonical_profile_count: manifest.len(),
        non_commercial_resolutions,
        commercial_resolutions,
        commercial_fallback_count,
        tagged_lines,
        lexicon_term_count: lexicon.len(),
        subtitle_timeline,
        timeline_end_ms,
        timeline_monotonic,
    }
}
