//! Live HSR character AI director reacting to weather and lightning with `343 m/s`
//! propagation delay, privacy-safe public-zone threat scoring, Book 1-4B Spoiler
//! Firewall guarding, and strict `Commercial` narrator fallback routing.
//!
//! Pure integer math, zero floating point, zero network I/O, `wasm32`-clean,
//! 100% pure ASCII using `\u{...}` Unicode scalar escapes.

use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};

use crate::llm_persona::HsrPersonaId;
use crate::search::fnv1a_64;

/// Locked commercial-safe narrator fallback voice UUID.
pub const DIRECTOR_COMMERCIAL_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Speed of sound in dry air at ~20 C (meters per second).
pub const DIRECTOR_THUNDER_SPEED_M_PER_S: u32 = 343;

/// Maximum modeled thunder distance in meters (`20 km`).
pub const DIRECTOR_MAX_THUNDER_DISTANCE_M: u32 = 20_000;

/// Maximum character reaction pause after thunder arrival (ms).
pub const DIRECTOR_MAX_REACTION_LAG_MS: u32 = 1_500;

/// Maximum threat score in integer basis points (`100.00%`).
pub const DIRECTOR_MAX_THREAT_BPS: u32 = 10_000;

/// Book 5A unlock boundary (Books 1-4B are `0..=4`, Book 5A+ is `>= 5`).
pub const DIRECTOR_SPOILER_BOOK_5A_INDEX: u8 = SPOILER_BOOK_5A_INDEX;

/// Deterministic pure-ASCII redaction marker.
pub const DIRECTOR_SPOILER_MARKER: &str = SPOILER_SCRUB_MARKER;

/// Distribution licensing mode for character reaction voices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectorDistributionMode {
    Commercial,
    NonCommercial,
}

/// Weather state observed by the live HSR AI director.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectorWeatherKind {
    Clear,
    Rain,
    Fog,
    LightningStorm,
    ThunderSquall,
}

impl DirectorWeatherKind {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Rain => "rain",
            Self::Fog => "fog",
            Self::LightningStorm => "lightning_storm",
            Self::ThunderSquall => "thunder_squall",
        }
    }
}

/// Computes speed-of-sound thunder propagation delay in milliseconds (`343 m/s`).
#[must_use]
pub const fn director_thunder_propagation_ms(distance_m: u32) -> u32 {
    let clamped = if distance_m > DIRECTOR_MAX_THUNDER_DISTANCE_M {
        DIRECTOR_MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    ((clamped as u64) * 1_000 / (DIRECTOR_THUNDER_SPEED_M_PER_S as u64)) as u32
}

/// Computes the scheduled thunder reaction timestamp after a lightning flash.
///
/// Unconditionally satisfies `result >= flash_ts_ms.saturating_add(propagation_ms)`.
#[must_use]
pub const fn director_thunder_reaction_timestamp_ms(
    flash_ts_ms: u64,
    distance_m: u32,
    lag_ms: u32,
) -> u64 {
    let prop_ms = director_thunder_propagation_ms(distance_m) as u64;
    let clamped_lag = if lag_ms > DIRECTOR_MAX_REACTION_LAG_MS {
        DIRECTOR_MAX_REACTION_LAG_MS
    } else {
        lag_ms
    } as u64;
    flash_ts_ms
        .saturating_add(prop_ms)
        .saturating_add(clamped_lag)
}

/// Input snapshot for privacy-safe public-zone threat scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorThreatInput {
    pub decklists_visible: bool,
    pub public_board_score: u32,
    pub public_open_mana: u32,
    pub public_commander_casts: u32,
    /// Strictly ignored when `decklists_visible == false`.
    pub hidden_hand_threat_bps: u32,
    /// Strictly ignored when `decklists_visible == false`.
    pub private_decklist_threat_bps: u32,
}

const fn cap_u32(val: u32, max_val: u32) -> u32 {
    if val > max_val { max_val } else { val }
}

