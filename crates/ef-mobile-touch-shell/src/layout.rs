//! Safe-area inset responsive layout breakpoints for phones, tablets, and foldables.

use serde::{Deserialize, Serialize};

use crate::error::MobileShellError;
use crate::phase_ring::Handedness;
use crate::trig::BPS_ONE;

/// Responsive device layout breakpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayoutBreakpoint {
    /// Narrow portrait handset (e.g. 390x844 dp).
    PhonePortrait,
    /// Landscape handset (e.g. 844x390 dp).
    PhoneLandscape,
    /// Tablet viewport (shortest logical side >= 600 dp, non-foldable).
    Tablet,
    /// Unfolded foldable viewport (hinge present or wide near-square tablet posture).
    FoldableUnfolded,
}

impl LayoutBreakpoint {
    /// Short stable label for telemetry / UI shells.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PhonePortrait => "phone_portrait",
            Self::PhoneLandscape => "phone_landscape",
            Self::Tablet => "tablet",
            Self::FoldableUnfolded => "foldable_unfolded",
        }
    }

    /// ASCII-only HUD display label for this breakpoint.
    #[must_use]
    pub const fn hud_label(self) -> &'static str {
        match self {
            Self::PhonePortrait => "PHONE PORTRAIT",
            Self::PhoneLandscape => "PHONE LANDSCAPE",
            Self::Tablet => "TABLET",
            Self::FoldableUnfolded => "FOLDABLE",
        }
    }
}

/// Physical pixel safe-area insets (notch, status bar, rounded corners, home indicator).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeAreaInsets {
    pub top_px: u32,
    pub right_px: u32,
    pub bottom_px: u32,
    pub left_px: u32,
}

impl SafeAreaInsets {
    /// Returns `true` when all four insets are zero.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.top_px == 0 && self.right_px == 0 && self.bottom_px == 0 && self.left_px == 0
    }

    /// Enforces minimum bottom and horizontal thumb-zone safe-area padding.
    #[must_use]
    pub fn with_thumb_floor(self, min_bottom_px: u32, min_side_px: u32) -> Self {
        Self {
            top_px: self.top_px,
            right_px: self.right_px.max(min_side_px),
            bottom_px: self.bottom_px.max(min_bottom_px),
            left_px: self.left_px.max(min_side_px),
        }
    }

    /// Clamps opposing inset pairs so `left + right <= width_px` and `top + bottom <= height_px`.
    ///
    /// Oversized opposing pairs are scaled proportionally in pure integer arithmetic
    /// to avoid negative or inverted safe rectangles on compact viewports.
    #[must_use]
    pub fn clamped_to(self, width_px: u32, height_px: u32) -> Self {
        let (left_px, right_px) = clamp_opposing_pair(self.left_px, self.right_px, width_px);
        let (top_px, bottom_px) = clamp_opposing_pair(self.top_px, self.bottom_px, height_px);
        Self {
            top_px,
            right_px,
            bottom_px,
            left_px,
        }
    }
}

fn clamp_opposing_pair(a: u32, b: u32, max_sum: u32) -> (u32, u32) {
    let sum = u64::from(a).saturating_add(u64::from(b));
    let limit = u64::from(max_sum);
    if sum <= limit {
        return (a, b);
    }
    if limit == 0 || sum == 0 {
        return (0, 0);
    }
    let scaled_a = (u64::from(a).saturating_mul(limit) / sum) as u32;
    let scaled_b = max_sum.saturating_sub(scaled_a);
    (scaled_a, scaled_b)
}

/// Viewport geometry supplied by the host platform shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportMetrics {
    pub width_px: u32,
    pub height_px: u32,
    /// DPI scale factor in basis points (`10_000` = 1.0x, `20_000` = 2.0x, `30_000` = 3.0x).
    pub dpi_scale_bps: u32,
    /// Center vertical hinge / crease width in physical pixels (`0` for flat displays).
    pub hinge_width_px: u32,
    pub insets: SafeAreaInsets,
}

