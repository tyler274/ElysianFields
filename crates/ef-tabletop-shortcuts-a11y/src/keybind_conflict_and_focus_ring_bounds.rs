//! Pure-integer guards for unique keybind collision detection, screen-reader
//! ARIA live-region throttle bounds, and high-contrast colorblind mana-symbol
//! palette parity across all five `ColorblindMode` presets.
//!
//! Pure-Rust, zero-Bevy default features, pure integer, `wasm32`-clean,
//! zero floats, zero unordered maps/time/PRNG, pure ASCII, zero new local
//! hash helpers. Reuses `crate::{BindingMap, ColorblindMode, ColorblindPalette,
//! MOD_ALL_MASK, ManaColor, WCAG_AA_MIN_X100, WCAG_AAA_MIN_X100, WcagLevel,
//! fnv1a_64, meets_wcag_aa, meets_wcag_aaa}`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    BindingMap, ColorblindMode, ColorblindPalette, MOD_ALL_MASK, ManaColor, WCAG_AA_MIN_X100,
    WCAG_AAA_MIN_X100, WcagLevel, fnv1a_64, meets_wcag_aa, meets_wcag_aaa,
};

/// Minimum allowed polite ARIA live-region throttle cooldown in milliseconds.
pub const MIN_ARIA_COOLDOWN_MS: u64 = 100;
/// Default polite ARIA live-region throttle cooldown in milliseconds.
pub const DEFAULT_ARIA_COOLDOWN_MS: u64 = 750;
/// Maximum allowed polite ARIA live-region throttle cooldown in milliseconds.
pub const MAX_ARIA_COOLDOWN_MS: u64 = 10_000;
/// Expected canonical mana color count per colorblind palette preset.
pub const EXPECTED_MANA_SWATCH_COUNT: usize = 5;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const KEYBIND_A11Y_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by keybind collision or palette parity verification.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum KeybindA11yBoundsError {
    #[error("keybind map contains {count} duplicate chord conflict(s)")]
    BindingConflictsDetected { count: usize },
    #[error("palette {mode:?} failed validation: {reason}")]
    PaletteParityFailure {
        mode: ColorblindMode,
        reason: String,
    },
    #[error("palette {mode:?} swatch {mana:?} contrast {ratio_x100} below gate {required_x100}")]
    InsufficientContrast {
        mode: ColorblindMode,
        mana: ManaColor,
        ratio_x100: u32,
        required_x100: u32,
    },
}

/// Packs `(key_code, modifiers)` into a canonical 16-bit chord identifier.
#[must_use]
pub const fn pack_chord_pure(key_code: u8, raw_modifiers: u8) -> u16 {
    let mods = (raw_modifiers & MOD_ALL_MASK) as u16;
    (mods << 8) | (key_code as u16)
}

/// Returns `true` iff two distinct actions collide on the exact same chord.
#[must_use]
pub const fn is_keybind_conflict_pure(
    chord_a: u16,
    action_a: u16,
    chord_b: u16,
    action_b: u16,
) -> bool {
    chord_a == chord_b && action_a != action_b
}

/// Checks a full `BindingMap` for zero duplicate chord collisions.
pub fn verify_binding_map_unique(map: &BindingMap) -> Result<usize, KeybindA11yBoundsError> {
    let conflicts = map.detect_conflicts();
    if !conflicts.is_empty() {
        return Err(KeybindA11yBoundsError::BindingConflictsDetected {
            count: conflicts.len(),
        });
    }
    Ok(map.len())
}

/// Clamps polite ARIA live-region throttle cooldown into `100..=10_000` ms.
#[must_use]
pub const fn clamp_aria_cooldown_ms_pure(raw_ms: u64) -> u64 {
    if raw_ms < MIN_ARIA_COOLDOWN_MS {
        MIN_ARIA_COOLDOWN_MS
    } else if raw_ms > MAX_ARIA_COOLDOWN_MS {
        MAX_ARIA_COOLDOWN_MS
    } else {
        raw_ms
    }
}

