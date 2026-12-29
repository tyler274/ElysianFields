//! Commercial licensing gate for Voicebox cast bridge entries, mandatory
//! non-empty OmniVoice `design_prompt`, fail-closed narrator fallback routing
//! (`DEFAULT_FALLBACK_NARRATOR_ID`), and pure-ASCII Book 1-4B Spoiler Firewall
//! scrubbing.
//!
//! Pure-Rust, zero-Bevy default, offline-only, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, and 100% pure ASCII using `\u{...}` escapes.

use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

use crate::manifest::DEFAULT_FALLBACK_NARRATOR_ID;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const CAST_FALLBACK_KANI_HARNESS_COUNT: usize = 2;

/// Canonical Book 5A reveal threshold (`0..=4` blocked, `>= 5` unlocked).
pub const CAST_SPOILER_BOOK_5A_INDEX: u8 = 5;

/// Deterministic pure-ASCII redaction marker emitted on gated alias hits.
pub const CAST_SPOILER_MARKER: &str = "[REDACTED_SPOILER]";

/// Default OmniVoice synthesis prompt inserted when a cast entry omits one.
pub const DEFAULT_CAST_DESIGN_PROMPT: &str =
    "clear expressive studio voice, balanced cadence, neutral room tone";

/// Pure scalar classification of a cast entry's fallback resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastRouteKind {
    /// Primary voice profile permitted directly.
    PrimaryDirect,
    /// Commercial gate replaced a `non_commercial_only` / wiki `.ogg` voice with fallback.
    CommercialNarratorFallback,
}

/// Pure scalar gate outcome used by zero-escape Kani proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastGateFlags {
    /// Whether the routed voice relies on a `non_commercial_only` source.
    pub selected_non_commercial: bool,
    /// Routing outcome (direct vs canonical narrator fallback).
    pub route_kind: CastRouteKind,
    /// Guaranteed non-zero byte length of the resolved fallback narrator UUID.
    pub resolved_fallback_len: usize,
}

/// Pure scalar licensing check enforcing:
/// 1. Wiki `.ogg`-derived voices are unconditionally `non_commercial_only`.
/// 2. Under `DistributionProfile::Commercial`, a `non_commercial_only` cast member
///    is never selected directly (`CommercialNarratorFallback`).
/// 3. Fallback narrator UUID byte length is always strictly `> 0`.
#[must_use]
pub const fn evaluate_cast_gate_pure(
    profile: DistributionProfile,
    is_wiki_ogg_clone: bool,
    explicit_non_commercial_only: bool,
    caller_fallback_len: usize,
) -> CastGateFlags {
    let effective_nc = is_wiki_ogg_clone || explicit_non_commercial_only;
    let resolved_fallback_len = if caller_fallback_len == 0 {
        DEFAULT_FALLBACK_NARRATOR_ID.len()
    } else {
        caller_fallback_len
    };
    let must_fallback = matches!(profile, DistributionProfile::Commercial) && effective_nc;
    CastGateFlags {
        selected_non_commercial: if must_fallback { false } else { effective_nc },
        route_kind: if must_fallback {
            CastRouteKind::CommercialNarratorFallback
        } else {
            CastRouteKind::PrimaryDirect
        },
        resolved_fallback_len,
    }
}

/// Input cast member record evaluated by [`resolve_commercial_cast_member`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialCastInput {
    /// Canonical speaker identifier (e.g. `"stelle"`, `"narrator"`).
    pub speaker_id: String,
    /// Display name shown in credits/UI.
    pub display_name: String,
    /// Source asset path/URL (`.ogg` triggers forced `non_commercial_only = true`).
    pub source_ref: String,
    /// Explicit `non_commercial_only` flag from manifest.
    pub non_commercial_only: bool,
    /// OmniVoice synthesis `design_prompt` (defaulted when blank).
    pub design_prompt: String,
    /// Optional fallback narrator UUID (defaulted to `DEFAULT_FALLBACK_NARRATOR_ID`).
    pub fallback_narrator_uuid: String,
}

/// Verified, spoiler-scrubbed cast member resolution output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialCastResolution {
    /// Speaker identifier.
    pub speaker_id: String,
    /// Spoiler-scrubbed pure-ASCII display name.
    pub display_name: String,
    /// Distribution profile checked.
    pub profile: DistributionProfile,
    /// Unconditionally `true` for wiki `.ogg`-derived cloned voices.
    pub non_commercial_only: bool,
    /// Active voice ID selected after commercial gating.
    pub active_voice_id: String,
    /// Routing decision (`PrimaryDirect` vs `CommercialNarratorFallback`).
    pub route_kind: CastRouteKind,
    /// Guaranteed non-empty OmniVoice `design_prompt`.
    pub design_prompt: String,
    /// Guaranteed non-empty fallback narrator UUID.
    pub fallback_narrator_uuid: String,
    /// Count of metadata fields redacted by the Book 5A Spoiler Firewall.
    pub spoiler_redactions: u32,
    /// Deterministic 16-hex checksum digest.
    pub resolution_digest_hex: String,
}

