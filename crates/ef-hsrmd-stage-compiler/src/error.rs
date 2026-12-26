//! Typed error definitions for HSR-MD parsing, Spoiler Firewall checks, and Stage3D compilation.

use ef_stage3d_theater_player::TheaterPlayerError;
use thiserror::Error;

/// Errors emitted while parsing HSR-MD scripts, auditing Spoiler Firewall rules,
/// or compiling acts into Stage3D timelines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HsrmdCompilerError {
    /// Input script contained no narrative turns, directions, or epigraph beats.
    #[error("HSR-MD script is empty or contains no compilable beats")]
    EmptyDocument,

    /// YAML-like frontmatter block was malformed or unclosed.
    #[error("invalid frontmatter at line {line}: {reason}")]
    InvalidFrontmatter {
        /// 1-based line number where the error occurred.
        line: usize,
        /// Human-readable diagnostic message.
        reason: String,
    },

    /// Required frontmatter field was missing or blank.
    #[error("missing required frontmatter field `{field}`")]
    MissingFrontmatterField {
        /// Name of the missing field.
        field: &'static str,
    },

    /// Inline HTML comment directive could not be parsed.
    #[error("invalid directive `{directive}` at line {line}: {reason}")]
    InvalidDirective {
        /// 1-based line number where the directive appeared.
        line: usize,
        /// Directive name (for example `@dir`, `@scene`, or `@boss_phase`).
        directive: String,
        /// Human-readable diagnostic message.
        reason: String,
    },

    /// Mood label fell outside the seven canonical Stage3D moods.
    #[error("invalid mood `{value}` at line {line}")]
    InvalidMood {
        /// 1-based line number.
        line: usize,
        /// Rejected mood string.
        value: String,
    },

    /// Delivery pace fell outside `slow | normal | fast`.
    #[error("invalid pace `{value}` at line {line}")]
    InvalidPace {
        /// 1-based line number.
        line: usize,
        /// Rejected pace string.
        value: String,
    },

    /// Delivery intensity fell outside `0..=2`.
    #[error("invalid intensity `{value}` at line {line} (expected 0, 1, or 2)")]
    InvalidIntensity {
        /// 1-based line number.
        line: usize,
        /// Rejected intensity string.
        value: String,
    },

    /// Post-beat pause fell outside `0 | 120 | 250 | 500` ms.
    #[error("invalid pause_ms `{value}` at line {line} (expected 0, 120, 250, or 500)")]
    InvalidPauseMs {
        /// 1-based line number.
        line: usize,
        /// Rejected pause value.
        value: String,
    },

    /// Vocal FX preset was unrecognized.
    #[error("invalid vocal_fx `{value}` at line {line}")]
    InvalidVocalFx {
        /// 1-based line number.
        line: usize,
        /// Rejected vocal FX label.
        value: String,
    },

    /// Camera shot preset was unrecognized.
    #[error("invalid camera_shot `{value}` at line {line}")]
    InvalidCameraShot {
        /// 1-based line number.
        line: usize,
        /// Rejected camera shot label.
        value: String,
    },

    /// Stage blocking zone was unrecognized.
    #[error("invalid stage_zone `{value}` at line {line}")]
    InvalidStageZone {
        /// 1-based line number.
        line: usize,
        /// Rejected stage zone label.
        value: String,
    },

    /// Stereo pan override was non-finite or outside `-1.0..=1.0`.
    #[error("invalid stereo_pan `{value}` at line {line} (expected finite value in -1.0..=1.0)")]
    InvalidStereoPan {
        /// 1-based line number.
        line: usize,
        /// Rejected stereo pan string.
        value: String,
    },

    /// Boss phase marker contained an invalid phase index.
    #[error("invalid boss phase `{value}` at line {line} (expected integer >= 1)")]
    InvalidBossPhase {
        /// 1-based line number.
        line: usize,
        /// Rejected phase string.
        value: String,
    },

    /// Non-verbal tag was not in the recognized OmniVoice or performance tag set.
    #[error("invalid OmniVoice tag `[{tag}]` at line {line}")]
    InvalidOmniVoiceTag {
        /// 1-based line number.
        line: usize,
        /// Rejected unbracketed tag slug.
        tag: String,
    },

    /// Speaker identifier violated canonical `^[a-z0-9_]+$` normalization rules.
    #[error("invalid speaker id `{speaker}` at line {line}")]
    InvalidSpeakerId {
        /// 1-based line number.
        line: usize,
        /// Rejected speaker identifier.
        speaker: String,
    },

    /// Distribution profile label was unrecognized.
    #[error("invalid distribution_profile `{value}` at line {line}")]
    InvalidDistributionProfile {
        /// 1-based line number.
        line: usize,
        /// Rejected distribution profile label.
        value: String,
    },

    /// Unknown volume identifier failed closed under the Spoiler Firewall.
    #[error("unknown volume id `{volume_id}` rejected fail-closed by Spoiler Firewall")]
    UnknownVolume {
        /// Unrecognized volume identifier.
        volume_id: String,
    },

    /// Spoiler Firewall blocked a restricted late-version name leak in Books 1–4B.
    #[error(
        "spoiler firewall violation in volume `{volume_id}` (book {book_ordinal}) at `{location}`: {reason}"
    )]
    SpoilerFirewallViolation {
        /// Offending volume identifier.
        volume_id: String,
        /// Resolved 1-based book ordinal.
        book_ordinal: u32,
        /// Field or turn identifier where the leak occurred.
        location: String,
        /// Diagnostic description without echoing restricted literals.
        reason: String,
    },

    /// Synthesized `Stage3dAct` failed structural schema validation.
    #[error("Stage3D schema validation failed for act `{act_id}`: {reason}")]
    Stage3dSchemaInvalid {
        /// Compiled act identifier.
        act_id: String,
        /// Joined validation errors.
        reason: String,
    },

    /// Underlying `ef-stage3d-theater-player` compilation or gating failed.
    #[error("theater player compilation failed: {0}")]
    TheaterCompileFailed(#[from] TheaterPlayerError),

    /// Embedded VFX choreography failed timeline validation.
    #[error("VFX choreography validation failed in act `{act_id}`: {reason}")]
    VfxTimelineInvalid {
        /// Compiled act identifier.
        act_id: String,
        /// Underlying validation error message.
        reason: String,
    },

    /// Instant-skip compilation violated its strict `0 ms` latency invariant.
    #[error("skip_instant mode in act `{act_id}` violated 0ms invariant ({blocking_ms}ms)")]
    SkipLatencyViolation {
        /// Compiled act identifier.
        act_id: String,
        /// Illegal non-zero blocking duration in milliseconds.
        blocking_ms: u64,
    },

    /// JSON serialization failed while producing report output.
    #[error("serialization failed: {0}")]
    SerializationError(String),
}
