//! Reusable card frame integer layout boxes (`0..=10_000` bps), pairwise
//! non-overlap verification across title/art/type/oracle/PT slots, and dynamic
//! font-size step-down floor for long oracle text.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `crate::layout::{BPS_SCALE, RectBps}` and `crate::fnv1a_64`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fnv1a_64;
use crate::layout::{BPS_SCALE, RectBps};

/// Maximum oracle text font size in integer tenths of a point (`11.0 pt`).
pub const ORACLE_FONT_MAX_TENTHS_PT: u16 = 110;

/// Minimum readable oracle text font size floor in integer tenths (`6.5 pt`).
pub const ORACLE_FONT_MIN_TENTHS_PT: u16 = 65;

/// Step-down decrement per layout retry in integer tenths (`0.5 pt`).
pub const ORACLE_FONT_STEP_TENTHS_PT: u16 = 5;

/// Approximate pure-integer character capacity of the oracle box at `11.0 pt`.
const BASE_CHARS_PER_LINE: u32 = 34;

/// Approximate pure-integer line capacity of the oracle box at `11.0 pt`.
const BASE_MAX_LINES: u32 = 7;

/// Validation failures returned by frame layout and box overlap checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum CardFrameBoundsError {
    #[error("layout slot '{slot}' is empty or exceeds BPS_SCALE ({BPS_SCALE})")]
    SlotOutOfBounds { slot: &'static str },
    #[error("layout slots '{a}' and '{b}' overlap")]
    SlotOverlap { a: &'static str, b: &'static str },
}

/// Canonical five primary card frame rectangles in normalized basis points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFrameBoxSet {
    pub title: RectBps,
    pub art: RectBps,
    pub typeline: RectBps,
    pub oracle: RectBps,
    pub pt_box: RectBps,
}

/// Returns the canonical non-overlapping card frame layout boxes (`0..=10_000` bps).
#[must_use]
pub const fn canonical_card_frame_boxes() -> CardFrameBoxSet {
    CardFrameBoxSet {
        title: RectBps::new(600, 450, 8_800, 750),
        art: RectBps::new(600, 1_300, 8_800, 3_600),
        typeline: RectBps::new(600, 5_000, 8_800, 700),
        oracle: RectBps::new(600, 5_800, 8_800, 2_900),
        pt_box: RectBps::new(7_400, 8_800, 2_000, 750),
    }
}

/// Symmetric half-open rectangle overlap predicate using `u32` edges (zero overflow).
#[must_use]
pub const fn rects_overlap_pure(a: RectBps, b: RectBps) -> bool {
    let a_right = a.right();
    let b_right = b.right();
    let a_bottom = a.bottom();
    let b_bottom = b.bottom();
    let x_overlap = (a.x as u32) < b_right && (b.x as u32) < a_right;
    let y_overlap = (a.y as u32) < b_bottom && (b.y as u32) < a_bottom;
    x_overlap && y_overlap
}

/// Checks every slot is non-empty within `0..=10_000` bps and all pairs are disjoint.
///
/// # Errors
///
/// Returns [`CardFrameBoundsError`] on any out-of-bounds, empty, or overlapping pair.
pub fn validate_frame_boxes_non_overlapping(
    boxes: &CardFrameBoxSet,
) -> Result<(), CardFrameBoundsError> {
    let slots = [
        ("title", boxes.title),
        ("art", boxes.art),
        ("typeline", boxes.typeline),
        ("oracle", boxes.oracle),
        ("pt_box", boxes.pt_box),
    ];
    for &(name, rect) in &slots {
        if !rect.is_valid_within_bounds() {
            return Err(CardFrameBoundsError::SlotOutOfBounds { slot: name });
        }
    }
    for i in 0..slots.len() {
        for j in (i + 1)..slots.len() {
            if rects_overlap_pure(slots[i].1, slots[j].1) {
                return Err(CardFrameBoundsError::SlotOverlap {
                    a: slots[i].0,
                    b: slots[j].0,
                });
            }
        }
    }
    Ok(())
}

/// Pure-integer estimated oracle character capacity for a font size in `[65, 110]`
/// tenths of a point. Smaller font sizes monotonically expand line and column capacity.
#[must_use]
pub const fn estimate_oracle_capacity_chars_pure(font_tenths_pt: u16) -> u32 {
    let f = if font_tenths_pt < ORACLE_FONT_MIN_TENTHS_PT {
        ORACLE_FONT_MIN_TENTHS_PT
    } else if font_tenths_pt > ORACLE_FONT_MAX_TENTHS_PT {
        ORACLE_FONT_MAX_TENTHS_PT
    } else {
        font_tenths_pt
    };
    let max_f = ORACLE_FONT_MAX_TENTHS_PT as u32;
    let cur_f = f as u32;
    let chars_per_line = (BASE_CHARS_PER_LINE * max_f) / cur_f;
    let max_lines = (BASE_MAX_LINES * max_f) / cur_f;
    chars_per_line * max_lines
}

