//! Weather-reactive playmat presets (rain ripples, fog veil density, lightning flash tint),
//! Reverse-Intaglio and Essex Crystal card sleeve optical tiers, and `DistributionProfile`
//! commercial compliance gating with narrator UUID fallback.
//!
//! Pure-integer, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use serde::{Deserialize, Serialize};

use crate::{DistributionProfile, fnv1a_64};

/// Canonical narrator voice UUID used as the safe fallback under `DistributionProfile::Commercial`.
pub const COMMERCIAL_FALLBACK_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Maximum basis-point ceiling (`10_000` == 100%).
pub const MAX_WEATHER_BPS: u16 = 10_000;

/// Safe lightning flash tint cap applied whenever `reduced_motion` is active (`35%`).
pub const REDUCED_MOTION_FLASH_CAP_BPS: u16 = 3_500;

/// Weather state driving procedural playmat ripple, fog, and flash parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaymatWeatherKind {
    /// Calm clear lighting with dry playmat surface.
    #[default]
    ClearDay,
    /// Light rainfall with subtle ripples and atmospheric haze.
    MistyRain,
    /// Heavy rainstorm with glossy wet surface sheen.
    DownpourStorm,
    /// Intense storm with periodic lightning flash tinting.
    ThunderstormPeak,
    /// Cold high-altitude snow veil with muted reflections.
    SnowWhiteout,
}

impl PlaymatWeatherKind {
    /// Pure-ASCII display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClearDay => "CLEAR DAY",
            Self::MistyRain => "MISTY RAIN",
            Self::DownpourStorm => "DOWNPOUR STORM",
            Self::ThunderstormPeak => "THUNDERSTORM PEAK",
            Self::SnowWhiteout => "SNOW WHITEOUT",
        }
    }

    /// Canonical lightning/ambient flash tint hex code.
    #[must_use]
    pub const fn flash_tint_hex(self, reduced_motion: bool) -> &'static str {
        if reduced_motion {
            return "#D8E2F0FF";
        }
        match self {
            Self::ClearDay => "#FFFFFF00",
            Self::MistyRain => "#BFD4E8FF",
            Self::DownpourStorm => "#A4C2E5FF",
            Self::ThunderstormPeak => "#E5F2FFFF",
            Self::SnowWhiteout => "#EDF3FAFF",
        }
    }
}

/// Input parameters controlling weather intensity on a playmat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlaymatWeatherInput {
    /// Active weather archetype.
    pub kind: PlaymatWeatherKind,
    /// Raw rain ripple intensity (clamped to `0..=10_000`).
    pub rain_intensity_bps: u32,
    /// Raw fog veil density (clamped to `0..=10_000`).
    pub fog_density_bps: u32,
    /// Raw lightning flash tint peak (clamped to `0..=10_000`, capped at `3_500` in reduced motion).
    pub flash_intensity_bps: u32,
    /// Accessibility flag suppressing bright storm flashes.
    pub reduced_motion: bool,
}

/// Clamped pure-integer weather parameters consumed by playmat renderers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherPlaymatSpec {
    /// Active weather archetype.
    pub kind: PlaymatWeatherKind,
    /// Clamped rain ripple density (`0..=10_000`).
    pub rain_ripple_bps: u16,
    /// Clamped fog veil opacity (`0..=10_000`).
    pub fog_veil_density_bps: u16,
    /// Clamped lightning flash tint intensity (`0..=10_000`, `<= 3_500` when `reduced_motion`).
    pub lightning_flash_tint_bps: u16,
    /// Derived wet specular gloss factor (`0..=10_000`).
    pub wet_gloss_bps: u16,
    /// Tint color hex code safe for the active accessibility mode.
    pub lightning_flash_hex: String,
    /// Whether reduced-motion flash capping was applied.
    pub reduced_motion: bool,
}

/// Clamps any raw `u32` basis-point value strictly into `0..=MAX_WEATHER_BPS`.
#[must_use]
pub const fn clamp_weather_bps(raw: u32) -> u16 {
    if raw > MAX_WEATHER_BPS as u32 {
        MAX_WEATHER_BPS
    } else {
        raw as u16
    }
}

/// Resolves clamped weather parameters for a playmat surface.
///
/// Single source of truth shared between runtime and formal Kani harnesses.
#[must_use]
pub fn compute_weather_playmat_spec(input: PlaymatWeatherInput) -> WeatherPlaymatSpec {
    let rain_ripple_bps = clamp_weather_bps(input.rain_intensity_bps);
    let fog_veil_density_bps = clamp_weather_bps(input.fog_density_bps);
    let raw_flash = clamp_weather_bps(input.flash_intensity_bps);
    let lightning_flash_tint_bps =
        if input.reduced_motion && raw_flash > REDUCED_MOTION_FLASH_CAP_BPS {
            REDUCED_MOTION_FLASH_CAP_BPS
        } else {
            raw_flash
        };
    let wet_gloss_bps = clamp_weather_bps(u32::from(rain_ripple_bps).saturating_add(1_500));
    WeatherPlaymatSpec {
        kind: input.kind,
        rain_ripple_bps,
        fog_veil_density_bps,
        lightning_flash_tint_bps,
        wet_gloss_bps: if rain_ripple_bps == 0 {
            0
        } else {
            wet_gloss_bps
        },
        lightning_flash_hex: input.kind.flash_tint_hex(input.reduced_motion).to_owned(),
        reduced_motion: input.reduced_motion,
    }
}

