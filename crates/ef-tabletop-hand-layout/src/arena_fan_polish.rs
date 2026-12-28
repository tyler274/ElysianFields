//! Arena hand-fan quadratic Bezier arc solver (0..=15 cards across desktop/tablet/mobile),
//! playable-card legality halo taxonomy, smart auto-pass dimming with interrupt overrides,
//! symmetric hover-peek neighbor push, and deterministic layout digests.
//!
//! Pure-integer basis-point math (`0..=10_000`): zero floating-point operations (zero NaN/Inf),
//! `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::layout::{BASE_SCALE_BPS, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS, ViewportPoint};

/// Maximum card count handled by the polished Arena hand-fan arc solver.
pub const MAX_POLISH_FAN_CARDS: usize = 15;

/// Default resting scale for non-hovered cards (`1.00x`).
pub const REST_SCALE_BPS: u16 = BASE_SCALE_BPS;

/// Default dim opacity applied when smart auto-pass is active with no interrupt override.
pub const AUTOPASS_DIM_BPS: u16 = 4_500;

/// Soft dim opacity applied to unplayable cards when an interrupt highlights legal responses.
pub const INTERRUPT_UNPLAYABLE_DIM_BPS: u16 = 2_200;

/// Responsive target viewport class for hand-fan arc geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanViewportPreset {
    /// Wide desktop tabletop arc (`15%..85%` horizontal span).
    #[default]
    Desktop,
    /// Medium tablet arc (`12%..88%` horizontal span).
    Tablet,
    /// Compact mobile handset arc (`8%..92%` horizontal span, taller hover peek).
    Mobile,
}

impl FanViewportPreset {
    /// Pure-ASCII label for telemetry and HUD diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Desktop => "DESKTOP",
            Self::Tablet => "TABLET",
            Self::Mobile => "MOBILE",
        }
    }

    /// Returns the tuned pure-integer arc configuration for this viewport preset.
    #[must_use]
    pub const fn arc_config(self) -> FanArcConfig {
        match self {
            Self::Desktop => FanArcConfig {
                preset: self,
                left_x_bps: 1_500,
                right_x_bps: 8_500,
                base_y_bps: 9_150,
                apex_y_bps: 8_350,
                max_tilt_cdeg: 1_400,
                min_spacing_bps: 380,
                max_spacing_bps: 1_150,
                hover_lift_bps: 1_150,
                hover_scale_bps: 12_800,
                neighbor_push_bps: 520,
            },
            Self::Tablet => FanArcConfig {
                preset: self,
                left_x_bps: 1_200,
                right_x_bps: 8_800,
                base_y_bps: 9_250,
                apex_y_bps: 8_450,
                max_tilt_cdeg: 1_650,
                min_spacing_bps: 350,
                max_spacing_bps: 1_200,
                hover_lift_bps: 1_350,
                hover_scale_bps: 13_000,
                neighbor_push_bps: 600,
            },
            Self::Mobile => FanArcConfig {
                preset: self,
                left_x_bps: 800,
                right_x_bps: 9_200,
                base_y_bps: 9_400,
                apex_y_bps: 8_600,
                max_tilt_cdeg: 1_900,
                min_spacing_bps: 320,
                max_spacing_bps: 1_300,
                hover_lift_bps: 1_750,
                hover_scale_bps: 13_800,
                neighbor_push_bps: 720,
            },
        }
    }
}

/// Pure-integer quadratic Bezier arc and hover-peek geometry parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanArcConfig {
    /// Preset provenance.
    pub preset: FanViewportPreset,
    /// Leftmost anchor X coordinate in basis points (`0..=10_000`).
    pub left_x_bps: i32,
    /// Rightmost anchor X coordinate in basis points (`0..=10_000`).
    pub right_x_bps: i32,
    /// Outer edge baseline Y coordinate in basis points (`0..=10_000`, higher = lower on screen).
    pub base_y_bps: i32,
    /// Bezier control-point Y coordinate controlling upward curve apex.
    pub apex_y_bps: i32,
    /// Maximum card tilt in centidegrees at arc edges (`1_400` = 14.00 deg).
    pub max_tilt_cdeg: i32,
    /// Minimum horizontal center-to-center spacing floor in basis points.
    pub min_spacing_bps: u32,
    /// Maximum horizontal center-to-center spacing ceiling in basis points.
    pub max_spacing_bps: u32,
    /// Upward vertical lift applied to the hovered card in basis points.
    pub hover_lift_bps: i32,
    /// Scale applied to the hovered card in basis points (`12_800` = 1.28x).
    pub hover_scale_bps: u16,
    /// Base horizontal push applied symmetrically to immediate neighbors of a hovered card.
    pub neighbor_push_bps: i32,
}