/// Selects the largest oracle font size in `[65, 110]` (step `5`) whose estimated
/// capacity fits `text_len`. Returns `(font_tenths_pt, fits_without_truncation)`.
#[must_use]
pub const fn select_oracle_font_tenths_pt_pure(text_len: usize) -> (u16, bool) {
    let len_u32 = if text_len > (u32::MAX as usize) {
        u32::MAX
    } else {
        text_len as u32
    };
    let mut font = ORACLE_FONT_MAX_TENTHS_PT;
    loop {
        if estimate_oracle_capacity_chars_pure(font) >= len_u32 {
            return (font, true);
        }
        if font <= ORACLE_FONT_MIN_TENTHS_PT {
            return (ORACLE_FONT_MIN_TENTHS_PT, false);
        }
        font -= ORACLE_FONT_STEP_TENTHS_PT;
    }
}

/// Verified card frame layout and oracle text-fit summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFrameLayoutReport {
    pub boxes: CardFrameBoxSet,
    pub oracle_text_len: usize,
    pub oracle_font_tenths_pt: u16,
    pub oracle_capacity_chars: u32,
    pub fits_without_truncation: bool,
    pub digest_u64: u64,
}

/// Computes a verified canonical frame layout and dynamic oracle font step-down plan.
///
/// # Errors
///
/// Returns [`CardFrameBoundsError`] if box validation fails.
pub fn compute_frame_layout_report(
    boxes: CardFrameBoxSet,
    oracle_text: &str,
) -> Result<CardFrameLayoutReport, CardFrameBoundsError> {
    validate_frame_boxes_non_overlapping(&boxes)?;
    let oracle_text_len = oracle_text.chars().count();
    let (oracle_font_tenths_pt, fits_without_truncation) =
        select_oracle_font_tenths_pt_pure(oracle_text_len);
    let oracle_capacity_chars = estimate_oracle_capacity_chars_pure(oracle_font_tenths_pt);

    let mut bytes = [0_u8; 15];
    bytes[0..8].copy_from_slice(&(oracle_text_len as u64).to_le_bytes());
    bytes[8..10].copy_from_slice(&oracle_font_tenths_pt.to_le_bytes());
    bytes[10..14].copy_from_slice(&oracle_capacity_chars.to_le_bytes());
    bytes[14] = u8::from(fits_without_truncation);

    Ok(CardFrameLayoutReport {
        boxes,
        oracle_text_len,
        oracle_font_tenths_pt,
        oracle_capacity_chars,
        fits_without_truncation,
        digest_u64: fnv1a_64(&bytes),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_rects_overlap_symmetric_and_disjoint_canonical() {
        let a = RectBps::new(kani::any(), kani::any(), kani::any(), kani::any());
        let b = RectBps::new(kani::any(), kani::any(), kani::any(), kani::any());
        assert_eq!(rects_overlap_pure(a, b), rects_overlap_pure(b, a));

        let c = canonical_card_frame_boxes();
        assert!(c.title.is_valid_within_bounds());
        assert!(c.art.is_valid_within_bounds());
        assert!(c.typeline.is_valid_within_bounds());
        assert!(c.oracle.is_valid_within_bounds());
        assert!(c.pt_box.is_valid_within_bounds());
        assert!(!rects_overlap_pure(c.title, c.art));
        assert!(!rects_overlap_pure(c.art, c.typeline));
        assert!(!rects_overlap_pure(c.typeline, c.oracle));
        assert!(!rects_overlap_pure(c.oracle, c.pt_box));
    }

    #[kani::proof]
    fn kani_oracle_font_step_down_bounded_and_monotonic() {
        let len1: u16 = kani::any();
        let len2: u16 = kani::any();
        let (f1, _) = select_oracle_font_tenths_pt_pure(len1 as usize);
        assert!(f1 >= ORACLE_FONT_MIN_TENTHS_PT && f1 <= ORACLE_FONT_MAX_TENTHS_PT);
        assert_eq!(
            (ORACLE_FONT_MAX_TENTHS_PT - f1) % ORACLE_FONT_STEP_TENTHS_PT,
            0
        );
        if len2 >= len1 {
            let (f2, _) = select_oracle_font_tenths_pt_pure(len2 as usize);
            assert!(f2 <= f1);
        }
    }
}
