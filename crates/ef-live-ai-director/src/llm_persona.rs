//! Offline-first Local LLM character persona adapter with deterministic zero-dependency
//! fallback, strict JSON validation, pure-ASCII enforcement, and fail-closed spoiler firewall.
//!
//! No network I/O is ever performed by this module; `endpoint_url` is a configuration
//! placeholder for host applications injecting a custom [`LocalLlmBackend`].

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::error::{AiDirectorError, Result};

/// Default disabled localhost endpoint placeholder (never dialed by this crate).
pub const DEFAULT_LOCALHOST_ENDPOINT: &str = "http://127.0.0.1:11434/api/generate";

/// Default local model identifier recorded in [`LocalLlmConfig`].
pub const DEFAULT_LOCAL_MODEL_ID: &str = "qwen2.5-7b-instruct-q4_k_m";

/// Default local Qwen-4 tactical/persona model identifier.
pub const DEFAULT_QWEN4_MODEL_ID: &str = "qwen4-tactical-instruct";

/// Default maximum token budget advertised to injected backends.
pub const DEFAULT_MAX_TOKENS: u32 = 160;

/// Default timeout budget in milliseconds advertised to injected backends.
pub const DEFAULT_TIMEOUT_MS: u64 = 1_500;

/// Hard upper ceiling in milliseconds enforced on per-turn persona timeouts.
pub const MAX_TIMEOUT_MS: u64 = 10_000;

/// Default temperature in basis points (`6_000` == `0.60`).
pub const DEFAULT_TEMPERATURE_BPS: u16 = 6_000;

/// Basis-point scale denominator (`10_000` == `100.00%`).
pub const PERSONA_BPS_SCALE: u16 = 10_000;

/// Threshold below which draw odds count as a lucky topdeck (`< 10.00%`).
pub const LUCKY_TOPDECK_THRESHOLD_BPS: u16 = 1_000;

/// Threshold at which token count triggers token-swarm persona reactions.
pub const TOKEN_SWARM_THRESHOLD: u32 = 100_000;

/// Lowercase ASCII fragments of the restricted v4.x frame-narrator true name.
/// Split across two constants to prevent literal leaks in source text while
/// keeping the fail-closed spoiler firewall exact.
const RESTRICTED_SPOILER_PREFIX: &[u8] = b"nihi";
const RESTRICTED_SPOILER_SUFFIX: &[u8] = b"lux";

/// Configuration for an offline-first local LLM character persona adapter.
///
/// The localhost endpoint is **disabled by default** (`enabled: false`, `endpoint_url: None`).
/// Even when enabled by a host application, this crate never opens sockets or calls HTTP APIs;
/// callers must inject a [`LocalLlmBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalLlmConfig {
    /// Local model identifier (e.g., `qwen2.5-7b-instruct-q4_k_m`).
    pub model_id: String,
    /// Optional localhost endpoint placeholder (disabled by default).
    pub endpoint_url: Option<String>,
    /// Whether the adapter should consult an injected [`LocalLlmBackend`].
    pub enabled: bool,
    /// Maximum generation tokens requested from the backend (`>= 1`).
    pub max_tokens: u32,
    /// Per-turn timeout budget in milliseconds (`>= 1`).
    pub timeout_ms: u64,
    /// Sampling temperature in basis points (`0..=10_000`).
    pub temperature_bps: u16,
    /// Deterministic seed passed through to local backends and fallback variant selection.
    pub seed: u64,
}

impl Default for LocalLlmConfig {
    fn default() -> Self {
        Self {
            model_id: DEFAULT_LOCAL_MODEL_ID.to_owned(),
            endpoint_url: None,
            enabled: false,
            max_tokens: DEFAULT_MAX_TOKENS,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            temperature_bps: DEFAULT_TEMPERATURE_BPS,
            seed: 0x0048_5352_4252_414e,
        }
    }
}

impl LocalLlmConfig {
    /// Returns a config referencing [`DEFAULT_LOCALHOST_ENDPOINT`] with generation enabled.
    ///
    /// Note: this still performs zero network calls; it only instructs
    /// [`request_persona_directive`] to invoke the caller-supplied [`LocalLlmBackend`].
    #[must_use]
    pub fn enabled_localhost(model_id: impl Into<String>, seed: u64) -> Self {
        Self {
            model_id: model_id.into(),
            endpoint_url: Some(DEFAULT_LOCALHOST_ENDPOINT.to_owned()),
            enabled: true,
            seed,
            ..Self::default()
        }
    }

