//! Weather-reactive Stage3D lighting and wetness cues, 5-Act Main Book / 1-Act Novella
//! audio-play timeline sync with `343 m/s` flash-to-crack thunder offset, and Book 1-4B
//! Spoiler Firewall caption guarding via `ef_core::spoiler_norm`.
//!
//! Pure integer math, zero floating point, zero network I/O, `wasm32`-clean.

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};

/// Locked act count for Main Book Stage3D audio-play cycles.
pub const MAIN_BOOK_ACT_COUNT: u8 = 5;

/// Locked act count for Novella Stage3D audio-play cycles.
pub const NOVELLA_ACT_COUNT: u8 = 1;

/// Maximum basis-point intensity or density (`100.00%`).
pub const STAGE_MAX_BPS: u16 = 10_000;

/// Strict flash intensity ceiling when `reduced_motion` is enabled.
pub const REDUCED_MOTION_MAX_FLASH_BPS: u16 = 0;

/// Speed of sound in dry air at ~20 C (meters per second).
pub const STAGE_THUNDER_SPEED_M_PER_S: u32 = 343;

/// Maximum modeled thunder distance in meters (`20 km`).
pub const STAGE_MAX_THUNDER_DISTANCE_M: u32 = 20_000;

/// Canonical Stage3D redaction placeholder matching `ef_core::spoiler_norm`.
pub const STAGE_SPOILER_MARKER: &str = SPOILER_SCRUB_MARKER;

/// Locked audio-play granularity classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageWorkKind {
    MainBook,
    Novella,
}

/// Returns the locked act count (`5` for Main Books, `1` for Novellas).
#[must_use]
pub const fn required_act_count(kind: StageWorkKind) -> u8 {
    match kind {
        StageWorkKind::MainBook => MAIN_BOOK_ACT_COUNT,
        StageWorkKind::Novella => NOVELLA_ACT_COUNT,
    }
}

/// Returns `true` when `act_number` lies within `1..=required_act_count(kind)`.
#[must_use]
pub const fn is_valid_act_number(kind: StageWorkKind, act_number: u8) -> bool {
    act_number >= 1 && act_number <= required_act_count(kind)
}

/// Weather state driving Stage3D lighting, wetness specular sheen, and fog cues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageWeatherMode {
    Clear,
    Drizzle,
    SeaFog,
    Storm,
    ThunderSquall,
}

impl StageWeatherMode {
    /// All canonical Stage3D weather modes in order.
    pub const ALL: [Self; 5] = [
        Self::Clear,
        Self::Drizzle,
        Self::SeaFog,
        Self::Storm,
        Self::ThunderSquall,
    ];

    /// Stable snake-case label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Drizzle => "drizzle",
            Self::SeaFog => "sea_fog",
            Self::Storm => "storm",
            Self::ThunderSquall => "thunder_squall",
        }
    }
}

/// Pure-integer 8-bit sRGB tint for Stage3D lightning flashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageRgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl StageRgb8 {
    /// Constructs an 8-bit sRGB tint.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Clamps lightning flash intensity to `0..=10_000` BPS, forcing `0` under `reduced_motion`.
#[must_use]
pub const fn clamp_stage_flash_bps(raw_bps: u16, reduced_motion: bool) -> u16 {
    if reduced_motion {
        REDUCED_MOTION_MAX_FLASH_BPS
    } else if raw_bps > STAGE_MAX_BPS {
        STAGE_MAX_BPS
    } else {
        raw_bps
    }
}

/// Computes deterministic flash-to-crack thunder delay in milliseconds (`343 m/s`).
#[must_use]
pub const fn stage_thunder_delay_ms(distance_m: u32) -> u32 {
    let clamped = if distance_m > STAGE_MAX_THUNDER_DISTANCE_M {
        STAGE_MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    ((clamped as u64) * 1_000 / (STAGE_THUNDER_SPEED_M_PER_S as u64)) as u32
}

/// Weather-reactive Stage3D lighting and surface-wetness descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageWeatherLightingCue {
    pub mode: StageWeatherMode,
    pub rain_intensity_bps: u16,
    pub fog_density_bps: u16,
    pub wetness_specular_bps: u16,
    pub lightning_tint: StageRgb8,
    pub lightning_flash_bps: u16,
    pub reduced_motion_applied: bool,
}

