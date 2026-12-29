//! Six planetary destination Solari lighting presets with deterministic color
//! temperatures, exposure/contrast bounds, dielectric card-foil and hosiery sheen
//! flags, and reduced-motion calm lock invariants.

use bevy::light::{Atmosphere, DirectionalLight, EnvironmentMapLight, light_consts};
use bevy::math::Vec3;
use ef_cloth_hair_sim::HosieryPreset;
use serde::{Deserialize, Serialize};

use crate::SolariError;
use crate::envmap_cdf::{PlanetaryArena, planetary_lighting_preset};
use crate::psr_materials::{
    PsrRoutingRule, route_dielectric_material, route_holographic_card_foil, route_hosiery_material,
};

/// Canonical six planetary destinations covered by Solari lighting presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanetaryDestination {
    /// Orbital research station under cold starlight and glass-bay fills.
    HertaSpaceStation,
    /// Snowbound bastion city with ice albedo and warm amber lantern rims.
    BelobogEternalFreeze,
    /// Floating verdant ark bathed in jade haze and warm lantern clusters.
    XianzhouLuofu,
    /// Gilded dreamscape skyline under neon magenta-violet horizon bounce.
    PenaconyDreamscape,
    /// Mythic marble-and-bronze dawn sky with crisp morning rim lighting.
    AmphoreusDawn,
    /// Astral Express observation car framed by brass cabin warmth and deep cosmos.
    AstralExpressCosmos,
}

impl PlanetaryDestination {
    /// Ordered list of all six planetary destinations.
    pub const ALL: [Self; 6] = [
        Self::HertaSpaceStation,
        Self::BelobogEternalFreeze,
        Self::XianzhouLuofu,
        Self::PenaconyDreamscape,
        Self::AmphoreusDawn,
        Self::AstralExpressCosmos,
    ];

    /// Pure-ASCII snake_case preset identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "herta_space_station",
            Self::BelobogEternalFreeze => "belobog_eternal_freeze",
            Self::XianzhouLuofu => "xianzhou_luofu",
            Self::PenaconyDreamscape => "penacony_dreamscape",
            Self::AmphoreusDawn => "amphoreus_dawn",
            Self::AstralExpressCosmos => "astral_express_cosmos",
        }
    }

    /// Pure-ASCII human-readable destination name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "Herta Space Station",
            Self::BelobogEternalFreeze => "Belobog Eternal Freeze",
            Self::XianzhouLuofu => "Xianzhou Luofu",
            Self::PenaconyDreamscape => "Penacony Dreamscape",
            Self::AmphoreusDawn => "Amphoreus Dawn",
            Self::AstralExpressCosmos => "Astral Express Cosmos",
        }
    }

    /// Pure-ASCII soundtrack album code paired with this destination.
    #[must_use]
    pub const fn world_album_code(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "hss",
            Self::BelobogEternalFreeze => "jvi",
            Self::XianzhouLuofu => "xlu",
            Self::PenaconyDreamscape => "pnc",
            Self::AmphoreusDawn => "amp",
            Self::AstralExpressCosmos => "cos",
        }
    }

    /// Parse a destination identifier case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "herta_space_station" | "hss" => Some(Self::HertaSpaceStation),
            "belobog_eternal_freeze" | "jarilo_vi" | "jvi" => Some(Self::BelobogEternalFreeze),
            "xianzhou_luofu" | "xlu" => Some(Self::XianzhouLuofu),
            "penacony_dreamscape" | "penacony" | "pnc" => Some(Self::PenaconyDreamscape),
            "amphoreus_dawn" | "amphoreus" | "amp" => Some(Self::AmphoreusDawn),
            "astral_express_cosmos" | "cosmos" | "cos" => Some(Self::AstralExpressCosmos),
            _ => None,
        }
    }

    /// Maps destinations that share a legacy 4-arena CDF preset back to [`PlanetaryArena`].
    #[must_use]
    pub const fn legacy_arena(self) -> Option<PlanetaryArena> {
        match self {
            Self::HertaSpaceStation => Some(PlanetaryArena::HertaSpaceStation),
            Self::BelobogEternalFreeze => Some(PlanetaryArena::JariloVI),
            Self::XianzhouLuofu => Some(PlanetaryArena::XianzhouLuofu),
            Self::PenaconyDreamscape => Some(PlanetaryArena::Penacony),
            Self::AmphoreusDawn | Self::AstralExpressCosmos => None,
        }
    }
}

