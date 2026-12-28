//! Chapter-indexed HSR story campaign weather, 3D room acoustics, thunder sync,
//! Commercial narrator fallback, and strict Spoiler Firewall stage director.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, deterministic integer-bps core, and
//! `wasm32-unknown-unknown`-clean with zero external crate additions.

use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, WorldAlbum};
use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, contains_gated_spoiler, normalize_spoiler_scan_key, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};

use crate::campaign_catalog::{CampaignCatalog, CampaignVolumeSpec, StagePlayActSpec};
use crate::progression_and_spoiler::{
    LATE_V4_FORBIDDEN_ALIAS_HASH, contains_forbidden_token_hash, fnv1a_lower_str,
};

/// Count of zero-escape `#[cfg(kani)]` proof harnesses in this module.
pub const STAGE_ATMOSPHERE_KANI_HARNESS_COUNT: usize = 2;

/// Dry-air speed of sound at 20 C (m/s), matching weather and raytraced audio crates.
pub const STAGE_SPEED_OF_SOUND_MPS: f32 = 343.0;

/// Maximum thunder distance clamped in meters (`50 km`).
pub const MAX_THUNDER_DISTANCE_M: u32 = 50_000;

/// Basis-point scale (`10_000 bps = 1.0`).
pub const STAGE_BPS_SCALE: u16 = 10_000;

/// Minimum reduced-motion strike cooldown in milliseconds (`1 / 0.6 s = 1.67 Hz <= 3 Hz`).
pub const STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS: u32 = 600;

/// Maximum reduced-motion flash peak in basis points (`0.35`).
pub const STAGE_REDUCED_MOTION_MAX_FLASH_BPS: u16 = 3_500;

/// Maximum reduced-motion flash delta in basis points (`0.25`).
pub const STAGE_REDUCED_MOTION_MAX_DELTA_BPS: u16 = 2_500;

/// Minimum clamped room RT60 in milliseconds (`0.05 s`).
pub const STAGE_MIN_RT60_MS: u32 = 50;

/// Maximum clamped room RT60 in milliseconds (`12.0 s`).
pub const STAGE_MAX_RT60_MS: u32 = 12_000;

/// Canonical HSR planetary / sub-zone stage environments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoryWorldStage {
    /// Metallic glass-and-steel orbital station bays.
    HertaSpaceStation,
    /// Snow-swept exterior stone streets and citadel walls.
    BelobogSurface,
    /// Enclosed underground industrial cavern and mine shafts.
    BelobogUnderworld,
    /// Rain-slicked jade pavilions, timber bridges, and water courtyards.
    XianzhouLuofu,
    /// Velvet, brass, and glass grand dreamscape halls.
    Penacony,
    /// Monumental marble sanctuaries with cathedral-scale decay.
    Amphoreus,
}

impl StoryWorldStage {
    /// Exhaustive list of all six canonical stage environments.
    pub const ALL: [Self; 6] = [
        Self::HertaSpaceStation,
        Self::BelobogSurface,
        Self::BelobogUnderworld,
        Self::XianzhouLuofu,
        Self::Penacony,
        Self::Amphoreus,
    ];

    /// Stable pure-ASCII stage identifier.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "herta_space_station",
            Self::BelobogSurface => "belobog_surface",
            Self::BelobogUnderworld => "belobog_underworld",
            Self::XianzhouLuofu => "xianzhou_luofu",
            Self::Penacony => "penacony",
            Self::Amphoreus => "amphoreus",
        }
    }
}

/// Weather presets mirrored from the G110 weather core contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageWeatherPreset {
    /// Clear sky with light haze.
    Clear,
    /// Diffuse overcast cloud deck.
    Overcast,
    /// Light steady rain.
    Drizzle,
    /// Heavy continuous rainfall.
    Downpour,
    /// Heavy storm with active lightning and delayed thunder.
    Thunderstorm,
    /// Thick low-lying mist or steam.
    DenseFog,
    /// Sub-freezing snow squall.
    Blizzard,
    /// Warm particulate ashfall.
    AshStorm,
}