/// Evaluates whether a screen-reader ARIA live-region announcement may emit.
///
/// Polite announcements respect the clamped cooldown window; assertive alerts
/// bypass the polite cooldown so critical priority/timer notices are never lost.
#[must_use]
pub const fn aria_emit_allowed_pure(
    now_ms: u64,
    last_emit_ms: u64,
    raw_cooldown_ms: u64,
    is_assertive: bool,
    has_emitted: bool,
) -> bool {
    if is_assertive || !has_emitted {
        return true;
    }
    let cooldown = clamp_aria_cooldown_ms_pure(raw_cooldown_ms);
    now_ms.saturating_sub(last_emit_ms) >= cooldown
}

/// Pure queue-capacity admission check (`max_cap > 0 && current_len < max_cap`).
#[must_use]
pub const fn queue_slot_within_cap_pure(current_len: usize, max_cap: usize) -> bool {
    max_cap > 0 && current_len < max_cap
}

/// Bounded ARIA live-region throttle state tracking emit/suppressed counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AriaLiveThrottle {
    pub cooldown_ms: u64,
    pub last_polite_emit_ms: u64,
    pub has_emitted_polite: bool,
    pub emitted_count: u64,
    pub throttled_count: u64,
}

impl AriaLiveThrottle {
    /// Constructs a new throttle with cooldown clamped into `100..=10_000` ms.
    #[must_use]
    pub const fn new(raw_cooldown_ms: u64) -> Self {
        Self {
            cooldown_ms: clamp_aria_cooldown_ms_pure(raw_cooldown_ms),
            last_polite_emit_ms: 0,
            has_emitted_polite: false,
            emitted_count: 0,
            throttled_count: 0,
        }
    }

    /// Evaluates one candidate announcement and updates deterministic counters.
    pub const fn try_emit(&mut self, now_ms: u64, is_assertive: bool) -> bool {
        let allowed = aria_emit_allowed_pure(
            now_ms,
            self.last_polite_emit_ms,
            self.cooldown_ms,
            is_assertive,
            self.has_emitted_polite,
        );
        if allowed {
            self.emitted_count = self.emitted_count.saturating_add(1);
            if !is_assertive {
                self.last_polite_emit_ms = now_ms;
                self.has_emitted_polite = true;
            }
        } else {
            self.throttled_count = self.throttled_count.saturating_add(1);
        }
        allowed
    }
}

/// Parity audit summary for one `ColorblindMode` mana palette preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorblindParityReport {
    pub mode: ColorblindMode,
    pub swatch_count: usize,
    pub distinct_glyph_count: usize,
    pub min_contrast_x100: u32,
    pub all_meet_wcag_aa: bool,
    pub all_meet_wcag_aaa: bool,
    pub palette_digest: u64,
}

/// Verifies one colorblind mana palette preset has 5 distinct colors, 5 distinct
/// shape glyphs, and satisfies WCAG AA (or AAA for `HighContrast`).
pub fn audit_colorblind_palette_parity(
    mode: ColorblindMode,
) -> Result<ColorblindParityReport, KeybindA11yBoundsError> {
    let palette = ColorblindPalette::preset(mode);
    palette
        .validate()
        .map_err(|err| KeybindA11yBoundsError::PaletteParityFailure {
            mode,
            reason: err.to_string(),
        })?;

    let mut glyphs = BTreeSet::new();
    let mut colors = BTreeSet::new();
    for swatch in &palette.swatches {
        let _ = glyphs.insert(swatch.glyph_tag.as_str());
        let _ = colors.insert(swatch.mana);
    }
    if colors.len() != EXPECTED_MANA_SWATCH_COUNT || glyphs.len() != EXPECTED_MANA_SWATCH_COUNT {
        return Err(KeybindA11yBoundsError::PaletteParityFailure {
            mode,
            reason: "palette must provide 5 unique mana colors and 5 unique glyph tags".to_owned(),
        });
    }

    let bg = crate::Rgb::from_hex(&palette.background_hex).map_err(|err| {
        KeybindA11yBoundsError::PaletteParityFailure {
            mode,
            reason: err.to_string(),
        }
    })?;
    let report =
        palette
            .contrast_report()
            .map_err(|err| KeybindA11yBoundsError::PaletteParityFailure {
                mode,
                reason: err.to_string(),
            })?;

    let mut min_contrast_x100 = u32::MAX;
    let mut min_mana = ManaColor::White;
    let mut all_aa = true;
    let mut all_aaa = true;
    for (mana, ratio_x100, level) in report {
        if ratio_x100 < min_contrast_x100 {
            min_contrast_x100 = ratio_x100;
            min_mana = mana;
        }
        let fg_hex = palette
            .swatches
            .iter()
            .find(|s| s.mana == mana)
            .map(|s| s.hex.as_str())
            .unwrap_or("#000000");
        let fg = crate::Rgb::from_hex(fg_hex).unwrap_or(crate::Rgb::new(0, 0, 0));
        all_aa &= meets_wcag_aa(fg, bg) && level >= WcagLevel::AA;
        all_aaa &= meets_wcag_aaa(fg, bg) && level >= WcagLevel::AAA;
    }

    let required = if mode == ColorblindMode::HighContrast {
        WCAG_AAA_MIN_X100
    } else {
        WCAG_AA_MIN_X100
    };
    if min_contrast_x100 < required {
        return Err(KeybindA11yBoundsError::InsufficientContrast {
            mode,
            mana: min_mana,
            ratio_x100: min_contrast_x100,
            required_x100: required,
        });
    }

    let digest_input = format!("{:?}|{}|{min_contrast_x100}", palette.mode, glyphs.len());
    Ok(ColorblindParityReport {
        mode,
        swatch_count: colors.len(),
        distinct_glyph_count: glyphs.len(),
        min_contrast_x100,
        all_meet_wcag_aa: all_aa,
        all_meet_wcag_aaa: all_aaa,
        palette_digest: fnv1a_64(digest_input.as_bytes()),
    })
}

