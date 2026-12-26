//! Synchronized Stage3D act playback timeline types, validation, and deterministic digests.

use ef_stage3d_core::{BeatEntry, BeatKind, CameraShot, DistributionProfile, VrmExpressionPose};
use ef_vfx_timeline::{AnimationPaceMode, CompiledChoreography};
use ef_voice_cast_bridge::VoiceResolutionMode;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use ef_audio_director::MusicState;

/// FNV-1a 64-bit offset basis used for deterministic timeline and playback digests.
pub const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime multiplier.
pub const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Playback speed profile trading cinematic pacing for rapid review or instant skip.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackSpeedMode {
    /// Full authored theatrical cadence (`1.0x`).
    #[default]
    Normal1x,
    /// Double-speed playback (`0.5x` duration) preserving every cue frame in order.
    Turbo2x,
    /// Zero-latency skip (`0 ms` duration and `0 ms` blocking) retaining final frame states.
    SkipInstant,
}

impl PlaybackSpeedMode {
    /// All supported playback speed modes in canonical order.
    pub const ALL: [Self; 3] = [Self::Normal1x, Self::Turbo2x, Self::SkipInstant];

    /// Stable machine-readable label for diagnostics and digests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal1x => "normal_1x",
            Self::Turbo2x => "turbo_2x",
            Self::SkipInstant => "skip_instant",
        }
    }

    /// Multiplicative duration factor applied to normal-speed millisecond timestamps.
    #[must_use]
    pub const fn duration_scale(self) -> f64 {
        match self {
            Self::Normal1x => 1.0,
            Self::Turbo2x => 0.5,
            Self::SkipInstant => 0.0,
        }
    }

    /// Returns `true` when this speed mode blocks real-time progression during playback.
    #[must_use]
    pub const fn is_blocking(self) -> bool {
        !matches!(self, Self::SkipInstant)
    }

    /// Maps this theater speed mode onto the VFX choreography engine's pace mode.
    #[must_use]
    pub const fn to_vfx_pace_mode(self) -> AnimationPaceMode {
        match self {
            Self::Normal1x => AnimationPaceMode::Cinematic,
            Self::Turbo2x => AnimationPaceMode::FastTurbo,
            Self::SkipInstant => AnimationPaceMode::InstantTacticalSkip,
        }
    }

    /// Deterministically scales a normal-speed millisecond duration for this playback mode.
    #[must_use]
    pub const fn scale_duration_ms(self, normal_ms: u64) -> u64 {
        match self {
            Self::Normal1x => normal_ms,
            Self::Turbo2x => {
                if normal_ms == 0 {
                    0
                } else {
                    let half = normal_ms.div_ceil(2);
                    if half == 0 { 1 } else { half }
                }
            }
            Self::SkipInstant => 0,
        }
    }
}

/// High-level theater camera framing preset synthesized from Stage3D beat staging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraShotKind {
    /// Broad establishing shot introducing a scene or location transition.
    EstablishingWide,
    /// Tight framing focused on the active speaker's expression and viseme lip-sync.
    SpeakerCloseUp,
    /// Balanced medium framing for conversational exchanges.
    TwoShotConversation,
    /// High-drama push-in synchronized with boss phase shifts and VFX stingers.
    BossPhaseReveal,
    /// Pulled-back overlook shot returning control to the narrator or tabletop view.
    TabletopPullback,
}

impl CameraShotKind {
    /// All supported camera shot kinds in canonical showcase order.
    pub const ALL: [Self; 5] = [
        Self::EstablishingWide,
        Self::SpeakerCloseUp,
        Self::TwoShotConversation,
        Self::BossPhaseReveal,
        Self::TabletopPullback,
    ];

