//! Opt-in local Qwen-4 tactical action-ranking adapter with strict JSON schema
//! verification, loopback-only endpoint enforcement, and fail-closed deterministic
//! Minimax fallback.
//!
//! Zero network I/O occurs inside this crate. Host applications desiring live
//! localhost inference inject a [`Qwen4TacticalBackend`] targeting an OpenAI-compatible
//! `127.0.0.1` / `localhost` / `[::1]` endpoint.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::minimax_search::{
    AiDecisionSource, AiStepDecision, AiStepExecutor, AiStepRequest, MinimaxSearchConfig,
    TacticalAction, TacticalBoardState, search_minimax,
};

/// Default local Qwen-4 tactical model identifier.
pub const DEFAULT_QWEN4_MODEL_ID: &str = "qwen4-tactical-instruct";

/// Default disabled localhost OpenAI-compatible chat-completions endpoint placeholder.
pub const DEFAULT_QWEN4_ENDPOINT: &str = "http://127.0.0.1:8080/v1/chat/completions";

/// Contract schema version for Qwen-4 tactical ranking payloads.
pub const QWEN4_SCHEMA_VERSION: u32 = 1;

/// Default per-decision timeout budget advertised to injected backends (milliseconds).
pub const DEFAULT_QWEN4_TIMEOUT_MS: u64 = 1_500;

/// Default minimum confidence basis points (`5_000` == `50.0%`) required to override Minimax.
pub const DEFAULT_MIN_CONFIDENCE_BPS: u16 = 5_000;

/// Basis-point scale denominator (`10_000` == `100.0%`).
pub const QWEN4_BPS_SCALE: u16 = 10_000;

/// Configuration for the opt-in localhost Qwen-4 tactical adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Qwen4AdapterConfig {
    /// Disabled by default so offline runs stay strictly deterministic.
    pub enabled: bool,
    /// Local Qwen-4 model identifier.
    pub model_id: String,
    /// Optional localhost loopback OpenAI-compatible endpoint URL.
    pub endpoint_url: Option<String>,
    /// Per-decision timeout budget in milliseconds (`>= 1`).
    pub timeout_ms: u64,
    /// Maximum response tokens requested from the local backend (`>= 1`).
    pub max_tokens: u32,
    /// Sampling temperature in basis points (`0..=10_000`).
    pub temperature_bps: u16,
    /// Minimum model confidence required before overriding Minimax baseline.
    pub min_confidence_bps: u16,
}

impl Default for Qwen4AdapterConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model_id: DEFAULT_QWEN4_MODEL_ID.to_owned(),
            endpoint_url: None,
            timeout_ms: DEFAULT_QWEN4_TIMEOUT_MS,
            max_tokens: 192,
            temperature_bps: 2_000,
            min_confidence_bps: DEFAULT_MIN_CONFIDENCE_BPS,
        }
    }
}

impl Qwen4AdapterConfig {
    /// Builds an enabled localhost config targeting [`DEFAULT_QWEN4_ENDPOINT`].
    #[must_use]
    pub fn enabled_localhost() -> Self {
        Self {
            enabled: true,
            endpoint_url: Some(DEFAULT_QWEN4_ENDPOINT.to_owned()),
            ..Self::default()
        }
    }

    /// Validates pure-ASCII, bounds, and localhost-only loopback invariants.
    pub fn validate(&self) -> Result<(), Qwen4FallbackReason> {
        if self.model_id.trim().is_empty() || !is_clean_ascii(&self.model_id) {
            return Err(Qwen4FallbackReason::InvalidConfig {
                reason: "model_id must be non-empty printable ASCII".to_owned(),
            });
        }
        if self.timeout_ms == 0 || self.max_tokens == 0 {
            return Err(Qwen4FallbackReason::InvalidConfig {
                reason: "timeout_ms and max_tokens must be >= 1".to_owned(),
            });
        }
        if self.temperature_bps > QWEN4_BPS_SCALE || self.min_confidence_bps > QWEN4_BPS_SCALE {
            return Err(Qwen4FallbackReason::InvalidConfig {
                reason: "basis-point fields must be in 0..=10000".to_owned(),
            });
        }
        if let Some(ref url) = self.endpoint_url
            && !is_localhost_loopback_url(url)
        {
            return Err(Qwen4FallbackReason::NonLocalEndpoint {
                endpoint: url.clone(),
            });
        }
        Ok(())
    }
}