/// Verifies parity across all five canonical `ColorblindMode` presets.
pub fn audit_all_colorblind_palettes() -> Result<Vec<ColorblindParityReport>, KeybindA11yBoundsError>
{
    let modes = [
        ColorblindMode::Default,
        ColorblindMode::Deuteranopia,
        ColorblindMode::Protanopia,
        ColorblindMode::Tritanopia,
        ColorblindMode::HighContrast,
    ];
    let mut reports = Vec::with_capacity(modes.len());
    for mode in modes {
        reports.push(audit_colorblind_palette_parity(mode)?);
    }
    Ok(reports)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves canonical chord packing masks unknown modifier bits and detects
    /// collisions strictly between distinct actions sharing the same chord,
    /// with zero assumption escapes.
    #[kani::proof]
    fn verify_keybind_chord_uniqueness_and_conflict_guard() {
        let key_a: u8 = kani::any();
        let mod_a: u8 = kani::any();
        let key_b: u8 = kani::any();
        let mod_b: u8 = kani::any();
        let action_a: u16 = kani::any();
        let action_b: u16 = kani::any();

        let packed_a = pack_chord_pure(key_a, mod_a);
        let packed_b = pack_chord_pure(key_b, mod_b);
        assert!((packed_a >> 8) <= u16::from(MOD_ALL_MASK));
        assert!((packed_a & 0x00FF) == u16::from(key_a));
        assert!(!is_keybind_conflict_pure(
            packed_a, action_a, packed_a, action_a
        ));
        assert!(
            is_keybind_conflict_pure(packed_a, action_a, packed_b, action_b)
                == (packed_a == packed_b && action_a != action_b)
        );
    }

    /// Proves ARIA throttle cooldown bounds (`100..=10_000` ms), assertive
    /// alert bypass, polite cooldown enforcement, and queue capacity bounds
    /// across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_aria_throttle_cooldown_and_wcag_bounds() {
        let now_ms: u64 = kani::any();
        let last_emit_ms: u64 = kani::any();
        let raw_cooldown: u64 = kani::any();
        let is_assertive: bool = kani::any();
        let has_emitted: bool = kani::any();

        let cooldown = clamp_aria_cooldown_ms_pure(raw_cooldown);
        assert!(cooldown >= MIN_ARIA_COOLDOWN_MS && cooldown <= MAX_ARIA_COOLDOWN_MS);

        let allowed = aria_emit_allowed_pure(
            now_ms,
            last_emit_ms,
            raw_cooldown,
            is_assertive,
            has_emitted,
        );
        if is_assertive || !has_emitted {
            assert!(allowed);
        } else {
            assert!(allowed == (now_ms.saturating_sub(last_emit_ms) >= cooldown));
        }

        let current_len: usize = kani::any();
        let max_cap: usize = kani::any();
        assert!(
            queue_slot_within_cap_pure(current_len, max_cap)
                == (max_cap > 0 && current_len < max_cap)
        );
    }
}