    /// Stable machine-readable label for telemetry and digests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EstablishingWide => "establishing_wide",
            Self::SpeakerCloseUp => "speaker_close_up",
            Self::TwoShotConversation => "two_shot_conversation",
            Self::BossPhaseReveal => "boss_phase_reveal",
            Self::TabletopPullback => "tabletop_pullback",
        }
    }

    /// Maps a `ef-stage3d-core` beat camera shot and boss flag into a [`CameraShotKind`].
    #[must_use]
    pub const fn from_stage3d_shot(shot: CameraShot, is_boss_phase: bool) -> Self {
        if is_boss_phase {
            return Self::BossPhaseReveal;
        }
        match shot {
            CameraShot::WideEstablish => Self::EstablishingWide,
            CameraShot::CloseupDialogue => Self::SpeakerCloseUp,
            CameraShot::MediumTwoShot => Self::TwoShotConversation,
            CameraShot::DramaticPush => Self::BossPhaseReveal,
            CameraShot::NarratorOverlook => Self::TabletopPullback,
        }
    }

    /// Selects a [`CameraShotKind`] for a Stage3D beat, accounting for narrator/epigraph beats
    /// and boss phase escalations.
    #[must_use]
    pub const fn from_beat(beat: &BeatEntry, is_boss_beat: bool) -> Self {
        if is_boss_beat {
            return Self::BossPhaseReveal;
        }
        if beat.is_frame_narrator
            && matches!(
                beat.kind,
                BeatKind::Narration | BeatKind::Epigraph | BeatKind::StageDirection
            )
            && matches!(beat.camera_shot, CameraShot::NarratorOverlook)
        {
            return Self::TabletopPullback;
        }
        Self::from_stage3d_shot(beat.camera_shot, false)
    }
}

/// Dominant viseme cue paired with the full normalized VRM expression pose for a frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisemeHint {
    /// Dominant mouth viseme channel (`"aa"`, `"ih"`, `"ou"`, `"ee"`, `"oh"`, or `"neutral"`).
    pub channel: String,
    /// Normalized intensity of the dominant viseme channel (`0.0..=1.0`).
    pub weight: f32,
    /// Full normalized VRM 1.0 facial pose derived from beat mood, tags, and ARKit hints.
    pub pose: VrmExpressionPose,
}

impl VisemeHint {
    /// Derives the dominant viseme channel from a [`VrmExpressionPose`], optionally falling
    /// back to a deterministic spoken-vowel estimate when pose mouth channels are all zero.
    #[must_use]
    pub fn from_pose_and_text(pose: VrmExpressionPose, display_text: &str, spoken: bool) -> Self {
        let candidates = [
            ("aa", pose.aa),
            ("ih", pose.ih),
            ("ou", pose.ou),
            ("ee", pose.ee),
            ("oh", pose.oh),
        ];

        let mut best_channel = "neutral";
        let mut best_weight = 0.0_f32;
        for (name, weight) in candidates {
            if weight.is_finite() && weight > best_weight {
                best_channel = name;
                best_weight = weight.clamp(0.0, 1.0);
            }
        }

        if best_weight <= f32::EPSILON && spoken && !display_text.trim().is_empty() {
            let (ch, w) = infer_vowel_viseme(display_text);
            best_channel = ch;
            best_weight = w;
        }

        Self {
            channel: best_channel.to_owned(),
            weight: best_weight,
            pose,
        }
    }
}

/// Single synchronized cue frame emitted along a compiled Stage3D act playback timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TheaterCueFrame {
    /// Inclusive playback timestamp in milliseconds from act start.
    pub frame_ms: u64,
    /// Duration of this frame in milliseconds (`0` under [`PlaybackSpeedMode::SkipInstant`]).
    pub duration_ms: u64,
    /// Exclusive end timestamp in milliseconds (`frame_ms + duration_ms`).
    pub end_ms: u64,
    /// Stable act identifier (`<volume_id>-act-<act_number:02>`).
    pub act_id: String,
    /// Immutable source beat cue identifier.
    pub audio_cue_id: String,
    /// Scene identifier owning this beat.
    pub scene_id: String,
    /// Canonical speaker ID from the Stage3D cast roster.
    pub speaker: String,
    /// Human-readable speaker display name for subtitles.
    pub speaker_display_name: String,
    /// Resolved voice profile ID after licensing evaluation.
    pub resolved_voice_id: String,
    /// Voice resolution mode selected under the active distribution profile.
    pub voice_resolution_mode: VoiceResolutionMode,
    /// `true` when a non-commercial voice fell back to the commercially cleared narrator.
    pub fallback_applied: bool,
    /// Synchronized VRM expression pose and dominant lip-sync viseme cue.
    pub viseme_hint: VisemeHint,
    /// Clean display subtitle text stripped of raw inline performance markers.
    pub subtitle_text: String,
    /// Optional accessibility caption describing non-verbal vocal tags.
    pub non_verbal_caption: Option<String>,
    /// Active adaptive music state aligned to this frame.
    pub music_state: MusicState,
    /// Logical soundtrack track identifier for `music_state`.
    pub music_track_id: String,
    /// Effective music bus gain in dB after voice/SFX ducking (`<= 0.0`).
    pub music_gain_db: f32,
    /// Active camera shot framing for this beat.
    pub camera_shot: CameraShotKind,
    /// Optional synchronized VFX choreography compiled for this beat.
    pub vfx_choreography: Option<CompiledChoreography>,
    /// `true` iff this frame cleared both volume-level and content-level Spoiler Firewall checks.
    pub spoiler_safe: bool,
}

