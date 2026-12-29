//! Server-side AI inference proxy contract with per-seat request/token budgets,
//! Book 1-4B Unicode-confusable Spoiler Firewall scrubbing, strict `Commercial`
//! narrator UUID enforcement, secret-redaction checks, and fail-closed backend routing.
//!
//! Pure-Rust, pure-integer (zero floating-point math), `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, deterministic, and 100% pure ASCII using `\u{...}` escapes.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::privacy_and_replay_guard::{GATEWAY_FALLBACK_NARRATOR_UUID, is_valid_uuid_syntax};

/// Maximum permitted prompt size in UTF-8 bytes.
pub const MAX_AI_PROMPT_BYTES: usize = 1_024;

/// Default maximum AI requests allowed per seat within one rate window.
pub const DEFAULT_MAX_AI_REQUESTS_PER_WINDOW: u32 = 16;

/// Default maximum AI tokens allowed per seat within one rate window.
pub const DEFAULT_MAX_AI_TOKENS_PER_WINDOW: u32 = 4_096;

/// First campaign book index where gated late-arc names are unlocked (Book 5A).
pub const PROXY_SPOILER_BOOK_5A_INDEX: u8 = 5;

/// Redaction marker emitted when an AI prompt or response triggers the spoiler gate.
pub const PROXY_SPOILER_MARKER: &str = "[REDACTED_SPOILER]";

/// Configured AI inference backend selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiBackendKind {
    /// Cloud-hosted Gemini API free-tier backend (key injected via Secret Manager).
    GeminiApiFreeTier,
    /// Optional scale-to-zero Cloud Run GPU local-LLM backend.
    LocalLlmCloudRunGpu,
    /// Zero-network deterministic offline fallback persona response.
    OfflineDeterministicFallback,
}

/// Non-secret availability flags for upstream AI backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiBackendAvailability {
    pub gemini_configured: bool,
    pub local_gpu_configured: bool,
    pub commercial_mode: bool,
}

/// Pure backend router failing closed to [`AiBackendKind::OfflineDeterministicFallback`]
/// whenever the requested upstream backend is unconfigured.
#[must_use]
pub const fn select_ai_backend(
    requested: AiBackendKind,
    availability: AiBackendAvailability,
) -> AiBackendKind {
    match requested {
        AiBackendKind::GeminiApiFreeTier => {
            if availability.gemini_configured {
                AiBackendKind::GeminiApiFreeTier
            } else {
                AiBackendKind::OfflineDeterministicFallback
            }
        }
        AiBackendKind::LocalLlmCloudRunGpu => {
            if availability.local_gpu_configured {
                AiBackendKind::LocalLlmCloudRunGpu
            } else {
                AiBackendKind::OfflineDeterministicFallback
            }
        }
        AiBackendKind::OfflineDeterministicFallback => AiBackendKind::OfflineDeterministicFallback,
    }
}

/// Per-seat pure-integer AI request and token budget state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatAiBudgetState {
    pub requests_used: u32,
    pub tokens_used: u32,
    pub max_requests: u32,
    pub max_tokens: u32,
}

impl Default for SeatAiBudgetState {
    fn default() -> Self {
        Self {
            requests_used: 0,
            tokens_used: 0,
            max_requests: DEFAULT_MAX_AI_REQUESTS_PER_WINDOW,
            max_tokens: DEFAULT_MAX_AI_TOKENS_PER_WINDOW,
        }
    }
}

/// Pure fail-closed budget consumption kernel shared with Kani proofs.
#[must_use]
pub const fn try_consume_ai_budget_pure(
    state: SeatAiBudgetState,
    request_tokens: u32,
) -> Option<SeatAiBudgetState> {
    if state.requests_used >= state.max_requests {
        return None;
    }
    let next_tokens = match state.tokens_used.checked_add(request_tokens) {
        Some(v) => v,
        None => return None,
    };
    if next_tokens > state.max_tokens {
        return None;
    }
    Some(SeatAiBudgetState {
        requests_used: state.requests_used + 1,
        tokens_used: next_tokens,
        max_requests: state.max_requests,
        max_tokens: state.max_tokens,
    })
}