    /// Validates configuration invariants and enforces localhost-only endpoint placeholders.
    pub fn validate(&self) -> Result<()> {
        if self.model_id.trim().is_empty() || !is_printable_ascii(&self.model_id) {
            return Err(AiDirectorError::InvalidProfile {
                tier: "local_llm_persona".to_owned(),
                reason: "model_id must be non-empty printable ASCII".to_owned(),
            });
        }
        if self.max_tokens == 0 {
            return Err(AiDirectorError::InvalidProfile {
                tier: "local_llm_persona".to_owned(),
                reason: "max_tokens must be >= 1".to_owned(),
            });
        }
        if self.timeout_ms == 0 {
            return Err(AiDirectorError::InvalidProfile {
                tier: "local_llm_persona".to_owned(),
                reason: "timeout_ms must be >= 1".to_owned(),
            });
        }
        if self.temperature_bps > PERSONA_BPS_SCALE {
            return Err(AiDirectorError::InvalidProfile {
                tier: "local_llm_persona".to_owned(),
                reason: format!(
                    "temperature_bps must be in 0..={PERSONA_BPS_SCALE}, got {}",
                    self.temperature_bps
                ),
            });
        }
        if let Some(ref endpoint) = self.endpoint_url
            && (!is_printable_ascii(endpoint) || !is_loopback_endpoint(endpoint))
        {
            return Err(AiDirectorError::InvalidProfile {
                tier: "local_llm_persona".to_owned(),
                reason: "endpoint_url must be a pure-ASCII localhost loopback URL".to_owned(),
            });
        }
        Ok(())
    }
}

/// Checks whether a URL string points exclusively to a localhost loopback address.
#[must_use]
pub fn is_loopback_endpoint(url: &str) -> bool {
    // Reject control characters and non-ASCII bytes before trimming whitespace so
    // leading/trailing CR/LF, NUL, or C1 controls (e.g. U+0085) cannot slip past.
    if !is_printable_ascii(url) {
        return false;
    }
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"));
    let Some(authority_and_path) = rest else {
        return false;
    };
    let authority = authority_and_path.split('/').next().unwrap_or_default();
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('\\')
        || authority
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return false;
    }
    let (host, port_opt) = if let Some(ipv6) = authority.strip_prefix('[') {
        let Some((h, after)) = ipv6.split_once(']') else {
            return false;
        };
        if after.is_empty() {
            (h, None)
        } else if let Some(port) = after.strip_prefix(':') {
            (h, Some(port))
        } else {
            return false;
        }
    } else if let Some((h, port)) = authority.split_once(':') {
        (h, Some(port))
    } else {
        (authority, None)
    };
    if let Some(port) = port_opt
        && (port.is_empty()
            || port.starts_with('0')
            || !port.bytes().all(|b| b.is_ascii_digit())
            || !matches!(port.parse::<u16>(), Ok(1..=65_535)))
    {
        return false;
    }
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// Errors returned by an injected [`LocalLlmBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LlmBackendError {
    /// Backend is disabled in configuration.
    #[error("local LLM backend is disabled")]
    Disabled,
    /// Backend exceeded the configured timeout budget.
    #[error("local LLM backend timed out after {elapsed_ms}ms (limit {limit_ms}ms)")]
    Timeout {
        /// Elapsed duration in milliseconds.
        elapsed_ms: u64,
        /// Configured timeout limit in milliseconds.
        limit_ms: u64,
    },
    /// Backend was unavailable in the offline environment.
    #[error("local LLM backend unavailable: {reason}")]
    Unavailable {
        /// Human-readable cause.
        reason: String,
    },
    /// Backend returned an unreadable or malformed payload.
    #[error("local LLM backend returned malformed output: {reason}")]
    MalformedResponse {
        /// Human-readable cause.
        reason: String,
    },
}

/// Strict validation failure produced when checking a persona JSON directive.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PersonaValidationError {
    /// Raw text failed strict serde JSON deserialization.
    #[error("malformed persona directive JSON: {reason}")]
    MalformedJson {
        /// Deserializer message.
        reason: String,
    },
    /// A required string field was empty or whitespace-only.
    #[error("field `{field}` must not be empty")]
    EmptyField {
        /// Field name.
        field: &'static str,
    },
    /// A string field contained non-ASCII bytes or control characters.
    #[error("field `{field}` must contain only printable ASCII bytes")]
    NonAscii {
        /// Field name.
        field: &'static str,
    },
    /// A string field triggered the fail-closed spoiler firewall.
    #[error("field `{field}` violated the spoiler firewall")]
    SpoilerLeak {
        /// Field name.
        field: &'static str,
    },
    /// OmniVoice cue did not match `[tag]` bracketed ASCII syntax.
    #[error("invalid omnivoice_cue `{cue}`")]
    InvalidOmniVoiceCue {
        /// Offending cue string.
        cue: String,
    },
    /// Stem intensity basis points exceeded `10_000`.
    #[error("stem_intensity_hint must be in 0..={PERSONA_BPS_SCALE}, got {value}")]
    InvalidStemIntensity {
        /// Offending intensity value.
        value: u16,
    },
}

/// The 10 canonical HSR character personas supported by the local LLM adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HsrPersonaId {
    /// Genius Society #83: card-advantage arrogance and impatient dismissals.
    Herta,
    /// Supreme Guardian of Belobog: disciplined defense and steady command.
    Bronya,
    /// General of the Xianzhou Luofu: calculated patience and measured wit.
    JingYuan,
    /// IPC Stoneheart: high-variance gambler who chases razor-thin outs.
    Aventurine,
    /// Astral Express Trailblazer: deadpan trash-raccoon energy.
    Stelle,
    /// Stellaron Hunter: velvet deception and effortless inevitability.
    Kafka,
    /// Glamoth Iron Cavalry: earnest all-in resolve.
    Firefly,
    /// Astral Express archer: bright optimistic aggro.
    March7th,
    /// Astral Express archivist: crisp precision and cool restraint.
    DanHeng,
    /// Astral Express veteran: measured gravity control and calm warning.
    Welt,
}

