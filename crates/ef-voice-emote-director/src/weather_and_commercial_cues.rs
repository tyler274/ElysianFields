//! Weather-reactive character banter scheduling synced to speed-of-sound thunder
//! propagation delay, Lapidary Intaglio/Reverse-Intaglio reveal fanfare callouts,
//! strict `Commercial` narrator fallback gating, and Book 5A pure-ASCII Spoiler
//! Firewall scrubbing.
//!
//! Pure integer math, zero floating point, zero network I/O, `wasm32`-clean.

use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, scrub_gated_spoiler,
};
use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

use crate::local_llm_persona::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, FRAME_TRUE_NAME_MIN_CHAPTER, PersonaId, WeatherCondition,
};
use crate::narrator_events::GemIntaglioTier;
use crate::types::{AHA_NARRATOR_SPEAKER_ID, CuePriority, FALLBACK_VOICE_ID};

/// Speed of sound in dry air at ~20 C (meters per second).
pub const THUNDER_SPEED_OF_SOUND_M_PER_S: u32 = 343;

/// Maximum modeled lightning-to-listener distance in meters (`20 km`).
pub const MAX_THUNDER_DISTANCE_M: u32 = 20_000;

/// Default human/character reaction pause added after thunder arrives (ms).
pub const DEFAULT_REACTION_LAG_MS: u32 = 180;

/// Maximum permitted post-thunder reaction pause (ms).
pub const MAX_REACTION_LAG_MS: u32 = 1_500;

/// Chapter gate unlocking the restricted v4.x frame-narrator true name (Book 5A).
pub const BOOK_5A_SPOILER_GATE_CHAPTER: u16 = FRAME_TRUE_NAME_MIN_CHAPTER;

/// Redaction placeholder inserted by the Book 5A Spoiler Firewall SSOT.
pub const SPOILER_REDACTION_TOKEN: &str = SPOILER_SCRUB_MARKER;

/// Maps a chapter number to a spoiler-gate book index aligned to `SPOILER_BOOK_5A_INDEX`.
#[must_use]
pub const fn chapter_to_book_index(current_chapter: u16) -> u8 {
    if current_chapter < BOOK_5A_SPOILER_GATE_CHAPTER {
        SPOILER_BOOK_5A_INDEX - 1
    } else {
        SPOILER_BOOK_5A_INDEX
    }
}

/// Computes deterministic speed-of-sound thunder propagation delay in milliseconds
/// using integer division `clamp(distance_m, 0, MAX_THUNDER_DISTANCE_M) * 1000 / 343`.
#[must_use]
pub const fn thunder_propagation_delay_ms(distance_m: u32) -> u32 {
    let clamped_m = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    ((clamped_m as u64) * 1_000 / (THUNDER_SPEED_OF_SOUND_M_PER_S as u64)) as u32
}

/// Computes the scheduled character reaction delay after a lightning flash.
///
/// Always satisfies `result >= thunder_propagation_delay_ms(distance_m)`.
#[must_use]
pub const fn thunder_reaction_delay_ms(distance_m: u32, reaction_lag_ms: u32) -> u32 {
    let propagation_ms = thunder_propagation_delay_ms(distance_m);
    let clamped_lag_ms = if reaction_lag_ms > MAX_REACTION_LAG_MS {
        MAX_REACTION_LAG_MS
    } else {
        reaction_lag_ms
    };
    propagation_ms.saturating_add(clamped_lag_ms)
}

/// Deterministic voice routing outcome after applying the commercial licensing gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommercialVoiceRoute {
    pub speaker_id: &'static str,
    pub voice_uuid: &'static str,
    pub used_fallback: bool,
    pub non_commercial_only_emitted: bool,
}