/// Typed errors emitted by Stage3D theater compilation, gating, and playback.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TheaterPlayerError {
    /// Caller attempted to seek backwards past the player's current monotonic cursor.
    #[error(
        "non-monotonic seek rejected: current cursor {current_ms}ms > requested {requested_ms}ms"
    )]
    NonMonotonicSeek {
        /// Current playback cursor in milliseconds.
        current_ms: u64,
        /// Rejected earlier target cursor in milliseconds.
        requested_ms: u64,
    },

    /// Requested act index does not exist in the player's loaded act roster.
    #[error("act index {index} out of range (loaded acts: {total_acts})")]
    ActIndexOutOfRange {
        /// Requested zero-based act index.
        index: usize,
        /// Total acts currently loaded.
        total_acts: usize,
    },

    /// Playback was invoked before loading any act timeline.
    #[error("cannot advance or seek an empty theater timeline")]
    EmptyTimeline,

    /// Source `Stage3dAct` failed structural validation checks.
    #[error("invalid Stage3D act `{act_id}`: {reason}")]
    InvalidActSchema {
        /// Identifier of the rejected act.
        act_id: String,
        /// Summary of validation failure(s).
        reason: String,
    },

    /// Act breached either the `max_unlocked_book` gate or early-volume Spoiler Firewall checks.
    #[error(
        "spoiler firewall breach in act `{act_id}` (volume `{volume_id}`, book {book_ordinal}, max unlocked {max_unlocked_book}): {reason}"
    )]
    SpoilerFirewallBreach {
        /// Identifier of the blocked act.
        act_id: String,
        /// Source volume identifier.
        volume_id: String,
        /// Book ordinal parsed from `volume_id`.
        book_ordinal: u32,
        /// Highest book ordinal permitted by the active Spoiler Firewall.
        max_unlocked_book: u32,
        /// Reason the firewall blocked playback.
        reason: String,
    },

    /// Commercial distribution profile blocked an unbacked or non-commercial voice asset.
    #[error("commercial license leak rejected in act `{act_id}` for asset `{asset_id}`: {reason}")]
    CommercialLicenseLeak {
        /// Identifier of the blocked act.
        act_id: String,
        /// Offending voice or cast asset identifier.
        asset_id: String,
        /// Licensing failure detail.
        reason: String,
    },

    /// Offline voice manifest resolution failed for a beat speaker.
    #[error("voice resolution failed in act `{act_id}` for speaker `{speaker}`: {reason}")]
    VoiceResolutionFailed {
        /// Identifier of the act.
        act_id: String,
        /// Speaker identifier that failed resolution.
        speaker: String,
        /// Underlying resolver error message.
        reason: String,
    },

    /// Subtitle timeline validation failed.
    #[error("invalid subtitle timeline in act `{act_id}`: {reason}")]
    SubtitleTimelineInvalid {
        /// Identifier of the act.
        act_id: String,
        /// Underlying subtitle validation message.
        reason: String,
    },

    /// Embedded VFX choreography failed validation.
    #[error("invalid VFX choreography in act `{act_id}`: {reason}")]
    VfxChoreographyInvalid {
        /// Identifier of the act.
        act_id: String,
        /// Underlying VFX validation message.
        reason: String,
    },

    /// Compiled cue frames are not monotonically ordered by `frame_ms`.
    #[error(
        "cue timeline out of order in act `{act_id}` at index {index}: {prev_ms}ms > {curr_ms}ms"
    )]
    TimelineNotMonotonic {
        /// Identifier of the act.
        act_id: String,
        /// Index of the out-of-order frame.
        index: usize,
        /// Preceding frame timestamp.
        prev_ms: u64,
        /// Offending frame timestamp.
        curr_ms: u64,
    },

    /// `SkipInstant` timeline or embedded choreography had non-zero blocking duration.
    #[error("skip_instant mode in act `{act_id}` must not block playback (found {blocking_ms}ms)")]
    BlockingSkipMode {
        /// Identifier of the act.
        act_id: String,
        /// Illegal non-zero blocking duration.
        blocking_ms: u64,
    },
}