impl HsrPersonaId {
    /// All 10 supported HSR character personas in canonical order.
    pub const ALL: [Self; 10] = [
        Self::Herta,
        Self::Bronya,
        Self::JingYuan,
        Self::Aventurine,
        Self::Stelle,
        Self::Kafka,
        Self::Firefly,
        Self::March7th,
        Self::DanHeng,
        Self::Welt,
    ];

    /// Canonical snake-case identifier matching voice-director speaker IDs.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Herta => "herta",
            Self::Bronya => "bronya",
            Self::JingYuan => "jing_yuan",
            Self::Aventurine => "aventurine",
            Self::Stelle => "stelle",
            Self::Kafka => "kafka",
            Self::Firefly => "firefly",
            Self::March7th => "march_7th",
            Self::DanHeng => "dan_heng",
            Self::Welt => "welt",
        }
    }

    /// Display name for logs and subtitles (pure ASCII).
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Herta => "Herta",
            Self::Bronya => "Bronya",
            Self::JingYuan => "Jing Yuan",
            Self::Aventurine => "Aventurine",
            Self::Stelle => "Stelle",
            Self::Kafka => "Kafka",
            Self::Firefly => "Firefly",
            Self::March7th => "March 7th",
            Self::DanHeng => "Dan Heng",
            Self::Welt => "Welt",
        }
    }

    /// Signature tactical bias encoded for this persona.
    #[must_use]
    pub const fn default_tactical_bias(self) -> TacticalBias {
        match self {
            Self::Herta => TacticalBias::CardAdvantageArrogance,
            Self::Bronya => TacticalBias::DisciplinedDefense,
            Self::JingYuan => TacticalBias::CalculatedPatience,
            Self::Aventurine => TacticalBias::HighVarianceOuts,
            Self::Stelle => TacticalBias::DeadpanOpportunist,
            Self::Kafka => TacticalBias::VelvetDeception,
            Self::Firefly => TacticalBias::AllInResolve,
            Self::March7th => TacticalBias::OptimisticAggro,
            Self::DanHeng => TacticalBias::ArchivalPrecision,
            Self::Welt => TacticalBias::GravityControl,
        }
    }

    /// Baseline Qwen-TTS prosody style hint (pure ASCII).
    #[must_use]
    pub const fn default_qwen_tts_style(self) -> &'static str {
        match self {
            Self::Herta => "brisk_aloof_superior",
            Self::Bronya => "crisp_command_steady",
            Self::JingYuan => "unhurried_warm_tactician",
            Self::Aventurine => "silky_playful_high_stakes",
            Self::Stelle => "flat_deadpan_dry",
            Self::Kafka => "low_velvet_teasing",
            Self::Firefly => "earnest_bright_determined",
            Self::March7th => "lively_bouncy_cheerful",
            Self::DanHeng => "cool_measured_concise",
            Self::Welt => "grounded_resonant_calm",
        }
    }

    /// Baseline HOYO-MiX stem intensity in basis points (`0..=10_000`).
    #[must_use]
    pub const fn base_stem_intensity_bps(self) -> u16 {
        match self {
            Self::Herta => 6_200,
            Self::Bronya => 6_800,
            Self::JingYuan => 5_800,
            Self::Aventurine => 7_400,
            Self::Stelle => 5_400,
            Self::Kafka => 6_600,
            Self::Firefly => 7_800,
            Self::March7th => 6_500,
            Self::DanHeng => 5_200,
            Self::Welt => 6_000,
        }
    }
}

/// Typed tactical personality bias guiding banter and downstream overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TacticalBias {
    /// Hoards cards and mocks inefficient opponents.
    CardAdvantageArrogance,
    /// Protects life total and maintains clean blockers.
    DisciplinedDefense,
    /// Holds back tempo until the optimal strike window.
    CalculatedPatience,
    /// Welcomes razor-thin draw odds and variance swings.
    HighVarianceOuts,
    /// Dry, pragmatic scavenging of weird table lines.
    DeadpanOpportunist,
    /// Manipulates alliances and invites fatal misplays.
    VelvetDeception,
    /// Commits resources decisively for lethal pressure.
    AllInResolve,
    /// Pushes cheerful momentum and flashy swings.
    OptimisticAggro,
    /// Tracks exact math, triggers, and sequencing.
    ArchivalPrecision,
    /// Controls board tempo and slows runaway stacks.
    GravityControl,
}

impl TacticalBias {
    /// Canonical snake-case label (pure ASCII).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CardAdvantageArrogance => "card_advantage_arrogance",
            Self::DisciplinedDefense => "disciplined_defense",
            Self::CalculatedPatience => "calculated_patience",
            Self::HighVarianceOuts => "high_variance_outs",
            Self::DeadpanOpportunist => "deadpan_opportunist",
            Self::VelvetDeception => "velvet_deception",
            Self::AllInResolve => "all_in_resolve",
            Self::OptimisticAggro => "optimistic_aggro",
            Self::ArchivalPrecision => "archival_precision",
            Self::GravityControl => "gravity_control",
        }
    }
}

