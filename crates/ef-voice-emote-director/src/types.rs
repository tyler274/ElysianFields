//! Deterministic pure-integer types, OmniVoice tag validator, SplitMix64 PRNG,
//! and FNV-1a 64-bit digest helpers for the voice and emote director.

use std::collections::BTreeMap;

use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

/// Canonical Aeon Aha frame-narrator speaker key.
pub const AHA_NARRATOR_SPEAKER_ID: &str = "aha_narrator";

/// Canonical Aeon Aha frame-narrator persona label (spoiler-safe).
pub const AHA_NARRATOR_PERSONA: &str = "aeon_aha_frame_narrator";

/// Commercially cleared fallback narrator voice identifier.
pub const FALLBACK_VOICE_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Basis-point denominator representing `100.00%` gain.
pub const BPS_SCALE: u16 = 10_000;

/// FNV-1a 64-bit offset basis.
pub const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime multiplier.
pub const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Extends an FNV-1a 64-bit accumulator with raw bytes.
#[must_use]
pub fn fnv1a_extend(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// Extends an FNV-1a 64-bit accumulator with a little-endian `u64`.
#[must_use]
pub fn fnv1a_u64(hash: u64, value: u64) -> u64 {
    fnv1a_extend(hash, &value.to_le_bytes())
}

/// Extends an FNV-1a 64-bit accumulator with a `bool` byte.
#[must_use]
pub fn fnv1a_bool(hash: u64, value: bool) -> u64 {
    fnv1a_extend(hash, &[u8::from(value)])
}

/// Extends an FNV-1a 64-bit accumulator with a length-prefixed UTF-8 string.
#[must_use]
pub fn fnv1a_str(hash: u64, text: &str) -> u64 {
    let h = fnv1a_u64(hash, text.len() as u64);
    fnv1a_extend(h, text.as_bytes())
}

/// Deterministic, dependency-free `SplitMix64` PRNG for reproducible cue rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Constructs a new `SplitMix64` generator from an explicit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the raw internal state for snapshotting and FNV-1a hashing.
    #[must_use]
    pub const fn state(self) -> u64 {
        self.state
    }

    /// Advances the generator and returns the next uniformly distributed `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Samples a deterministic index in `0..upper` without floating point math.
    pub fn next_index(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        let n = u64::try_from(upper).unwrap_or(u64::MAX);
        usize::try_from(self.next_u64() % n).unwrap_or(0)
    }
}

/// Live tabletop event kinds mapped to character voice-lines and narrator quips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceEventKind {
    CommanderCast,
    BoardWipe,
    Counterspell,
    Betrayal,
    LethalSwing,
    TopdeckMiracle,
    MonarchCrownStolen,
    EmoteTriggered,
    MatchVictory,
    MatchDefeat,
    MulliganKeep,
    StackOverflowChain,
}

impl VoiceEventKind {
    /// Returns all twelve canonical event triggers in stable declaration order.
    #[must_use]
    pub const fn all() -> [Self; 12] {
        [
            Self::CommanderCast,
            Self::BoardWipe,
            Self::Counterspell,
            Self::Betrayal,
            Self::LethalSwing,
            Self::TopdeckMiracle,
            Self::MonarchCrownStolen,
            Self::EmoteTriggered,
            Self::MatchVictory,
            Self::MatchDefeat,
            Self::MulliganKeep,
            Self::StackOverflowChain,
        ]
    }

    /// Returns the canonical snake-case identifier for this event kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommanderCast => "commander_cast",
            Self::BoardWipe => "board_wipe",
            Self::Counterspell => "counterspell",
            Self::Betrayal => "betrayal",
            Self::LethalSwing => "lethal_swing",
            Self::TopdeckMiracle => "topdeck_miracle",
            Self::MonarchCrownStolen => "monarch_crown_stolen",
            Self::EmoteTriggered => "emote_triggered",
            Self::MatchVictory => "match_victory",
            Self::MatchDefeat => "match_defeat",
            Self::MulliganKeep => "mulligan_keep",
            Self::StackOverflowChain => "stack_overflow_chain",
        }
    }

    /// Returns the default priority tier assigned to cues triggered by this event.
    #[must_use]
    pub const fn default_priority(self) -> CuePriority {
        match self {
            Self::MulliganKeep | Self::EmoteTriggered => CuePriority::Ambient,
            Self::CommanderCast | Self::Counterspell | Self::MonarchCrownStolen => {
                CuePriority::Standard
            }
            Self::BoardWipe | Self::Betrayal | Self::TopdeckMiracle | Self::StackOverflowChain => {
                CuePriority::Dramatic
            }
            Self::LethalSwing => CuePriority::Critical,
            Self::MatchVictory | Self::MatchDefeat => CuePriority::Terminal,
        }
    }
}