/// Computes a threat score in `0..=10_000` BPS using only public zone information
/// whenever `input.decklists_visible == false`.
#[must_use]
pub const fn score_public_threat_bps(input: DirectorThreatInput) -> u32 {
    let board = cap_u32(input.public_board_score.saturating_mul(60), 4_500);
    let mana = cap_u32(input.public_open_mana.saturating_mul(150), 2_000);
    let cmd = cap_u32(input.public_commander_casts.saturating_mul(250), 1_000);
    let priv_term = if input.decklists_visible {
        cap_u32(input.private_decklist_threat_bps, 1_500)
            .saturating_add(cap_u32(input.hidden_hand_threat_bps, 1_000))
    } else {
        0
    };
    let total = board
        .saturating_add(mana)
        .saturating_add(cmd)
        .saturating_add(priv_term);
    cap_u32(total, DIRECTOR_MAX_THREAT_BPS)
}

/// Checks for gated v4.x entity leaks strictly before Book 5A (`book_index < 5`),
/// delegating unconditionally to the canonical `ef_core::spoiler_norm` normalizer.
#[must_use]
pub fn director_line_has_spoiler(text: &str, book_index: u8) -> bool {
    contains_gated_spoiler(text, book_index)
}

/// Scrubs gated spoilers prior to Book 5A and normalizes output to printable pure ASCII.
#[must_use]
pub fn scrub_director_line_ascii(text: &str, book_index: u8) -> (String, bool) {
    let (scrubbed, redacted) = scrub_gated_spoiler(text, book_index);
    let clean: String = scrubbed
        .chars()
        .map(|ch| {
            if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u8)) {
                ch
            } else {
                ' '
            }
        })
        .collect();
    (clean, redacted)
}

/// Default pure-ASCII weather reaction line for an HSR persona.
#[must_use]
pub const fn default_director_weather_line(weather: DirectorWeatherKind) -> &'static str {
    match weather {
        DirectorWeatherKind::Clear => "Skies clear. Focus on the board.",
        DirectorWeatherKind::Rain => "Rain on the glass. Hold your instants.",
        DirectorWeatherKind::Fog => "Visibility low. Track public mana carefully.",
        DirectorWeatherKind::LightningStorm => "Lightning flashed. Wait for the crack.",
        DirectorWeatherKind::ThunderSquall => "Heavy squall overhead. Steady priority.",
    }
}

/// Complete privacy-safe, weather-synced AI director reaction cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorReactionCue {
    pub persona: HsrPersonaId,
    pub weather: DirectorWeatherKind,
    pub flash_ts_ms: u64,
    pub propagation_delay_ms: u32,
    pub reaction_ts_ms: u64,
    pub threat_bps: u32,
    pub used_open_decklists: bool,
    pub voice_uuid: String,
    pub commercial_fallback_used: bool,
    pub line: String,
    pub line_redacted: bool,
    pub digest_u64: u64,
    pub digest_hex: String,
}