/// Hosiery ray-routing sheen tier enabled by a planetary lighting preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HosierySheenMode {
    /// No special hosiery sheen pass enabled.
    Off,
    /// Alpha-masked Beer-Lambert sheer hosiery dual-lobe sheen only.
    AlphaMaskedSheer,
    /// Both alpha-masked sheer sheen and open-lattice fishnet any-hit routing.
    SheerAndFishnetAnyHit,
}

impl HosierySheenMode {
    /// Pure-ASCII identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::AlphaMaskedSheer => "alpha_masked_sheer",
            Self::SheerAndFishnetAnyHit => "sheer_and_fishnet_any_hit",
        }
    }

    /// Returns `true` when any hosiery sheen routing is active.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Returns `true` when open-lattice fishnet refractive any-hit routing is active.
    #[must_use]
    pub const fn includes_fishnet_any_hit(self) -> bool {
        matches!(self, Self::SheerAndFishnetAnyHit)
    }
}

/// Dielectric card-foil and hosiery sheen routing configuration for a destination.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SheenMaterialFlags {
    /// Enable iridescent thin-film holographic card-foil routing.
    pub card_foil_thin_film: bool,
    /// Enable dielectric specular lobe sampling boost on non-metallic card stock.
    pub dielectric_specular_boost: bool,
    /// Hosiery sheen and any-hit lattice routing mode.
    pub hosiery_sheen_mode: HosierySheenMode,
    /// Thin-film foil layer thickness in nanometers (`[120.0, 720.0]`).
    pub foil_thin_film_thickness_nm: f32,
    /// Thin-film foil index of refraction (`[1.3, 2.2]`).
    pub foil_thin_film_ior: f32,
    /// Normalized peak microfiber sheen intensity (`[0.0, 1.0]`).
    pub hosiery_sheen_strength: f32,
}

/// Exposure, contrast, bloom, and strobe safety bounds for a destination preset.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExposureContrastBounds {
    /// Nominal exposure offset in EV (`[-4.0, 4.0]`).
    pub exposure_ev: f32,
    /// Minimum permitted exposure in EV.
    pub min_exposure_ev: f32,
    /// Maximum permitted exposure in EV.
    pub max_exposure_ev: f32,
    /// Nominal contrast multiplier (`[0.75, 1.6]`).
    pub contrast: f32,
    /// Maximum contrast allowed when reduced-motion calm lock is engaged.
    pub max_contrast_calm: f32,
    /// Maximum bloom intensity (`[0.0, 0.8]`).
    pub max_bloom_intensity: f32,
    /// Maximum ambient flash/strobe frequency in Hz (`0.0` in reduced-motion calm lock).
    pub max_strobe_hz: f32,
}

/// Complete deterministic Solari lighting preset for one planetary destination.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DestinationSolariPreset {
    /// Target planetary destination.
    pub destination: PlanetaryDestination,
    /// Pure-ASCII stable preset identifier.
    pub preset_id: String,
    /// Pure-ASCII human-readable destination title.
    pub display_name: String,
    /// Pure-ASCII paired soundtrack album code.
    pub world_album_code: String,
    /// Key light correlated color temperature in Kelvin (`[2500.0, 12000.0]`).
    pub key_color_temp_kelvin: f32,
    /// Rim light correlated color temperature in Kelvin (`[2500.0, 15000.0]`).
    pub rim_color_temp_kelvin: f32,
    /// Directional key illuminance in lux (`> 0.0`).
    pub key_illuminance_lux: f32,
    /// Rim accent intensity in lux (`> 0.0`).
    pub rim_intensity_lux: f32,
    /// Linear RGB tint for the directional key light (`[0.0, 1.0]`).
    pub key_sun_rgb: [f32; 3],
    /// Linear RGB tint for the separating rim light (`[0.0, 1.0]`).
    pub rim_rgb: [f32; 3],
    /// Exposure, contrast, bloom, and strobe safety bounds.
    pub bounds: ExposureContrastBounds,
    /// Dielectric card-foil and hosiery sheen flags and parameters.
    pub sheen: SheenMaterialFlags,
    /// Whether reduced-motion calm lock is currently active.
    pub reduced_motion_locked: bool,
    /// Ambient light pulse modulation frequency in Hz (`0.0` when locked).
    pub ambient_pulse_hz: f32,
    /// Sky/environment turntable rotation speed in degrees/second (`0.0` when locked).
    pub env_rotation_deg_per_sec: f32,
    /// Atmospheric inner shell radius in meters.
    pub atmosphere_inner_radius_m: f32,
    /// Atmospheric outer shell radius in meters (`> inner`).
    pub atmosphere_outer_radius_m: f32,
    /// Environment-map IBL intensity (`> 0.0`).
    pub envmap_intensity: f32,
    /// VRPT priority multiplier assigned to holographic card foil.
    pub psr_foil_vrpt_weight: f32,
    /// VRPT priority multiplier assigned to hosiery sheen.
    pub psr_hosiery_vrpt_weight: f32,
}