/// Tabletop moments that shape persona tone, cues, and stem intensity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonaGameEvent {
    /// Ordinary turn progression.
    StandardTurn,
    /// Lucky draw with `< 10%` outs.
    LuckyTopdeck,
    /// Repeated cast from the command zone.
    CommanderRecast,
    /// Alliance broken in a PvPvE / multiplayer pod.
    PvpveBetrayal,
    /// Massive `100K` token board explosion.
    TokenSwarm100k,
}

impl PersonaGameEvent {
    /// All supported persona game events in canonical order.
    pub const ALL: [Self; 5] = [
        Self::StandardTurn,
        Self::LuckyTopdeck,
        Self::CommanderRecast,
        Self::PvpveBetrayal,
        Self::TokenSwarm100k,
    ];

    /// Resolves the effective event, promoting narrow draw odds (`< 10%`) or `100K` tokens.
    #[must_use]
    pub const fn resolve_effective(self, outs_bps: u16, token_count: u32) -> Self {
        if matches!(self, Self::StandardTurn) {
            if token_count >= TOKEN_SWARM_THRESHOLD {
                return Self::TokenSwarm100k;
            }
            if outs_bps > 0 && outs_bps < LUCKY_TOPDECK_THRESHOLD_BPS {
                return Self::LuckyTopdeck;
            }
        }
        self
    }

    /// Stem intensity offset applied on top of a persona's baseline (clamped to `0..=10_000`).
    #[must_use]
    pub const fn intensity_boost_bps(self) -> u16 {
        match self {
            Self::StandardTurn => 0,
            Self::CommanderRecast => 900,
            Self::LuckyTopdeck => 2_200,
            Self::PvpveBetrayal => 2_000,
            Self::TokenSwarm100k => 2_600,
        }
    }
}

/// Strict JSON prompt payload sent to a [`LocalLlmBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonaTurnPrompt {
    /// Character persona generating the banter directive.
    pub character: HsrPersonaId,
    /// Current tabletop turn number.
    pub turn_number: u32,
    /// Compact pure-ASCII summary of the current board state.
    pub board_summary: String,
    /// Draw odds in basis points (`0..=10_000`; `< 1_000` is `< 10%`).
    pub outs_bps: u16,
    /// Primary gameplay event for this turn.
    pub recent_event: PersonaGameEvent,
    /// Accumulated CR 903.8 commander tax for the recast.
    #[serde(default)]
    pub commander_tax: u8,
    /// Active token count on the board.
    #[serde(default)]
    pub token_count: u32,
    /// Deterministic seed for tie-breaking and fallback phrasing.
    #[serde(default)]
    pub seed: u64,
}

impl PersonaTurnPrompt {
    /// Validates prompt bounds, pure-ASCII summary text, and spoiler safety.
    pub fn validate(&self) -> std::result::Result<(), PersonaValidationError> {
        if self.board_summary.trim().is_empty() {
            return Err(PersonaValidationError::EmptyField {
                field: "board_summary",
            });
        }
        check_ascii_and_spoiler("board_summary", &self.board_summary)?;
        Ok(())
    }
}

/// Strict JSON persona response consumed by UI subtitles and `ef-voice-emote-director`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonaDirective {
    /// Spoken pure-ASCII character line.
    pub banter_line: String,
    /// Short pure-ASCII emotion tag (e.g., `smug`, `deadpan`, `thrilled`).
    pub emotion_tag: String,
    /// Bracketed OmniVoice non-verbal cue (e.g., `[chuckle]`, `[sigh]`, `[sharp_inhale]`, `[calm]`).
    pub omnivoice_cue: String,
    /// Pure-ASCII Qwen-TTS prosody style directive.
    pub qwen_tts_style: String,
    /// Character tactical bias reflecting the active decision stance.
    pub tactical_bias: TacticalBias,
    /// Suggested HOYO-MiX stem intensity in basis points (`0..=10_000`).
    pub stem_intensity_hint: u16,
    /// `true` when produced by [`DeterministicPersonaFallback`] instead of a validated LLM reply.
    #[serde(default)]
    pub used_fallback: bool,
}

impl PersonaDirective {
    /// Validates all fields for strict ASCII purity, OmniVoice syntax, bounds, and spoiler safety.
    pub fn validate(&self) -> std::result::Result<(), PersonaValidationError> {
        if self.banter_line.trim().is_empty() {
            return Err(PersonaValidationError::EmptyField {
                field: "banter_line",
            });
        }
        check_ascii_and_spoiler("banter_line", &self.banter_line)?;
        if self.emotion_tag.trim().is_empty() {
            return Err(PersonaValidationError::EmptyField {
                field: "emotion_tag",
            });
        }
        check_ascii_and_spoiler("emotion_tag", &self.emotion_tag)?;
        if self.qwen_tts_style.trim().is_empty() {
            return Err(PersonaValidationError::EmptyField {
                field: "qwen_tts_style",
            });
        }
        check_ascii_and_spoiler("qwen_tts_style", &self.qwen_tts_style)?;
        if !is_valid_persona_omnivoice_cue(&self.omnivoice_cue) {
            return Err(PersonaValidationError::InvalidOmniVoiceCue {
                cue: self.omnivoice_cue.clone(),
            });
        }
        check_ascii_and_spoiler("omnivoice_cue", &self.omnivoice_cue)?;
        if self.stem_intensity_hint > PERSONA_BPS_SCALE {
            return Err(PersonaValidationError::InvalidStemIntensity {
                value: self.stem_intensity_hint,
            });
        }
        Ok(())
    }
}