/// Formats a stable act identifier from a `volume_id` and `act_number`.
#[must_use]
pub fn format_act_id(volume_id: &str, act_number: u32) -> String {
    format!(
        "{}-act-{act_number:02}",
        volume_id.trim().to_ascii_lowercase()
    )
}

/// Maps a canonical volume identifier onto a 1-based book ordinal for Spoiler Firewall gating.
///
/// Unknown volume identifiers return `u32::MAX` so the firewall fails closed.
#[must_use]
pub fn volume_book_ordinal(volume_id: &str) -> u32 {
    let lower = volume_id.trim().to_ascii_lowercase();
    match lower.as_str() {
        "book-01" | "book-1" => 1,
        "book-02" | "book-2" => 2,
        "book-03" | "book-3" => 3,
        "book-04a" | "book-04b" | "book-04" | "book-4a" | "book-4b" | "book-4" => 4,
        "book-05a" | "book-05b" | "book-05" | "book-5a" | "book-5b" | "book-5" => 5,
        _ => {
            if let Some(rest) = lower.strip_prefix("book-") {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                digits.parse::<u32>().unwrap_or(u32::MAX)
            } else if lower.starts_with("n1-") || lower.starts_with("nc") {
                1
            } else if lower.starts_with("n2-") {
                2
            } else if lower.starts_with("n3-") {
                3
            } else if lower.starts_with("n4-") {
                4
            } else if lower.starts_with("n5-") {
                5
            } else {
                u32::MAX
            }
        }
    }
}

/// Validates monotonic ordering, spoiler safety, and zero-blocking skip invariants across `frames`.
///
/// # Errors
/// Returns [`TheaterPlayerError`] on the first invariant breach.
pub fn validate_cue_timeline(
    act_id: &str,
    frames: &[TheaterCueFrame],
    speed_mode: PlaybackSpeedMode,
) -> Result<(), TheaterPlayerError> {
    let mut prev_ms = 0_u64;
    for (index, frame) in frames.iter().enumerate() {
        if index > 0 && frame.frame_ms < prev_ms {
            return Err(TheaterPlayerError::TimelineNotMonotonic {
                act_id: act_id.to_owned(),
                index,
                prev_ms,
                curr_ms: frame.frame_ms,
            });
        }
        if frame.end_ms < frame.frame_ms {
            return Err(TheaterPlayerError::TimelineNotMonotonic {
                act_id: act_id.to_owned(),
                index,
                prev_ms: frame.frame_ms,
                curr_ms: frame.end_ms,
            });
        }
        if !frame.spoiler_safe {
            return Err(TheaterPlayerError::SpoilerFirewallBreach {
                act_id: act_id.to_owned(),
                volume_id: String::new(),
                book_ordinal: u32::MAX,
                max_unlocked_book: 0,
                reason: format!(
                    "frame `{}` is marked spoiler_safe = false",
                    frame.audio_cue_id
                ),
            });
        }
        if speed_mode == PlaybackSpeedMode::SkipInstant {
            if frame.frame_ms != 0 || frame.duration_ms != 0 || frame.end_ms != 0 {
                return Err(TheaterPlayerError::BlockingSkipMode {
                    act_id: act_id.to_owned(),
                    blocking_ms: frame.end_ms.max(frame.duration_ms),
                });
            }
            if let Some(choreo) = &frame.vfx_choreography
                && choreo.blocking_duration_ms != 0
            {
                return Err(TheaterPlayerError::BlockingSkipMode {
                    act_id: act_id.to_owned(),
                    blocking_ms: choreo.blocking_duration_ms,
                });
            }
        }
        prev_ms = frame.frame_ms;
    }
    Ok(())
}

