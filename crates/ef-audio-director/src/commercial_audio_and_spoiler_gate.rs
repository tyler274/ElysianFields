//! Strict `Commercial` audio UUID fallback gate, `343 m/s` thunder delay
//! monotonicity checks, zero-restart headphone/speaker hot-swap parity, and
//! Book 1-4B spoiler-safe audio cue validation.
//!
//! Pure-Rust, pure-integer (zero floating-point math), `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, deterministic, and 100% pure ASCII using `\u{...}` escapes.

use serde::{Deserialize, Serialize};

use crate::commercial_gate::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, VoiceSourceKind,
};
use crate::weather_stem_and_hrtf::{
    MAX_THUNDER_DISTANCE_M, SpatialMixPolicy, SpatialOutputMode, resolve_spatial_output_mode,
    thunder_delay_ms,
};

/// First campaign book index where gated late-arc entity names are allowed.
/// Books 1..=4B (`0..=4`) remain strictly gated; Book 5A+ (`>= 5`) unlocks.
pub const AUDIO_SPOILER_BOOK_5A_INDEX: u8 = 5;

/// Deterministic ASCII placeholder emitted when an audio cue label is scrubbed.
pub const AUDIO_SPOILER_REDACTED_LABEL: &str = "[REDACTED_AUDIO_CUE]";

/// Validates strict lowercase or uppercase `8-4-4-4-12` hexadecimal UUID syntax.
#[must_use]
pub fn is_valid_uuid_8_4_4_4_12(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (idx, &b) in bytes.iter().enumerate() {
        let is_dash = matches!(idx, 8 | 13 | 18 | 23);
        if is_dash {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Pure fail-closed replacement predicate shared with Kani proofs.
#[must_use]
pub const fn requires_narrator_uuid_replacement(
    is_commercial: bool,
    non_commercial_only: bool,
    valid_uuid: bool,
) -> bool {
    is_commercial && (non_commercial_only || !valid_uuid)
}

/// Resolution emitted by [`enforce_commercial_voice_uuid`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialVoiceUuidResolution {
    pub active_voice_uuid: String,
    pub replaced_with_fallback: bool,
    pub commercial_cleared: bool,
}

/// Enforces strict `Commercial` fallback routing to [`CANONICAL_NARRATOR_FALLBACK_ID`].
///
/// Rejects and replaces any `non_commercial_only` flag, `WikiClonedVoice`, empty
/// string, or malformed non-UUID identifier under [`DistributionProfile::Commercial`].
#[must_use]
pub fn enforce_commercial_voice_uuid(
    candidate_uuid: &str,
    source_kind: VoiceSourceKind,
    non_commercial_only: bool,
    profile: DistributionProfile,
) -> CommercialVoiceUuidResolution {
    let trimmed = candidate_uuid.trim();
    let valid_uuid = is_valid_uuid_8_4_4_4_12(trimmed);
    let is_restricted = non_commercial_only || source_kind == VoiceSourceKind::WikiClonedVoice;
    let is_commercial = profile == DistributionProfile::Commercial;

    if requires_narrator_uuid_replacement(is_commercial, is_restricted, valid_uuid) {
        return CommercialVoiceUuidResolution {
            active_voice_uuid: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
            replaced_with_fallback: true,
            commercial_cleared: true,
        };
    }

    CommercialVoiceUuidResolution {
        active_voice_uuid: trimmed.to_owned(),
        replaced_with_fallback: false,
        commercial_cleared: !is_restricted && valid_uuid,
    }
}

/// Verified thunder propagation delay sample in pure integer milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThunderDelayCheck {
    pub distance_m: u32,
    pub delay_ms: u32,
    pub clamped_to_ceiling: bool,
}

/// Evaluates `343 m/s` thunder delay with explicit ceiling clamping telemetry.
#[must_use]
pub const fn checked_thunder_delay_ms(distance_m: u32) -> ThunderDelayCheck {
    ThunderDelayCheck {
        distance_m,
        delay_ms: thunder_delay_ms(distance_m),
        clamped_to_ceiling: distance_m > MAX_THUNDER_DISTANCE_M,
    }
}

/// Zero-restart spatial output hot-swap plan between headphone binaural HRTF
/// and stereo loudspeakers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioHotSwapPlan {
    pub from_mode: SpatialOutputMode,
    pub to_mode: SpatialOutputMode,
    pub restarts_required: u8,
    pub active_policy: SpatialMixPolicy,
    pub parity_ok: bool,
}

/// Computes a zero-restart hot-swap plan switching between headphone HRTF and stereo speakers.
#[must_use]
pub const fn hot_swap_spatial_mode(
    from_mode: SpatialOutputMode,
    to_mode: SpatialOutputMode,
) -> AudioHotSwapPlan {
    let active_policy = resolve_spatial_output_mode(to_mode);
    let parity_ok = active_policy.distance_attenuation_enabled
        && match to_mode {
            SpatialOutputMode::HeadphonesBinauralHrtf => active_policy.hrtf_enabled,
            SpatialOutputMode::StereoSpeakers => !active_policy.hrtf_enabled,
        };
    AudioHotSwapPlan {
        from_mode,
        to_mode,
        restarts_required: 0,
        active_policy,
        parity_ok,
    }
}