/// Errors emitted by AI inference proxy validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AiProxyError {
    /// Prompt was empty or exceeded [`MAX_AI_PROMPT_BYTES`].
    #[error("AI prompt size {bytes} bytes outside 1..={max}")]
    InvalidPromptSize { bytes: usize, max: usize },
    /// Prompt contained disallowed ASCII or C1 control characters.
    #[error("AI prompt must not contain control characters")]
    ControlCharInPrompt,
    /// Seat exhausted its per-window request or token budget.
    #[error("AI seat budget exceeded")]
    BudgetExceeded,
    /// Upstream response contained potential secret/API-key material.
    #[error("AI response blocked: potential secret material detected")]
    SecretLeakBlocked,
}

/// Validated AI inference proxy request payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiProxyRequest {
    pub seat_index: u8,
    pub requested_backend: AiBackendKind,
    pub spoiler_book_index: u8,
    pub prompt_text: String,
    pub estimated_tokens: u32,
    pub voice_uuid: String,
    pub voice_non_commercial_only: bool,
}

/// Sanitized AI inference proxy response ready to return to the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiProxyDecision {
    pub resolved_backend: AiBackendKind,
    pub sanitized_prompt: String,
    pub sanitized_reply: String,
    pub prompt_spoiler_scrubbed: bool,
    pub reply_spoiler_scrubbed: bool,
    pub active_voice_uuid: String,
    pub voice_fallback_used: bool,
    pub next_budget: SeatAiBudgetState,
}

/// Checks for common secret/API-key substrings to ensure keys never leak in replies.
#[must_use]
pub fn contains_secret_like_material(text: &str) -> bool {
    text.contains("GEMINI_API_KEY")
        || text.contains("AIza")
        || text.contains("sk-")
        || text.contains("BEGIN PRIVATE KEY")
}

/// Evaluates and sanitizes an AI proxy request and proposed upstream reply.
pub fn process_ai_proxy_exchange(
    req: &AiProxyRequest,
    raw_reply: &str,
    availability: AiBackendAvailability,
    budget: SeatAiBudgetState,
) -> Result<AiProxyDecision, AiProxyError> {
    let prompt_bytes = req.prompt_text.len();
    if prompt_bytes == 0 || prompt_bytes > MAX_AI_PROMPT_BYTES {
        return Err(AiProxyError::InvalidPromptSize {
            bytes: prompt_bytes,
            max: MAX_AI_PROMPT_BYTES,
        });
    }
    if req.prompt_text.chars().any(|ch| {
        let code = ch as u32;
        (code < 0x20 && !matches!(ch, '\t' | '\n' | '\r')) || matches!(code, 0x7f..=0x9f)
    }) {
        return Err(AiProxyError::ControlCharInPrompt);
    }

    let next_budget = try_consume_ai_budget_pure(budget, req.estimated_tokens)
        .ok_or(AiProxyError::BudgetExceeded)?;

    let resolved_backend = select_ai_backend(req.requested_backend, availability);
    let (sanitized_prompt, prompt_spoiler_scrubbed) =
        scrub_proxy_spoiler(&req.prompt_text, req.spoiler_book_index);

    let effective_reply = if resolved_backend == AiBackendKind::OfflineDeterministicFallback {
        "Offline narrator fallback ready."
    } else {
        raw_reply
    };
    if contains_secret_like_material(effective_reply) {
        return Err(AiProxyError::SecretLeakBlocked);
    }

    let (sanitized_reply, reply_spoiler_scrubbed) =
        scrub_proxy_spoiler(effective_reply, req.spoiler_book_index);

    let valid_uuid = is_valid_uuid_syntax(&req.voice_uuid);
    let (active_voice_uuid, voice_fallback_used) =
        if !valid_uuid || (availability.commercial_mode && req.voice_non_commercial_only) {
            (GATEWAY_FALLBACK_NARRATOR_UUID.to_owned(), true)
        } else {
            (req.voice_uuid.clone(), false)
        };

    Ok(AiProxyDecision {
        resolved_backend,
        sanitized_prompt,
        sanitized_reply,
        prompt_spoiler_scrubbed,
        reply_spoiler_scrubbed,
        active_voice_uuid,
        voice_fallback_used,
        next_budget,
    })
}