/// Returns the deterministic Solari lighting preset for `destination`.
#[must_use]
pub fn destination_solari_preset(destination: PlanetaryDestination) -> DestinationSolariPreset {
    let (
        key_color_temp_kelvin,
        rim_color_temp_kelvin,
        key_illuminance_lux,
        rim_intensity_lux,
        key_sun_rgb,
        rim_rgb,
        bounds,
        sheen,
        ambient_pulse_hz,
        env_rotation_deg_per_sec,
        atmosphere_inner_radius_m,
        atmosphere_outer_radius_m,
        envmap_intensity,
    ) = match destination {
        PlanetaryDestination::HertaSpaceStation => (
            6_800.0,
            9_200.0,
            light_consts::lux::RAW_SUNLIGHT * 0.22,
            4_200.0,
            [0.88, 0.94, 1.0],
            [0.48, 0.78, 1.0],
            ExposureContrastBounds {
                exposure_ev: -0.25,
                min_exposure_ev: -1.5,
                max_exposure_ev: 1.0,
                contrast: 1.12,
                max_contrast_calm: 1.04,
                max_bloom_intensity: 0.22,
                max_strobe_hz: 0.8,
            },
            SheenMaterialFlags {
                card_foil_thin_film: true,
                dielectric_specular_boost: true,
                hosiery_sheen_mode: HosierySheenMode::SheerAndFishnetAnyHit,
                foil_thin_film_thickness_nm: 380.0,
                foil_thin_film_ior: 1.62,
                hosiery_sheen_strength: 0.62,
            },
            0.25,
            1.2,
            1_200_000.0,
            1_215_000.0,
            380.0,
        ),
        PlanetaryDestination::BelobogEternalFreeze => (
            7_600.0,
            3_400.0,
            light_consts::lux::FULL_DAYLIGHT,
            5_600.0,
            [0.84, 0.91, 1.0],
            [1.0, 0.66, 0.34],
            ExposureContrastBounds {
                exposure_ev: -0.65,
                min_exposure_ev: -2.0,
                max_exposure_ev: 0.5,
                contrast: 1.18,
                max_contrast_calm: 1.06,
                max_bloom_intensity: 0.26,
                max_strobe_hz: 0.5,
            },
            SheenMaterialFlags {
                card_foil_thin_film: true,
                dielectric_specular_boost: true,
                hosiery_sheen_mode: HosierySheenMode::AlphaMaskedSheer,
                foil_thin_film_thickness_nm: 340.0,
                foil_thin_film_ior: 1.56,
                hosiery_sheen_strength: 0.48,
            },
            0.18,
            0.8,
            6_180_000.0,
            6_285_000.0,
            640.0,
        ),
        PlanetaryDestination::XianzhouLuofu => (
            4_800.0,
            5_900.0,
            light_consts::lux::OVERCAST_DAY * 12.0,
            4_800.0,
            [1.0, 0.93, 0.78],
            [0.52, 0.86, 0.76],
            ExposureContrastBounds {
                exposure_ev: 0.1,
                min_exposure_ev: -1.2,
                max_exposure_ev: 1.4,
                contrast: 1.08,
                max_contrast_calm: 1.02,
                max_bloom_intensity: 0.24,
                max_strobe_hz: 0.6,
            },
            SheenMaterialFlags {
                card_foil_thin_film: true,
                dielectric_specular_boost: true,
                hosiery_sheen_mode: HosierySheenMode::SheerAndFishnetAnyHit,
                foil_thin_film_thickness_nm: 460.0,
                foil_thin_film_ior: 1.66,
                hosiery_sheen_strength: 0.70,
            },
            0.22,
            1.0,
            4_850_000.0,
            4_965_000.0,
            520.0,
        ),
        PlanetaryDestination::PenaconyDreamscape => (
            3_600.0,
            11_000.0,
            light_consts::lux::CIVIL_TWILIGHT * 900.0,
            7_400.0,
            [1.0, 0.76, 0.42],
            [0.86, 0.40, 0.96],
            ExposureContrastBounds {
                exposure_ev: 0.35,
                min_exposure_ev: -1.0,
                max_exposure_ev: 1.8,
                contrast: 1.28,
                max_contrast_calm: 1.08,
                max_bloom_intensity: 0.38,
                max_strobe_hz: 1.5,
            },
            SheenMaterialFlags {
                card_foil_thin_film: true,
                dielectric_specular_boost: true,
                hosiery_sheen_mode: HosierySheenMode::SheerAndFishnetAnyHit,
                foil_thin_film_thickness_nm: 520.0,
                foil_thin_film_ior: 1.72,
                hosiery_sheen_strength: 0.84,
            },
            0.45,
            2.4,
            5_400_000.0,
            5_510_000.0,
            490.0,
        ),
        PlanetaryDestination::AmphoreusDawn => (
            3_900.0,
            6_400.0,
            light_consts::lux::RAW_SUNLIGHT * 0.48,
            5_100.0,
            [1.0, 0.82, 0.56],
            [0.64, 0.76, 0.98],
            ExposureContrastBounds {
                exposure_ev: -0.1,
                min_exposure_ev: -1.4,
                max_exposure_ev: 1.2,
                contrast: 1.15,
                max_contrast_calm: 1.05,
                max_bloom_intensity: 0.28,
                max_strobe_hz: 0.7,
            },
            SheenMaterialFlags {
                card_foil_thin_film: true,
                dielectric_specular_boost: true,
                hosiery_sheen_mode: HosierySheenMode::AlphaMaskedSheer,
                foil_thin_film_thickness_nm: 430.0,
                foil_thin_film_ior: 1.68,
                hosiery_sheen_strength: 0.66,
            },
            0.20,
            0.9,
            6_371_000.0,
            6_491_000.0,
            590.0,
        ),
        PlanetaryDestination::AstralExpressCosmos => (
            5_600.0,
            10_500.0,
            light_consts::lux::OVERCAST_DAY * 6.0,
            3_900.0,
            [0.98, 0.89, 0.74],
            [0.42, 0.64, 1.0],
            ExposureContrastBounds {
                exposure_ev: 0.2,
                min_exposure_ev: -1.2,
                max_exposure_ev: 1.5,
                contrast: 1.22,
                max_contrast_calm: 1.06,
                max_bloom_intensity: 0.30,
                max_strobe_hz: 0.4,
            },
            SheenMaterialFlags {
                card_foil_thin_film: true,
                dielectric_specular_boost: true,
                hosiery_sheen_mode: HosierySheenMode::SheerAndFishnetAnyHit,
                foil_thin_film_thickness_nm: 400.0,
                foil_thin_film_ior: 1.64,
                hosiery_sheen_strength: 0.74,
            },
            0.15,
            1.6,
            900_000.0,
            920_000.0,
            340.0,
        ),
    };

    DestinationSolariPreset {
        destination,
        preset_id: destination.label().to_owned(),
        display_name: destination.display_name().to_owned(),
        world_album_code: destination.world_album_code().to_owned(),
        key_color_temp_kelvin,
        rim_color_temp_kelvin,
        key_illuminance_lux,
        rim_intensity_lux,
        key_sun_rgb,
        rim_rgb,
        bounds,
        sheen,
        reduced_motion_locked: false,
        ambient_pulse_hz,
        env_rotation_deg_per_sec,
        atmosphere_inner_radius_m,
        atmosphere_outer_radius_m,
        envmap_intensity,
        psr_foil_vrpt_weight: 2.15,
        psr_hosiery_vrpt_weight: match sheen.hosiery_sheen_mode {
            HosierySheenMode::Off => 1.0,
            HosierySheenMode::AlphaMaskedSheer => 1.75,
            HosierySheenMode::SheerAndFishnetAnyHit => 2.35,
        },
    }
}