/// Fixed-point weather parameters for deterministic stage synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageWeatherProfile {
    /// Discrete weather preset.
    pub preset: StageWeatherPreset,
    /// Rain rate in `0..=10_000` bps.
    pub rain_bps: u16,
    /// Snow rate in `0..=10_000` bps.
    pub snow_bps: u16,
    /// Ash rate in `0..=10_000` bps.
    pub ash_bps: u16,
    /// Fog density in `0..=10_000` bps.
    pub fog_density_bps: u16,
    /// Equilibrium character/surface wetness target in `0..=10_000` bps.
    pub wetness_target_bps: u16,
    /// Scheduled lightning rate in millihertz (`0..=5_000`).
    pub lightning_rate_mhz: u16,
}

impl StageWeatherProfile {
    /// Returns the canonical profile for `preset`, clamped into safe ranges.
    #[must_use]
    pub const fn for_preset(preset: StageWeatherPreset) -> Self {
        match preset {
            StageWeatherPreset::Clear => Self {
                preset,
                rain_bps: 0,
                snow_bps: 0,
                ash_bps: 0,
                fog_density_bps: 8,
                wetness_target_bps: 0,
                lightning_rate_mhz: 0,
            },
            StageWeatherPreset::Overcast => Self {
                preset,
                rain_bps: 0,
                snow_bps: 0,
                ash_bps: 0,
                fog_density_bps: 35,
                wetness_target_bps: 500,
                lightning_rate_mhz: 0,
            },
            StageWeatherPreset::Drizzle => Self {
                preset,
                rain_bps: 3_000,
                snow_bps: 0,
                ash_bps: 0,
                fog_density_bps: 65,
                wetness_target_bps: 4_500,
                lightning_rate_mhz: 0,
            },
            StageWeatherPreset::Downpour => Self {
                preset,
                rain_bps: 8_500,
                snow_bps: 0,
                ash_bps: 0,
                fog_density_bps: 140,
                wetness_target_bps: 9_200,
                lightning_rate_mhz: 0,
            },
            StageWeatherPreset::Thunderstorm => Self {
                preset,
                rain_bps: 10_000,
                snow_bps: 0,
                ash_bps: 0,
                fog_density_bps: 200,
                wetness_target_bps: 10_000,
                lightning_rate_mhz: 250,
            },
            StageWeatherPreset::DenseFog => Self {
                preset,
                rain_bps: 500,
                snow_bps: 0,
                ash_bps: 0,
                fog_density_bps: 480,
                wetness_target_bps: 2_000,
                lightning_rate_mhz: 0,
            },
            StageWeatherPreset::Blizzard => Self {
                preset,
                rain_bps: 0,
                snow_bps: 9_500,
                ash_bps: 0,
                fog_density_bps: 280,
                wetness_target_bps: 3_500,
                lightning_rate_mhz: 0,
            },
            StageWeatherPreset::AshStorm => Self {
                preset,
                rain_bps: 0,
                snow_bps: 0,
                ash_bps: 9_000,
                fog_density_bps: 320,
                wetness_target_bps: 0,
                lightning_rate_mhz: 40,
            },
        }
    }
}

/// Physical acoustic material families matching the G111 ray-traced audio presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageAcousticMaterial {
    /// Dense masonry stone or marble.
    Stone,
    /// Hardwood or lacquered pavilion timber.
    Wood,
    /// Heavy pile carpet or velvet hall drapery.
    Carpet,
    /// Architectural glass panels.
    Glass,
    /// Structural steel/alloy bulkhead.
    Metal,
    /// Calm water surface or reflection pool.
    WaterSurface,
    /// Poured reinforced concrete.
    Concrete,
}

/// 3D room acoustic profile paired with each HSR story stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageRoomAcousticProfile {
    /// Dominant boundary material.
    pub primary_material: StageAcousticMaterial,
    /// Secondary trim/floor material.
    pub secondary_material: StageAcousticMaterial,
    /// Estimated enclosed volume in cubic meters.
    pub room_volume_m3: u32,
    /// Open-sky outdoor ratio in `0..=10_000` bps (`10_000` = open sky).
    pub outdoor_factor_bps: u16,
    /// 3-band RT60 decay times `[250 Hz, 1 kHz, 4 kHz]` in milliseconds (`50..=12_000`).
    pub rt60_ms: [u32; 3],
    /// Average 3-band surface absorption `[low, mid, high]` in `0..=10_000` bps.
    pub absorption_bps: [u16; 3],
}