impl Default for FanArcConfig {
    fn default() -> Self {
        FanViewportPreset::Desktop.arc_config()
    }
}

/// Playable-card legality halo taxonomy rendered around hand and command-zone cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayableHaloKind {
    /// Card cannot be played or cast in the current window.
    #[default]
    None,
    /// Card is a playable land drop (empty stack, main phase, land drop remaining).
    LandDrop,
    /// Card is castable at sorcery speed.
    Castable,
    /// Card is castable at instant speed / response window.
    InstantSpeed,
    /// Card is a castable Commander (from Command Zone or hand).
    CommanderCast,
}

impl PlayableHaloKind {
    /// Returns `true` when this card is currently legal to play or cast.
    #[must_use]
    pub const fn is_playable(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Stable RGBA hex tint for UI/shader halo rendering.
    #[must_use]
    pub const fn color_rgba_hex(self) -> &'static str {
        match self {
            Self::None => "#00000000",
            Self::LandDrop => "#38D399FF",
            Self::Castable => "#4DC9F6FF",
            Self::InstantSpeed => "#FFD166FF",
            Self::CommanderCast => "#C084FCFF",
        }
    }

    /// Visual highlight sorting priority (higher renders more prominently).
    #[must_use]
    pub const fn visual_priority(self) -> u8 {
        match self {
            Self::None => 0,
            Self::LandDrop => 1,
            Self::Castable => 2,
            Self::InstantSpeed => 3,
            Self::CommanderCast => 4,
        }
    }
}

/// Smart auto-pass dimming state governing hand card legibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPassDimmingMode {
    /// Normal active priority; zero forced dimming.
    #[default]
    Normal,
    /// Smart auto-pass is engaged (zero legal plays); hand dims cleanly.
    AutoPassActive,
    /// Interrupt override (new stack item / Hold Full Control / legal instant response);
    /// playable cards remain fully bright (`0` dim) while unplayable cards soften.
    InterruptOverride,
}

/// Input card descriptor fed into [`compute_arena_fan_layout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaFanCardInput {
    /// Stable card identifier.
    pub card_id: u64,
    /// Playable halo classification for the current rules window.
    pub halo: PlayableHaloKind,
}

/// Computed transform, halo, dimming, and stacking metadata for one card in the fan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaFanCardSlot {
    /// Zero-based index inside the hand fan.
    pub index: usize,
    /// Card identifier mirrored from input.
    pub card_id: u64,
    /// Clamped screen position in basis points (`0..=10_000`).
    pub position: ViewportPoint,
    /// Tilt angle in centidegrees (negative = CCW left edge, `0` = upright/hovered).
    pub tilt_cdeg: i32,
    /// Scale factor in basis points (`10_000` = 1.00x).
    pub scale_bps: u16,
    /// Draw-order z-index (hovered card always sits highest).
    pub z_index: u16,
    /// Playable halo taxonomy to render.
    pub halo: PlayableHaloKind,
    /// Auto-pass dimming overlay opacity in basis points (`0` = bright, `10_000` = opaque dim).
    pub dim_bps: u16,
    /// Whether this card is the currently hovered peek card.
    pub is_hovered: bool,
}

/// Complete deterministic output of [`compute_arena_fan_layout`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaFanLayout {
    /// Viewport preset used for geometry calculation.
    pub preset: FanViewportPreset,
    /// Active auto-pass dimming mode resolved for this frame.
    pub dimming_mode: AutoPassDimmingMode,
    /// Clamped horizontal spacing between adjacent resting card centers (bps).
    pub resting_spacing_bps: u32,
    /// Active hovered card index, if any.
    pub hovered_index: Option<usize>,
    /// Ordered card layout slots (`0..=15`).
    pub slots: Vec<ArenaFanCardSlot>,
    /// Deterministic lowercase 16-hex-char FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Evaluates a pure-integer quadratic Bezier curve coordinate at `t_bps` (`0..=10_000`),
/// clamped strictly to `VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS`.
#[must_use]
pub const fn eval_quad_bezier_clamped(p0: i32, p1: i32, p2: i32, t_bps: u32) -> i32 {
    let t = if t_bps > 10_000 {
        10_000i64
    } else {
        t_bps as i64
    };
    let inv = 10_000i64 - t;
    let num = inv * inv * (p0 as i64) + 2 * inv * t * (p1 as i64) + t * t * (p2 as i64);
    let val = num / 100_000_000i64;
    if val < VIEWPORT_MIN_BPS as i64 {
        VIEWPORT_MIN_BPS
    } else if val > VIEWPORT_MAX_BPS as i64 {
        VIEWPORT_MAX_BPS
    } else {
        val as i32
    }
}