/// Returns all six planetary destination Solari lighting presets in canonical order.
#[must_use]
pub fn all_destination_solari_presets() -> Vec<DestinationSolariPreset> {
    PlanetaryDestination::ALL
        .into_iter()
        .map(destination_solari_preset)
        .collect()
}

/// Applies a deterministic reduced-motion calm lock to `preset`.
///
/// Zeroes pulse, turntable rotation, and strobe modulation, clamps contrast to
/// `bounds.max_contrast_calm`, and caps bloom intensity at `0.15`.
#[must_use]
pub fn apply_reduced_motion_calm_lock(preset: &DestinationSolariPreset) -> DestinationSolariPreset {
    let mut calm = preset.clone();
    calm.reduced_motion_locked = true;
    calm.ambient_pulse_hz = 0.0;
    calm.env_rotation_deg_per_sec = 0.0;
    calm.bounds.max_strobe_hz = 0.0;
    calm.bounds.contrast = calm.bounds.contrast.min(calm.bounds.max_contrast_calm);
    calm.bounds.max_bloom_intensity = calm.bounds.max_bloom_intensity.min(0.15);
    calm.bounds.exposure_ev = calm
        .bounds
        .exposure_ev
        .clamp(calm.bounds.min_exposure_ev, calm.bounds.max_exposure_ev);
    calm
}

