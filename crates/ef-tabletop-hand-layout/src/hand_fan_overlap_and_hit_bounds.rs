//! Pure-integer hand-fan card positioning (`1..=60` cards), guaranteed non-zero
//! hover/click hitbox strips, hover z-lift isolation, and viewport clamping for
//! `1318x768` desktop and mobile widths.
//!
//! Reuses [`fnv1a_64`]. Zero Bevy, zero floats, zero unordered maps, zero
//! wall-clock calls, zero RNG, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::digest::fnv1a_64;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const HAND_FAN_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum card count accepted by the bounded hand-fan solver.
pub const MIN_FAN_CARD_COUNT: usize = 1;

/// Maximum card count accepted by the bounded hand-fan solver (`1..=60`).
pub const MAX_FAN_CARD_COUNT: usize = 60;

/// Desktop reference viewport width (`1318x768`).
pub const DESKTOP_1318X768_WIDTH_PX: u32 = 1_318;

/// Desktop reference viewport height (`1318x768`).
pub const DESKTOP_1318X768_HEIGHT_PX: u32 = 768;

/// Mobile reference viewport width (`390x844`).
pub const MOBILE_390X844_WIDTH_PX: u32 = 390;

/// Mobile reference viewport height (`390x844`).
pub const MOBILE_390X844_HEIGHT_PX: u32 = 844;

/// Minimum exposed horizontal hitbox strip (px) guaranteed per card.
pub const MIN_HITBOX_STRIP_PX: u32 = 1;

/// Base z-order assigned to the leftmost resting card.
pub const BASE_Z_ORDER_START: u16 = 10;

/// Elevated z-order assigned exclusively to the hovered card.
///
/// Strictly exceeds `BASE_Z_ORDER_START + MAX_FAN_CARD_COUNT` (`70`).
pub const HOVER_Z_LIFT_ORDER: u16 = 200;

/// Vertical lift (px) applied to the hovered card, clamped to `y_px >= 0`.
pub const DEFAULT_HOVER_LIFT_PX: u32 = 28;

/// Errors emitted by [`compute_hand_fan_bounds`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FanLayoutBoundsError {
    /// Hand contains zero cards.
    #[error("hand fan requires at least 1 card")]
    ZeroCards,

    /// Hand exceeds `MAX_FAN_CARD_COUNT` (`60`).
    #[error("hand fan card count {count} exceeds maximum {max}")]
    TooManyCards {
        /// Supplied card count.
        count: usize,
        /// Inclusive upper bound.
        max: usize,
    },

    /// Viewport lacks sufficient width or height to give every card a hitbox.
    #[error("invalid viewport {width_px}x{height_px} for {count} cards")]
    InvalidViewport {
        /// Viewport width in pixels.
        width_px: u32,
        /// Viewport height in pixels.
        height_px: u32,
        /// Requested card count.
        count: usize,
    },
}

/// Pixel-space viewport and card-dimension specification for hand-fan layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandFanViewport {
    /// Total viewport width in pixels.
    pub width_px: u32,
    /// Total viewport height in pixels.
    pub height_px: u32,
    /// Horizontal outer margin reserved on both left and right edges (px).
    pub horizontal_margin_px: u32,
    /// Bottom outer margin reserved below resting cards (px).
    pub bottom_margin_px: u32,
    /// Ideal resting card width in pixels.
    pub card_width_px: u32,
    /// Ideal resting card height in pixels.
    pub card_height_px: u32,
}

impl HandFanViewport {
    /// Reference `1318x768` desktop viewport.
    #[must_use]
    pub const fn desktop_1318x768() -> Self {
        Self {
            width_px: DESKTOP_1318X768_WIDTH_PX,
            height_px: DESKTOP_1318X768_HEIGHT_PX,
            horizontal_margin_px: 40,
            bottom_margin_px: 12,
            card_width_px: 120,
            card_height_px: 168,
        }
    }

    /// Reference `390x844` mobile portrait viewport.
    #[must_use]
    pub const fn mobile_390x844() -> Self {
        Self {
            width_px: MOBILE_390X844_WIDTH_PX,
            height_px: MOBILE_390X844_HEIGHT_PX,
            horizontal_margin_px: 12,
            bottom_margin_px: 16,
            card_width_px: 90,
            card_height_px: 126,
        }
    }