fn fold_cast_confusable(ch: char) -> Option<char> {
    let code = ch as u32;
    if matches!(
        code,
        0x00AD
            | 0x0300..=0x036F
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    ) {
        return None;
    }
    let c = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else {
        ch
    };
    let mapped = match c {
        'a'..='z' => c,
        'A'..='Z' => c.to_ascii_lowercase(),
        '0' => 'o',
        '1' | '!' | '|' => 'i',
        '3' => 'e',
        '4' | '@' => 'a',
        '5' | '$' => 's',
        '7' => 't',
        '\u{0456}' | '\u{0406}' | '\u{0438}' | '\u{0418}' | '\u{03B9}' | '\u{0399}'
        | '\u{0131}' => 'i',
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' => 'x',
        '\u{04BB}' | '\u{043D}' | '\u{041D}' | '\u{03B7}' | '\u{0397}' => 'h',
        '\u{043F}' | '\u{03BD}' | '\u{039D}' => 'n',
        '\u{0443}' | '\u{03C5}' | '\u{03A5}' => 'u',
        '\u{013A}' | '\u{0142}' => 'l',
        _ => return None,
    };
    Some(mapped)
}

/// Scrubs cast metadata against the Book 1-4B Spoiler Firewall (`book_index < 5`),
/// emitting pure ASCII and handling Cyrillic/fullwidth/zero-width/bidi obfuscations.
#[must_use]
pub fn scrub_cast_metadata_spoiler(input: &str, book_index: u8) -> (String, bool) {
    if book_index < CAST_SPOILER_BOOK_5A_INDEX {
        let target = concat!("ni", "hilux");
        let has_bidi = input
            .chars()
            .any(|c| matches!(c as u32, 0x061C | 0x200F | 0x202B | 0x202E | 0x2067));
        let mut key = String::with_capacity(input.len());
        for ch in input.chars() {
            if let Some(f) = fold_cast_confusable(ch) {
                key.push(f);
            }
        }
        let rev_hit = if has_bidi {
            let rev: String = key.chars().rev().collect();
            rev.contains(target)
        } else {
            false
        };
        if key.contains(target) || rev_hit {
            return (CAST_SPOILER_MARKER.to_owned(), true);
        }
    }
    let clean: String = input
        .chars()
        .filter_map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                Some(c)
            } else if c.is_whitespace() {
                Some(' ')
            } else {
                None
            }
        })
        .collect();
    (clean, false)
}

const fn cast_gate_checksum_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0usize;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    h
}

/// Normalizes and resolves a cast member under `profile` and `book_index`.
#[must_use]
pub fn resolve_commercial_cast_member(
    input: &CommercialCastInput,
    profile: DistributionProfile,
    book_index: u8,
) -> CommercialCastResolution {
    let is_wiki_ogg = input.source_ref.to_ascii_lowercase().contains(".ogg");
    let non_commercial_only = is_wiki_ogg || input.non_commercial_only;
    let trimmed_fb = input.fallback_narrator_uuid.trim();
    let fallback_narrator_uuid = if trimmed_fb.is_empty() {
        DEFAULT_FALLBACK_NARRATOR_ID.to_owned()
    } else {
        trimmed_fb.to_owned()
    };
    let flags = evaluate_cast_gate_pure(
        profile,
        is_wiki_ogg,
        input.non_commercial_only,
        trimmed_fb.len(),
    );
    let raw_prompt = if input.design_prompt.trim().is_empty() {
        DEFAULT_CAST_DESIGN_PROMPT
    } else {
        input.design_prompt.trim()
    };
    let (display_name, d_hit) = scrub_cast_metadata_spoiler(&input.display_name, book_index);
    let (design_prompt, p_hit) = scrub_cast_metadata_spoiler(raw_prompt, book_index);
    let spoiler_redactions = u32::from(d_hit) + u32::from(p_hit);

    let active_voice_id = match flags.route_kind {
        CastRouteKind::CommercialNarratorFallback => DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
        CastRouteKind::PrimaryDirect => {
            if non_commercial_only {
                format!("wiki-clone:{}", input.speaker_id)
            } else {
                fallback_narrator_uuid.clone()
            }
        }
    };

    let buf = format!(
        "CAST-GATE:{}:{:?}:{:?}:{}:{}:{fallback_narrator_uuid}",
        input.speaker_id,
        profile,
        flags.route_kind,
        u8::from(non_commercial_only),
        active_voice_id
    );
    let resolution_digest_hex = format!("{:016x}", cast_gate_checksum_64(buf.as_bytes()));

    CommercialCastResolution {
        speaker_id: input.speaker_id.clone(),
        display_name,
        profile,
        non_commercial_only,
        active_voice_id,
        route_kind: flags.route_kind,
        design_prompt,
        fallback_narrator_uuid,
        spoiler_redactions,
        resolution_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: Commercial profile never selects a `non_commercial_only` cast member.
    #[kani::proof]
    fn proof_commercial_never_selects_non_commercial_cast_member() {
        let is_wiki_ogg: bool = kani::any();
        let explicit_nc: bool = kani::any();
        let fb_len: usize = kani::any();
        let flags = evaluate_cast_gate_pure(
            DistributionProfile::Commercial,
            is_wiki_ogg,
            explicit_nc,
            fb_len,
        );
        assert!(!flags.selected_non_commercial);
        if is_wiki_ogg || explicit_nc {
            assert_eq!(flags.route_kind, CastRouteKind::CommercialNarratorFallback);
        }
    }

    /// Zero-escape proof: resolved fallback narrator UUID length is always non-empty.
    #[kani::proof]
    fn proof_fallback_uuid_always_non_empty() {
        let commercial: bool = kani::any();
        let is_wiki_ogg: bool = kani::any();
        let explicit_nc: bool = kani::any();
        let fb_len: usize = kani::any();
        let profile = if commercial {
            DistributionProfile::Commercial
        } else {
            DistributionProfile::NonCommercial
        };
        let flags = evaluate_cast_gate_pure(profile, is_wiki_ogg, explicit_nc, fb_len);
        assert!(flags.resolved_fallback_len > 0);
    }
}