/// Validates finiteness, physical ranges, pure-ASCII IDs, sheen flags, and reduced-motion invariants.
pub fn validate_destination_solari_preset(
    preset: &DestinationSolariPreset,
) -> Result<(), SolariError> {
    if preset.preset_id.is_empty() || !preset.preset_id.is_ascii() {
        return Err(SolariError::InvalidPolicy(
            "preset_id must be non-empty pure ASCII",
        ));
    }
    if preset.display_name.is_empty() || !preset.display_name.is_ascii() {
        return Err(SolariError::InvalidPolicy(
            "display_name must be non-empty pure ASCII",
        ));
    }
    if preset.world_album_code.is_empty() || !preset.world_album_code.is_ascii() {
        return Err(SolariError::InvalidPolicy(
            "world_album_code must be non-empty pure ASCII",
        ));
    }
    if preset.preset_id != preset.destination.label() {
        return Err(SolariError::InvalidPolicy(
            "preset_id must match destination label",
        ));
    }

    for (name, value) in [
        ("key_color_temp_kelvin", preset.key_color_temp_kelvin),
        ("rim_color_temp_kelvin", preset.rim_color_temp_kelvin),
        ("key_illuminance_lux", preset.key_illuminance_lux),
        ("rim_intensity_lux", preset.rim_intensity_lux),
        ("exposure_ev", preset.bounds.exposure_ev),
        ("min_exposure_ev", preset.bounds.min_exposure_ev),
        ("max_exposure_ev", preset.bounds.max_exposure_ev),
        ("contrast", preset.bounds.contrast),
        ("max_contrast_calm", preset.bounds.max_contrast_calm),
        ("max_bloom_intensity", preset.bounds.max_bloom_intensity),
        ("max_strobe_hz", preset.bounds.max_strobe_hz),
        (
            "foil_thin_film_thickness_nm",
            preset.sheen.foil_thin_film_thickness_nm,
        ),
        ("foil_thin_film_ior", preset.sheen.foil_thin_film_ior),
        (
            "hosiery_sheen_strength",
            preset.sheen.hosiery_sheen_strength,
        ),
        ("ambient_pulse_hz", preset.ambient_pulse_hz),
        ("env_rotation_deg_per_sec", preset.env_rotation_deg_per_sec),
        (
            "atmosphere_inner_radius_m",
            preset.atmosphere_inner_radius_m,
        ),
        (
            "atmosphere_outer_radius_m",
            preset.atmosphere_outer_radius_m,
        ),
        ("envmap_intensity", preset.envmap_intensity),
        ("psr_foil_vrpt_weight", preset.psr_foil_vrpt_weight),
        ("psr_hosiery_vrpt_weight", preset.psr_hosiery_vrpt_weight),
    ] {
        if !value.is_finite() {
            return Err(SolariError::NonFiniteOrOutOfRange(name));
        }
    }

    if !(2_500.0..=12_000.0).contains(&preset.key_color_temp_kelvin) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "key_color_temp_kelvin out of [2500, 12000]",
        ));
    }
    if !(2_500.0..=15_000.0).contains(&preset.rim_color_temp_kelvin) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "rim_color_temp_kelvin out of [2500, 15000]",
        ));
    }
    if preset.key_illuminance_lux <= 0.0 || preset.rim_intensity_lux <= 0.0 {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "key/rim light intensities must be positive",
        ));
    }
    for channel in preset.key_sun_rgb.into_iter().chain(preset.rim_rgb) {
        if !channel.is_finite() || !(0.0..=1.0).contains(&channel) {
            return Err(SolariError::NonFiniteOrOutOfRange(
                "RGB tint channel must be finite within [0.0, 1.0]",
            ));
        }
    }

    let b = preset.bounds;
    if !(-4.0..=4.0).contains(&b.min_exposure_ev)
        || !(-4.0..=4.0).contains(&b.max_exposure_ev)
        || b.min_exposure_ev > b.exposure_ev
        || b.exposure_ev > b.max_exposure_ev
    {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "exposure_ev must lie within [-4, 4] and [min, max]",
        ));
    }
    if !(0.75..=1.6).contains(&b.contrast)
        || !(0.75..=1.6).contains(&b.max_contrast_calm)
        || b.max_contrast_calm > b.contrast && !preset.reduced_motion_locked
    {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "contrast bounds out of [0.75, 1.6]",
        ));
    }
    if !(0.0..=0.8).contains(&b.max_bloom_intensity) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "max_bloom_intensity out of [0.0, 0.8]",
        ));
    }
    if !(0.0..=2.5).contains(&b.max_strobe_hz) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "max_strobe_hz out of [0.0, 2.5]",
        ));
    }

    let s = preset.sheen;
    if !(120.0..=720.0).contains(&s.foil_thin_film_thickness_nm) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "foil_thin_film_thickness_nm out of [120, 720]",
        ));
    }
    if !(1.3..=2.2).contains(&s.foil_thin_film_ior) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "foil_thin_film_ior out of [1.3, 2.2]",
        ));
    }
    if !(0.0..=1.0).contains(&s.hosiery_sheen_strength) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "hosiery_sheen_strength out of [0.0, 1.0]",
        ));
    }

    if preset.atmosphere_inner_radius_m <= 0.0
        || preset.atmosphere_outer_radius_m <= preset.atmosphere_inner_radius_m
    {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "atmosphere outer radius must exceed positive inner radius",
        ));
    }
    if preset.envmap_intensity <= 0.0 {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "envmap_intensity must be positive",
        ));
    }

    if preset.ambient_pulse_hz < 0.0 || preset.env_rotation_deg_per_sec < 0.0 {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "motion frequencies must be non-negative",
        ));
    }
    if preset.reduced_motion_locked
        && (preset.ambient_pulse_hz != 0.0
            || preset.env_rotation_deg_per_sec != 0.0
            || b.max_strobe_hz != 0.0
            || b.contrast > b.max_contrast_calm
            || b.max_bloom_intensity > 0.15)
    {
        return Err(SolariError::InvalidPolicy(
            "reduced-motion calm lock violated",
        ));
    }

    Ok(())
}