/// Checks that `url` targets exclusively a localhost loopback host over HTTP(S).
#[must_use]
pub fn is_localhost_loopback_url(url: &str) -> bool {
    if !is_clean_ascii(url) {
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

/// Pure printable ASCII check (rejects control chars and non-ASCII bytes).
#[must_use]
pub fn is_clean_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

/// Public candidate descriptor embedded inside [`Qwen4TacticalRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Qwen4ActionCandidate {
    /// Original index into the caller's candidate slice.
    pub index: usize,
    /// Deterministic action signature.
    pub signature: String,
    /// Effective mana cost.
    pub mana_cost: u32,
    /// Deterministic minimax baseline score.
    pub minimax_score: i64,
}

/// Structured prompt request sent to a local Qwen-4 tactical backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Qwen4TacticalRequest {
    /// Contract schema version (`QWEN4_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Local model identifier.
    pub model_id: String,
    /// Hex-encoded canonical state hash.
    pub state_hash_hex: String,
    /// Turn number.
    pub turn_number: u32,
    /// Acting seat ID.
    pub acting_player: u64,
    /// Public `(seat_id, life)` summary sorted by seat.
    pub life_summary: Vec<(u64, i32)>,
    /// Current LIFO stack item count.
    pub stack_len: usize,
    /// Ranked candidate list.
    pub candidates: Vec<Qwen4ActionCandidate>,
    /// Pure-ASCII structured ranking prompt.
    pub prompt_text: String,
}

impl Qwen4TacticalRequest {
    /// Renders an OpenAI-compatible `/v1/chat/completions` JSON request body.
    #[must_use]
    pub fn to_openai_chat_payload(&self, config: &Qwen4AdapterConfig) -> serde_json::Value {
        serde_json::json!({
            "model": self.model_id,
            "temperature": f64::from(config.temperature_bps) / f64::from(QWEN4_BPS_SCALE),
            "max_tokens": config.max_tokens,
            "response_format": { "type": "json_object" },
            "messages": [
                {
                    "role": "system",
                    "content": "You are a deterministic card-game tactical ranker. Respond ONLY with strict JSON matching {\"chosen_index\":int,\"confidence_bps\":0..10000,\"rationale\":\"ascii\",\"alternative_index\":int|null}."
                },
                {
                    "role": "user",
                    "content": self.prompt_text
                }
            ]
        })
    }
}

/// Strict JSON schema returned by a local Qwen-4 tactical backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Qwen4TacticalChoice {
    /// Chosen index into `candidates`.
    pub chosen_index: usize,
    /// Model self-reported confidence in basis points (`0..=10_000`).
    pub confidence_bps: u16,
    /// Concise pure-ASCII tactical rationale.
    pub rationale: String,
    /// Optional runner-up candidate index.
    pub alternative_index: Option<usize>,
}