    /// Left edge of the usable horizontal span in pixels.
    #[must_use]
    pub const fn usable_left_px(self) -> u32 {
        let half = self.width_px / 2;
        if self.horizontal_margin_px > half {
            half
        } else {
            self.horizontal_margin_px
        }
    }

    /// Total usable horizontal span (px) inside margins.
    #[must_use]
    pub const fn usable_span_px(self) -> u32 {
        let left = self.usable_left_px();
        self.width_px.saturating_sub(left.saturating_mul(2))
    }

    /// Exclusive right edge of the usable horizontal span in pixels.
    #[must_use]
    pub const fn usable_right_px(self) -> u32 {
        self.usable_left_px().saturating_add(self.usable_span_px())
    }
}

/// Computed pixel-space geometry and hitbox strip for one card in the fan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanCardHitBounds {
    /// Zero-based slot index in `0..card_count`.
    pub index: usize,
    /// Clamped left edge of the rendered card (px).
    pub x_px: i32,
    /// Clamped top edge of the rendered card (px).
    pub y_px: i32,
    /// Rendered card width (px, `>= 1`).
    pub width_px: u32,
    /// Rendered card height (px, `>= 1`).
    pub height_px: u32,
    /// Inclusive left edge of this card's disjoint hover/click hitbox strip (px).
    pub hitbox_left_px: i32,
    /// Exclusive right edge of this card's disjoint hover/click hitbox strip (px).
    pub hitbox_right_px: i32,
    /// Layer ordering (`HOVER_Z_LIFT_ORDER` for hovered, else ascending from `BASE_Z_ORDER_START`).
    pub z_order: u16,
    /// Whether this card is the uniquely hovered card.
    pub hovered: bool,
}

impl FanCardHitBounds {
    /// Width of the guaranteed non-zero horizontal hitbox strip in pixels.
    #[must_use]
    pub const fn hitbox_width_px(self) -> u32 {
        if self.hitbox_right_px <= self.hitbox_left_px {
            0
        } else {
            (self.hitbox_right_px - self.hitbox_left_px) as u32
        }
    }

    /// Returns `true` when the card body lies completely inside `vp`.
    #[must_use]
    pub const fn is_clipped_to_viewport(self, vp: HandFanViewport) -> bool {
        if self.x_px < 0 || self.y_px < 0 {
            return false;
        }
        let right = (self.x_px as u64).saturating_add(self.width_px as u64);
        let bottom = (self.y_px as u64).saturating_add(self.height_px as u64);
        right <= vp.width_px as u64 && bottom <= vp.height_px as u64
    }

    /// Returns `true` when `(px, py)` falls inside this card's hitbox strip.
    #[must_use]
    pub const fn contains_hitbox(self, px: i32, py: i32) -> bool {
        px >= self.hitbox_left_px
            && px < self.hitbox_right_px
            && py >= self.y_px
            && (py as i64) < (self.y_px as i64) + (self.height_px as i64)
    }
}

/// Solves `(effective_card_w, step_px, start_x_px)` for `card_count` cards
/// inside `vp`, guaranteeing a disjoint `>= 1 px` hitbox strip per card and zero
/// horizontal clipping whenever `vp.usable_span_px() >= card_count`.
#[must_use]
pub const fn solve_fan_horizontal_pure(card_count: usize, vp: HandFanViewport) -> (u32, u32, u32) {
    let usable_left = vp.usable_left_px();
    let usable_span = vp.usable_span_px();
    if card_count <= 1 {
        let card_w = if vp.card_width_px == 0 {
            1
        } else if vp.card_width_px > usable_span {
            usable_span
        } else {
            vp.card_width_px
        };
        let start_x = usable_left.saturating_add(usable_span.saturating_sub(card_w) / 2);
        return (card_w, 0, start_x);
    }

    let gaps = (card_count - 1) as u32;
    let max_card_w_for_min_strip = usable_span.saturating_sub(gaps);
    let mut card_w = if vp.card_width_px == 0 {
        1
    } else {
        vp.card_width_px
    };
    if card_w > max_card_w_for_min_strip {
        card_w = if max_card_w_for_min_strip == 0 {
            1
        } else {
            max_card_w_for_min_strip
        };
    }

    let available_for_gaps = usable_span.saturating_sub(card_w);
    let max_fit_step = available_for_gaps / gaps;
    let ideal_step = card_w.saturating_add(8);
    let raw_step = if max_fit_step < ideal_step {
        max_fit_step
    } else {
        ideal_step
    };
    let step = if raw_step < MIN_HITBOX_STRIP_PX {
        MIN_HITBOX_STRIP_PX
    } else {
        raw_step
    };

    let total_span = step.saturating_mul(gaps).saturating_add(card_w);
    let extra = usable_span.saturating_sub(total_span);
    let start_x = usable_left.saturating_add(extra / 2);
    (card_w, step, start_x)
}