/// Builds real upstream `bevy::light` components for any of the six planetary destinations.
#[must_use]
pub fn destination_preset_to_bevy_lights(
    preset: &DestinationSolariPreset,
) -> (Atmosphere, EnvironmentMapLight, DirectionalLight) {
    if let Some(arena) = preset.destination.legacy_arena() {
        let legacy = planetary_lighting_preset(arena);
        return (legacy.atmosphere, legacy.environment_map, legacy.key_light);
    }

    let ground_albedo = match preset.destination {
        PlanetaryDestination::AmphoreusDawn => Vec3::new(0.62, 0.56, 0.48),
        PlanetaryDestination::AstralExpressCosmos => Vec3::new(0.08, 0.10, 0.18),
        _ => Vec3::new(0.35, 0.35, 0.40),
    };
    (
        Atmosphere {
            inner_radius: preset.atmosphere_inner_radius_m,
            outer_radius: preset.atmosphere_outer_radius_m,
            ground_albedo,
            medium: Default::default(),
        },
        EnvironmentMapLight {
            intensity: preset.envmap_intensity,
            ..Default::default()
        },
        DirectionalLight {
            illuminance: preset.key_illuminance_lux,
            shadow_maps_enabled: true,
            contact_shadows_enabled: true,
            ..Default::default()
        },
    )
}