/// Reason a Qwen-4 tactical call failed closed to deterministic Minimax.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Qwen4FallbackReason {
    /// Adapter disabled by config.
    #[error("qwen4 adapter disabled")]
    Disabled,
    /// Configuration failed validation.
    #[error("invalid qwen4 config: {reason}")]
    InvalidConfig {
        /// Human-readable cause.
        reason: String,
    },
    /// Endpoint was not a loopback address.
    #[error("rejected non-localhost endpoint: {endpoint}")]
    NonLocalEndpoint {
        /// Rejected endpoint string.
        endpoint: String,
    },
    /// Backend offline or unreachable.
    #[error("qwen4 backend offline")]
    Offline,
    /// Backend timed out.
    #[error("qwen4 backend timed out after {elapsed_ms}ms (limit {limit_ms}ms)")]
    Timeout {
        /// Elapsed milliseconds.
        elapsed_ms: u64,
        /// Timeout ceiling.
        limit_ms: u64,
    },
    /// Backend returned a non-success HTTP status or transport failure.
    #[error("qwen4 backend error: {reason}")]
    BackendError {
        /// Pure-ASCII failure cause.
        reason: String,
    },
    /// Raw output failed strict JSON parsing or schema checks.
    #[error("malformed qwen4 json: {reason}")]
    MalformedJson {
        /// Deserializer error.
        reason: String,
    },
    /// Model selected an out-of-bounds candidate index.
    #[error("illegal candidate index {index} (count {candidate_count})")]
    IllegalIndex {
        /// Returned index.
        index: usize,
        /// Number of legal candidates.
        candidate_count: usize,
    },
    /// Model confidence fell below the configured threshold.
    #[error("confidence {confidence_bps} bps below minimum {min_required_bps} bps")]
    LowConfidence {
        /// Returned confidence.
        confidence_bps: u16,
        /// Configured minimum.
        min_required_bps: u16,
    },
}

/// Transport error emitted by an injected [`Qwen4TacticalBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Qwen4BackendError {
    /// Local endpoint is offline.
    #[error("offline")]
    Offline,
    /// Request exceeded timeout budget.
    #[error("timed out after {elapsed_ms}ms (limit {limit_ms}ms)")]
    Timeout {
        /// Elapsed time.
        elapsed_ms: u64,
        /// Configured timeout limit.
        limit_ms: u64,
    },
    /// Other pure-ASCII error message.
    #[error("{0}")]
    Other(String),
}

/// Pluggable local backend trait for Qwen-4 tactical action ranking.
pub trait Qwen4TacticalBackend {
    /// Invokes a local model (or test stub) and returns raw JSON response text.
    fn rank_actions(
        &self,
        request: &Qwen4TacticalRequest,
        config: &Qwen4AdapterConfig,
    ) -> Result<String, Qwen4BackendError>;
}

/// Always-offline backend guaranteed to perform zero I/O and trigger deterministic fallback.
#[derive(Debug, Clone, Copy, Default)]
pub struct OfflineQwen4Backend;

impl Qwen4TacticalBackend for OfflineQwen4Backend {
    fn rank_actions(
        &self,
        _request: &Qwen4TacticalRequest,
        _config: &Qwen4AdapterConfig,
    ) -> Result<String, Qwen4BackendError> {
        Err(Qwen4BackendError::Offline)
    }
}

/// Builds a deterministic, pure-ASCII [`Qwen4TacticalRequest`] from public state.
#[must_use]
pub fn build_qwen4_tactical_request(
    state: &TacticalBoardState,
    candidates: &[TacticalAction],
    ranked_scores: &[(usize, i64)],
    model_id: &str,
    extra_context: Option<&str>,
) -> Qwen4TacticalRequest {
    let score_map: std::collections::BTreeMap<usize, i64> = ranked_scores.iter().copied().collect();
    let action_list: Vec<Qwen4ActionCandidate> = candidates
        .iter()
        .enumerate()
        .map(|(index, action)| Qwen4ActionCandidate {
            index,
            signature: action.action_signature(),
            mana_cost: action.effective_mana(),
            minimax_score: score_map.get(&index).copied().unwrap_or(0),
        })
        .collect();
    let life_summary: Vec<(u64, i32)> = state
        .players
        .iter()
        .map(|(pid, p)| (u64::from(pid.0), p.life))
        .collect();
    let state_hash_hex = format!("{:016x}", state.canonical_hash());

    let mut prompt = format!(
        "turn={} actor={} stack={} state={} life={:?} actions=",
        state.turn_number,
        state.priority_player.0,
        state.stack.len(),
        state_hash_hex,
        life_summary
    );
    for c in &action_list {
        prompt.push_str(&format!(
            "[#{} {} mana={} mm={}] ",
            c.index, c.signature, c.mana_cost, c.minimax_score
        ));
    }
    if let Some(ctx) = extra_context
        && !ctx.trim().is_empty()
        && is_clean_ascii(ctx)
    {
        prompt.push_str("ctx=");
        prompt.push_str(ctx.trim());
    }

    Qwen4TacticalRequest {
        schema_version: QWEN4_SCHEMA_VERSION,
        model_id: model_id.to_owned(),
        state_hash_hex,
        turn_number: state.turn_number,
        acting_player: u64::from(state.priority_player.0),
        life_summary,
        stack_len: state.stack.len(),
        candidates: action_list,
        prompt_text: prompt,
    }
}