/// Routes a persona voice request under the requested [`DistributionProfile`].
///
/// Under `DistributionProfile::Commercial`, any cloned (`is_non_commercial_clone`) or
/// non-commercial-safe voice fails closed to `AHA_NARRATOR_SPEAKER_ID` and
/// `COMMERCIAL_NARRATOR_FALLBACK_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`).
#[must_use]
pub const fn resolve_commercial_voice_route(
    persona: PersonaId,
    is_non_commercial_clone: bool,
    profile: DistributionProfile,
) -> CommercialVoiceRoute {
    let card = persona.voice_card();
    let requires_non_commercial = is_non_commercial_clone || !card.commercial_safe;
    match profile {
        DistributionProfile::Commercial => {
            if requires_non_commercial {
                CommercialVoiceRoute {
                    speaker_id: AHA_NARRATOR_SPEAKER_ID,
                    voice_uuid: COMMERCIAL_NARRATOR_FALLBACK_UUID,
                    used_fallback: true,
                    non_commercial_only_emitted: false,
                }
            } else {
                CommercialVoiceRoute {
                    speaker_id: card.speaker_id,
                    voice_uuid: COMMERCIAL_NARRATOR_FALLBACK_UUID,
                    used_fallback: false,
                    non_commercial_only_emitted: false,
                }
            }
        }
        DistributionProfile::NonCommercial => CommercialVoiceRoute {
            speaker_id: card.speaker_id,
            voice_uuid: if requires_non_commercial {
                card.speaker_id
            } else {
                FALLBACK_VOICE_ID
            },
            used_fallback: false,
            non_commercial_only_emitted: requires_non_commercial,
        },
    }
}

/// Returns `true` when `text` contains the Book 5A-gated alias while `current_chapter < 500`.
///
/// Delegates Unicode confusable/homoglyph/zero-width normalization to `ef_core::spoiler_norm`.
#[must_use]
pub fn contains_gated_alias(text: &str, current_chapter: u16) -> bool {
    contains_gated_spoiler(text, chapter_to_book_index(current_chapter))
}

/// Normalizes text to printable pure ASCII and redacts the gated alias before Book 5A.
///
/// Delegates confusable detection and scrubbing to `ef_core::spoiler_norm`, returning
/// `(scrubbed_text, did_redact)`.
#[must_use]
pub fn scrub_spoiler_pure_ascii(raw: &str, current_chapter: u16) -> (String, bool) {
    let book_index = chapter_to_book_index(current_chapter);
    let (scrubbed, did_redact) = scrub_gated_spoiler(raw, book_index);
    let ascii_clean: String = scrubbed
        .chars()
        .map(|ch| {
            if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u8)) {
                ch
            } else {
                ' '
            }
        })
        .collect();
    (ascii_clean, did_redact)
}

/// Scheduled weather-reactive banter cue aligned with thunder propagation delay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherBanterCue {
    pub cue_id: String,
    pub weather: WeatherCondition,
    pub distance_m: u32,
    pub propagation_delay_ms: u32,
    pub scheduled_delay_ms: u32,
    pub priority: CuePriority,
    pub persona: PersonaId,
    pub speaker_id: String,
    pub voice_uuid: String,
    pub used_commercial_fallback: bool,
    pub non_commercial_only_emitted: bool,
    pub spoiler_redacted: bool,
    pub line: String,
}

/// Scheduled Lapidary Intaglio / Reverse-Intaglio reveal fanfare callout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryFanfareCue {
    pub cue_id: String,
    pub tier: GemIntaglioTier,
    pub priority: CuePriority,
    pub persona: PersonaId,
    pub speaker_id: String,
    pub voice_uuid: String,
    pub used_commercial_fallback: bool,
    pub non_commercial_only_emitted: bool,
    pub spoiler_redacted: bool,
    pub fanfare_delay_ms: u32,
    pub callout: String,
}

/// Builds a weather-reactive banter line using spoiler-safe, pure-ASCII phrasing.
#[must_use]
pub const fn default_weather_banter_line(weather: WeatherCondition) -> &'static str {
    match weather {
        WeatherCondition::Clear => "Clear skies over the tabletop. Make your play.",
        WeatherCondition::Overcast => "Storm clouds gathering. Keep your counters ready.",
        WeatherCondition::Drizzle => "Light rain across the playmat. Watch the reflections.",
        WeatherCondition::HeavyRain => "Heavy downpour. Hold priority through the glare.",
        WeatherCondition::Thunderstorm => "Flash first, thunder after. Steady hands on the stack.",
    }
}