/// Derives validated PSR routing rules directly from a destination preset's sheen flags.
pub fn route_destination_sheen_psr(
    preset: &DestinationSolariPreset,
) -> Result<Vec<PsrRoutingRule>, SolariError> {
    validate_destination_solari_preset(preset)?;
    let mut rules = Vec::new();
    if preset.sheen.dielectric_specular_boost {
        rules.push(route_dielectric_material(0.20, 1.52)?);
    }
    if preset.sheen.card_foil_thin_film {
        rules.push(route_holographic_card_foil(
            0.12,
            preset.sheen.foil_thin_film_ior,
            preset.sheen.foil_thin_film_thickness_nm,
        )?);
    }
    if preset.sheen.hosiery_sheen_mode.is_enabled() {
        rules.push(route_hosiery_material(
            HosieryPreset::Denier5UltraSheer,
            0.78,
            1.12,
        )?);
    }
    if preset.sheen.hosiery_sheen_mode.includes_fishnet_any_hit() {
        rules.push(route_hosiery_material(
            HosieryPreset::FishnetFine,
            0.72,
            1.10,
        )?);
    }
    Ok(rules)
}

/// Computes a deterministic 64-bit FNV-1a digest over a destination lighting preset.
#[must_use]
pub fn destination_solari_preset_digest(preset: &DestinationSolariPreset) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    mix(&mut hash, preset.preset_id.as_bytes());
    mix(&mut hash, preset.world_album_code.as_bytes());
    mix(
        &mut hash,
        &preset.key_color_temp_kelvin.to_bits().to_le_bytes(),
    );
    mix(
        &mut hash,
        &preset.rim_color_temp_kelvin.to_bits().to_le_bytes(),
    );
    mix(
        &mut hash,
        &preset.bounds.exposure_ev.to_bits().to_le_bytes(),
    );
    mix(&mut hash, &preset.bounds.contrast.to_bits().to_le_bytes());
    mix(
        &mut hash,
        &preset.bounds.max_strobe_hz.to_bits().to_le_bytes(),
    );
    mix(&mut hash, &[u8::from(preset.sheen.card_foil_thin_film)]);
    mix(
        &mut hash,
        &[u8::from(preset.sheen.dielectric_specular_boost)],
    );
    mix(
        &mut hash,
        preset.sheen.hosiery_sheen_mode.label().as_bytes(),
    );
    mix(&mut hash, &[u8::from(preset.reduced_motion_locked)]);
    mix(&mut hash, &preset.ambient_pulse_hz.to_bits().to_le_bytes());
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_planetary_destinations_validate_ascii_finite_and_distinct() {
        let presets = all_destination_solari_presets();
        assert_eq!(presets.len(), 6);

        let mut ids = std::collections::BTreeSet::new();
        let mut albums = std::collections::BTreeSet::new();
        for preset in &presets {
            validate_destination_solari_preset(preset).expect("valid destination preset");
            assert!(preset.preset_id.is_ascii());
            assert!(preset.display_name.is_ascii());
            assert!(preset.world_album_code.is_ascii());
            assert!(ids.insert(preset.preset_id.clone()));
            assert!(albums.insert(preset.world_album_code.clone()));

            assert!(preset.sheen.card_foil_thin_film);
            assert!(preset.sheen.dielectric_specular_boost);
            assert!(preset.sheen.hosiery_sheen_mode.is_enabled());

            let (atmo, env, key) = destination_preset_to_bevy_lights(preset);
            assert!(atmo.outer_radius > atmo.inner_radius);
            assert!(env.intensity > 0.0);
            assert!(key.illuminance > 0.0);

            let psr_rules = route_destination_sheen_psr(preset).expect("destination psr rules");
            assert!(psr_rules.len() >= 3);
        }

        assert_eq!(
            PlanetaryDestination::parse("amphoreus_dawn"),
            Some(PlanetaryDestination::AmphoreusDawn)
        );
        assert_eq!(
            PlanetaryDestination::parse("COS"),
            Some(PlanetaryDestination::AstralExpressCosmos)
        );
        assert_eq!(PlanetaryDestination::parse("unknown_world"), None);
    }

    #[test]
    fn reduced_motion_calm_lock_zeroes_motion_and_clamps_contrast_bloom() {
        for base in all_destination_solari_presets() {
            let calm = apply_reduced_motion_calm_lock(&base);
            validate_destination_solari_preset(&calm).expect("valid calm preset");
            assert!(calm.reduced_motion_locked);
            assert_eq!(calm.ambient_pulse_hz, 0.0);
            assert_eq!(calm.env_rotation_deg_per_sec, 0.0);
            assert_eq!(calm.bounds.max_strobe_hz, 0.0);
            assert!(calm.bounds.contrast <= calm.bounds.max_contrast_calm);
            assert!(calm.bounds.max_bloom_intensity <= 0.15);
            assert_ne!(
                destination_solari_preset_digest(&base),
                destination_solari_preset_digest(&calm)
            );
        }
    }

    #[test]
    fn validator_rejects_nan_non_ascii_and_broken_calm_lock() {
        let mut bad_nan = destination_solari_preset(PlanetaryDestination::PenaconyDreamscape);
        bad_nan.key_color_temp_kelvin = f32::NAN;
        assert!(validate_destination_solari_preset(&bad_nan).is_err());

        let mut bad_inf = destination_solari_preset(PlanetaryDestination::AmphoreusDawn);
        bad_inf.bounds.exposure_ev = f32::INFINITY;
        assert!(validate_destination_solari_preset(&bad_inf).is_err());

        let mut bad_ascii = destination_solari_preset(PlanetaryDestination::XianzhouLuofu);
        bad_ascii.display_name = "Xianzhou\u{2014}Luofu".to_owned();
        assert!(validate_destination_solari_preset(&bad_ascii).is_err());

        let mut broken_calm = apply_reduced_motion_calm_lock(&destination_solari_preset(
            PlanetaryDestination::HertaSpaceStation,
        ));
        broken_calm.bounds.max_strobe_hz = 1.2;
        assert!(validate_destination_solari_preset(&broken_calm).is_err());

        let mut bad_sheen = destination_solari_preset(PlanetaryDestination::BelobogEternalFreeze);
        bad_sheen.sheen.foil_thin_film_ior = 0.9;
        assert!(validate_destination_solari_preset(&bad_sheen).is_err());
    }

    #[test]
    fn destination_preset_digests_are_deterministic_and_unique() {
        let mut digests = std::collections::BTreeSet::new();
        for dest in PlanetaryDestination::ALL {
            let p1 = destination_solari_preset(dest);
            let p2 = destination_solari_preset(dest);
            let d1 = destination_solari_preset_digest(&p1);
            let d2 = destination_solari_preset_digest(&p2);
            assert_eq!(d1, d2);
            assert!(digests.insert(d1));
        }
        assert_eq!(digests.len(), 6);
    }

    #[test]
    fn destination_presets_contain_zero_early_spoiler_terms() {
        let forbidden = String::from_utf8(vec![b'n', b'i', b'h', b'i', b'l', b'u', b'x']).unwrap();
        for preset in all_destination_solari_presets() {
            let json = serde_json::to_string(&preset).expect("serialize preset");
            assert!(json.is_ascii());
            assert!(!json.to_ascii_lowercase().contains(&forbidden));
        }
    }
}