impl ViewportMetrics {
    /// Creates a standard phone portrait viewport (`1170x2532` @ 3.0x, typical notch + home bar).
    #[must_use]
    pub const fn phone_portrait_default() -> Self {
        Self {
            width_px: 1_170,
            height_px: 2_532,
            dpi_scale_bps: 30_000,
            hinge_width_px: 0,
            insets: SafeAreaInsets {
                top_px: 141,
                right_px: 0,
                bottom_px: 102,
                left_px: 0,
            },
        }
    }

    /// Creates a standard phone landscape viewport (`2532x1170` @ 3.0x, side notch + home bar).
    #[must_use]
    pub const fn phone_landscape_default() -> Self {
        Self {
            width_px: 2_532,
            height_px: 1_170,
            dpi_scale_bps: 30_000,
            hinge_width_px: 0,
            insets: SafeAreaInsets {
                top_px: 0,
                right_px: 141,
                bottom_px: 63,
                left_px: 141,
            },
        }
    }

    /// Creates a standard tablet viewport (`2048x1536` @ 2.0x).
    #[must_use]
    pub const fn tablet_default() -> Self {
        Self {
            width_px: 2_048,
            height_px: 1_536,
            dpi_scale_bps: 20_000,
            hinge_width_px: 0,
            insets: SafeAreaInsets {
                top_px: 48,
                right_px: 0,
                bottom_px: 40,
                left_px: 0,
            },
        }
    }

    /// Creates an unfolded foldable viewport (`2176x1812` @ 2.5x with 40px center hinge).
    #[must_use]
    pub const fn foldable_unfolded_default() -> Self {
        Self {
            width_px: 2_176,
            height_px: 1_812,
            dpi_scale_bps: 25_000,
            hinge_width_px: 40,
            insets: SafeAreaInsets {
                top_px: 60,
                right_px: 0,
                bottom_px: 36,
                left_px: 0,
            },
        }
    }

    /// Validates viewport dimensions and DPI scale.
    pub fn validate(self) -> Result<Self, MobileShellError> {
        if self.width_px == 0 || self.height_px == 0 || self.dpi_scale_bps == 0 {
            return Err(MobileShellError::InvalidViewport {
                width_px: self.width_px,
                height_px: self.height_px,
                dpi_scale_bps: self.dpi_scale_bps,
            });
        }
        Ok(self)
    }

    /// Converts physical pixels to logical dp using integer division.
    #[must_use]
    pub fn px_to_dp(self, px: u32) -> u32 {
        if self.dpi_scale_bps == 0 {
            return px;
        }
        let scaled = u64::from(px).saturating_mul(BPS_ONE as u64);
        let dp = scaled / u64::from(self.dpi_scale_bps);
        u32::try_from(dp).unwrap_or(u32::MAX)
    }

    /// Converts logical dp to physical pixels using integer division.
    #[must_use]
    pub fn dp_to_px(self, dp: u32) -> u32 {
        if self.dpi_scale_bps == 0 {
            return dp;
        }
        let scaled = u64::from(dp).saturating_mul(u64::from(self.dpi_scale_bps));
        let px = scaled / (BPS_ONE as u64);
        u32::try_from(px).unwrap_or(u32::MAX)
    }
}

/// Axis-aligned rectangle in physical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenRect {
    pub x_px: i32,
    pub y_px: i32,
    pub width_px: u32,
    pub height_px: u32,
}

impl ScreenRect {
    /// Returns the exclusive right edge in physical pixels.
    #[must_use]
    pub fn right_px(self) -> i32 {
        self.x_px
            .saturating_add(i32::try_from(self.width_px).unwrap_or(i32::MAX))
    }

    /// Returns the exclusive bottom edge in physical pixels.
    #[must_use]
    pub fn bottom_px(self) -> i32 {
        self.y_px
            .saturating_add(i32::try_from(self.height_px).unwrap_or(i32::MAX))
    }

    /// Returns `true` when `(px, py)` lies within this rectangle.
    #[must_use]
    pub fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x_px && py >= self.y_px && px < self.right_px() && py < self.bottom_px()
    }

    /// Returns `true` when this rectangle lies completely inside `container`.
    #[must_use]
    pub fn is_within(self, container: Self) -> bool {
        self.x_px >= container.x_px
            && self.y_px >= container.y_px
            && self.right_px() <= container.right_px()
            && self.bottom_px() <= container.bottom_px()
    }
}