/// Builds the Lapidary Intaglio reveal callout for the given carving tier.
#[must_use]
pub const fn default_lapidary_callout(tier: GemIntaglioTier) -> &'static str {
    match tier {
        GemIntaglioTier::None => "Raw cut logged. No intaglio relief engraved.",
        GemIntaglioTier::FrontSignetIntaglio => {
            "Front signet intaglio complete. Surface crest catches the light."
        }
        GemIntaglioTier::ReverseCharacterIntaglio => {
            "Reverse-pavilion intaglio revealed. Portrait suspended inside the gem."
        }
        GemIntaglioTier::EssexCrystalMasterwork => {
            "Essex Crystal masterwork unveiled. Reverse dome carving at peak clarity."
        }
    }
}

/// Maps a [`GemIntaglioTier`] to its fanfare priority and reveal stagger delay (ms).
#[must_use]
pub const fn lapidary_fanfare_timing(tier: GemIntaglioTier) -> (CuePriority, u32) {
    match tier {
        GemIntaglioTier::None => (CuePriority::Ambient, 0),
        GemIntaglioTier::FrontSignetIntaglio => (CuePriority::Standard, 120),
        GemIntaglioTier::ReverseCharacterIntaglio => (CuePriority::Dramatic, 220),
        GemIntaglioTier::EssexCrystalMasterwork => (CuePriority::Critical, 360),
    }
}

/// Schedules a weather-reactive banter cue synchronized to thunder propagation delay.
#[must_use]
#[expect(clippy::too_many_arguments)]
pub fn schedule_weather_banter_cue(
    cue_id: impl Into<String>,
    weather: WeatherCondition,
    distance_m: u32,
    reaction_lag_ms: u32,
    persona: PersonaId,
    is_non_commercial_clone: bool,
    profile: DistributionProfile,
    current_chapter: u16,
    custom_line: Option<&str>,
) -> WeatherBanterCue {
    let route = resolve_commercial_voice_route(persona, is_non_commercial_clone, profile);
    let propagation_delay_ms = match weather {
        WeatherCondition::Thunderstorm => thunder_propagation_delay_ms(distance_m),
        _ => 0,
    };
    let scheduled_delay_ms = match weather {
        WeatherCondition::Thunderstorm => thunder_reaction_delay_ms(distance_m, reaction_lag_ms),
        _ => 0,
    };
    let priority = match weather {
        WeatherCondition::Thunderstorm => CuePriority::Dramatic,
        WeatherCondition::HeavyRain => CuePriority::Standard,
        WeatherCondition::Clear | WeatherCondition::Overcast | WeatherCondition::Drizzle => {
            CuePriority::Ambient
        }
    };
    let raw_line = custom_line.unwrap_or_else(|| default_weather_banter_line(weather));
    let (line, spoiler_redacted) = scrub_spoiler_pure_ascii(raw_line, current_chapter);

    WeatherBanterCue {
        cue_id: cue_id.into(),
        weather,
        distance_m,
        propagation_delay_ms,
        scheduled_delay_ms,
        priority,
        persona,
        speaker_id: route.speaker_id.to_owned(),
        voice_uuid: route.voice_uuid.to_owned(),
        used_commercial_fallback: route.used_fallback,
        non_commercial_only_emitted: route.non_commercial_only_emitted,
        spoiler_redacted,
        line,
    }
}

/// Schedules a Lapidary Intaglio / Reverse-Intaglio reveal fanfare callout.
#[must_use]
pub fn schedule_lapidary_fanfare_cue(
    cue_id: impl Into<String>,
    tier: GemIntaglioTier,
    persona: PersonaId,
    is_non_commercial_clone: bool,
    profile: DistributionProfile,
    current_chapter: u16,
    custom_callout: Option<&str>,
) -> LapidaryFanfareCue {
    let route = resolve_commercial_voice_route(persona, is_non_commercial_clone, profile);
    let (priority, fanfare_delay_ms) = lapidary_fanfare_timing(tier);
    let raw_callout = custom_callout.unwrap_or_else(|| default_lapidary_callout(tier));
    let (callout, spoiler_redacted) = scrub_spoiler_pure_ascii(raw_callout, current_chapter);

    LapidaryFanfareCue {
        cue_id: cue_id.into(),
        tier,
        priority,
        persona,
        speaker_id: route.speaker_id.to_owned(),
        voice_uuid: route.voice_uuid.to_owned(),
        used_commercial_fallback: route.used_fallback,
        non_commercial_only_emitted: route.non_commercial_only_emitted,
        spoiler_redacted,
        fanfare_delay_ms,
        callout,
    }
}