/// Computes pure-integer center-to-center spacing clamped to `[min_spacing_bps, max_spacing_bps]`
/// and bounded above by `span_bps` so cards never overflow the viewport span.
#[must_use]
pub const fn compute_clamped_spacing_bps(
    card_count: usize,
    span_bps: u32,
    min_spacing_bps: u32,
    max_spacing_bps: u32,
) -> u32 {
    if card_count <= 1 || span_bps == 0 {
        return 0;
    }
    let gaps = (card_count - 1) as u32;
    let raw = span_bps / gaps;
    let eff_max = if max_spacing_bps < span_bps {
        max_spacing_bps
    } else {
        span_bps
    };
    let eff_min = if min_spacing_bps <= eff_max {
        min_spacing_bps
    } else {
        eff_max
    };
    if raw < eff_min {
        eff_min
    } else if raw > eff_max {
        eff_max
    } else {
        raw
    }
}

/// Resolves the effective auto-pass dimming mode from runtime flags.
#[must_use]
pub const fn resolve_dimming_mode(
    auto_pass_active: bool,
    interrupt_override: bool,
) -> AutoPassDimmingMode {
    if interrupt_override {
        AutoPassDimmingMode::InterruptOverride
    } else if auto_pass_active {
        AutoPassDimmingMode::AutoPassActive
    } else {
        AutoPassDimmingMode::Normal
    }
}

/// Resolves per-card dim opacity (`0..=10_000` bps) respecting auto-pass and interrupt overrides.
#[must_use]
pub const fn resolve_card_dim_bps(
    halo: PlayableHaloKind,
    auto_pass_active: bool,
    interrupt_override: bool,
) -> u16 {
    if interrupt_override {
        if halo.is_playable() {
            0
        } else {
            INTERRUPT_UNPLAYABLE_DIM_BPS
        }
    } else if auto_pass_active {
        AUTOPASS_DIM_BPS
    } else {
        0
    }
}