impl StageRoomAcousticProfile {
    /// Returns `true` when all RT60 and bps fields stay inside valid physical bounds.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.outdoor_factor_bps <= STAGE_BPS_SCALE
            && self.absorption_bps[0] <= STAGE_BPS_SCALE
            && self.absorption_bps[1] <= STAGE_BPS_SCALE
            && self.absorption_bps[2] <= STAGE_BPS_SCALE
            && self.rt60_ms[0] >= STAGE_MIN_RT60_MS
            && self.rt60_ms[0] <= STAGE_MAX_RT60_MS
            && self.rt60_ms[1] >= STAGE_MIN_RT60_MS
            && self.rt60_ms[1] <= STAGE_MAX_RT60_MS
            && self.rt60_ms[2] >= STAGE_MIN_RT60_MS
            && self.rt60_ms[2] <= STAGE_MAX_RT60_MS
    }
}

/// Synchronized dynamic thunder/lightning cue derived from `343.0 m/s` propagation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageThunderCue {
    /// Clamped distance from listener to bolt strike in meters (`0..=50_000`).
    pub distance_m: u32,
    /// Propagation delay in milliseconds (`distance_m * 1000 / 343`).
    pub delay_ms: u32,
    /// Peak normalized flash intensity in `0..=10_000` bps.
    pub flash_peak_bps: u16,
    /// Minimum allowed cooldown between flashes in milliseconds.
    pub min_cooldown_ms: u32,
    /// Whether WCAG 2.3.1 reduced-motion caps were enforced.
    pub reduced_motion: bool,
}

/// Computes a deterministic, photosensitivity-guarded thunder cue.
#[must_use]
pub const fn compute_stage_thunder_cue(
    distance_m: u32,
    strength_bps: u16,
    reduced_motion: bool,
) -> StageThunderCue {
    let dist = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    // Integer ceil/round approximation of distance_m * 1000 / 343 (strictly monotonic).
    let delay_ms = (dist * 1_000) / 343;
    let clamped_strength = if strength_bps > STAGE_BPS_SCALE {
        STAGE_BPS_SCALE
    } else {
        strength_bps
    };
    let (flash_peak_bps, min_cooldown_ms) = if reduced_motion {
        let peak = if clamped_strength > STAGE_REDUCED_MOTION_MAX_FLASH_BPS {
            STAGE_REDUCED_MOTION_MAX_FLASH_BPS
        } else {
            clamped_strength
        };
        (peak, STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS)
    } else {
        (clamped_strength, 150)
    };
    StageThunderCue {
        distance_m: dist,
        delay_ms,
        flash_peak_bps,
        min_cooldown_ms,
        reduced_motion,
    }
}

/// Returns the canonical weather profile for a stage environment (escalated for boss acts).
#[must_use]
pub const fn weather_for_stage(stage: StoryWorldStage, is_boss_act: bool) -> StageWeatherProfile {
    let preset = match (stage, is_boss_act) {
        (StoryWorldStage::HertaSpaceStation, false) => StageWeatherPreset::Clear,
        (StoryWorldStage::HertaSpaceStation, true) => StageWeatherPreset::Overcast,
        (StoryWorldStage::BelobogSurface, _) => StageWeatherPreset::Blizzard,
        (StoryWorldStage::BelobogUnderworld, false) => StageWeatherPreset::DenseFog,
        (StoryWorldStage::BelobogUnderworld, true) => StageWeatherPreset::AshStorm,
        (StoryWorldStage::XianzhouLuofu, false) => StageWeatherPreset::Downpour,
        (StoryWorldStage::XianzhouLuofu, true) => StageWeatherPreset::Thunderstorm,
        (StoryWorldStage::Penacony, false) => StageWeatherPreset::Overcast,
        (StoryWorldStage::Penacony, true) => StageWeatherPreset::Thunderstorm,
        (StoryWorldStage::Amphoreus, false) => StageWeatherPreset::Clear,
        (StoryWorldStage::Amphoreus, true) => StageWeatherPreset::Thunderstorm,
    };
    StageWeatherProfile::for_preset(preset)
}

