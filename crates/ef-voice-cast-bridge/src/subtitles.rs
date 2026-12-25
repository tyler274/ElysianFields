//! Deterministic monotonic subtitle timeline builder.

use ef_stage3d_core::BeatEntry;
use serde::{Deserialize, Serialize};

use crate::manifest::VoiceBridgeError;
use crate::tags::{
    NonVerbalTag, extract_inline_tags, format_non_verbal_caption, parse_nv_tags,
    strip_performance_tags,
};

const MS_PER_WORD: u64 = 380;
const MIN_SPOKEN_SPAN_MS: u64 = 800;
const MIN_NON_VERBAL_SPAN_MS: u64 = 400;

/// Input cue consumed by [`build_subtitle_timeline`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleCueInput {
    /// Stable cue identifier.
    pub cue_id: String,
    /// Display name of the speaking character or narrator.
    pub speaker_name: String,
    /// Spoken line text (inline performance markers are stripped in subtitles).
    pub text: String,
    /// Non-verbal performance tags associated with this cue.
    #[serde(default)]
    pub tags: Vec<NonVerbalTag>,
    /// Trailing silence interval after this subtitle span ends, in milliseconds.
    #[serde(default)]
    pub pause_after_ms: u64,
    /// Optional explicit cue duration in milliseconds overriding the word-count heuristic.
    #[serde(default)]
    pub duration_override_ms: Option<u64>,
}

impl SubtitleCueInput {
    /// Constructs a subtitle cue input with default timing heuristics and no trailing pause.
    pub fn new(
        cue_id: impl Into<String>,
        speaker_name: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            cue_id: cue_id.into(),
            speaker_name: speaker_name.into(),
            text: text.into(),
            tags: Vec::new(),
            pause_after_ms: 0,
            duration_override_ms: None,
        }
    }

    /// Attaches non-verbal tags.
    #[must_use]
    pub fn with_tags(mut self, tags: Vec<NonVerbalTag>) -> Self {
        self.tags = tags;
        self
    }

    /// Sets trailing pause duration in milliseconds.
    #[must_use]
    pub fn with_pause_after_ms(mut self, pause_after_ms: u64) -> Self {
        self.pause_after_ms = pause_after_ms;
        self
    }

    /// Sets an explicit duration override in milliseconds.
    #[must_use]
    pub fn with_duration_override_ms(mut self, duration_ms: u64) -> Self {
        self.duration_override_ms = Some(duration_ms);
        self
    }

    /// Converts an `ef-stage3d-core` [`BeatEntry`] into a [`SubtitleCueInput`].
    pub fn from_beat(beat: &BeatEntry, speaker_display_name: impl Into<String>) -> Self {
        Self {
            cue_id: beat.audio_cue_id.clone(),
            speaker_name: speaker_display_name.into(),
            text: beat.text.clone(),
            tags: parse_nv_tags(&beat.nv_tags),
            pause_after_ms: u64::from(beat.pause_ms),
            duration_override_ms: None,
        }
    }
}

/// Resolved monotonic subtitle span with clean display text and optional accessibility caption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleSpan {
    /// Stable cue identifier.
    pub cue_id: String,
    /// Speaker display name.
    pub speaker_name: String,
    /// Clean plain subtitle text free of raw tag markers.
    pub display_text: String,
    /// Inclusive start timestamp in milliseconds.
    pub start_ms: u64,
    /// Exclusive end timestamp in milliseconds (`end_ms > start_ms`).
    pub end_ms: u64,
    /// Optional accessibility caption describing non-verbal vocal cues.
    pub non_verbal_caption: Option<String>,
}

/// Builds a deterministic, strictly monotonic, non-overlapping subtitle timeline.
pub fn build_subtitle_timeline(
    cues: &[SubtitleCueInput],
    start_offset_ms: u64,
) -> Vec<SubtitleSpan> {
    let mut spans = Vec::with_capacity(cues.len());
    let mut cursor = start_offset_ms;

    for cue in cues {
        let mut combined_tags = cue.tags.clone();
        combined_tags.extend(extract_inline_tags(&cue.text));

        let display_text = strip_performance_tags(&cue.text);
        let non_verbal_caption = format_non_verbal_caption(&combined_tags);

        let duration_ms = match cue.duration_override_ms {
            Some(override_ms) => override_ms.max(1),
            None => estimate_duration_ms(&display_text, &combined_tags),
        };

        let start_ms = cursor;
        let end_ms = start_ms
            .saturating_add(duration_ms)
            .max(start_ms.saturating_add(1));

        spans.push(SubtitleSpan {
            cue_id: cue.cue_id.clone(),
            speaker_name: cue.speaker_name.clone(),
            display_text,
            start_ms,
            end_ms,
            non_verbal_caption,
        });

        cursor = end_ms.saturating_add(cue.pause_after_ms);
    }

    spans
}

/// Verifies that a subtitle timeline is strictly monotonic, non-overlapping,
/// and free of recognized raw tag markers.
pub fn validate_subtitle_timeline(spans: &[SubtitleSpan]) -> Result<(), VoiceBridgeError> {
    let mut prev_end: Option<u64> = None;

    for span in spans {
        if span.end_ms <= span.start_ms {
            return Err(VoiceBridgeError::InvalidCueInput {
                reason: format!(
                    "subtitle span `{}` has non-positive duration ({}..{})",
                    span.cue_id, span.start_ms, span.end_ms
                ),
            });
        }
        if let Some(prev) = prev_end
            && span.start_ms < prev
        {
            return Err(VoiceBridgeError::InvalidCueInput {
                reason: format!(
                    "subtitle span `{}` overlaps previous span (start {} < prev end {})",
                    span.cue_id, span.start_ms, prev
                ),
            });
        }
        if !extract_inline_tags(&span.display_text).is_empty() {
            return Err(VoiceBridgeError::InvalidCueInput {
                reason: format!(
                    "subtitle span `{}` contains unstripped raw performance tag markers",
                    span.cue_id
                ),
            });
        }
        prev_end = Some(span.end_ms);
    }

    Ok(())
}

fn estimate_duration_ms(display_text: &str, tags: &[NonVerbalTag]) -> u64 {
    let word_count = display_text.split_whitespace().count() as u64;
    let tag_ms = tags.iter().fold(0_u64, |acc, tag| {
        acc.saturating_add(tag.extra_duration_ms())
    });

    let base_ms = if word_count == 0 {
        MIN_NON_VERBAL_SPAN_MS
    } else {
        word_count
            .saturating_mul(MS_PER_WORD)
            .max(MIN_SPOKEN_SPAN_MS)
    };

    base_ms.saturating_add(tag_ms)
}