/// Computes a deterministic 64-bit FNV-1a digest over a compiled act's header and cue frames.
#[must_use]
pub fn compute_frames_digest(
    act_id: &str,
    frames: &[TheaterCueFrame],
    speed_mode: PlaybackSpeedMode,
    distribution_profile: DistributionProfile,
    max_unlocked_book: u32,
) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    hash = fnv1a_str(hash, act_id);
    hash = fnv1a_str(hash, speed_mode.label());
    hash = fnv1a_u8(
        hash,
        match distribution_profile {
            DistributionProfile::NonCommercial => 0,
            DistributionProfile::Commercial => 1,
        },
    );
    hash = fnv1a_u32(hash, max_unlocked_book);
    hash = fnv1a_u64(hash, frames.len() as u64);

    for frame in frames {
        hash = fnv1a_u64(hash, frame.frame_ms);
        hash = fnv1a_u64(hash, frame.duration_ms);
        hash = fnv1a_u64(hash, frame.end_ms);
        hash = fnv1a_str(hash, &frame.audio_cue_id);
        hash = fnv1a_str(hash, &frame.speaker);
        hash = fnv1a_str(hash, &frame.resolved_voice_id);
        hash = fnv1a_u8(hash, u8::from(frame.fallback_applied));
        hash = fnv1a_str(hash, &frame.viseme_hint.channel);
        hash = fnv1a_f32(hash, frame.viseme_hint.weight);
        hash = fnv1a_str(hash, &frame.subtitle_text);
        hash = fnv1a_str(hash, frame.music_state.as_str());
        hash = fnv1a_f32(hash, frame.music_gain_db);
        hash = fnv1a_str(hash, frame.camera_shot.label());
        hash = fnv1a_u8(hash, u8::from(frame.spoiler_safe));
        if let Some(choreo) = &frame.vfx_choreography {
            hash = fnv1a_u8(hash, 1);
            hash = fnv1a_u64(hash, choreo.digest);
        } else {
            hash = fnv1a_u8(hash, 0);
        }
    }

    hash
}

/// Folds a raw byte slice into a running FNV-1a 64-bit hash.
#[must_use]
pub fn fnv1a_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// Folds a length-prefixed UTF-8 string into a running FNV-1a 64-bit hash.
#[must_use]
pub fn fnv1a_str(hash: u64, value: &str) -> u64 {
    let hash = fnv1a_u64(hash, value.len() as u64);
    fnv1a_bytes(hash, value.as_bytes())
}

/// Folds a single byte into a running FNV-1a 64-bit hash.
#[must_use]
pub fn fnv1a_u8(hash: u64, value: u8) -> u64 {
    fnv1a_bytes(hash, &[value])
}

/// Folds a little-endian `u32` into a running FNV-1a 64-bit hash.
#[must_use]
pub fn fnv1a_u32(hash: u64, value: u32) -> u64 {
    fnv1a_bytes(hash, &value.to_le_bytes())
}

/// Folds a little-endian `u64` into a running FNV-1a 64-bit hash.
#[must_use]
pub fn fnv1a_u64(hash: u64, value: u64) -> u64 {
    fnv1a_bytes(hash, &value.to_le_bytes())
}

/// Folds a canonicalized `f32` (`-0.0` normalized to `0.0`) into a running FNV-1a 64-bit hash.
#[must_use]
pub fn fnv1a_f32(hash: u64, value: f32) -> u64 {
    let normalized = if value == 0.0 { 0.0 } else { value };
    fnv1a_bytes(hash, &normalized.to_bits().to_le_bytes())
}

fn infer_vowel_viseme(text: &str) -> (&'static str, f32) {
    let mut aa = 0_u32;
    let mut ih = 0_u32;
    let mut ou = 0_u32;
    let mut ee = 0_u32;
    let mut oh = 0_u32;

    for ch in text.chars() {
        match ch.to_ascii_lowercase() {
            'a' => aa += 1,
            'i' | 'y' => ih += 1,
            'u' => ou += 1,
            'e' => ee += 1,
            'o' => oh += 1,
            _ => {}
        }
    }

    let max = [("aa", aa), ("ee", ee), ("oh", oh), ("ih", ih), ("ou", ou)]
        .into_iter()
        .max_by_key(|(_, count)| *count);

    match max {
        Some((channel, count)) if count > 0 => (channel, 0.35),
        _ => ("neutral", 0.0),
    }
}