/// Returns the canonical 3D room acoustic profile for a stage environment.
#[must_use]
pub const fn acoustics_for_stage(stage: StoryWorldStage) -> StageRoomAcousticProfile {
    match stage {
        StoryWorldStage::HertaSpaceStation => StageRoomAcousticProfile {
            primary_material: StageAcousticMaterial::Metal,
            secondary_material: StageAcousticMaterial::Glass,
            room_volume_m3: 1_200,
            outdoor_factor_bps: 0,
            rt60_ms: [1_450, 1_100, 780],
            absorption_bps: [600, 800, 1_100],
        },
        StoryWorldStage::BelobogSurface => StageRoomAcousticProfile {
            primary_material: StageAcousticMaterial::Stone,
            secondary_material: StageAcousticMaterial::Concrete,
            room_volume_m3: 18_000,
            outdoor_factor_bps: 7_800,
            rt60_ms: [320, 240, 160],
            absorption_bps: [7_200, 7_600, 8_100],
        },
        StoryWorldStage::BelobogUnderworld => StageRoomAcousticProfile {
            primary_material: StageAcousticMaterial::Concrete,
            secondary_material: StageAcousticMaterial::Stone,
            room_volume_m3: 4_800,
            outdoor_factor_bps: 0,
            rt60_ms: [2_400, 1_900, 1_250],
            absorption_bps: [900, 1_200, 1_800],
        },
        StoryWorldStage::XianzhouLuofu => StageRoomAcousticProfile {
            primary_material: StageAcousticMaterial::Wood,
            secondary_material: StageAcousticMaterial::WaterSurface,
            room_volume_m3: 6_500,
            outdoor_factor_bps: 4_500,
            rt60_ms: [980, 740, 490],
            absorption_bps: [3_400, 3_800, 4_400],
        },
        StoryWorldStage::Penacony => StageRoomAcousticProfile {
            primary_material: StageAcousticMaterial::Carpet,
            secondary_material: StageAcousticMaterial::Glass,
            room_volume_m3: 9_200,
            outdoor_factor_bps: 500,
            rt60_ms: [1_950, 1_350, 720],
            absorption_bps: [1_800, 2_800, 4_600],
        },
        StoryWorldStage::Amphoreus => StageRoomAcousticProfile {
            primary_material: StageAcousticMaterial::Stone,
            secondary_material: StageAcousticMaterial::Stone,
            room_volume_m3: 24_000,
            outdoor_factor_bps: 2_200,
            rt60_ms: [4_800, 3_900, 2_450],
            absorption_bps: [400, 550, 850],
        },
    }
}

/// Checks whether a candidate narrator/caption string violates the chapter-gated
/// Spoiler Firewall (Books 1-4B strictly block the v4.x restricted alias via
/// `ef_core::spoiler_norm`, including Unicode homoglyphs, fullwidth ASCII,
/// zero-width formatters, combining diacritics, and leetspeak).
#[must_use]
pub fn text_passes_stage_spoiler_firewall(book_ordinal: u32, text: &str) -> bool {
    if book_ordinal >= u32::from(SPOILER_BOOK_5A_INDEX) {
        return true;
    }
    let book_idx = u8::try_from(book_ordinal).unwrap_or(0);
    if contains_gated_spoiler(text, book_idx) {
        return false;
    }
    if contains_forbidden_token_hash(text, &[LATE_V4_FORBIDDEN_ALIAS_HASH]) {
        return false;
    }
    let folded = normalize_spoiler_scan_key(text);
    fnv1a_lower_str(&folded) != LATE_V4_FORBIDDEN_ALIAS_HASH
}

