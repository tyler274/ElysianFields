//! Pure-integer Arena board preset VRAM tier compatibility, entity/prop caps,
//! kinetic theme palette ID verification, and reduced-motion accessibility
//! override guards.
//!
//! Pure-Rust, zero-Bevy default features, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII.
//! Reuses `crate::commander_weather_and_escrow::MAX_BPS` and
//! `crate::digest::fnv1a_64`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander_weather_and_escrow::MAX_BPS;
use crate::digest::fnv1a_64;

/// Default kinetic slash-wipe transition duration when reduced motion is off.
pub const DEFAULT_SLASH_WIPE_MS: u16 = 180;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const PRESET_BUDGET_THEME_KANI_HARNESS_COUNT: usize = 2;

/// Target runtime VRAM and geometry tier for board presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeVramTier {
    Mobile,
    WasmWeb,
    Desktop,
}

impl RuntimeVramTier {
    /// Hard VRAM budget ceiling in MiB.
    #[must_use]
    pub const fn max_vram_mib(self) -> u32 {
        match self {
            Self::Mobile => 512,
            Self::WasmWeb => 768,
            Self::Desktop => 4_096,
        }
    }

    /// Hard total tabletop entity cap.
    #[must_use]
    pub const fn max_entities(self) -> u32 {
        match self {
            Self::Mobile => 256,
            Self::WasmWeb => 512,
            Self::Desktop => 4_096,
        }
    }

    /// Hard decorative tabletop prop cap.
    #[must_use]
    pub const fn max_props(self) -> u32 {
        match self {
            Self::Mobile => 64,
            Self::WasmWeb => 128,
            Self::Desktop => 512,
        }
    }

    /// Maps an arbitrary `u8` modulo 3 into a `RuntimeVramTier`.
    #[must_use]
    pub const fn from_ordinal(ord: u8) -> Self {
        match ord % 3 {
            0 => Self::Mobile,
            1 => Self::WasmWeb,
            _ => Self::Desktop,
        }
    }
}

/// Verified kinetic UI theme palette identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[serde(rename_all = "snake_case")]
pub enum KineticThemePaletteId {
    /// High-contrast crimson/obsidian comic slash palette.
    Persona5Crimson = 1,
    /// Parchment/gilt filigree chronicle palette.
    MetaphorFiligree = 2,
    /// High-contrast asphalt/neon sticker-burst palette.
    ZzzStickerBurst = 3,
}

impl KineticThemePaletteId {
    /// Parses a raw palette ID (`1..=3`), failing closed on unknown IDs.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::Persona5Crimson),
            2 => Some(Self::MetaphorFiligree),
            3 => Some(Self::ZzzStickerBurst),
            _ => None,
        }
    }

    /// Returns the numeric palette ID (`1..=3`).
    #[must_use]
    pub const fn palette_code(self) -> u8 {
        self as u8
    }

    /// Returns the canonical ASCII theme slug.
    #[must_use]
    pub const fn canonical_slug(self) -> &'static str {
        match self {
            Self::Persona5Crimson => "kinetic_crimson_slash",
            Self::MetaphorFiligree => "kinetic_gilt_filigree",
            Self::ZzzStickerBurst => "kinetic_sticker_burst",
        }
    }

    /// Returns the primary hex accent color for the palette.
    #[must_use]
    pub const fn accent_rgb_hex(self) -> &'static str {
        match self {
            Self::Persona5Crimson => "#E0243C",
            Self::MetaphorFiligree => "#D4AF37",
            Self::ZzzStickerBurst => "#F5E427",
        }
    }
}

/// Errors emitted when validating board preset budgets or palette IDs.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PresetBudgetError {
    #[error("entity count {got} exceeds {tier:?} cap {max}")]
    EntityCapExceeded {
        tier: RuntimeVramTier,
        got: u32,
        max: u32,
    },
    #[error("prop count {got} exceeds {tier:?} cap {max}")]
    PropCapExceeded {
        tier: RuntimeVramTier,
        got: u32,
        max: u32,
    },
    #[error("VRAM estimate {got_mib} MiB exceeds {tier:?} budget {max_mib} MiB")]
    VramBudgetExceeded {
        tier: RuntimeVramTier,
        got_mib: u32,
        max_mib: u32,
    },
    #[error("unknown kinetic theme palette id {raw_id}")]
    UnknownPaletteId { raw_id: u8 },
}