/// Computes bounded pixel-space geometry and disjoint hitbox strip for a single
/// card slot `index` within a `card_count`-card hand fan.
///
/// Assumes `1 <= card_count <= MAX_FAN_CARD_COUNT`, `index < card_count`,
/// `vp.usable_span_px() >= card_count`, and `vp.height_px >= 1`.
#[must_use]
pub const fn compute_card_slot_pure(
    index: usize,
    card_count: usize,
    hovered_index: Option<usize>,
    vp: HandFanViewport,
) -> FanCardHitBounds {
    let (card_w, step, start_x) = solve_fan_horizontal_pure(card_count, vp);
    let x = start_x.saturating_add(step.saturating_mul(index as u32));

    let raw_card_h = if vp.card_height_px == 0 {
        1
    } else {
        vp.card_height_px
    };
    let card_h = if raw_card_h > vp.height_px {
        vp.height_px
    } else {
        raw_card_h
    };
    let margin_bottom = if vp.bottom_margin_px > vp.height_px.saturating_sub(card_h) {
        vp.height_px.saturating_sub(card_h)
    } else {
        vp.bottom_margin_px
    };
    let base_y = vp
        .height_px
        .saturating_sub(card_h)
        .saturating_sub(margin_bottom);

    let center_double = card_count.saturating_sub(1);
    let dist_from_center = if index.saturating_mul(2) >= center_double {
        index.saturating_mul(2) - center_double
    } else {
        center_double - index.saturating_mul(2)
    };
    let arc_drop = if center_double == 0 {
        0
    } else {
        let sixth = card_h / 6;
        let max_drop = if sixth < 24 { sixth } else { 24 };
        ((dist_from_center as u64)
            .saturating_mul(dist_from_center as u64)
            .saturating_mul(max_drop as u64)
            / ((center_double as u64).saturating_mul(center_double as u64))) as u32
    };
    let max_y = vp.height_px - card_h;
    let candidate_y = base_y.saturating_add(arc_drop);
    let rested_y = if candidate_y < max_y {
        candidate_y
    } else {
        max_y
    };

    let hovered = match hovered_index {
        Some(h) => h == index,
        None => false,
    };
    let y = if hovered {
        rested_y.saturating_sub(DEFAULT_HOVER_LIFT_PX)
    } else {
        rested_y
    };
    let z_order = if hovered {
        HOVER_Z_LIFT_ORDER
    } else {
        BASE_Z_ORDER_START.saturating_add(index as u16)
    };

    let hitbox_right = if index + 1 < card_count {
        x.saturating_add(step)
    } else {
        x.saturating_add(card_w)
    };

    FanCardHitBounds {
        index,
        x_px: x as i32,
        y_px: y as i32,
        width_px: card_w,
        height_px: card_h,
        hitbox_left_px: x as i32,
        hitbox_right_px: hitbox_right as i32,
        z_order,
        hovered,
    }
}

/// Computes the complete bounded hand-fan layout for `1..=60` cards.
pub fn compute_hand_fan_bounds(
    card_count: usize,
    hovered_index: Option<usize>,
    vp: HandFanViewport,
) -> Result<Vec<FanCardHitBounds>, FanLayoutBoundsError> {
    if card_count < MIN_FAN_CARD_COUNT {
        return Err(FanLayoutBoundsError::ZeroCards);
    }
    if card_count > MAX_FAN_CARD_COUNT {
        return Err(FanLayoutBoundsError::TooManyCards {
            count: card_count,
            max: MAX_FAN_CARD_COUNT,
        });
    }
    if vp.height_px == 0 || (vp.usable_span_px() as usize) < card_count {
        return Err(FanLayoutBoundsError::InvalidViewport {
            width_px: vp.width_px,
            height_px: vp.height_px,
            count: card_count,
        });
    }
    let mut slots = Vec::with_capacity(card_count);
    for idx in 0..card_count {
        slots.push(compute_card_slot_pure(idx, card_count, hovered_index, vp));
    }
    Ok(slots)
}