/// Builds a pure-integer Stage3D weather lighting cue honoring `reduced_motion`.
#[must_use]
pub const fn build_stage_weather_lighting(
    mode: StageWeatherMode,
    reduced_motion: bool,
) -> StageWeatherLightingCue {
    let (rain, fog, wet, tint, raw_flash) = match mode {
        StageWeatherMode::Clear => (0, 250, 400, StageRgb8::new(255, 250, 240), 0),
        StageWeatherMode::Drizzle => (3_200, 2_400, 5_100, StageRgb8::new(204, 218, 236), 400),
        StageWeatherMode::SeaFog => (1_400, 8_900, 4_200, StageRgb8::new(190, 206, 218), 0),
        StageWeatherMode::Storm => (7_800, 5_200, 8_600, StageRgb8::new(182, 210, 255), 5_800),
        StageWeatherMode::ThunderSquall => {
            (9_400, 4_600, 9_500, StageRgb8::new(224, 240, 255), 9_200)
        }
    };
    StageWeatherLightingCue {
        mode,
        rain_intensity_bps: rain,
        fog_density_bps: fog,
        wetness_specular_bps: wet,
        lightning_tint: tint,
        lightning_flash_bps: clamp_stage_flash_bps(raw_flash, reduced_motion),
        reduced_motion_applied: reduced_motion,
    }
}

/// Checks whether a Stage3D caption triggers the Book 1-4B Spoiler Firewall (`< 5`).
#[must_use]
pub fn stage_caption_has_spoiler(caption: &str, book_index: u8) -> bool {
    contains_gated_spoiler(caption, book_index)
}

/// Scrubs gated spoilers via `ef_core::spoiler_norm` and normalizes output to pure ASCII.
#[must_use]
pub fn scrub_stage_caption_ascii(caption: &str, book_index: u8) -> (String, bool) {
    let (scrubbed, did_redact) = scrub_gated_spoiler(caption, book_index);
    let ascii: String = scrubbed
        .chars()
        .map(|ch| {
            if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u8)) {
                ch
            } else {
                ' '
            }
        })
        .collect();
    (ascii, did_redact)
}

/// Synchronized Stage3D act cue coupling weather lighting, thunder crack offset,
/// and Spoiler Firewall-checked pure-ASCII caption text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageActSyncCue {
    pub work_kind: StageWorkKind,
    pub act_number: u8,
    pub book_index: u8,
    pub act_start_ms: u64,
    pub flash_offset_ms: u64,
    pub thunder_crack_ms: u64,
    pub lighting: StageWeatherLightingCue,
    pub caption: String,
    pub caption_redacted: bool,
}

/// Schedules a validated act-sync cue (`None` when `act_number` violates 5-Act / 1-Act lock).
#[must_use]
#[expect(clippy::too_many_arguments)]
pub fn schedule_stage_act_sync(
    work_kind: StageWorkKind,
    act_number: u8,
    book_index: u8,
    act_start_ms: u64,
    flash_offset_ms: u64,
    thunder_distance_m: u32,
    weather_mode: StageWeatherMode,
    reduced_motion: bool,
    raw_caption: &str,
) -> Option<StageActSyncCue> {
    if !is_valid_act_number(work_kind, act_number) {
        return None;
    }
    let lighting = build_stage_weather_lighting(weather_mode, reduced_motion);
    let thunder_delay = match weather_mode {
        StageWeatherMode::Storm | StageWeatherMode::ThunderSquall => {
            u64::from(stage_thunder_delay_ms(thunder_distance_m))
        }
        _ => 0,
    };
    let thunder_crack_ms = act_start_ms
        .saturating_add(flash_offset_ms)
        .saturating_add(thunder_delay);
    let (caption, caption_redacted) = scrub_stage_caption_ascii(raw_caption, book_index);

    Some(StageActSyncCue {
        work_kind,
        act_number,
        book_index,
        act_start_ms,
        flash_offset_ms,
        thunder_crack_ms,
        lighting,
        caption,
        caption_redacted,
    })
}