/// Ordered voice-cue priority tiers used for anti-spam preemption and ducking depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CuePriority {
    /// Ambient flavor or casual emotes easily preempted by gameplay tension.
    Ambient,
    /// Core spell and commander moments.
    Standard,
    /// High-drama swings such as board wipes, betrayals, or deep stack chains.
    Dramatic,
    /// Lethal combat declarations that override ambient and standard chatter.
    Critical,
    /// Match-ending victory or defeat stingers that preempt every lower tier.
    Terminal,
}

impl CuePriority {
    /// Numeric priority rank suitable for telemetry and serialization audits.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Ambient => 10,
            Self::Standard => 30,
            Self::Dramatic => 60,
            Self::Critical => 90,
            Self::Terminal => 100,
        }
    }

    /// Returns the recommended background-music gain (in basis points) while this cue plays.
    #[must_use]
    pub const fn duck_gain_bps(self) -> u16 {
        match self {
            Self::Ambient => 7_500,
            Self::Standard => 6_000,
            Self::Dramatic => 4_500,
            Self::Critical => 3_500,
            Self::Terminal => 2_500,
        }
    }
}

/// Validates a single bracketed OmniVoice non-verbal performance tag.
///
/// Supported forms:
/// - `[whisper]`, `[laugh]`, `[sigh]`, `[gasp]`, `[heh]`, `[deadpan]`, `[shout]`, `[breath]`
/// - `[pause:<secs>s]` where `<secs>` is a positive finite decimal like `0.4` or `1.25`
/// - `[pause:<ms>ms]` where `<ms>` is a positive integer like `250`
/// - `[tone:<label>]` where `<label>` is non-empty ASCII alphanumeric/hyphen/underscore/space
#[must_use]
pub fn is_valid_omnivoice_tag(tag: &str) -> bool {
    let Some(inner) = tag.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return false;
    };
    if inner.is_empty() || inner.trim() != inner {
        return false;
    }
    if matches!(
        inner,
        "whisper" | "laugh" | "sigh" | "gasp" | "heh" | "deadpan" | "shout" | "breath"
    ) {
        return true;
    }
    if let Some(pause_body) = inner.strip_prefix("pause:") {
        if let Some(ms_raw) = pause_body.strip_suffix("ms") {
            return ms_raw.parse::<u32>().is_ok_and(|ms| ms > 0 && ms <= 10_000);
        }
        if let Some(sec_raw) = pause_body.strip_suffix('s') {
            return is_positive_decimal_seconds(sec_raw);
        }
        return false;
    }
    if let Some(tone) = inner.strip_prefix("tone:") {
        return !tone.is_empty()
            && tone.trim() == tone
            && tone
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b' ');
    }
    false
}

/// Pure-integer decimal validator for durations like `0.4`, `1`, or `2.50` (`<= 10.0s`).
fn is_positive_decimal_seconds(raw: &str) -> bool {
    if raw.is_empty() {
        return false;
    }
    let mut parts = raw.split('.');
    let Some(whole) = parts.next() else {
        return false;
    };
    let frac = parts.next();
    if parts.next().is_some() {
        return false;
    }
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(whole_num) = whole.parse::<u32>() else {
        return false;
    };
    let frac_num = if let Some(f) = frac {
        if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        f.parse::<u32>().unwrap_or(0)
    } else {
        0
    };
    let is_positive = whole_num > 0 || frac_num > 0;
    let within_limit = whole_num < 10 || (whole_num == 10 && frac_num == 0);
    is_positive && within_limit
}

/// Validates every OmniVoice tag in a slice, returning the first offending tag on failure.
pub fn validate_omnivoice_tags(tags: &[String]) -> Result<(), String> {
    for tag in tags {
        if !is_valid_omnivoice_tag(tag) {
            return Err(format!("invalid OmniVoice tag `{tag}`"));
        }
    }
    Ok(())
}