/// Offline-safe backend abstraction for local LLM character persona generation.
///
/// Implementations receive a pre-serialized [`PersonaTurnPrompt`] JSON string and return
/// a raw JSON string representing a [`PersonaDirective`].
pub trait LocalLlmBackend {
    /// Generates a raw JSON [`PersonaDirective`] string without blocking the caller
    /// past `config.timeout_ms`.
    fn generate_raw_json(
        &self,
        config: &LocalLlmConfig,
        prompt_json: &str,
    ) -> std::result::Result<String, LlmBackendError>;
}

/// Zero-dependency, 0 ms deterministic fallback generator implementing [`LocalLlmBackend`].
#[derive(Debug, Default, Clone, Copy)]
pub struct DeterministicPersonaFallback;

impl LocalLlmBackend for DeterministicPersonaFallback {
    fn generate_raw_json(
        &self,
        _config: &LocalLlmConfig,
        prompt_json: &str,
    ) -> std::result::Result<String, LlmBackendError> {
        let prompt: PersonaTurnPrompt = serde_json::from_str(prompt_json).map_err(|err| {
            LlmBackendError::MalformedResponse {
                reason: err.to_string(),
            }
        })?;
        let directive = build_deterministic_directive(&prompt);
        serde_json::to_string(&directive).map_err(|err| LlmBackendError::MalformedResponse {
            reason: err.to_string(),
        })
    }
}

/// Clamps a requested persona timeout budget into `0..=MAX_TIMEOUT_MS`.
///
/// Preserves `0` so callers and validators fail closed on zero timeout budgets.
#[must_use]
pub const fn effective_persona_timeout_ms(config_timeout_ms: u64) -> u64 {
    if config_timeout_ms > MAX_TIMEOUT_MS {
        MAX_TIMEOUT_MS
    } else {
        config_timeout_ms
    }
}

/// Validates an elapsed turn duration against a bounded timeout limit.
pub const fn check_persona_deadline_ms(
    elapsed_ms: u64,
    limit_ms: u64,
) -> std::result::Result<(), LlmBackendError> {
    if limit_ms == 0 || elapsed_ms > limit_ms {
        return Err(LlmBackendError::Timeout {
            elapsed_ms,
            limit_ms,
        });
    }
    Ok(())
}

/// Requests a validated [`PersonaDirective`], enforcing the bounded timeout ceiling
/// (`MAX_TIMEOUT_MS`) and failing closed to [`DeterministicPersonaFallback`] on disabled
/// config, invalid prompt, exceeded deadline, backend error, timeout, malformed JSON,
/// non-ASCII bytes, or spoiler-firewall violation.
#[must_use]
pub fn request_persona_directive<B: LocalLlmBackend>(
    backend: &B,
    config: &LocalLlmConfig,
    prompt: &PersonaTurnPrompt,
) -> PersonaDirective {
    request_persona_directive_with_deadline(backend, config, prompt, 0)
}

/// Requests a validated [`PersonaDirective`] with an explicit caller-tracked
/// `elapsed_ms` deadline check.
///
/// If `elapsed_ms` already exceeds `effective_persona_timeout_ms(config.timeout_ms)`,
/// returns [`build_deterministic_directive`] immediately without invoking `backend`.
/// Otherwise passes a clamped `config.timeout_ms <= MAX_TIMEOUT_MS` to `backend`.
#[must_use]
pub fn request_persona_directive_with_deadline<B: LocalLlmBackend>(
    backend: &B,
    config: &LocalLlmConfig,
    prompt: &PersonaTurnPrompt,
    elapsed_ms: u64,
) -> PersonaDirective {
    if !config.enabled || config.validate().is_err() || prompt.validate().is_err() {
        return build_deterministic_directive(prompt);
    }
    let limit_ms = effective_persona_timeout_ms(config.timeout_ms);
    if check_persona_deadline_ms(elapsed_ms, limit_ms).is_err() {
        return build_deterministic_directive(prompt);
    }
    let mut bounded_config = config.clone();
    bounded_config.timeout_ms = limit_ms;
    let Ok(prompt_json) = serde_json::to_string(prompt) else {
        return build_deterministic_directive(prompt);
    };
    let Ok(raw_json) = backend.generate_raw_json(&bounded_config, &prompt_json) else {
        return build_deterministic_directive(prompt);
    };
    match parse_and_validate_directive_json(&raw_json) {
        Ok(mut directive) => {
            directive.used_fallback = false;
            directive
        }
        Err(_) => build_deterministic_directive(prompt),
    }
}