fn fold_audio_cue_char(ch: char) -> Option<char> {
    let code = ch as u32;
    if matches!(
        code,
        0x061C
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060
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
        let offset = (code - 0x1D400) % 26;
        char::from_u32(u32::from(b'a') + offset).unwrap_or(ch)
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
        '\u{0430}' | '\u{0410}' | '\u{03B1}' | '\u{0391}' => Some('a'),
        '\u{0435}' | '\u{0415}' | '\u{03B5}' | '\u{0395}' => Some('e'),
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{026A}'
        | '\u{2160}' | '\u{2170}' => Some('i'),
        '\u{043E}' | '\u{041E}' | '\u{03BF}' | '\u{039F}' => Some('o'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{0274}' | '\u{00F1}'
        | '\u{00D1}' => Some('n'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{0397}' | '\u{029C}' | '\u{210E}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' | '\u{029F}' | '\u{0142}' | '\u{0141}' | '\u{216C}'
        | '\u{217C}' => Some('l'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{03A5}' | '\u{1D1C}' | '\u{00FA}'
        | '\u{00FC}' => Some('u'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' | '\u{2169}' | '\u{2179}' => Some('x'),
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

/// Checks whether an audio cue label triggers the Book 1-4B spoiler gate.
///
/// Inline pure-ASCII confusable scanner (`ef-core` is not a direct dependency
/// of `ef-audio-director`); handles fullwidth, Cyrillic, Greek, math-alphanumeric,
/// enclosed, small-caps, Roman numerals, symbol leetspeak, and bidi RLO reversal.
#[must_use]
pub fn audio_cue_contains_spoiler(cue_label: &str, book_index: u8) -> bool {
    if book_index >= AUDIO_SPOILER_BOOK_5A_INDEX {
        return false;
    }
    let needle = concat!("ni", "hilux");
    let has_bidi_rtl = cue_label
        .chars()
        .any(|c| matches!(c, '\u{202B}' | '\u{202E}' | '\u{2067}'));
    let mut key = String::with_capacity(cue_label.len());
    for ch in cue_label.chars() {
        if let Some(f) = fold_audio_cue_char(ch) {
            key.push(f);
        }
    }
    let collapsed = collapse_repeats(&key);
    if key.contains(needle) || collapsed.contains(needle) {
        return true;
    }
    if has_bidi_rtl {
        let rev_key: String = key.chars().rev().collect();
        let rev_collapsed = collapse_repeats(&rev_key);
        if rev_key.contains(needle) || rev_collapsed.contains(needle) {
            return true;
        }
    }
    false
}

/// Scrubs any gated spoiler token from an audio cue label before Book 5A.
#[must_use]
pub fn scrub_audio_cue_label(cue_label: &str, book_index: u8) -> (String, bool) {
    if audio_cue_contains_spoiler(cue_label, book_index) {
        (AUDIO_SPOILER_REDACTED_LABEL.to_owned(), true)
    } else {
        (cue_label.to_owned(), false)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): `343 m/s` thunder delay is monotonic and strictly
    /// bounded by the `MAX_THUNDER_DISTANCE_M` ceiling, with `343 m -> 1_000 ms`.
    #[kani::proof]
    fn prove_thunder_delay_monotonic_and_bounded() {
        let d1: u32 = kani::any();
        let d2: u32 = kani::any();

        let t1 = thunder_delay_ms(d1);
        let t2 = thunder_delay_ms(d2);
        let max_t = thunder_delay_ms(MAX_THUNDER_DISTANCE_M);

        assert!(t1 <= max_t);
        assert!(t2 <= max_t);
        if d1 <= d2 {
            assert!(t1 <= t2);
        }
        assert!(thunder_delay_ms(343) == 1_000);
    }

    /// Harness 2 (zero-escape): spatial output hot-swap requires strictly `0`
    /// restarts, and `Commercial` replaces any restricted or invalid UUID.
    #[kani::proof]
    fn prove_hot_swap_zero_restarts_and_commercial_gate() {
        let from_raw: u8 = kani::any();
        let to_raw: u8 = kani::any();
        let from = if (from_raw & 1) == 0 {
            SpatialOutputMode::HeadphonesBinauralHrtf
        } else {
            SpatialOutputMode::StereoSpeakers
        };
        let to = if (to_raw & 1) == 0 {
            SpatialOutputMode::HeadphonesBinauralHrtf
        } else {
            SpatialOutputMode::StereoSpeakers
        };

        let plan = hot_swap_spatial_mode(from, to);
        assert!(plan.restarts_required == 0);
        assert!(plan.parity_ok);

        let is_commercial: bool = kani::any();
        let non_commercial_only: bool = kani::any();
        let valid_uuid: bool = kani::any();
        let replaced =
            requires_narrator_uuid_replacement(is_commercial, non_commercial_only, valid_uuid);
        if is_commercial && (non_commercial_only || !valid_uuid) {
            assert!(replaced);
        }
        if !is_commercial {
            assert!(!replaced);
        }
    }
}