/// Descriptor for a single voiced character or frame-narrator tabletop cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCueDescriptor {
    /// Stable unique cue identifier.
    pub cue_id: String,
    /// Event kind that triggers this cue.
    pub event_kind: VoiceEventKind,
    /// Canonical speaker key (e.g. `stelle`, `dan_heng`, `aha_narrator`).
    pub speaker_id: String,
    /// Human-readable subtitle/display line.
    pub display_line: String,
    /// OmniVoice non-verbal performance tags (e.g. `[whisper]`, `[pause:0.4s]`).
    pub omnivoice_tags: Vec<String>,
    /// Preemption and ducking priority tier.
    pub priority: CuePriority,
    /// Per-speaker minimum cooldown before this speaker may fire again.
    pub cooldown_ms: u64,
    /// Estimated spoken duration used for active-cue ducking and preemption windows.
    pub estimated_duration_ms: u64,
    /// `true` when cleared for commercial distribution without voice-clone fallback.
    pub commercial_safe: bool,
    /// Fallback narrator voice identifier used when commercial builds fail closed.
    pub fallback_voice_id: String,
    /// `true` once [`Self::resolve_for_profile`] rerouted this cue to the fallback narrator.
    #[serde(default)]
    pub fallback_applied: bool,
    /// Optional original speaker preserved when commercial fallback rewrites `speaker_id`.
    #[serde(default)]
    pub original_speaker_id: Option<String>,
}

impl VoiceCueDescriptor {
    /// Resolves this cue under a target [`DistributionProfile`].
    ///
    /// Commercial builds fail closed on any non-commercial cloned line, cleanly falling back
    /// to an `aha_narrator` descriptor bound to [`FALLBACK_VOICE_ID`].
    #[must_use]
    pub fn resolve_for_profile(&self, profile: DistributionProfile) -> Self {
        match profile {
            DistributionProfile::NonCommercial => self.clone(),
            DistributionProfile::Commercial if self.commercial_safe => self.clone(),
            DistributionProfile::Commercial => {
                let fallback_line = format!(
                    "[sigh] Let the narrator handle that one: {}",
                    self.display_line
                );
                Self {
                    cue_id: format!("{}.commercial_fallback", self.cue_id),
                    event_kind: self.event_kind,
                    speaker_id: AHA_NARRATOR_SPEAKER_ID.to_owned(),
                    display_line: fallback_line,
                    omnivoice_tags: vec!["[tone:wry]".to_owned(), "[pause:0.25s]".to_owned()],
                    priority: self.priority,
                    cooldown_ms: self.cooldown_ms,
                    estimated_duration_ms: self.estimated_duration_ms,
                    commercial_safe: true,
                    fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
                    fallback_applied: true,
                    original_speaker_id: Some(self.speaker_id.clone()),
                }
            }
        }
    }

    /// Formats the performance line prefixed by OmniVoice tags for downstream TTS bridges.
    #[must_use]
    pub fn render_tagged_line(&self) -> String {
        if self.omnivoice_tags.is_empty() {
            return self.display_line.clone();
        }
        format!("{} {}", self.omnivoice_tags.join(" "), self.display_line)
    }

    /// Extends an FNV-1a accumulator with this cue's deterministic fields.
    #[must_use]
    pub fn hash_into(&self, mut hash: u64) -> u64 {
        hash = fnv1a_str(hash, &self.cue_id);
        hash = fnv1a_str(hash, self.event_kind.as_str());
        hash = fnv1a_str(hash, &self.speaker_id);
        hash = fnv1a_str(hash, &self.display_line);
        hash = fnv1a_u64(hash, self.omnivoice_tags.len() as u64);
        for tag in &self.omnivoice_tags {
            hash = fnv1a_str(hash, tag);
        }
        hash = fnv1a_u64(hash, u64::from(self.priority.rank()));
        hash = fnv1a_u64(hash, self.cooldown_ms);
        hash = fnv1a_u64(hash, self.estimated_duration_ms);
        hash = fnv1a_bool(hash, self.commercial_safe);
        hash = fnv1a_str(hash, &self.fallback_voice_id);
        hash = fnv1a_bool(hash, self.fallback_applied);
        if let Some(ref orig) = self.original_speaker_id {
            hash = fnv1a_bool(hash, true);
            hash = fnv1a_str(hash, orig);
        } else {
            hash = fnv1a_bool(hash, false);
        }
        hash
    }
}