/// Hit-tests `(px, py)` against `slots`, returning the highest `z_order` card
/// whose disjoint hitbox strip contains the point.
#[must_use]
pub fn hit_test_fan_bounds(slots: &[FanCardHitBounds], px: i32, py: i32) -> Option<usize> {
    let mut best: Option<(u16, usize)> = None;
    for slot in slots {
        if slot.contains_hitbox(px, py) {
            match best {
                Some((z, _)) if z >= slot.z_order => {}
                _ => best = Some((slot.z_order, slot.index)),
            }
        }
    }
    best.map(|(_, idx)| idx)
}

/// Deterministic 64-bit FNV-1a digest over a computed hand-fan bounds slice.
#[must_use]
pub fn fan_layout_bounds_digest(slots: &[FanCardHitBounds]) -> u64 {
    let mut bytes = Vec::with_capacity(slots.len() * 24);
    for slot in slots {
        bytes.extend_from_slice(&slot.x_px.to_le_bytes());
        bytes.extend_from_slice(&slot.y_px.to_le_bytes());
        bytes.extend_from_slice(&slot.width_px.to_le_bytes());
        bytes.extend_from_slice(&slot.height_px.to_le_bytes());
        bytes.extend_from_slice(&slot.hitbox_left_px.to_le_bytes());
        bytes.extend_from_slice(&slot.hitbox_right_px.to_le_bytes());
        bytes.extend_from_slice(&slot.z_order.to_le_bytes());
        bytes.extend_from_slice(&[u8::from(slot.hovered), 0]);
    }
    fnv1a_64(&bytes)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_hand_fan_slot_clipped_and_nonzero_hitbox() {
        let count = (kani::any::<usize>() % MAX_FAN_CARD_COUNT) + 1;
        let index = kani::any::<usize>() % count;
        let has_hover = kani::any::<bool>();
        let hovered_index = if has_hover {
            Some(kani::any::<usize>() % count)
        } else {
            None
        };
        let is_mobile = kani::any::<bool>();
        let vp = if is_mobile {
            HandFanViewport::mobile_390x844()
        } else {
            HandFanViewport::desktop_1318x768()
        };

        let slot = compute_card_slot_pure(index, count, hovered_index, vp);
        assert!(slot.width_px >= 1);
        assert!(slot.height_px >= 1);
        assert!(slot.hitbox_left_px < slot.hitbox_right_px);
        assert!(slot.is_clipped_to_viewport(vp));
        if slot.hovered {
            assert_eq!(slot.z_order, HOVER_Z_LIFT_ORDER);
            assert!(slot.z_order > BASE_Z_ORDER_START.saturating_add(MAX_FAN_CARD_COUNT as u16));
        } else {
            assert!(slot.z_order < HOVER_Z_LIFT_ORDER);
        }
    }

    #[kani::proof]
    fn prove_hand_fan_hover_z_isolation_and_strict_order() {
        let count = (kani::any::<usize>() % (MAX_FAN_CARD_COUNT - 1)) + 2;
        let i0 = kani::any::<usize>() % count;
        let i1 = kani::any::<usize>() % count;
        let (a, b) = if i0 < i1 {
            (i0, i1)
        } else if i1 < i0 {
            (i1, i0)
        } else if i0 + 1 < count {
            (i0, i0 + 1)
        } else {
            (i0 - 1, i0)
        };
        let hovered_index = Some(kani::any::<usize>() % count);
        let is_mobile = kani::any::<bool>();
        let vp = if is_mobile {
            HandFanViewport::mobile_390x844()
        } else {
            HandFanViewport::desktop_1318x768()
        };

        let slot_a = compute_card_slot_pure(a, count, hovered_index, vp);
        let slot_b = compute_card_slot_pure(b, count, hovered_index, vp);
        assert!(slot_a.hitbox_right_px <= slot_b.hitbox_left_px);
        if slot_a.hovered {
            assert!(!slot_b.hovered);
            assert!(slot_a.z_order > slot_b.z_order);
        } else if slot_b.hovered {
            assert!(slot_b.z_order > slot_a.z_order);
        } else {
            assert!(slot_a.z_order < slot_b.z_order);
        }
    }
}