/// Sanitizes stage narrator/HUD text against the Spoiler Firewall, replacing any
/// leaking caption in Books 1-4B with a safe neutral frame-narrator string and
/// stripping control and invisible/bidi format characters.
#[must_use]
pub fn sanitize_stage_caption_for_book(book_ordinal: u32, caption: &str) -> String {
    let strip_controls = |s: &str| -> String {
        s.chars()
            .filter(|&ch| ch == '\t' || !ef_core::spoiler_norm::is_control_or_invisible_char(ch))
            .collect()
    };
    if book_ordinal >= u32::from(SPOILER_BOOK_5A_INDEX) {
        return caption.to_owned();
    }
    let book_idx = u8::try_from(book_ordinal).unwrap_or(0);
    let (_, was_scrubbed) = scrub_gated_spoiler(caption, book_idx);
    if was_scrubbed || !text_passes_stage_spoiler_firewall(book_ordinal, caption) {
        "[redacted: future-arc alias gated]".to_owned()
    } else {
        strip_controls(caption)
    }
}

/// Resolves the active narrator voice ID, failing over to the locked Commercial
/// fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`) whenever commercial
/// distribution is requested for a wiki-cloned voice.
#[must_use]
pub fn resolve_stage_narrator_voice_id(
    distribution: DistributionProfile,
    requested_voice_id: &str,
    is_non_commercial_clone: bool,
) -> &str {
    match distribution {
        DistributionProfile::Commercial if is_non_commercial_clone => {
            CANONICAL_NARRATOR_FALLBACK_ID
        }
        DistributionProfile::Commercial if requested_voice_id.trim().is_empty() => {
            CANONICAL_NARRATOR_FALLBACK_ID
        }
        _ => requested_voice_id,
    }
}

/// Complete resolved atmosphere, acoustic, thunder, and spoiler-safe narrator
/// bundle for one story stage-play act.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageAtmosphereBundle {
    /// Owning campaign volume ID.
    pub volume_id: String,
    /// Stage-play act ID.
    pub act_id: String,
    /// Narrative book ordinal (`1..=5`).
    pub book_ordinal: u32,
    /// Resolved planetary/sub-zone stage environment.
    pub stage: StoryWorldStage,
    /// Synchronized weather preset and fixed-point parameters.
    pub weather: StageWeatherProfile,
    /// Synchronized 3D room acoustic material/RT60 profile.
    pub acoustics: StageRoomAcousticProfile,
    /// Optional thunder cue when the stage weather schedules lightning.
    pub thunder_cue: Option<StageThunderCue>,
    /// Resolved narrator voice identifier respecting Commercial licensing.
    pub narrator_voice_id: String,
    /// Spoiler-safe atmospheric caption.
    pub safe_caption: String,
}

/// Selects the canonical [`StoryWorldStage`] for a volume and act specification.
#[must_use]
pub fn select_stage_for_act(
    volume: &CampaignVolumeSpec,
    act: &StagePlayActSpec,
) -> StoryWorldStage {
    if volume.volume_id == "book-01" && act.act_number == 1 {
        return StoryWorldStage::HertaSpaceStation;
    }
    if volume.volume_id.contains("underworld")
        || (volume.volume_id == "book-01" && matches!(act.act_number, 3 | 4))
    {
        return StoryWorldStage::BelobogUnderworld;
    }
    if volume.volume_id == "n2-6-swarm-disaster" || volume.volume_id == "n2-7-gold-and-gears" {
        return StoryWorldStage::HertaSpaceStation;
    }
    match act.world_album {
        WorldAlbum::Hss => StoryWorldStage::HertaSpaceStation,
        WorldAlbum::Jvi => StoryWorldStage::BelobogSurface,
        WorldAlbum::Xlu => StoryWorldStage::XianzhouLuofu,
        WorldAlbum::Pnc => StoryWorldStage::Penacony,
        WorldAlbum::Amp => StoryWorldStage::Amphoreus,
    }
}