fn fold_proxy_char(ch: char) -> Option<char> {
    let code = ch as u32;
    if matches!(
        code,
        0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2065
            | 0x2066..=0x2069
            | 0xFEFF
            | 0x00AD
            | 0x0300..=0x036F
            | 0xFE0E..=0xFE0F
    ) {
        return None;
    }
    let base = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else if (0x24B6..=0x24CF).contains(&code) {
        char::from_u32(u32::from(b'a') + (code - 0x24B6)).unwrap_or(ch)
    } else if (0x24D0..=0x24E9).contains(&code) {
        char::from_u32(u32::from(b'a') + (code - 0x24D0)).unwrap_or(ch)
    } else if (0x1D400..=0x1D6A3).contains(&code) {
        char::from_u32(u32::from(b'a') + ((code - 0x1D400) % 26)).unwrap_or(ch)
    } else {
        ch
    };
    if base.is_ascii() {
        return match base.to_ascii_lowercase() {
            'a'..='z' => Some(base.to_ascii_lowercase()),
            '1' | '!' | '|' => Some('i'),
            '0' => Some('o'),
            '3' => Some('e'),
            '4' | '@' => Some('a'),
            '5' | '$' => Some('s'),
            '7' => Some('t'),
            _ => None,
        };
    }
    match base {
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{026A}'
        | '\u{2170}' => Some('i'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{0274}' | '\u{00F1}' => Some('n'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{029C}' | '\u{210E}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' | '\u{029F}' | '\u{0142}' | '\u{217C}' => Some('l'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{1D1C}' | '\u{00FA}' | '\u{00FC}' => Some('u'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{2179}' => Some('x'),
        _ => None,
    }
}

fn collapse_repeats(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<char> = None;
    for ch in s.chars() {
        if prev != Some(ch) {
            out.push(ch);
            prev = Some(ch);
        }
    }
    out
}

/// Scrubs gated future-arc tokens before Book 5A (pure ASCII `\u{...}` confusable aware).
#[must_use]
pub fn scrub_proxy_spoiler(input: &str, book_index: u8) -> (String, bool) {
    if book_index >= PROXY_SPOILER_BOOK_5A_INDEX {
        return (input.to_owned(), false);
    }
    let needle = concat!("ni", "hilux");
    let has_bidi = input.chars().any(|c| {
        matches!(
            c,
            '\u{061C}' | '\u{200F}' | '\u{202D}' | '\u{202E}' | '\u{2066}' | '\u{2067}'
        )
    });
    let mut key = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(f) = fold_proxy_char(ch) {
            key.push(f);
        }
    }
    let collapsed = collapse_repeats(&key);
    let hit_fwd = key.contains(needle) || collapsed.contains(needle);
    let hit_rev = if has_bidi {
        let rev: String = key.chars().rev().collect();
        rev.contains(needle) || collapse_repeats(&rev).contains(needle)
    } else {
        false
    };
    if hit_fwd || hit_rev {
        (PROXY_SPOILER_MARKER.to_owned(), true)
    } else {
        (input.to_owned(), false)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): accepted AI budget transitions NEVER exceed
    /// `max_requests` or `max_tokens` and never overflow.
    #[kani::proof]
    fn prove_ai_budget_never_exceeds_cap() {
        let state = SeatAiBudgetState {
            requests_used: kani::any(),
            tokens_used: kani::any(),
            max_requests: kani::any(),
            max_tokens: kani::any(),
        };
        let req_tokens: u32 = kani::any();

        if let Some(next) = try_consume_ai_budget_pure(state, req_tokens) {
            assert!(next.requests_used <= state.max_requests);
            assert!(next.tokens_used <= state.max_tokens);
            assert!(next.requests_used == state.requests_used + 1);
            assert!(next.tokens_used == state.tokens_used + req_tokens);
        }
    }

    /// Harness 2 (zero-escape): unconfigured upstream AI backends ALWAYS fail
    /// closed to `OfflineDeterministicFallback`.
    #[kani::proof]
    fn prove_unconfigured_upstream_falls_back_offline() {
        let req_raw: u8 = kani::any();
        let req = match req_raw % 3 {
            0 => AiBackendKind::GeminiApiFreeTier,
            1 => AiBackendKind::LocalLlmCloudRunGpu,
            _ => AiBackendKind::OfflineDeterministicFallback,
        };
        let availability = AiBackendAvailability {
            gemini_configured: kani::any(),
            local_gpu_configured: kani::any(),
            commercial_mode: kani::any(),
        };

        let chosen = select_ai_backend(req, availability);
        if !availability.gemini_configured {
            assert!(chosen != AiBackendKind::GeminiApiFreeTier);
        }
        if !availability.local_gpu_configured {
            assert!(chosen != AiBackendKind::LocalLlmCloudRunGpu);
        }
    }
}