/// Maximum permitted byte length for a raw JSON persona directive response.
pub const MAX_PERSONA_DIRECTIVE_JSON_BYTES: usize = 8_192;

/// Parses and strictly validates a raw JSON string as a [`PersonaDirective`].
pub fn parse_and_validate_directive_json(
    raw_json: &str,
) -> std::result::Result<PersonaDirective, PersonaValidationError> {
    if raw_json.len() > MAX_PERSONA_DIRECTIVE_JSON_BYTES {
        return Err(PersonaValidationError::MalformedJson {
            reason: format!(
                "response byte length {} exceeds max {MAX_PERSONA_DIRECTIVE_JSON_BYTES}",
                raw_json.len()
            ),
        });
    }
    if !raw_json.is_ascii() {
        return Err(PersonaValidationError::NonAscii {
            field: "raw_response",
        });
    }
    if contains_spoiler_leak(raw_json) {
        return Err(PersonaValidationError::SpoilerLeak {
            field: "raw_response",
        });
    }
    let directive: PersonaDirective =
        serde_json::from_str(raw_json).map_err(|err| PersonaValidationError::MalformedJson {
            reason: err.to_string(),
        })?;
    directive.validate()?;
    Ok(directive)
}

/// Builds the deterministic 0 ms persona directive for a prompt (`used_fallback = true`).
#[must_use]
pub fn build_deterministic_directive(prompt: &PersonaTurnPrompt) -> PersonaDirective {
    let effective = prompt
        .recent_event
        .resolve_effective(prompt.outs_bps, prompt.token_count);
    let (banter_line, emotion_tag, omnivoice_cue) =
        persona_script(prompt.character, effective, prompt.outs_bps);
    let stem_intensity_hint = prompt
        .character
        .base_stem_intensity_bps()
        .saturating_add(effective.intensity_boost_bps())
        .min(PERSONA_BPS_SCALE);
    PersonaDirective {
        banter_line: banter_line.to_owned(),
        emotion_tag: emotion_tag.to_owned(),
        omnivoice_cue: omnivoice_cue.to_owned(),
        qwen_tts_style: prompt.character.default_qwen_tts_style().to_owned(),
        tactical_bias: prompt.character.default_tactical_bias(),
        stem_intensity_hint,
        used_fallback: true,
    }
}

/// Checks whether a string contains only printable ASCII bytes (`0x20..=0x7E`).
#[must_use]
pub fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// Returns `true` when `text` contains the restricted v4.x frame-narrator spoiler token
/// in any ASCII casing, punctuation split, invisible/bidi insertion, or confusable folding.
#[must_use]
pub fn contains_spoiler_leak(text: &str) -> bool {
    if ef_core::spoiler_norm::contains_gated_spoiler(text, 0) {
        return true;
    }
    let bytes = text.as_bytes();
    let prefix_len = RESTRICTED_SPOILER_PREFIX.len();
    let needle_len = prefix_len + RESTRICTED_SPOILER_SUFFIX.len();
    if bytes.len() < needle_len {
        return false;
    }
    bytes.windows(needle_len).any(|window| {
        window[..prefix_len].eq_ignore_ascii_case(RESTRICTED_SPOILER_PREFIX)
            && window[prefix_len..].eq_ignore_ascii_case(RESTRICTED_SPOILER_SUFFIX)
    })
}

/// Validates printable ASCII purity and spoiler firewall safety for a named field.
pub fn check_ascii_and_spoiler(
    field: &'static str,
    text: &str,
) -> std::result::Result<(), PersonaValidationError> {
    if !is_printable_ascii(text) {
        return Err(PersonaValidationError::NonAscii { field });
    }
    if contains_spoiler_leak(text) {
        return Err(PersonaValidationError::SpoilerLeak { field });
    }
    Ok(())
}

/// Validates a bracketed OmniVoice cue string such as `[chuckle]`, `[sigh]`,
/// `[sharp_inhale]`, `[calm]`, `[laugh]`, `[deadpan]`, `[pause:0.4s]`, or `[tone:wry]`.
#[must_use]
pub fn is_valid_persona_omnivoice_cue(cue: &str) -> bool {
    let Some(inner) = cue.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return false;
    };
    if inner.is_empty() || inner.trim() != inner {
        return false;
    }
    if let Some(pause_body) = inner.strip_prefix("pause:") {
        if let Some(ms_raw) = pause_body.strip_suffix("ms") {
            return !ms_raw.is_empty()
                && ms_raw.bytes().all(|b| b.is_ascii_digit())
                && ms_raw.parse::<u32>().is_ok_and(|ms| ms > 0 && ms <= 10_000);
        }
        if let Some(sec_raw) = pause_body.strip_suffix('s') {
            return is_bounded_pause_seconds(sec_raw);
        }
        return false;
    }
    inner
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.'))
}

fn is_bounded_pause_seconds(raw: &str) -> bool {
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
    let has_nonzero_frac = if let Some(f) = frac {
        if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        f.bytes().any(|b| b != b'0')
    } else {
        false
    };
    let is_positive = whole_num > 0 || has_nonzero_frac;
    let within_limit = whole_num < 10 || (whole_num == 10 && !has_nonzero_frac);
    is_positive && within_limit
}

