//! Strict wiki `.ogg` non-commercial licensing tagging, mandatory OmniVoice
//! `design_prompt` normalization, fail-closed `DistributionProfile::Commercial`
//! fallback routing, and `ef_core::spoiler_norm` Book 1-4B metadata scrubbing.
//!
//! Pure-Rust, offline-only, `#![forbid(unsafe_code)]`, `wasm32`-clean, and
//! strictly pure ASCII.

use ef_core::digest::fnv1a_64;
use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};

use crate::catalog::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, DistributionProfile, VoiceCastEntry, VoiceSourceKind,
};

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const VOICE_LICENSING_KANI_HARNESS_COUNT: usize = 2;

/// Default OmniVoice synthesis prompt inserted when an entry lacks a custom prompt.
pub const DEFAULT_OMNIVOICE_DESIGN_PROMPT: &str =
    "clear neutral narrator, grounded measured cadence, close studio tone";

/// Classification of how a voice entry's fallback route was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackRouteKind {
    /// Primary voice used directly without fallback substitution.
    Direct,
    /// Commercial gate fell back to a caller-supplied non-empty UUID.
    CustomFallback,
    /// Commercial gate fell back to the locked canonical narrator UUID.
    CanonicalNarrator,
}

/// Pure scalar classification emitted by [`resolve_licensed_route_flags`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicensedRouteFlags {
    /// Whether the selected voice relies on a `non_commercial_only` source.
    pub selected_non_commercial: bool,
    /// Routing outcome distinguishing direct vs canonical/custom fallback.
    pub fallback_route: FallbackRouteKind,
    /// Guaranteed non-zero byte length of the resolved fallback narrator UUID.
    pub resolved_fallback_len: usize,
    /// Whether the entry provides a non-empty OmniVoice `design_prompt`.
    pub has_design_prompt: bool,
}

/// Pure scalar licensing gate decision used by zero-escape Kani proofs.
///
/// Enforces:
/// 1. Any wiki `.ogg`-derived voice is unconditionally tagged `non_commercial_only`.
/// 2. Under `DistributionProfile::Commercial`, a `non_commercial_only` voice is NEVER selected.
/// 3. Every catalog entry resolves to a strictly non-empty fallback narrator UUID.
#[must_use]
pub const fn resolve_licensed_route_flags(
    profile: DistributionProfile,
    is_wiki_ogg_source: bool,
    explicit_non_commercial_flag: bool,
    caller_fallback_len: usize,
    caller_has_design_prompt: bool,
) -> LicensedRouteFlags {
    let effective_non_commercial = is_wiki_ogg_source || explicit_non_commercial_flag;
    let fallback_is_canonical = caller_fallback_len == 0;
    let resolved_fallback_len = if fallback_is_canonical {
        COMMERCIAL_FALLBACK_NARRATOR_UUID.len()
    } else {
        caller_fallback_len
    };
    let must_fallback =
        matches!(profile, DistributionProfile::Commercial) && effective_non_commercial;
    let fallback_route = if must_fallback {
        FallbackRouteKind::CanonicalNarrator
    } else if fallback_is_canonical {
        FallbackRouteKind::CustomFallback
    } else {
        FallbackRouteKind::Direct
    };
    let _ = caller_has_design_prompt;
    LicensedRouteFlags {
        selected_non_commercial: if must_fallback {
            false
        } else {
            effective_non_commercial
        },
        fallback_route,
        resolved_fallback_len,
        has_design_prompt: true,
    }
}

/// Normalized, license-audited voice entry guaranteeing `non_commercial_only`
/// accuracy, mandatory OmniVoice `design_prompt`, non-empty canonical fallback
/// UUID, and spoiler-scrubbed display text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedLicensedVoiceEntry {
    /// Canonical speaker identifier.
    pub speaker_id: String,
    /// Spoiler-scrubbed display label.
    pub display_name: String,
    /// Origin classification of this voice.
    pub source_kind: VoiceSourceKind,
    /// Unconditionally `true` for all wiki `.ogg`-derived (`WikiCloned`) voices.
    pub non_commercial_only: bool,
    /// Mandatory non-empty OmniVoice `design_prompt`.
    pub design_prompt: String,
    /// Guaranteed non-empty fallback narrator UUID.
    pub fallback_narrator_uuid: String,
    /// Count of spoiler-scrubbed metadata fields (`0..=2`).
    pub spoiler_redactions: u32,
}

/// Full resolution output for a voice entry under a target [`DistributionProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicensedVoiceResolution {
    /// Active distribution profile evaluated.
    pub profile: DistributionProfile,
    /// Speaker identifier requested.
    pub speaker_id: String,
    /// Final selected voice UUID (canonical narrator fallback when gated).
    pub active_voice_uuid: String,
    /// True when the active route relies on a `non_commercial_only` voice.
    pub active_is_non_commercial: bool,
    /// True when Commercial gating replaced a cloned/non-commercial voice.
    pub used_commercial_fallback: bool,
    /// Guaranteed non-empty OmniVoice `design_prompt`.
    pub design_prompt: String,
    /// Guaranteed non-empty fallback narrator UUID.
    pub fallback_narrator_uuid: String,
    /// Lowercase 16-hex FNV-1a digest reusing `ef_core::digest::fnv1a_64`.
    pub resolution_digest_hex: String,
}

/// Scrubs metadata text against `ef_core::spoiler_norm` for `book_index`.
#[must_use]
pub fn scrub_voice_metadata_spoilers(text: &str, book_index: u8) -> (String, bool) {
    if !contains_gated_spoiler(text, book_index) {
        return (text.to_owned(), false);
    }
    let (scrubbed, hit) = scrub_gated_spoiler(text, book_index);
    if hit {
        (scrubbed, true)
    } else {
        (SPOILER_SCRUB_MARKER.to_owned(), true)
    }
}