/// Pure-integer compatibility predicate for one runtime tier.
#[must_use]
pub const fn is_tier_compatible_pure(
    tier: RuntimeVramTier,
    entities: u32,
    props: u32,
    vram_mib: u32,
) -> bool {
    entities <= tier.max_entities() && props <= tier.max_props() && vram_mib <= tier.max_vram_mib()
}

/// Clamps basis points into `0..=MAX_BPS` (`0..=10_000`).
#[must_use]
pub const fn clamp_motion_bps(raw: u16) -> u16 {
    if raw > MAX_BPS { MAX_BPS } else { raw }
}

/// Motion parameters resolved under accessibility reduced-motion override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionAccessibilityPolicy {
    pub reduced_motion: bool,
    pub parallax_bps: u16,
    pub shake_bps: u16,
    pub flash_opacity_bps: u16,
    pub slash_wipe_duration_ms: u16,
}

/// Applies reduced-motion override: unconditionally zeroes parallax, shake,
/// flash opacity, and slash wipe duration when `reduced_motion == true`.
#[must_use]
pub const fn apply_reduced_motion_pure(
    reduced_motion: bool,
    requested_parallax_bps: u16,
    requested_shake_bps: u16,
    requested_flash_bps: u16,
) -> MotionAccessibilityPolicy {
    if reduced_motion {
        MotionAccessibilityPolicy {
            reduced_motion: true,
            parallax_bps: 0,
            shake_bps: 0,
            flash_opacity_bps: 0,
            slash_wipe_duration_ms: 0,
        }
    } else {
        MotionAccessibilityPolicy {
            reduced_motion: false,
            parallax_bps: clamp_motion_bps(requested_parallax_bps),
            shake_bps: clamp_motion_bps(requested_shake_bps),
            flash_opacity_bps: clamp_motion_bps(requested_flash_bps),
            slash_wipe_duration_ms: DEFAULT_SLASH_WIPE_MS,
        }
    }
}

/// Board preset resource budget and kinetic accessibility configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardPresetBudgetSpec {
    pub preset_id: u32,
    pub target_tier: RuntimeVramTier,
    pub entity_count: u32,
    pub prop_count: u32,
    pub estimated_vram_mib: u32,
    pub palette_id: KineticThemePaletteId,
    pub reduced_motion: bool,
}

impl BoardPresetBudgetSpec {
    /// Strictly validates geometry and VRAM caps for `self.target_tier`.
    pub const fn validate(&self) -> Result<(), PresetBudgetError> {
        let max_e = self.target_tier.max_entities();
        if self.entity_count > max_e {
            return Err(PresetBudgetError::EntityCapExceeded {
                tier: self.target_tier,
                got: self.entity_count,
                max: max_e,
            });
        }
        let max_p = self.target_tier.max_props();
        if self.prop_count > max_p {
            return Err(PresetBudgetError::PropCapExceeded {
                tier: self.target_tier,
                got: self.prop_count,
                max: max_p,
            });
        }
        let max_v = self.target_tier.max_vram_mib();
        if self.estimated_vram_mib > max_v {
            return Err(PresetBudgetError::VramBudgetExceeded {
                tier: self.target_tier,
                got_mib: self.estimated_vram_mib,
                max_mib: max_v,
            });
        }
        Ok(())
    }

    /// Clamps entity, prop, and VRAM values into `self.target_tier` bounds.
    #[must_use]
    pub const fn clamped(&self) -> Self {
        let max_e = self.target_tier.max_entities();
        let max_p = self.target_tier.max_props();
        let max_v = self.target_tier.max_vram_mib();
        Self {
            preset_id: self.preset_id,
            target_tier: self.target_tier,
            entity_count: if self.entity_count > max_e {
                max_e
            } else {
                self.entity_count
            },
            prop_count: if self.prop_count > max_p {
                max_p
            } else {
                self.prop_count
            },
            estimated_vram_mib: if self.estimated_vram_mib > max_v {
                max_v
            } else {
                self.estimated_vram_mib
            },
            palette_id: self.palette_id,
            reduced_motion: self.reduced_motion,
        }
    }