/// Complete computed responsive layout for the mobile tabletop shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponsiveLayout {
    pub breakpoint: LayoutBreakpoint,
    pub viewport: ViewportMetrics,
    pub safe_rect: ScreenRect,
    pub battlefield_rect: ScreenRect,
    pub stack_rect: ScreenRect,
    pub hand_tray_rect: ScreenRect,
    pub phase_ring_bounds: ScreenRect,
    pub hinge_keepout_rect: Option<ScreenRect>,
    pub thumb_zone_side: Handedness,
    pub max_visible_stack_cards: u8,
    pub min_touch_target_px: u32,
    pub card_scale_bps: u32,
}

impl ResponsiveLayout {
    /// Clamps a physical pixel point into `safe_rect` bounds.
    #[must_use]
    pub fn clamp_point_to_safe_area(&self, x_px: i32, y_px: i32) -> (i32, i32) {
        let max_x = self
            .safe_rect
            .right_px()
            .saturating_sub(1)
            .max(self.safe_rect.x_px);
        let max_y = self
            .safe_rect
            .bottom_px()
            .saturating_sub(1)
            .max(self.safe_rect.y_px);
        (
            x_px.clamp(self.safe_rect.x_px, max_x),
            y_px.clamp(self.safe_rect.y_px, max_y),
        )
    }

    /// Returns `true` when `(x_px, y_px)` lies inside the ergonomic thumb zone
    /// (hand tray or one-thumb bottom Phase Ring) within the safe area.
    #[must_use]
    pub fn is_in_thumb_zone(&self, x_px: i32, y_px: i32) -> bool {
        self.safe_rect.contains(x_px, y_px)
            && (self.phase_ring_bounds.contains(x_px, y_px)
                || self.hand_tray_rect.contains(x_px, y_px))
    }
}

/// Classifies a validated viewport into a [`LayoutBreakpoint`].
#[must_use]
pub fn classify_breakpoint(viewport: ViewportMetrics) -> LayoutBreakpoint {
    let w_dp = viewport.px_to_dp(viewport.width_px);
    let h_dp = viewport.px_to_dp(viewport.height_px);
    let shortest_dp = w_dp.min(h_dp);
    let longest_dp = w_dp.max(h_dp);

    // Explicit hinge on a wide display always selects FoldableUnfolded.
    if viewport.hinge_width_px > 0 && longest_dp >= 600 {
        return LayoutBreakpoint::FoldableUnfolded;
    }

    // Near-square wide viewport (aspect ratio in 0.80..=1.35) with >= 600dp width is foldable-like.
    if shortest_dp >= 600 {
        let aspect_bps = u64::from(w_dp)
            .saturating_mul(BPS_ONE as u64)
            .checked_div(u64::from(h_dp))
            .unwrap_or(BPS_ONE as u64);
        if (8_000..=12_500).contains(&aspect_bps) && h_dp >= 650 && w_dp >= 650 {
            return LayoutBreakpoint::FoldableUnfolded;
        }
        return LayoutBreakpoint::Tablet;
    }

    if viewport.width_px >= viewport.height_px {
        LayoutBreakpoint::PhoneLandscape
    } else {
        LayoutBreakpoint::PhonePortrait
    }
}

fn pct_u32(value: u32, pct: u32) -> u32 {
    (u64::from(value).saturating_mul(u64::from(pct)) / 100) as u32
}