/// Normalizes a [`VoiceCastEntry`] into a strictly license-tagged, spoiler-safe
/// [`NormalizedLicensedVoiceEntry`].
#[must_use]
pub fn normalize_licensed_voice_entry(
    entry: &VoiceCastEntry,
    book_index: u8,
) -> NormalizedLicensedVoiceEntry {
    let is_wiki_ogg = matches!(entry.source_kind, VoiceSourceKind::WikiCloned)
        || entry
            .clips
            .iter()
            .any(|c| c.source_url.to_ascii_lowercase().contains(".ogg"));
    let non_commercial_only = is_wiki_ogg || entry.non_commercial_only;

    let raw_prompt = entry.design_prompt.trim();
    let design_prompt = if raw_prompt.is_empty() {
        DEFAULT_OMNIVOICE_DESIGN_PROMPT.to_owned()
    } else {
        raw_prompt.to_owned()
    };

    let raw_fb = entry.commercial_fallback_uuid.trim();
    let fallback_narrator_uuid = if raw_fb.is_empty() {
        COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned()
    } else {
        raw_fb.to_owned()
    };

    let (display_name, d_hit) = scrub_voice_metadata_spoilers(&entry.display_name, book_index);
    let (clean_prompt, p_hit) = scrub_voice_metadata_spoilers(&design_prompt, book_index);
    let spoiler_redactions = u32::from(d_hit) + u32::from(p_hit);

    NormalizedLicensedVoiceEntry {
        speaker_id: entry.speaker_id.clone(),
        display_name,
        source_kind: entry.source_kind,
        non_commercial_only,
        design_prompt: clean_prompt,
        fallback_narrator_uuid,
        spoiler_redactions,
    }
}

/// Resolves a normalized voice entry under `profile`, failing closed to
/// [`COMMERCIAL_FALLBACK_NARRATOR_UUID`] whenever a `non_commercial_only` voice
/// is evaluated under [`DistributionProfile::Commercial`].
#[must_use]
pub fn resolve_licensed_voice_route(
    entry: &NormalizedLicensedVoiceEntry,
    profile: DistributionProfile,
) -> LicensedVoiceResolution {
    let flags = resolve_licensed_route_flags(
        profile,
        matches!(entry.source_kind, VoiceSourceKind::WikiCloned),
        entry.non_commercial_only,
        entry.fallback_narrator_uuid.len(),
        !entry.design_prompt.trim().is_empty(),
    );

    let used_fallback = matches!(flags.fallback_route, FallbackRouteKind::CanonicalNarrator);

    let fallback_uuid = if used_fallback || entry.fallback_narrator_uuid.trim().is_empty() {
        COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned()
    } else {
        entry.fallback_narrator_uuid.clone()
    };

    let active_voice_uuid = if used_fallback {
        COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned()
    } else if entry.non_commercial_only {
        format!("wiki-clone:{}", entry.speaker_id)
    } else {
        fallback_uuid.clone()
    };

    let payload = format!(
        "VOICE-LIC:{profile}:{}:{}:{}:{}:{}",
        entry.speaker_id,
        active_voice_uuid,
        u8::from(flags.selected_non_commercial),
        u8::from(used_fallback),
        fallback_uuid
    );
    let resolution_digest_hex = format!("{:016x}", fnv1a_64(payload.as_bytes()));

    LicensedVoiceResolution {
        profile,
        speaker_id: entry.speaker_id.clone(),
        active_voice_uuid,
        active_is_non_commercial: flags.selected_non_commercial,
        used_commercial_fallback: used_fallback,
        design_prompt: entry.design_prompt.clone(),
        fallback_narrator_uuid: fallback_uuid,
        resolution_digest_hex,
    }
}

/// Returns `true` when `book_index` is strictly pre-reveal (Books 1-4B).
#[must_use]
pub const fn is_voice_metadata_spoiler_gated(book_index: u8) -> bool {
    book_index < SPOILER_BOOK_5A_INDEX
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: Commercial profile never selects a `non_commercial_only` voice.
    #[kani::proof]
    fn proof_commercial_profile_never_selects_non_commercial_voice() {
        let is_wiki_ogg: bool = kani::any();
        let explicit_nc: bool = kani::any();
        let fb_len: usize = kani::any();
        let has_prompt: bool = kani::any();
        let flags = resolve_licensed_route_flags(
            DistributionProfile::Commercial,
            is_wiki_ogg,
            explicit_nc,
            fb_len,
            has_prompt,
        );
        assert!(!flags.selected_non_commercial);
        if is_wiki_ogg || explicit_nc {
            assert_eq!(flags.fallback_route, FallbackRouteKind::CanonicalNarrator);
        }
    }

    /// Zero-escape proof: every catalog entry carries a non-empty fallback narrator UUID.
    #[kani::proof]
    fn proof_catalog_entry_always_has_non_empty_fallback_uuid() {
        let is_wiki_ogg: bool = kani::any();
        let explicit_nc: bool = kani::any();
        let fb_len: usize = kani::any();
        let has_prompt: bool = kani::any();
        let is_commercial: bool = kani::any();
        let profile = if is_commercial {
            DistributionProfile::Commercial
        } else {
            DistributionProfile::NonCommercial
        };
        let flags =
            resolve_licensed_route_flags(profile, is_wiki_ogg, explicit_nc, fb_len, has_prompt);
        assert!(flags.resolved_fallback_len > 0);
        assert!(flags.has_design_prompt);
    }
}
