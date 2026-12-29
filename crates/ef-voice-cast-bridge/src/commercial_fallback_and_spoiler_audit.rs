//! Commercial licensing fail-closed audit, OmniVoice `design_prompt`
//! completeness validation, and Book 1-4B subtitle Spoiler Firewall auditing
//! for `ef-voice-cast-bridge`.
//!
//! Reuses `crate::commercial_cast_fallback::{CAST_SPOILER_BOOK_5A_INDEX,
//! CastRouteKind, evaluate_cast_gate_pure, scrub_cast_metadata_spoiler}` and
//! `crate::manifest::DEFAULT_FALLBACK_NARRATOR_ID` (zero duplicated fallback or
//! spoiler logic, zero new local hash helpers).
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, zero `HashMap`, zero
//! floats, pure ASCII.

use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commercial_cast_fallback::{
    CAST_SPOILER_BOOK_5A_INDEX, CastRouteKind, evaluate_cast_gate_pure, scrub_cast_metadata_spoiler,
};
use crate::manifest::DEFAULT_FALLBACK_NARRATOR_ID;

/// Minimum byte length required for a trimmed OmniVoice `design_prompt`.
pub const MIN_DESIGN_PROMPT_BYTES: usize = 8;

/// Maximum byte length permitted for an OmniVoice `design_prompt`.
pub const MAX_DESIGN_PROMPT_BYTES: usize = 512;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const CAST_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Input cast record verified by [`audit_cast_entry_commercial_and_spoiler`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastAuditEntry {
    /// Canonical speaker identifier.
    pub speaker_id: String,
    /// Declared primary voice profile UUID or identifier.
    pub voice_id: String,
    /// `true` when derived from wiki `.ogg` recordings (always non-commercial).
    pub is_ogg_cloned: bool,
    /// Explicit `non_commercial_only` licensing tag.
    pub non_commercial_only: bool,
    /// Fallback narrator UUID configured on the cast entry.
    pub fallback_narrator_uuid: String,
    /// OmniVoice synthesis prompt describing target vocal delivery.
    pub design_prompt: String,
    /// Associated subtitle lines to audit against the Book 1-4B Spoiler Firewall.
    pub subtitle_lines: Vec<String>,
}

/// Errors raised when a cast entry fails commercial, prompt, or spoiler auditing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CastAuditError {
    /// Commercial distribution encountered a `non_commercial_only` voice without
    /// the canonical narrator fallback UUID.
    #[error("commercial gate blocked non-commercial voice for speaker '{speaker_id}'")]
    CommercialFallbackRequired {
        /// Offending speaker identifier.
        speaker_id: String,
    },
    /// OmniVoice `design_prompt` was empty, too short, too long, or non-ASCII.
    #[error("invalid design_prompt for speaker '{speaker_id}': {reason}")]
    InvalidDesignPrompt {
        /// Offending speaker identifier.
        speaker_id: String,
        /// Specific failure description.
        reason: &'static str,
    },
    /// Configured fallback UUID did not match valid `8-4-4-4-12` hex format.
    #[error("invalid fallback narrator UUID for speaker '{speaker_id}'")]
    InvalidFallbackUuid {
        /// Offending speaker identifier.
        speaker_id: String,
    },
    /// Subtitle line leaked the gated late-book narrator identity before Book 5A.
    #[error(
        "book {book_index} spoiler leak detected for speaker '{speaker_id}' at subtitle line {line_index}"
    )]
    SpoilerLeakInSubtitle {
        /// Offending speaker identifier.
        speaker_id: String,
        /// Book index checked (`< 5` gated).
        book_index: u8,
        /// Zero-based subtitle line index containing the leak.
        line_index: usize,
    },
}

/// Deterministic audit receipt emitted for a passing cast entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastEntryAuditOutcome {
    /// Canonical speaker identifier.
    pub speaker_id: String,
    /// Resolved voice ID permitted for distribution.
    pub effective_voice_id: String,
    /// Routing classification from `evaluate_cast_gate_pure`.
    pub route_kind: CastRouteKind,
    /// `true` when Commercial fallback replaced a non-commercial voice.
    pub fallback_applied: bool,
    /// Verified trimmed `design_prompt` byte length.
    pub design_prompt_len: usize,
    /// Number of subtitle lines verified clean against the spoiler firewall.
    pub subtitle_lines_checked: usize,
    /// Deterministic 16-hex audit digest.
    pub audit_digest_hex: String,
}

/// Pure commercial licensing fail-closed predicate.
#[must_use]
pub const fn check_commercial_fallback_allowed_pure(
    is_commercial: bool,
    is_non_commercial_voice: bool,
    uses_canonical_narrator_fallback: bool,
) -> bool {
    if is_commercial && is_non_commercial_voice {
        uses_canonical_narrator_fallback
    } else {
        true
    }
}

/// Pure `design_prompt` byte-length bounds check.
#[must_use]
pub const fn is_design_prompt_len_valid_pure(byte_len: usize) -> bool {
    byte_len >= MIN_DESIGN_PROMPT_BYTES && byte_len <= MAX_DESIGN_PROMPT_BYTES
}

/// Strict `8-4-4-4-12` ASCII hex UUID syntax check.
#[must_use]
pub fn is_valid_narrator_uuid_exact(uuid: &str) -> bool {
    let bytes = uuid.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (idx, &b) in bytes.iter().enumerate() {
        if idx == 8 || idx == 13 || idx == 18 || idx == 23 {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Validates an OmniVoice `design_prompt` is non-empty, bounded, and printable ASCII.
pub fn validate_design_prompt(prompt: &str) -> Result<usize, &'static str> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err("prompt must not be empty");
    }
    if !is_design_prompt_len_valid_pure(trimmed.len()) {
        return Err("prompt length outside 8..=512 bytes");
    }
    if !trimmed.is_ascii() || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("prompt must contain printable ASCII only");
    }
    Ok(trimmed.len())
}