/// Strictly parses a raw [`Qwen4TacticalChoice`] JSON object and enforces bounds & ASCII rules.
pub fn parse_qwen4_tactical_choice(
    raw_json: &str,
    candidate_count: usize,
) -> Result<Qwen4TacticalChoice, Qwen4FallbackReason> {
    if candidate_count == 0 {
        return Err(Qwen4FallbackReason::IllegalIndex {
            index: 0,
            candidate_count: 0,
        });
    }
    let choice: Qwen4TacticalChoice =
        serde_json::from_str(raw_json).map_err(|err| Qwen4FallbackReason::MalformedJson {
            reason: err.to_string(),
        })?;
    if choice.chosen_index >= candidate_count {
        return Err(Qwen4FallbackReason::IllegalIndex {
            index: choice.chosen_index,
            candidate_count,
        });
    }
    if let Some(alt) = choice.alternative_index
        && alt >= candidate_count
    {
        return Err(Qwen4FallbackReason::IllegalIndex {
            index: alt,
            candidate_count,
        });
    }
    if choice.confidence_bps > QWEN4_BPS_SCALE {
        return Err(Qwen4FallbackReason::MalformedJson {
            reason: format!("confidence_bps out of range: {}", choice.confidence_bps),
        });
    }
    if choice.rationale.trim().is_empty() || !is_clean_ascii(&choice.rationale) {
        return Err(Qwen4FallbackReason::MalformedJson {
            reason: "rationale must be non-empty printable ASCII".to_owned(),
        });
    }
    Ok(choice)
}

/// Strictly parses either a direct JSON object or an OpenAI chat-completions envelope
/// (handling JSON-escaped inner `content` strings cleanly).
pub fn parse_qwen4_response_envelope(
    raw_json: &str,
    candidate_count: usize,
) -> Result<Qwen4TacticalChoice, Qwen4FallbackReason> {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json)
        && let Some(content) = val
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(serde_json::Value::as_str)
    {
        return parse_qwen4_tactical_choice(content, candidate_count);
    }
    parse_qwen4_tactical_choice(raw_json, candidate_count)
}

/// Hybrid tactical bot combining bounded alpha-beta Minimax with opt-in local Qwen-4
/// reranking and fail-closed deterministic fallback.
#[derive(Debug, Clone)]
pub struct MinimaxQwen4Bot<B: Qwen4TacticalBackend> {
    /// Minimax search bounds and board evaluation weights.
    pub minimax_config: MinimaxSearchConfig,
    /// Opt-in localhost Qwen-4 configuration.
    pub qwen4_config: Qwen4AdapterConfig,
    /// Injected local Qwen-4 backend.
    pub backend: B,
}

impl<B: Qwen4TacticalBackend> MinimaxQwen4Bot<B> {
    /// Creates a new hybrid bot.
    #[must_use]
    pub const fn new(
        minimax_config: MinimaxSearchConfig,
        qwen4_config: Qwen4AdapterConfig,
        backend: B,
    ) -> Self {
        Self {
            minimax_config,
            qwen4_config,
            backend,
        }
    }

    /// Creates a strictly offline hybrid bot that always executes deterministic Minimax.
    #[must_use]
    pub fn offline_default() -> MinimaxQwen4Bot<OfflineQwen4Backend> {
        MinimaxQwen4Bot::new(
            MinimaxSearchConfig::default(),
            Qwen4AdapterConfig::default(),
            OfflineQwen4Backend,
        )
    }
}