/// Deterministic cue bundle with FNV-1a 64-bit digest backed by `ef-core`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherCommercialCueBundle {
    pub profile: DistributionProfile,
    pub current_chapter: u16,
    pub weather_cues: Vec<WeatherBanterCue>,
    pub lapidary_cues: Vec<LapidaryFanfareCue>,
    pub digest_fnv1a: u64,
    pub digest_hex: String,
}

/// Computes the deterministic FNV-1a 64-bit digest across all cues in a bundle.
#[must_use]
pub fn build_weather_commercial_cue_bundle(
    profile: DistributionProfile,
    current_chapter: u16,
    weather_cues: Vec<WeatherBanterCue>,
    lapidary_cues: Vec<LapidaryFanfareCue>,
) -> WeatherCommercialCueBundle {
    let mut h = ef_core::digest::Fnv1a64Hasher::new();
    h.write_str(match profile {
        DistributionProfile::Commercial => "commercial",
        DistributionProfile::NonCommercial => "non_commercial",
    });
    h.write_u64(u64::from(current_chapter));
    h.write_u64(weather_cues.len() as u64);
    for cue in &weather_cues {
        h.write_str(&cue.cue_id);
        h.write_str(cue.weather.as_str());
        h.write_u64(u64::from(cue.distance_m));
        h.write_u64(u64::from(cue.propagation_delay_ms));
        h.write_u64(u64::from(cue.scheduled_delay_ms));
        h.write_str(&cue.speaker_id);
        h.write_str(&cue.voice_uuid);
        h.write_bool(cue.used_commercial_fallback);
        h.write_bool(cue.non_commercial_only_emitted);
        h.write_bool(cue.spoiler_redacted);
        h.write_str(&cue.line);
    }
    h.write_u64(lapidary_cues.len() as u64);
    for cue in &lapidary_cues {
        h.write_str(&cue.cue_id);
        h.write_str(cue.speaker_id.as_str());
        h.write_str(&cue.voice_uuid);
        h.write_u64(u64::from(cue.fanfare_delay_ms));
        h.write_bool(cue.used_commercial_fallback);
        h.write_bool(cue.non_commercial_only_emitted);
        h.write_bool(cue.spoiler_redacted);
        h.write_str(&cue.callout);
    }
    let h = h.finish();
    let digest_hex = format!("{h:016x}");

    WeatherCommercialCueBundle {
        profile,
        current_chapter,
        weather_cues,
        lapidary_cues,
        digest_fnv1a: h,
        digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that `DistributionProfile::Commercial` never emits a
    /// `non_commercial_only` voice and always routes restricted voices to the cleared
    /// narrator UUID fallback.
    #[kani::proof]
    fn verify_commercial_profile_blocks_non_commercial_voices() {
        let persona_idx: u8 = kani::any();
        let is_non_commercial_clone: bool = kani::any();
        let persona = PersonaId::from_index(persona_idx);
        let route = resolve_commercial_voice_route(
            persona,
            is_non_commercial_clone,
            DistributionProfile::Commercial,
        );
        assert!(!route.non_commercial_only_emitted);
        assert!(route.voice_uuid == COMMERCIAL_NARRATOR_FALLBACK_UUID);
        let restricted = is_non_commercial_clone || !persona.voice_card().commercial_safe;
        if restricted {
            assert!(route.used_fallback);
            assert!(route.speaker_id == AHA_NARRATOR_SPEAKER_ID);
        }
    }

    /// Proves unconditionally that the scheduled thunder reaction delay is always
    /// greater than or equal to the speed-of-sound propagation delay, and propagation
    /// delay stays bounded by the maximum distance ceiling.
    #[kani::proof]
    fn verify_thunder_reaction_delay_ge_propagation() {
        let distance_m: u32 = kani::any();
        let reaction_lag_ms: u32 = kani::any();
        let prop_ms = thunder_propagation_delay_ms(distance_m);
        let react_ms = thunder_reaction_delay_ms(distance_m, reaction_lag_ms);
        assert!(react_ms >= prop_ms);
        assert!(prop_ms <= thunder_propagation_delay_ms(MAX_THUNDER_DISTANCE_M));
    }
}