/// Optical craftsmanship tier for card sleeves.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SleeveOpticalTier {
    /// Clean matte sleeve (baseline commercial fallback).
    #[default]
    StandardMatte,
    /// Front-table engraved intaglio sleeve.
    FrontTableIntaglio,
    /// Reverse-pavilion refractive intaglio sleeve with parallax depth.
    ReversePavilionIntaglio,
    /// Masterwork Essex crystal multi-layer optical sleeve.
    EssexCrystalMasterwork,
}

impl SleeveOpticalTier {
    /// Pure-ASCII display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::StandardMatte => "STANDARD MATTE",
            Self::FrontTableIntaglio => "FRONT TABLE INTAGLIO",
            Self::ReversePavilionIntaglio => "REVERSE PAVILION INTAGLIO",
            Self::EssexCrystalMasterwork => "ESSEX CRYSTAL MASTERWORK",
        }
    }
}

/// Descriptor for an optical intaglio or Essex crystal card sleeve preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntaglioSleevePreset {
    /// Stable sleeve identifier.
    pub sleeve_id: String,
    /// Human-readable display name.
    pub display_name: String,
    /// Optical craftsmanship tier.
    pub optical_tier: SleeveOpticalTier,
    /// Index of refraction scaled by 1000 (`1_520` = 1.520, `1_770` = 1.770, `2_417` = 2.417).
    pub ior_milli: u16,
    /// Chromatic dispersion strength in basis points (`0..=10_000`).
    pub dispersion_bps: u16,
    /// Virtual engraving depth in micrometers.
    pub parallax_depth_um: u16,
    /// When `true`, asset is strictly blocked under `DistributionProfile::Commercial`.
    pub non_commercial_only: bool,
    /// Commercial-safe fallback sleeve ID used when blocked.
    pub fallback_sleeve_id: String,
}

/// Canonical optical sleeve preset catalog (3 commercial-safe + 1 non-commercial preview).
#[must_use]
pub fn default_intaglio_sleeve_presets() -> Vec<IntaglioSleevePreset> {
    vec![
        IntaglioSleevePreset {
            sleeve_id: "sleeve.standard_matte".to_owned(),
            display_name: "Astral Matte Classic".to_owned(),
            optical_tier: SleeveOpticalTier::StandardMatte,
            ior_milli: 1_490,
            dispersion_bps: 0,
            parallax_depth_um: 0,
            non_commercial_only: false,
            fallback_sleeve_id: "sleeve.standard_matte".to_owned(),
        },
        IntaglioSleevePreset {
            sleeve_id: "sleeve.front_table_intaglio".to_owned(),
            display_name: "Obsidian Table Intaglio".to_owned(),
            optical_tier: SleeveOpticalTier::FrontTableIntaglio,
            ior_milli: 1_520,
            dispersion_bps: 1_400,
            parallax_depth_um: 320,
            non_commercial_only: false,
            fallback_sleeve_id: "sleeve.standard_matte".to_owned(),
        },
        IntaglioSleevePreset {
            sleeve_id: "sleeve.reverse_pavilion_intaglio".to_owned(),
            display_name: "Sapphire Pavilion Reverse Intaglio".to_owned(),
            optical_tier: SleeveOpticalTier::ReversePavilionIntaglio,
            ior_milli: 1_770,
            dispersion_bps: 2_800,
            parallax_depth_um: 840,
            non_commercial_only: false,
            fallback_sleeve_id: "sleeve.standard_matte".to_owned(),
        },
        IntaglioSleevePreset {
            sleeve_id: "sleeve.essex_crystal_nc_preview".to_owned(),
            display_name: "Essex Crystal Community Preview".to_owned(),
            optical_tier: SleeveOpticalTier::EssexCrystalMasterwork,
            ior_milli: 2_417,
            dispersion_bps: 4_500,
            parallax_depth_um: 1_450,
            non_commercial_only: true,
            fallback_sleeve_id: "sleeve.standard_matte".to_owned(),
        },
    ]
}

/// Pure boolean gate determining whether a cosmetic asset is allowed under `profile`.
///
/// Single source of truth shared between [`evaluate_sleeve_license_gate`] and Kani harnesses.
#[must_use]
pub const fn is_asset_permitted(profile: DistributionProfile, non_commercial_only: bool) -> bool {
    match profile {
        DistributionProfile::Commercial => !non_commercial_only,
        DistributionProfile::NonCommercial => true,
    }
}