/// Deterministic Stage3D weather/act-sync bundle sealed with `ef_core::digest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageWeatherActSyncBundle {
    pub spoiler_book_5a_index: u8,
    pub cues: Vec<StageActSyncCue>,
    pub digest_u64: u64,
    pub digest_hex: String,
}

/// Computes a deterministic FNV-1a 64-bit digest over a slice of Stage3D act sync cues.
#[must_use]
pub fn build_stage_weather_act_bundle(cues: Vec<StageActSyncCue>) -> StageWeatherActSyncBundle {
    let mut h = FNV1A_OFFSET_BASIS_64;
    h = fnv1a_64_update(h, &[SPOILER_BOOK_5A_INDEX]);
    h = fnv1a_64_update(h, &(cues.len() as u64).to_le_bytes());
    for cue in &cues {
        h = fnv1a_64_update(
            h,
            &[u8::from(matches!(cue.work_kind, StageWorkKind::Novella))],
        );
        h = fnv1a_64_update(h, &[cue.act_number, cue.book_index]);
        h = fnv1a_64_update(h, &cue.act_start_ms.to_le_bytes());
        h = fnv1a_64_update(h, &cue.flash_offset_ms.to_le_bytes());
        h = fnv1a_64_update(h, &cue.thunder_crack_ms.to_le_bytes());
        h = fnv1a_64_update(h, cue.lighting.mode.as_str().as_bytes());
        h = fnv1a_64_update(h, &cue.lighting.lightning_flash_bps.to_le_bytes());
        h = fnv1a_64_update(h, &[u8::from(cue.lighting.reduced_motion_applied)]);
        h = fnv1a_64_update(h, &[u8::from(cue.caption_redacted)]);
        h = fnv1a_64_update(h, &(cue.caption.len() as u64).to_le_bytes());
        h = fnv1a_64_update(h, cue.caption.as_bytes());
    }
    let digest_hex = format!("{h:016x}");

    StageWeatherActSyncBundle {
        spoiler_book_5a_index: SPOILER_BOOK_5A_INDEX,
        cues,
        digest_u64: h,
        digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that Main Books strictly have 5 acts and Novellas strictly
    /// have 1 act, and `is_valid_act_number` enforces exact `1..=required_act_count` bounds.
    #[kani::proof]
    fn verify_main_book_5_acts_novella_1_act() {
        assert!(required_act_count(StageWorkKind::MainBook) == 5);
        assert!(required_act_count(StageWorkKind::Novella) == 1);

        let is_novella: bool = kani::any();
        let act_number: u8 = kani::any();
        let kind = if is_novella {
            StageWorkKind::Novella
        } else {
            StageWorkKind::MainBook
        };
        let valid = is_valid_act_number(kind, act_number);
        let expected = act_number >= 1 && act_number <= required_act_count(kind);
        assert!(valid == expected);
    }

    /// Proves unconditionally that lightning flash intensity is bounded in `0..=10_000` BPS
    /// and strictly forced to `0` whenever `reduced_motion` is enabled.
    #[kani::proof]
    fn verify_reduced_motion_flash_intensity_bounded() {
        let raw_bps: u16 = kani::any();
        let reduced_motion: bool = kani::any();
        let flash = clamp_stage_flash_bps(raw_bps, reduced_motion);
        assert!(flash <= STAGE_MAX_BPS);
        if reduced_motion {
            assert!(flash == REDUCED_MOTION_MAX_FLASH_BPS);
        }
    }
}