/// Computes the polished Arena quadratic Bezier hand-fan layout for `0..=15` cards.
#[must_use]
pub fn compute_arena_fan_layout(
    cards: &[ArenaFanCardInput],
    config: FanArcConfig,
    hovered_index: Option<usize>,
    auto_pass_active: bool,
    interrupt_override: bool,
) -> ArenaFanLayout {
    let clamped_cards = if cards.len() > MAX_POLISH_FAN_CARDS {
        &cards[..MAX_POLISH_FAN_CARDS]
    } else {
        cards
    };
    let count = clamped_cards.len();
    let dimming_mode = resolve_dimming_mode(auto_pass_active, interrupt_override);
    let valid_hover = hovered_index.filter(|&idx| idx < count);

    let left_x = config.left_x_bps.clamp(VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS);
    let right_x = config
        .right_x_bps
        .clamp(VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS)
        .max(left_x);
    let max_span = u32::try_from(right_x.saturating_sub(left_x)).unwrap_or(0);
    let resting_spacing_bps = compute_clamped_spacing_bps(
        count,
        max_span,
        config.min_spacing_bps,
        config.max_spacing_bps,
    );

    let used_span = if count <= 1 {
        0i32
    } else {
        i32::try_from(resting_spacing_bps.saturating_mul((count - 1) as u32))
            .unwrap_or(i32::MAX)
            .min(right_x.saturating_sub(left_x))
    };
    let mid_x = (left_x + right_x) / 2;
    let p0_x = mid_x.saturating_sub(used_span / 2);
    let p2_x = p0_x.saturating_add(used_span);
    let p1_x = (p0_x + p2_x) / 2;

    let base_y = config.base_y_bps.clamp(VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS);
    let apex_y = config.apex_y_bps.clamp(VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS);

    let mut slots = Vec::with_capacity(count);
    for (idx, card) in clamped_cards.iter().enumerate() {
        let t_bps: u32 = if count <= 1 {
            5_000
        } else {
            u32::try_from((idx as u64).saturating_mul(10_000) / ((count - 1) as u64))
                .unwrap_or(10_000)
        };

        let mut x = eval_quad_bezier_clamped(p0_x, p1_x, p2_x, t_bps);
        let mut y = eval_quad_bezier_clamped(base_y, apex_y, base_y, t_bps);

        let mut tilt_cdeg = if count <= 1 {
            0
        } else {
            let gaps = (count - 1) as i64;
            let signed_step = (2 * idx as i64) - gaps;
            let scaled = signed_step.saturating_mul(i64::from(config.max_tilt_cdeg));
            i32::try_from(scaled / gaps).unwrap_or(0)
        };
        let mut scale_bps = REST_SCALE_BPS;
        let mut z_index = u16::try_from(idx.saturating_add(1)).unwrap_or(u16::MAX);
        let is_hovered = valid_hover == Some(idx);

        if let Some(h) = valid_hover {
            if is_hovered {
                y = y.saturating_sub(config.hover_lift_bps);
                tilt_cdeg = 0;
                scale_bps = config.hover_scale_bps;
                z_index = 100;
            } else {
                let dist = idx.abs_diff(h) as i32;
                let push = config.neighbor_push_bps / dist.max(1);
                if idx < h {
                    x = x.saturating_sub(push);
                } else {
                    x = x.saturating_add(push);
                }
            }
        }

        let position = ViewportPoint::clamped(x, y);
        let dim_bps = resolve_card_dim_bps(card.halo, auto_pass_active, interrupt_override);

        slots.push(ArenaFanCardSlot {
            index: idx,
            card_id: card.card_id,
            position,
            tilt_cdeg,
            scale_bps,
            z_index,
            halo: card.halo,
            dim_bps,
            is_hovered,
        });
    }

    let mut layout = ArenaFanLayout {
        preset: config.preset,
        dimming_mode,
        resting_spacing_bps,
        hovered_index: valid_hover,
        slots,
        digest_hex: String::new(),
    };
    layout.digest_hex = json_digest(&layout);
    layout
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn decode_halo(tag: u8) -> PlayableHaloKind {
        match tag % 5 {
            0 => PlayableHaloKind::None,
            1 => PlayableHaloKind::LandDrop,
            2 => PlayableHaloKind::Castable,
            3 => PlayableHaloKind::InstantSpeed,
            _ => PlayableHaloKind::CommanderCast,
        }
    }

    /// Proves that the pure-integer quadratic Bezier solver stays strictly inside
    /// `0..=10_000` (zero NaN/overflow) and preserves monotonic X ordering when `p0_x <= p2_x`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_bezier_arc_bounds_and_monotonic_x() {
        let a_x: u16 = kani::any();
        let b_x: u16 = kani::any();
        let y0: u16 = kani::any();
        let y1: u16 = kani::any();
        let y2: u16 = kani::any();
        let raw_t0: u16 = kani::any();
        let raw_t1: u16 = kani::any();

        let p0_x = i32::from(a_x % 10_001);
        let p2_x = p0_x + i32::from(b_x % (10_001 - (a_x % 10_001)));
        let p1_x = (p0_x + p2_x) / 2;

        let p0_y = i32::from(y0 % 10_001);
        let p1_y = i32::from(y1 % 10_001);
        let p2_y = i32::from(y2 % 10_001);

        let ta = u32::from(raw_t0 % 10_001);
        let tb = u32::from(raw_t1 % 10_001);
        let (t0, t1) = if ta <= tb { (ta, tb) } else { (tb, ta) };

        let x0 = eval_quad_bezier_clamped(p0_x, p1_x, p2_x, t0);
        let x1 = eval_quad_bezier_clamped(p0_x, p1_x, p2_x, t1);
        let yy0 = eval_quad_bezier_clamped(p0_y, p1_y, p2_y, t0);
        let yy1 = eval_quad_bezier_clamped(p0_y, p1_y, p2_y, t1);

        assert!(x0 >= VIEWPORT_MIN_BPS && x0 <= VIEWPORT_MAX_BPS);
        assert!(x1 >= VIEWPORT_MIN_BPS && x1 <= VIEWPORT_MAX_BPS);
        assert!(yy0 >= VIEWPORT_MIN_BPS && yy0 <= VIEWPORT_MAX_BPS);
        assert!(yy1 >= VIEWPORT_MIN_BPS && yy1 <= VIEWPORT_MAX_BPS);
        assert!(x0 <= x1);
    }

    /// Proves that clamped spacing stays strictly bounded within `[0, span_bps]` and that
    /// dimming stays in `0..=10_000` with interrupt overrides clearing playable card dimming.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_clamped_spacing_and_dimming_bounds() {
        let count_raw: u8 = kani::any();
        let span_raw: u16 = kani::any();
        let min_raw: u16 = kani::any();
        let max_raw: u16 = kani::any();
        let halo_tag: u8 = kani::any();
        let auto_pass_active: bool = kani::any();
        let interrupt_override: bool = kani::any();

        let count = usize::from(count_raw % 16);
        let span = u32::from(span_raw);
        let s_lo = u32::from(min_raw.min(max_raw));
        let s_hi = u32::from(min_raw.max(max_raw));

        let spacing = compute_clamped_spacing_bps(count, span, s_lo, s_hi);
        assert!(spacing <= span);
        if count <= 1 || span == 0 {
            assert!(spacing == 0);
        } else {
            assert!(spacing <= s_hi);
        }

        let halo = decode_halo(halo_tag);
        let dim = resolve_card_dim_bps(halo, auto_pass_active, interrupt_override);
        assert!(dim <= 10_000);
        if interrupt_override && halo.is_playable() {
            assert!(dim == 0);
        }
    }
}