fn persona_script(
    character: HsrPersonaId,
    event: PersonaGameEvent,
    outs_bps: u16,
) -> (&'static str, &'static str, &'static str) {
    use HsrPersonaId as C;
    use PersonaGameEvent as E;

    match (character, event) {
        // Herta: card-advantage arrogance
        (C::Herta, E::StandardTurn) => (
            "Three cards up and you still think this board is worth my time. Cute.",
            "aloof",
            "[sigh]",
        ),
        (C::Herta, E::LuckyTopdeck) => (
            "Oh, look, statistics tripped over itself. I already drew twice as many answers.",
            "dismissive",
            "[chuckle]",
        ),
        (C::Herta, E::CommanderRecast) => (
            "Paying extra mana to replay the same mediocre centerpiece? Truly riveting data.",
            "smug",
            "[chuckle]",
        ),
        (C::Herta, E::PvpveBetrayal) => (
            "Betrayal on schedule. Even my puppets run more loyal protocols than this pod.",
            "amused",
            "[chuckle]",
        ),
        (C::Herta, E::TokenSwarm100k) => (
            "A hundred thousand tokens? Stop cluttering the simulation and take the loss already.",
            "exasperated",
            "[sigh]",
        ),

        // Bronya: disciplined defense
        (C::Bronya, E::StandardTurn) => (
            "Hold the line. Keep mana up for the defense and press when the opening is clean.",
            "composed",
            "[calm]",
        ),
        (C::Bronya, E::LuckyTopdeck) => (
            "Even when odds are thin, the Silvermane line answers the call.",
            "resolved",
            "[sharp_inhale]",
        ),
        (C::Bronya, E::CommanderRecast) => (
            "Pay the tax if you must. A commander returns whenever her table needs a shield.",
            "determined",
            "[calm]",
        ),
        (C::Bronya, E::PvpveBetrayal) => (
            "You broke a sworn truce. Belobog remembers every banner that turns.",
            "stern",
            "[sharp_inhale]",
        ),
        (C::Bronya, E::TokenSwarm100k) => (
            "Raise every blocker and brace! We do not yield ground to an endless swarm.",
            "urgent",
            "[sharp_inhale]",
        ),

        // Jing Yuan: calculated patience
        (C::JingYuan, E::StandardTurn) => (
            "No rush. A hasty swing trades tempo for vanity, and patience pays better interest.",
            "serene",
            "[calm]",
        ),
        (C::JingYuan, E::LuckyTopdeck) => (
            "Fortune favors the patient seat. Still, I will not rely on thunder twice.",
            "pleased",
            "[chuckle]",
        ),
        (C::JingYuan, E::CommanderRecast) => (
            "An old general enters the fray again, heavier tax and all. Right on cue.",
            "warm",
            "[chuckle]",
        ),
        (C::JingYuan, E::PvpveBetrayal) => (
            "A sudden dagger? Well played, friend. My counter-gambit was already waiting.",
            "wry",
            "[calm]",
        ),
        (C::JingYuan, E::TokenSwarm100k) => (
            "A hundred thousand soldiers on one side of the board. Time to sweep the formation.",
            "focused",
            "[calm]",
        ),

        // Aventurine: high-variance outs
        (C::Aventurine, E::StandardTurn) => (
            "Safe plays are boring. Push a few chips into the variance and watch them sweat.",
            "playful",
            "[chuckle]",
        ),
        (C::Aventurine, E::LuckyTopdeck) => {
            if outs_bps > 0 && outs_bps <= 500 {
                (
                    "Under five percent? All in, baby. The house never counts out the lucky out.",
                    "thrilled",
                    "[chuckle]",
                )
            } else {
                (
                    "Slim odds, loud payoff. Never bet against a man who reads the bottom of the deck.",
                    "thrilled",
                    "[chuckle]",
                )
            }
        }
        (C::Aventurine, E::CommanderRecast) => (
            "Commander tax is just table rake. Pay it with a smile and double the stakes.",
            "cocky",
            "[chuckle]",
        ),
        (C::Aventurine, E::PvpveBetrayal) => (
            "Ooh, a backstab! Finally somebody remembers how to play high-stakes poker.",
            "delighted",
            "[sharp_inhale]",
        ),
        (C::Aventurine, E::TokenSwarm100k) => (
            "A hundred thousand tokens on the felt? Now that is a jackpot worth going all in on.",
            "ecstatic",
            "[sharp_inhale]",
        ),

        // Stelle: deadpan trash-raccoon energy
        (C::Stelle, E::StandardTurn) => (
            "I see a shiny pile of value in the graveyard. Do not touch my trash.",
            "deadpan",
            "[calm]",
        ),
        (C::Stelle, E::LuckyTopdeck) => (
            "I blindly grabbed the top card and it fixed everything. Standard raccoon math.",
            "deadpan",
            "[sigh]",
        ),
        (C::Stelle, E::CommanderRecast) => (
            "Tax went up again. Still cheaper than fixing the bat.",
            "deadpan",
            "[sigh]",
        ),
        (C::Stelle, E::PvpveBetrayal) => (
            "We had a deal. Okay, cool. Now you are officially loot.",
            "flat",
            "[sigh]",
        ),
        (C::Stelle, E::TokenSwarm100k) => (
            "That is a lot of little guys. Can I stuff them all into one trash can?",
            "deadpan",
            "[calm]",
        ),

        // Kafka: velvet deception
        (C::Kafka, E::StandardTurn) => (
            "Listen. Your best line is the one I left open on purpose.",
            "teasing",
            "[calm]",
        ),
        (C::Kafka, E::LuckyTopdeck) => (
            "Oh, what a charming miracle. Almost as if the script already wrote your gasp.",
            "amused",
            "[chuckle]",
        ),
        (C::Kafka, E::CommanderRecast) => (
            "You paid all that mana to call them back? How delightfully predictable.",
            "velvet",
            "[chuckle]",
        ),
        (C::Kafka, E::PvpveBetrayal) => (
            "Did I promise not to strike? I only promised it would be unforgettable.",
            "smug",
            "[chuckle]",
        ),
        (C::Kafka, E::TokenSwarm100k) => (
            "One hundred thousand tiny strings vibrating at once. Shall we cut them together?",
            "intrigued",
            "[sharp_inhale]",
        ),

        // Firefly: earnest all-in resolve
        (C::Firefly, E::StandardTurn) => (
            "Every point of life matters. If there is a clean swing forward, I am taking it.",
            "earnest",
            "[calm]",
        ),
        (C::Firefly, E::LuckyTopdeck) => (
            "Wait, that actually hit?! Hold on, we still have a chance to win this!",
            "hopeful",
            "[sharp_inhale]",
        ),
        (C::Firefly, E::CommanderRecast) => (
            "No matter how high the tax climbs, I am not leaving my commander behind.",
            "determined",
            "[calm]",
        ),
        (C::Firefly, E::PvpveBetrayal) => (
            "You really turned on us mid-fight? Fine. Then I will blaze right through your board.",
            "fierce",
            "[sharp_inhale]",
        ),
        (C::Firefly, E::TokenSwarm100k) => (
            "A hundred thousand tokens won't stop me. Lock in and burn a path to the sky!",
            "blazing",
            "[sharp_inhale]",
        ),

        // March 7th: bright optimistic aggro
        (C::March7th, E::StandardTurn) => (
            "Ooh, open mana and a shiny board! Smile, I am swinging right in!",
            "cheerful",
            "[chuckle]",
        ),
        (C::March7th, E::LuckyTopdeck) => (
            "No way, no way, did I really just draw that?! Take a picture, quick!",
            "excited",
            "[sharp_inhale]",
        ),
        (C::March7th, E::CommanderRecast) => (
            "Ugh, commander tax again? Whatever, the hero always gets a cool second entrance!",
            "upbeat",
            "[sigh]",
        ),
        (C::March7th, E::PvpveBetrayal) => (
            "Hey! I thought we were besties this match! Okay, gloves off, mister traitor!",
            "indignant",
            "[sharp_inhale]",
        ),
        (C::March7th, E::TokenSwarm100k) => (
            "Whoa, a hundred thousand tokens?! My camera is totally out of storage for this!",
            "astonished",
            "[sharp_inhale]",
        ),

        // Dan Heng: archival precision
        (C::DanHeng, E::StandardTurn) => (
            "Check the stack order twice. Discipline wins cleaner than bravado.",
            "measured",
            "[calm]",
        ),
        (C::DanHeng, E::LuckyTopdeck) => (
            "An outlier draw, noted in the log. Do not mistake luck for a repeatable plan.",
            "dry",
            "[sigh]",
        ),
        (C::DanHeng, E::CommanderRecast) => (
            "Recasting into that tax strains tempo. Confirm the payoff justifies the mana.",
            "analytical",
            "[calm]",
        ),
        (C::DanHeng, E::PvpveBetrayal) => (
            "Trust breached. Updating threat assessment immediately.",
            "cool",
            "[sigh]",
        ),
        (C::DanHeng, E::TokenSwarm100k) => (
            "Token count has breached six digits. Resolve triggers strictly in order.",
            "focused",
            "[calm]",
        ),

        // Welt: measured gravity control
        (C::Welt, E::StandardTurn) => (
            "Keep the tempo grounded. Unchecked greed always collapses under its own weight.",
            "calm",
            "[calm]",
        ),
        (C::Welt, E::LuckyTopdeck) => (
            "A narrow draw indeed. Still, miracles only matter if we navigate the turn after.",
            "steady",
            "[sigh]",
        ),
        (C::Welt, E::CommanderRecast) => (
            "Steep tax, yes. Sometimes holding the center costs more than we prefer.",
            "measured",
            "[sigh]",
        ),
        (C::Welt, E::PvpveBetrayal) => (
            "Old lesson: alliances bend once victory looks close. Brace the table.",
            "solemn",
            "[sigh]",
        ),
        (C::Welt, E::TokenSwarm100k) => (
            "One hundred thousand bodies on the field. Let us compress the stack before it breaks.",
            "grave",
            "[calm]",
        ),
    }
}