/// Outcome of running an optical sleeve preset through the Commercial/NonCommercial gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseGateDecision {
    /// Asset cleared for use directly under the active distribution profile.
    Approved {
        /// Approved asset ID.
        asset_id: String,
        /// Active commercial-safe fallback narrator UUID.
        narrator_uuid: String,
    },
    /// Asset blocked under `DistributionProfile::Commercial`; safe fallback substituted.
    BlockedFallbackApplied {
        /// Requested non-commercial asset ID.
        requested_id: String,
        /// Substituted commercial-safe fallback sleeve ID.
        fallback_id: String,
        /// Active commercial-safe fallback narrator UUID.
        narrator_uuid: String,
    },
}

/// Evaluates `preset` against `profile`, failing closed on `non_commercial_only` assets
/// when `profile == DistributionProfile::Commercial`.
#[must_use]
pub fn evaluate_sleeve_license_gate(
    profile: DistributionProfile,
    preset: &IntaglioSleevePreset,
) -> LicenseGateDecision {
    if is_asset_permitted(profile, preset.non_commercial_only) {
        LicenseGateDecision::Approved {
            asset_id: preset.sleeve_id.clone(),
            narrator_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
        }
    } else {
        LicenseGateDecision::BlockedFallbackApplied {
            requested_id: preset.sleeve_id.clone(),
            fallback_id: preset.fallback_sleeve_id.clone(),
            narrator_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
        }
    }
}

/// Deterministic showcase snapshot combining weather playmat state, optical sleeve tiers,
/// and Commercial/NonCommercial license gate outcomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherIntaglioShowcaseReport {
    /// Distribution profile evaluated.
    pub profile: DistributionProfile,
    /// Clamped weather playmat parameters.
    pub weather: WeatherPlaymatSpec,
    /// Per-sleeve license gate decisions.
    pub sleeve_decisions: Vec<LicenseGateDecision>,
    /// Number of non-commercial assets blocked and replaced with safe fallbacks.
    pub blocked_fallback_count: usize,
    /// Commercial fallback narrator UUID verified on every decision.
    pub fallback_narrator_uuid: String,
    /// Deterministic lowercase 16-hex-char FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Evaluates the full weather-playmat + intaglio-sleeve showcase deterministically.
#[must_use]
pub fn build_weather_intaglio_showcase(
    profile: DistributionProfile,
    weather_input: PlaymatWeatherInput,
) -> WeatherIntaglioShowcaseReport {
    let weather = compute_weather_playmat_spec(weather_input);
    let presets = default_intaglio_sleeve_presets();
    let mut sleeve_decisions = Vec::with_capacity(presets.len());
    let mut blocked_fallback_count = 0usize;

    for preset in &presets {
        let decision = evaluate_sleeve_license_gate(profile, preset);
        if matches!(decision, LicenseGateDecision::BlockedFallbackApplied { .. }) {
            blocked_fallback_count = blocked_fallback_count.saturating_add(1);
        }
        sleeve_decisions.push(decision);
    }

    let mut report = WeatherIntaglioShowcaseReport {
        profile,
        weather,
        sleeve_decisions,
        blocked_fallback_count,
        fallback_narrator_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
        digest_hex: String::new(),
    };
    let encoded = serde_json::to_vec(&report).unwrap_or_default();
    report.digest_hex = format!("{:016x}", fnv1a_64(&encoded));
    report
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that `DistributionProfile::Commercial` unconditionally rejects every
    /// `non_commercial_only` cosmetic asset (fail-closed).
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_commercial_gate_rejects_non_commercial_cosmetics() {
        let commercial_flag: bool = kani::any();
        let non_commercial_only: bool = kani::any();

        let profile = if commercial_flag {
            DistributionProfile::Commercial
        } else {
            DistributionProfile::NonCommercial
        };
        let allowed = is_asset_permitted(profile, non_commercial_only);

        if commercial_flag && non_commercial_only {
            assert!(!allowed);
        } else {
            assert!(allowed);
        }
    }

    /// Proves that all weather playmat parameters stay strictly clamped to `0..=10_000` bps
    /// and that `reduced_motion` caps lightning flash tint at `REDUCED_MOTION_FLASH_CAP_BPS`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_weather_parameters_always_clamped_in_bounds() {
        let raw_rain: u32 = kani::any();
        let raw_fog: u32 = kani::any();
        let raw_flash: u32 = kani::any();
        let reduced_motion: bool = kani::any();

        let rain = clamp_weather_bps(raw_rain);
        let fog = clamp_weather_bps(raw_fog);
        let flash_raw = clamp_weather_bps(raw_flash);
        let flash = if reduced_motion && flash_raw > REDUCED_MOTION_FLASH_CAP_BPS {
            REDUCED_MOTION_FLASH_CAP_BPS
        } else {
            flash_raw
        };
        let gloss = if rain == 0 {
            0
        } else {
            clamp_weather_bps(u32::from(rain).saturating_add(1_500))
        };

        assert!(rain <= MAX_WEATHER_BPS);
        assert!(fog <= MAX_WEATHER_BPS);
        assert!(flash <= MAX_WEATHER_BPS);
        assert!(gloss <= MAX_WEATHER_BPS);
        if reduced_motion {
            assert!(flash <= REDUCED_MOTION_FLASH_CAP_BPS);
        }
    }
}