/// Builds a complete deterministic [`StageAtmosphereBundle`] for a single act.
#[must_use]
pub fn resolve_stage_atmosphere_bundle(
    volume: &CampaignVolumeSpec,
    act: &StagePlayActSpec,
    distribution: DistributionProfile,
    reduced_motion: bool,
    requested_narrator_voice_id: &str,
    is_non_commercial_clone: bool,
) -> StageAtmosphereBundle {
    let stage = select_stage_for_act(volume, act);
    let weather = weather_for_stage(stage, act.is_boss_act);
    let acoustics = acoustics_for_stage(stage);
    let thunder_cue = if weather.lightning_rate_mhz > 0 {
        let distance_m = if act.is_boss_act { 480 } else { 1_200 };
        Some(compute_stage_thunder_cue(distance_m, 8_500, reduced_motion))
    } else {
        None
    };
    let narrator_voice_id = resolve_stage_narrator_voice_id(
        distribution,
        requested_narrator_voice_id,
        is_non_commercial_clone,
    )
    .to_owned();
    let raw_caption = format!("{} - {}", stage.slug(), act.title);
    let safe_caption = sanitize_stage_caption_for_book(volume.book_ordinal, &raw_caption);

    StageAtmosphereBundle {
        volume_id: volume.volume_id.clone(),
        act_id: act.act_id.clone(),
        book_ordinal: volume.book_ordinal,
        stage,
        weather,
        acoustics,
        thunder_cue,
        narrator_voice_id,
        safe_caption,
    }
}

/// Resolves stage atmosphere bundles across all 51 acts in a [`CampaignCatalog`].
#[must_use]
pub fn resolve_all_stage_atmospheres(
    catalog: &CampaignCatalog,
    distribution: DistributionProfile,
    reduced_motion: bool,
) -> Vec<StageAtmosphereBundle> {
    let mut out = Vec::with_capacity(catalog.total_act_count);
    for vol in &catalog.volumes {
        for act in &vol.acts {
            out.push(resolve_stage_atmosphere_bundle(
                vol,
                act,
                distribution,
                reduced_motion,
                CANONICAL_NARRATOR_FALLBACK_ID,
                true,
            ));
        }
    }
    out
}

/// Checks thunder delay monotonicity and reduced-motion caps across arbitrary inputs.
#[must_use]
pub const fn check_stage_thunder_bounds(
    dist_a: u32,
    dist_b: u32,
    strength_bps: u16,
    reduced_motion: bool,
) -> bool {
    let (near, far) = if dist_a <= dist_b {
        (dist_a, dist_b)
    } else {
        (dist_b, dist_a)
    };
    let cue_near = compute_stage_thunder_cue(near, strength_bps, reduced_motion);
    let cue_far = compute_stage_thunder_cue(far, strength_bps, reduced_motion);
    let delay_ok =
        cue_near.delay_ms <= cue_far.delay_ms && cue_far.distance_m <= MAX_THUNDER_DISTANCE_M;
    let rm_ok = if reduced_motion {
        cue_near.flash_peak_bps <= STAGE_REDUCED_MOTION_MAX_FLASH_BPS
            && cue_near.min_cooldown_ms >= STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS
    } else {
        cue_near.flash_peak_bps <= STAGE_BPS_SCALE
    };
    delay_ok && rm_ok
}

/// Checks that all canonical stage acoustics stay bounded and Books 1-4B block leaks.
#[must_use]
pub fn check_stage_firewall_and_acoustics(book_ordinal: u8) -> bool {
    let restricted = concat!("ni", "hilux");
    let blocked_ok = if book_ordinal <= 4 {
        !text_passes_stage_spoiler_firewall(u32::from(book_ordinal), restricted)
    } else {
        text_passes_stage_spoiler_firewall(u32::from(book_ordinal), restricted)
    };
    let acoustics_ok = StoryWorldStage::ALL
        .iter()
        .all(|&s| acoustics_for_stage(s).is_valid());
    blocked_ok && acoustics_ok
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn proof_stage_thunder_delay_and_reduced_motion_bounded() {
        let d_a: u32 = u32::from(kani::any::<u16>());
        let d_b: u32 = u32::from(kani::any::<u16>());
        let strength: u16 = kani::any();
        let rm: bool = kani::any();
        assert!(check_stage_thunder_bounds(d_a, d_b, strength, rm));
    }

    #[kani::proof]
    fn proof_spoiler_firewall_blocks_books_1_to_4b() {
        let book_ordinal: u8 = kani::any();
        assert!(check_stage_firewall_and_acoustics(book_ordinal));
    }
}