/// Reason a candidate voice cue was suppressed by the anti-spam scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuppressionReason {
    /// Fired too soon after the previous globally played cue without higher priority.
    GlobalMinGap,
    /// Speaker is still inside their per-speaker cooldown window.
    SpeakerCooldown,
    /// A higher- or equal-priority cue is currently active on the voice bus.
    ActiveCuePriority,
    /// No cue matched the requested event (and optional speaker preference).
    NoEligibleCue,
}

/// Currently active voice cue tracked for preemption and music ducking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveCueState {
    /// Resolved cue currently playing.
    pub cue: VoiceCueDescriptor,
    /// Timestamp (ms) when playback started.
    pub started_at_ms: u64,
    /// Timestamp (ms) when playback completes.
    pub ends_at_ms: u64,
}

/// Background-music ducking envelope state computed in pure integer basis points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuckEnvelopeState {
    /// Current target BGM gain in basis points (`0..=10_000`).
    pub target_gain_bps: u16,
    /// `true` while a voice cue is actively holding BGM ducked below unity.
    pub duck_active: bool,
    /// Timestamp (ms) when the envelope will finish recovering to unity.
    pub release_at_ms: u64,
}

impl Default for DuckEnvelopeState {
    fn default() -> Self {
        Self {
            target_gain_bps: BPS_SCALE,
            duck_active: false,
            release_at_ms: 0,
        }
    }
}

/// Scheduler configuration governing anti-spam pacing, ducking, and profile gating.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceDirectorConfig {
    /// Deterministic seed initializing the `SplitMix64` rotation PRNG.
    pub seed: u64,
    /// Minimum gap (ms) between consecutive non-preempting cues from any speaker.
    pub global_min_gap_ms: u64,
    /// Floor cooldown (ms) enforced per speaker in addition to the cue's own `cooldown_ms`.
    pub min_speaker_cooldown_ms: u64,
    /// Duration (ms) after a cue ends during which BGM ramps back to unity gain.
    pub duck_release_ms: u64,
    /// Active licensing profile (`NonCommercial` or `Commercial`).
    pub distribution_profile: DistributionProfile,
    /// Maximum number of recent dispatch records kept inside the snapshot ring.
    pub max_history_len: usize,
}

impl Default for VoiceDirectorConfig {
    fn default() -> Self {
        Self {
            seed: 0x0574_5241_4c5f_0071,
            global_min_gap_ms: 1_500,
            min_speaker_cooldown_ms: 2_500,
            duck_release_ms: 600,
            distribution_profile: DistributionProfile::NonCommercial,
            max_history_len: 64,
        }
    }
}

/// Outcome returned when a tabletop event is submitted to the director.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchDecision {
    /// Timestamp (ms) when the event was processed.
    pub timestamp_ms: u64,
    /// Triggering event kind.
    pub event_kind: VoiceEventKind,
    /// `true` when the event played immediately (possibly preempting another cue).
    pub played: bool,
    /// Resolved cue descriptor if played.
    pub cue: Option<VoiceCueDescriptor>,
    /// Cue identifier preempted by this event, when priority preemption occurred.
    pub preempted_cue_id: Option<String>,
    /// Suppression reason when `played == false`.
    pub suppression: Option<SuppressionReason>,
    /// Ducking envelope state immediately after processing this event.
    pub duck_state: DuckEnvelopeState,
}

/// Cumulative counters exposed for HUD telemetry and verification.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorCounters {
    pub total_events: u64,
    pub total_played: u64,
    pub total_suppressed: u64,
    pub total_preemptions: u64,
    pub total_commercial_fallbacks: u64,
}

/// Serializable, lossless state snapshot for deterministic save/restore and digest checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorSnapshot {
    pub config: VoiceDirectorConfig,
    pub rng_state: u64,
    pub last_time_ms: u64,
    pub last_global_played_ms: Option<u64>,
    pub active_cue: Option<ActiveCueState>,
    pub speaker_cooldown_until_ms: BTreeMap<String, u64>,
    pub last_cue_by_event: BTreeMap<VoiceEventKind, String>,
    pub duck_state: DuckEnvelopeState,
    pub counters: DirectorCounters,
    pub history: Vec<DispatchDecision>,
}