/// Evaluates a privacy-safe, weather-synced AI director reaction cue with deterministic digest.
///
/// Under [`DirectorDistributionMode::Commercial`], this helper always substitutes
/// [`DIRECTOR_COMMERCIAL_FALLBACK_UUID`] and sets `commercial_fallback_used = true`
/// regardless of `is_non_commercial_clone`, because the non-fallback branch emits a
/// `local-clone-*` identifier and this function accepts no commercial per-persona
/// `voice_uuid` override. Callers carrying an explicit commercial-cleared voice UUID
/// should route through `BanterBudgetGuard::try_emit` instead.
#[must_use]
#[expect(clippy::too_many_arguments)]
pub fn build_director_reaction_cue(
    persona: HsrPersonaId,
    weather: DirectorWeatherKind,
    flash_ts_ms: u64,
    distance_m: u32,
    reaction_lag_ms: u32,
    threat_input: DirectorThreatInput,
    mode: DirectorDistributionMode,
    is_non_commercial_clone: bool,
    book_index: u8,
    custom_line: Option<&str>,
) -> DirectorReactionCue {
    let is_storm = matches!(
        weather,
        DirectorWeatherKind::LightningStorm | DirectorWeatherKind::ThunderSquall
    );
    let propagation_delay_ms = if is_storm {
        director_thunder_propagation_ms(distance_m)
    } else {
        0
    };
    let reaction_ts_ms = if is_storm {
        director_thunder_reaction_timestamp_ms(flash_ts_ms, distance_m, reaction_lag_ms)
    } else {
        flash_ts_ms
    };
    let threat_bps = score_public_threat_bps(threat_input);
    // Fail closed: Commercial mode has no per-persona commercial voice_uuid parameter here
    // (the non-fallback branch emits `local-clone-*`), so always substitute the locked narrator
    // fallback and truthfully report `commercial_fallback_used = true`. Callers with an explicit
    // commercial-cleared `voice_uuid` use `BanterBudgetGuard::try_emit`.
    let _ = is_non_commercial_clone;
    let commercial_fallback_used = matches!(mode, DirectorDistributionMode::Commercial);
    let voice_uuid = if commercial_fallback_used {
        DIRECTOR_COMMERCIAL_FALLBACK_UUID.to_owned()
    } else {
        format!("local-clone-{}", persona.slug())
    };
    let raw_line = custom_line.unwrap_or_else(|| default_director_weather_line(weather));
    let (line, line_redacted) = scrub_director_line_ascii(raw_line, book_index);

    let payload = format!(
        "DIR:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
        persona.slug(),
        weather.as_str(),
        flash_ts_ms,
        propagation_delay_ms,
        reaction_ts_ms,
        threat_bps,
        threat_input.decklists_visible,
        voice_uuid,
        line_redacted,
        line,
    );
    let digest_u64 = fnv1a_64(payload.as_bytes());
    let digest_hex = format!("{digest_u64:016x}");

    DirectorReactionCue {
        persona,
        weather,
        flash_ts_ms,
        propagation_delay_ms,
        reaction_ts_ms,
        threat_bps,
        used_open_decklists: threat_input.decklists_visible,
        voice_uuid,
        commercial_fallback_used,
        line,
        line_redacted,
        digest_u64,
        digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that hidden-hand and private-decklist threat inputs
    /// have zero effect when `decklists_visible == false`, and output stays bounded.
    #[kani::proof]
    fn verify_hidden_threat_zero_effect_when_decklists_hidden() {
        let board: u32 = kani::any();
        let mana: u32 = kani::any();
        let cmd: u32 = kani::any();
        let a = DirectorThreatInput {
            decklists_visible: false,
            public_board_score: board,
            public_open_mana: mana,
            public_commander_casts: cmd,
            hidden_hand_threat_bps: kani::any(),
            private_decklist_threat_bps: kani::any(),
        };
        let b = DirectorThreatInput {
            hidden_hand_threat_bps: kani::any(),
            private_decklist_threat_bps: kani::any(),
            ..a
        };
        let sa = score_public_threat_bps(a);
        let sb = score_public_threat_bps(b);
        assert!(sa == sb);
        assert!(sa <= DIRECTOR_MAX_THREAT_BPS);
    }

    /// Proves unconditionally that thunder reaction timestamps always meet or exceed
    /// the flash timestamp plus speed-of-sound propagation delay.
    #[kani::proof]
    fn verify_thunder_reaction_ts_ge_propagation() {
        let flash_ts_ms: u64 = kani::any();
        let distance_m: u32 = kani::any();
        let lag_ms: u32 = kani::any();
        let prop = u64::from(director_thunder_propagation_ms(distance_m));
        let react = director_thunder_reaction_timestamp_ms(flash_ts_ms, distance_m, lag_ms);
        assert!(react >= flash_ts_ms.saturating_add(prop));
        assert!(director_thunder_reaction_timestamp_ms(0, distance_m, lag_ms) >= prop);
    }
}