/// Computes safe-area-respecting zone rectangles for any supported breakpoint.
pub fn compute_responsive_layout(
    viewport: ViewportMetrics,
    handedness: Handedness,
) -> Result<ResponsiveLayout, MobileShellError> {
    let viewport = viewport.validate()?;
    let breakpoint = classify_breakpoint(viewport);

    let clamped_insets = viewport
        .insets
        .clamped_to(viewport.width_px, viewport.height_px);
    let safe_left = clamped_insets.left_px;
    let safe_top = clamped_insets.top_px;
    let safe_w = viewport
        .width_px
        .saturating_sub(clamped_insets.left_px)
        .saturating_sub(clamped_insets.right_px);
    let safe_h = viewport
        .height_px
        .saturating_sub(clamped_insets.top_px)
        .saturating_sub(clamped_insets.bottom_px);

    let safe_rect = ScreenRect {
        x_px: i32::try_from(safe_left).unwrap_or(0),
        y_px: i32::try_from(safe_top).unwrap_or(0),
        width_px: safe_w,
        height_px: safe_h,
    };

    // Enforce at least 44dp physical touch targets (Apple HIG / WCAG floor).
    let min_touch_target_px = viewport.dp_to_px(44).max(1);

    let (
        battlefield_rect,
        stack_rect,
        hand_tray_rect,
        phase_ring_bounds,
        hinge_keepout_rect,
        max_visible_stack_cards,
        card_scale_bps,
    ) = match breakpoint {
        LayoutBreakpoint::PhonePortrait => {
            let hand_h = pct_u32(safe_h, 22);
            let ring_size = pct_u32(safe_w, 42).min(pct_u32(safe_h, 28));
            let stack_w = pct_u32(safe_w, 34);
            let stack_h = pct_u32(safe_h, 34);
            let bf_h = safe_h.saturating_sub(hand_h);
            let ring_x = match handedness {
                Handedness::RightHanded => safe_rect.right_px().saturating_sub(ring_size as i32),
                Handedness::LeftHanded => safe_rect.x_px,
            };
            let stack_x = match handedness {
                Handedness::RightHanded => safe_rect.x_px,
                Handedness::LeftHanded => safe_rect.right_px().saturating_sub(stack_w as i32),
            };
            (
                ScreenRect {
                    x_px: safe_rect.x_px,
                    y_px: safe_rect.y_px,
                    width_px: safe_w,
                    height_px: bf_h,
                },
                ScreenRect {
                    x_px: stack_x,
                    y_px: safe_rect.y_px.saturating_add(pct_u32(safe_h, 14) as i32),
                    width_px: stack_w,
                    height_px: stack_h,
                },
                ScreenRect {
                    x_px: safe_rect.x_px,
                    y_px: safe_rect.bottom_px().saturating_sub(hand_h as i32),
                    width_px: safe_w,
                    height_px: hand_h,
                },
                ScreenRect {
                    x_px: ring_x,
                    y_px: safe_rect.bottom_px().saturating_sub(ring_size as i32),
                    width_px: ring_size,
                    height_px: ring_size,
                },
                None,
                3,
                7_800,
            )
        }
        LayoutBreakpoint::PhoneLandscape => {
            let hand_h = pct_u32(safe_h, 26);
            let ring_size = pct_u32(safe_h, 58).min(pct_u32(safe_w, 28));
            let stack_w = pct_u32(safe_w, 22);
            let bf_w = safe_w.saturating_sub(stack_w);
            let bf_h = safe_h.saturating_sub(hand_h);
            let (bf_x, stack_x, ring_x) = match handedness {
                Handedness::RightHanded => (
                    safe_rect.x_px.saturating_add(stack_w as i32),
                    safe_rect.x_px,
                    safe_rect.right_px().saturating_sub(ring_size as i32),
                ),
                Handedness::LeftHanded => (
                    safe_rect.x_px,
                    safe_rect.right_px().saturating_sub(stack_w as i32),
                    safe_rect.x_px,
                ),
            };
            (
                ScreenRect {
                    x_px: bf_x,
                    y_px: safe_rect.y_px,
                    width_px: bf_w,
                    height_px: bf_h,
                },
                ScreenRect {
                    x_px: stack_x,
                    y_px: safe_rect.y_px,
                    width_px: stack_w,
                    height_px: bf_h,
                },
                ScreenRect {
                    x_px: safe_rect.x_px,
                    y_px: safe_rect.bottom_px().saturating_sub(hand_h as i32),
                    width_px: safe_w,
                    height_px: hand_h,
                },
                ScreenRect {
                    x_px: ring_x,
                    y_px: safe_rect.bottom_px().saturating_sub(ring_size as i32),
                    width_px: ring_size,
                    height_px: ring_size,
                },
                None,
                4,
                8_500,
            )
        }
        LayoutBreakpoint::Tablet => {
            let hand_h = pct_u32(safe_h, 20);
            let stack_w = pct_u32(safe_w, 20);
            let ring_size = pct_u32(safe_h, 34).min(pct_u32(safe_w, 24));
            let bf_w = safe_w.saturating_sub(stack_w);
            let bf_h = safe_h.saturating_sub(hand_h);
            let (bf_x, stack_x, ring_x) = match handedness {
                Handedness::RightHanded => (
                    safe_rect.x_px.saturating_add(stack_w as i32),
                    safe_rect.x_px,
                    safe_rect.right_px().saturating_sub(ring_size as i32),
                ),
                Handedness::LeftHanded => (
                    safe_rect.x_px,
                    safe_rect.right_px().saturating_sub(stack_w as i32),
                    safe_rect.x_px,
                ),
            };
            (
                ScreenRect {
                    x_px: bf_x,
                    y_px: safe_rect.y_px,
                    width_px: bf_w,
                    height_px: bf_h,
                },
                ScreenRect {
                    x_px: stack_x,
                    y_px: safe_rect.y_px,
                    width_px: stack_w,
                    height_px: bf_h,
                },
                ScreenRect {
                    x_px: safe_rect.x_px,
                    y_px: safe_rect.bottom_px().saturating_sub(hand_h as i32),
                    width_px: safe_w,
                    height_px: hand_h,
                },
                ScreenRect {
                    x_px: ring_x,
                    y_px: safe_rect.bottom_px().saturating_sub(ring_size as i32),
                    width_px: ring_size,
                    height_px: ring_size,
                },
                None,
                6,
                10_000,
            )
        }
        LayoutBreakpoint::FoldableUnfolded => {
            let hinge_w = viewport.hinge_width_px.min(safe_w / 4);
            let center_x = safe_rect.x_px.saturating_add((safe_w / 2) as i32);
            let hinge_x = center_x.saturating_sub((hinge_w / 2) as i32);
            let hinge_rect = ScreenRect {
                x_px: hinge_x,
                y_px: safe_rect.y_px,
                width_px: hinge_w,
                height_px: safe_h,
            };
            let left_pane_w = safe_w.saturating_sub(hinge_w) / 2;
            let right_pane_x = hinge_rect.right_px();
            let right_pane_w = safe_rect.right_px().saturating_sub(right_pane_x).max(0) as u32;
            let hand_h = pct_u32(safe_h, 22);
            let ring_size = pct_u32(safe_h, 34).min(pct_u32(right_pane_w.min(left_pane_w), 70));
            let bf_h = safe_h.saturating_sub(hand_h);

            // Keep battlefield & stack separated across the hinge crease.
            let (bf_rect, stack_rect, ring_x) = match handedness {
                Handedness::RightHanded => (
                    ScreenRect {
                        x_px: right_pane_x,
                        y_px: safe_rect.y_px,
                        width_px: right_pane_w,
                        height_px: bf_h,
                    },
                    ScreenRect {
                        x_px: safe_rect.x_px,
                        y_px: safe_rect.y_px,
                        width_px: left_pane_w,
                        height_px: bf_h,
                    },
                    safe_rect.right_px().saturating_sub(ring_size as i32),
                ),
                Handedness::LeftHanded => (
                    ScreenRect {
                        x_px: safe_rect.x_px,
                        y_px: safe_rect.y_px,
                        width_px: left_pane_w,
                        height_px: bf_h,
                    },
                    ScreenRect {
                        x_px: right_pane_x,
                        y_px: safe_rect.y_px,
                        width_px: right_pane_w,
                        height_px: bf_h,
                    },
                    safe_rect.x_px,
                ),
            };
            (
                bf_rect,
                stack_rect,
                ScreenRect {
                    x_px: safe_rect.x_px,
                    y_px: safe_rect.bottom_px().saturating_sub(hand_h as i32),
                    width_px: safe_w,
                    height_px: hand_h,
                },
                ScreenRect {
                    x_px: ring_x,
                    y_px: safe_rect.bottom_px().saturating_sub(ring_size as i32),
                    width_px: ring_size,
                    height_px: ring_size,
                },
                Some(hinge_rect),
                6,
                9_600,
            )
        }
    };

    Ok(ResponsiveLayout {
        breakpoint,
        viewport,
        safe_rect,
        battlefield_rect,
        stack_rect,
        hand_tray_rect,
        phase_ring_bounds,
        hinge_keepout_rect,
        thumb_zone_side: handedness,
        max_visible_stack_cards,
        min_touch_target_px,
        card_scale_bps,
    })
}