    /// Resolves the kinetic motion policy for this preset.
    #[must_use]
    pub const fn motion_policy(&self) -> MotionAccessibilityPolicy {
        apply_reduced_motion_pure(self.reduced_motion, 3_500, 2_000, 1_500)
    }

    /// Computes a deterministic 64-bit digest reusing `crate::digest::fnv1a_64`.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut buf = [0u8; 19];
        buf[0..4].copy_from_slice(&self.preset_id.to_le_bytes());
        buf[4] = self.target_tier as u8;
        buf[5..9].copy_from_slice(&self.entity_count.to_le_bytes());
        buf[9..13].copy_from_slice(&self.prop_count.to_le_bytes());
        buf[13..17].copy_from_slice(&self.estimated_vram_mib.to_le_bytes());
        buf[17] = self.palette_id.palette_code();
        buf[18] = u8::from(self.reduced_motion);
        fnv1a_64(&buf)
    }
}

/// Validates a raw palette code and fails closed on unknown IDs.
pub const fn parse_palette_id_strict(
    raw_id: u8,
) -> Result<KineticThemePaletteId, PresetBudgetError> {
    match KineticThemePaletteId::from_u8(raw_id) {
        Some(id) => Ok(id),
        None => Err(PresetBudgetError::UnknownPaletteId { raw_id }),
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves tier cap monotonicity (`Mobile <= WasmWeb <= Desktop`) and that
    /// clamped specs always pass tier compatibility with zero assumption escapes.
    #[kani::proof]
    fn verify_vram_tier_clamping_and_monotonic_caps() {
        assert!(RuntimeVramTier::Mobile.max_vram_mib() <= RuntimeVramTier::WasmWeb.max_vram_mib());
        assert!(RuntimeVramTier::WasmWeb.max_vram_mib() <= RuntimeVramTier::Desktop.max_vram_mib());
        assert!(RuntimeVramTier::Mobile.max_entities() <= RuntimeVramTier::WasmWeb.max_entities());
        assert!(RuntimeVramTier::WasmWeb.max_entities() <= RuntimeVramTier::Desktop.max_entities());
        assert!(RuntimeVramTier::Mobile.max_props() <= RuntimeVramTier::WasmWeb.max_props());
        assert!(RuntimeVramTier::WasmWeb.max_props() <= RuntimeVramTier::Desktop.max_props());

        let tier_ord: u8 = kani::any();
        let entities: u32 = kani::any();
        let props: u32 = kani::any();
        let vram_mib: u32 = kani::any();
        let tier = RuntimeVramTier::from_ordinal(tier_ord);
        let clamped = BoardPresetBudgetSpec {
            preset_id: 1,
            target_tier: tier,
            entity_count: entities,
            prop_count: props,
            estimated_vram_mib: vram_mib,
            palette_id: KineticThemePaletteId::Persona5Crimson,
            reduced_motion: false,
        }
        .clamped();
        assert!(is_tier_compatible_pure(
            tier,
            clamped.entity_count,
            clamped.prop_count,
            clamped.estimated_vram_mib
        ));
    }

    /// Proves strict palette ID validation (`1..=3`) and unconditional zeroing
    /// of motion parameters under `reduced_motion == true` with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_palette_id_and_reduced_motion_override() {
        let raw_palette: u8 = kani::any();
        let parsed = KineticThemePaletteId::from_u8(raw_palette);
        assert!(parsed.is_some() == (raw_palette >= 1 && raw_palette <= 3));

        let reduced_motion: bool = kani::any();
        let parallax: u16 = kani::any();
        let shake: u16 = kani::any();
        let flash: u16 = kani::any();
        let policy = apply_reduced_motion_pure(reduced_motion, parallax, shake, flash);

        assert!(policy.parallax_bps <= MAX_BPS);
        assert!(policy.shake_bps <= MAX_BPS);
        assert!(policy.flash_opacity_bps <= MAX_BPS);
        if reduced_motion {
            assert!(policy.parallax_bps == 0);
            assert!(policy.shake_bps == 0);
            assert!(policy.flash_opacity_bps == 0);
            assert!(policy.slash_wipe_duration_ms == 0);
        }
    }
}