impl<B: Qwen4TacticalBackend> AiStepExecutor for MinimaxQwen4Bot<B> {
    fn choose_action(&mut self, request: &AiStepRequest) -> AiStepDecision {
        let baseline = search_minimax(
            &request.state,
            &request.candidates,
            &request.opponent_responses,
            &self.minimax_config,
        );

        if request.candidates.is_empty() {
            return AiStepDecision {
                selected_index: baseline.selected_index,
                action: baseline.selected_action,
                score: baseline.score,
                source: AiDecisionSource::Minimax,
                fallback_reason: None,
                stats: baseline.stats,
            };
        }

        if !self.qwen4_config.enabled {
            return AiStepDecision {
                selected_index: baseline.selected_index,
                action: baseline.selected_action,
                score: baseline.score,
                source: AiDecisionSource::Minimax,
                fallback_reason: None,
                stats: baseline.stats,
            };
        }

        if let Err(reason) = self.qwen4_config.validate() {
            return AiStepDecision {
                selected_index: baseline.selected_index,
                action: baseline.selected_action,
                score: baseline.score,
                source: AiDecisionSource::MinimaxFallback,
                fallback_reason: Some(reason.to_string()),
                stats: baseline.stats,
            };
        }

        let qwen_req = build_qwen4_tactical_request(
            &request.state,
            &request.candidates,
            &baseline.ranked_actions,
            &self.qwen4_config.model_id,
            request.prompt_context.as_deref(),
        );

        let raw = match self.backend.rank_actions(&qwen_req, &self.qwen4_config) {
            Ok(text) => text,
            Err(err) => {
                let reason = match err {
                    Qwen4BackendError::Offline => Qwen4FallbackReason::Offline,
                    Qwen4BackendError::Timeout {
                        elapsed_ms,
                        limit_ms,
                    } => Qwen4FallbackReason::Timeout {
                        elapsed_ms,
                        limit_ms,
                    },
                    Qwen4BackendError::Other(msg) => {
                        Qwen4FallbackReason::BackendError { reason: msg }
                    }
                };
                return AiStepDecision {
                    selected_index: baseline.selected_index,
                    action: baseline.selected_action,
                    score: baseline.score,
                    source: AiDecisionSource::MinimaxFallback,
                    fallback_reason: Some(reason.to_string()),
                    stats: baseline.stats,
                };
            }
        };

        let choice = match parse_qwen4_response_envelope(&raw, request.candidates.len()) {
            Ok(c) => c,
            Err(reason) => {
                return AiStepDecision {
                    selected_index: baseline.selected_index,
                    action: baseline.selected_action,
                    score: baseline.score,
                    source: AiDecisionSource::MinimaxFallback,
                    fallback_reason: Some(reason.to_string()),
                    stats: baseline.stats,
                };
            }
        };

        if choice.confidence_bps < self.qwen4_config.min_confidence_bps {
            let reason = Qwen4FallbackReason::LowConfidence {
                confidence_bps: choice.confidence_bps,
                min_required_bps: self.qwen4_config.min_confidence_bps,
            };
            return AiStepDecision {
                selected_index: baseline.selected_index,
                action: baseline.selected_action,
                score: baseline.score,
                source: AiDecisionSource::MinimaxFallback,
                fallback_reason: Some(reason.to_string()),
                stats: baseline.stats,
            };
        }

        let selected_score = baseline
            .ranked_actions
            .iter()
            .find(|(idx, _)| *idx == choice.chosen_index)
            .map_or(baseline.score, |(_, s)| *s);

        AiStepDecision {
            selected_index: choice.chosen_index,
            action: request.candidates[choice.chosen_index].clone(),
            score: selected_score,
            source: AiDecisionSource::Qwen4Ranked,
            fallback_reason: None,
            stats: baseline.stats,
        }
    }

    fn bot_name(&self) -> &'static str {
        "minimax_qwen4_hybrid"
    }
}