const fn mix_audit_word(mut x: u64) -> u64 {
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 30;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    x
}

fn compute_audit_digest_hex(
    profile: DistributionProfile,
    book_index: u8,
    speaker_id: &str,
    effective_voice_id: &str,
    route_kind: CastRouteKind,
    subtitle_count: usize,
) -> String {
    let mut acc: u64 = 0x6a09_e667_f3bc_c908
        ^ u64::from(matches!(profile, DistributionProfile::Commercial))
        ^ (u64::from(book_index) << 8)
        ^ (u64::from(matches!(
            route_kind,
            CastRouteKind::CommercialNarratorFallback
        )) << 16)
        ^ (subtitle_count as u64).rotate_left(24);
    for &b in speaker_id.as_bytes() {
        acc = mix_audit_word(acc.rotate_left(5) ^ u64::from(b));
    }
    acc = mix_audit_word(acc ^ 0xff);
    for &b in effective_voice_id.as_bytes() {
        acc = mix_audit_word(acc.rotate_left(5) ^ u64::from(b));
    }
    format!("{acc:016x}")
}

/// Audits a single cast entry for Commercial licensing fallback safety,
/// OmniVoice `design_prompt` completeness, and Book 1-4B subtitle spoiler hygiene.
pub fn audit_cast_entry_commercial_and_spoiler(
    profile: DistributionProfile,
    book_index: u8,
    entry: &CastAuditEntry,
) -> Result<CastEntryAuditOutcome, CastAuditError> {
    let trimmed_fallback = entry.fallback_narrator_uuid.trim();
    if !is_valid_narrator_uuid_exact(trimmed_fallback) {
        return Err(CastAuditError::InvalidFallbackUuid {
            speaker_id: entry.speaker_id.clone(),
        });
    }

    let design_prompt_len = validate_design_prompt(&entry.design_prompt).map_err(|reason| {
        CastAuditError::InvalidDesignPrompt {
            speaker_id: entry.speaker_id.clone(),
            reason,
        }
    })?;

    let gate = evaluate_cast_gate_pure(
        profile,
        entry.is_ogg_cloned,
        entry.non_commercial_only,
        trimmed_fallback.len(),
    );
    let is_commercial = matches!(profile, DistributionProfile::Commercial);
    let is_nc = entry.is_ogg_cloned || entry.non_commercial_only;
    let uses_canonical_fallback =
        trimmed_fallback.eq_ignore_ascii_case(DEFAULT_FALLBACK_NARRATOR_ID);

    if !check_commercial_fallback_allowed_pure(is_commercial, is_nc, uses_canonical_fallback) {
        return Err(CastAuditError::CommercialFallbackRequired {
            speaker_id: entry.speaker_id.clone(),
        });
    }

    if book_index < CAST_SPOILER_BOOK_5A_INDEX {
        for (line_index, line) in entry.subtitle_lines.iter().enumerate() {
            let (_scrubbed, redacted) = scrub_cast_metadata_spoiler(line, book_index);
            if redacted {
                return Err(CastAuditError::SpoilerLeakInSubtitle {
                    speaker_id: entry.speaker_id.clone(),
                    book_index,
                    line_index,
                });
            }
        }
    }

    let fallback_applied = matches!(gate.route_kind, CastRouteKind::CommercialNarratorFallback);
    let effective_voice_id = if fallback_applied {
        DEFAULT_FALLBACK_NARRATOR_ID.to_owned()
    } else {
        entry.voice_id.clone()
    };

    let audit_digest_hex = compute_audit_digest_hex(
        profile,
        book_index,
        &entry.speaker_id,
        &effective_voice_id,
        gate.route_kind,
        entry.subtitle_lines.len(),
    );

    Ok(CastEntryAuditOutcome {
        speaker_id: entry.speaker_id.clone(),
        effective_voice_id,
        route_kind: gate.route_kind,
        fallback_applied,
        design_prompt_len,
        subtitle_lines_checked: entry.subtitle_lines.len(),
        audit_digest_hex,
    })
}

/// Audits a batch of cast entries fail-closed.
pub fn audit_cast_batch(
    profile: DistributionProfile,
    book_index: u8,
    entries: &[CastAuditEntry],
) -> Result<Vec<CastEntryAuditOutcome>, CastAuditError> {
    let mut results = Vec::with_capacity(entries.len());
    for entry in entries {
        results.push(audit_cast_entry_commercial_and_spoiler(
            profile, book_index, entry,
        )?);
    }
    Ok(results)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// under Commercial distribution, non-commercial voices pass iff routed to
    /// the canonical narrator fallback UUID.
    #[kani::proof]
    fn proof_commercial_non_commercial_voice_requires_narrator_fallback() {
        let is_commercial: bool = kani::any();
        let is_nc: bool = kani::any();
        let uses_canonical_fallback: bool = kani::any();

        let allowed =
            check_commercial_fallback_allowed_pure(is_commercial, is_nc, uses_canonical_fallback);
        if is_commercial && is_nc {
            assert!(allowed == uses_canonical_fallback);
        } else {
            assert!(allowed);
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// `design_prompt` byte-length check matches exact inclusive range `8..=512`.
    #[kani::proof]
    fn proof_design_prompt_len_bounds_exact() {
        let len: usize = kani::any();
        assert!(
            is_design_prompt_len_valid_pure(len)
                == (len >= MIN_DESIGN_PROMPT_BYTES && len <= MAX_DESIGN_PROMPT_BYTES)
        );
    }
}
