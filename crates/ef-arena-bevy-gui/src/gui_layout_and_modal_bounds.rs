//! Pure-integer screen-layout non-overlap and modal viewport containment bounds
//! matching `modal_parity_layout_for_screen`.
//!
//! Zero floats, zero unordered maps, zero wall-clock or PRNG calls, pure ASCII,
//! `#![forbid(unsafe_code)]`, and two unconditional zero-escape `#[cfg(kani)]` harnesses.

use ef_arena_gui_state::ArenaScreen;

/// Reference desktop viewport width (720p).
pub const GUI_REF_VIEWPORT_1280X720_W: u32 = 1_280;

/// Reference desktop viewport height (720p).
pub const GUI_REF_VIEWPORT_1280X720_H: u32 = 720;

/// Reference desktop viewport width (1440x900).
pub const GUI_REF_VIEWPORT_1440X900_W: u32 = 1_440;

/// Reference desktop viewport height (1440x900).
pub const GUI_REF_VIEWPORT_1440X900_H: u32 = 900;

/// Top Y coordinate (px) of the `LiveTabletop` banter ticker strip (`y = 54..80`).
pub const GUI_BANTER_TICKER_TOP_PX: u32 = 54;

/// Height (px) of the `LiveTabletop` banter ticker strip (`y = 54..80`).
pub const GUI_BANTER_TICKER_HEIGHT_PX: u32 = 26;

/// Top Y coordinate (px) of the `MainMenu` toggle bar (`y = 46..70`).
pub const GUI_MAIN_MENU_BAR_TOP_PX: u32 = 46;

/// Top Y coordinate (px) of the `LiveTabletop` toggle bar (`y = 86..110`).
pub const GUI_TABLETOP_BAR_TOP_PX: u32 = 86;

/// Height (px) of the compact `Modes / Politics / Replay` toggle bar.
pub const GUI_TOGGLE_BAR_HEIGHT_PX: u32 = 24;

/// Top Y coordinate (px) of the modal overlay root on `MainMenu` and secondary screens.
pub const GUI_MAIN_MENU_OVERLAY_TOP_PX: u32 = 74;

/// Top Y coordinate (px) of the modal overlay root on `LiveTabletop`.
pub const GUI_TABLETOP_OVERLAY_TOP_PX: u32 = 114;

/// Left X coordinate (px) of the toggle bar and modal overlay root.
pub const GUI_OVERLAY_LEFT_PX: u32 = 12;

/// Width (px) of the desktop modal parity overlay root.
pub const GUI_OVERLAY_WIDTH_PX: u32 = 340;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const GUI_LAYOUT_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer axis-aligned screen rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuiIntRect {
    /// Left edge (px).
    pub x: u32,
    /// Top edge (px).
    pub y: u32,
    /// Rectangle width (px).
    pub width: u32,
    /// Rectangle height (px).
    pub height: u32,
}

impl GuiIntRect {
    /// Constructs a new integer rectangle.
    #[must_use]
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Overflow-safe check confirming `x + width <= vp_w` and `y + height <= vp_h`.
    #[must_use]
    pub const fn fits_within_viewport(self, vp_w: u32, vp_h: u32) -> bool {
        let Some(right) = self.x.checked_add(self.width) else {
            return false;
        };
        let Some(bottom) = self.y.checked_add(self.height) else {
            return false;
        };
        right <= vp_w && bottom <= vp_h
    }

    /// Returns `true` when `self` lies strictly above `below` with zero vertical overlap.
    #[must_use]
    pub const fn is_strictly_above(self, below: Self) -> bool {
        let Some(bottom) = self.y.checked_add(self.height) else {
            return false;
        };
        bottom < below.y
    }
}

/// Pure-integer vertical band specification mirroring `modal_parity_layout_for_screen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuiScreenBandLayout {
    /// Whether the compact `Modes / Politics / Replay` toggle bar is shown on this screen.
    pub bar_visible: bool,
    /// Optional banter ticker band (`Some` on `LiveTabletop` at `y = 54..80`).
    pub banter_band: Option<GuiIntRect>,
    /// Toggle bar rectangle.
    pub bar_rect: GuiIntRect,
    /// Modal overlay top/horizontal anchor rectangle (with `height == 0` placeholder).
    pub overlay_anchor: GuiIntRect,
}

/// Computes the exact pure-integer screen band layout matching `modal_parity_layout_for_screen`.
#[must_use]
pub const fn gui_screen_band_layout_pure(screen: ArenaScreen) -> GuiScreenBandLayout {
    match screen {
        ArenaScreen::MainMenu => GuiScreenBandLayout {
            bar_visible: false,
            banter_band: None,
            bar_rect: GuiIntRect::new(
                GUI_OVERLAY_LEFT_PX,
                GUI_MAIN_MENU_BAR_TOP_PX,
                GUI_OVERLAY_WIDTH_PX,
                GUI_TOGGLE_BAR_HEIGHT_PX,
            ),
            overlay_anchor: GuiIntRect::new(
                GUI_OVERLAY_LEFT_PX,
                GUI_MAIN_MENU_OVERLAY_TOP_PX,
                GUI_OVERLAY_WIDTH_PX,
                0,
            ),
        },
        ArenaScreen::LiveTabletop => GuiScreenBandLayout {
            bar_visible: true,
            banter_band: Some(GuiIntRect::new(
                GUI_OVERLAY_LEFT_PX,
                GUI_BANTER_TICKER_TOP_PX,
                GUI_OVERLAY_WIDTH_PX,
                GUI_BANTER_TICKER_HEIGHT_PX,
            )),
            bar_rect: GuiIntRect::new(
                GUI_OVERLAY_LEFT_PX,
                GUI_TABLETOP_BAR_TOP_PX,
                GUI_OVERLAY_WIDTH_PX,
                GUI_TOGGLE_BAR_HEIGHT_PX,
            ),
            overlay_anchor: GuiIntRect::new(
                GUI_OVERLAY_LEFT_PX,
                GUI_TABLETOP_OVERLAY_TOP_PX,
                GUI_OVERLAY_WIDTH_PX,
                0,
            ),
        },
        ArenaScreen::MultiplayerLobby
        | ArenaScreen::MulliganModal
        | ArenaScreen::MatchSummary
        | ArenaScreen::Deckbuilder => GuiScreenBandLayout {
            bar_visible: false,
            banter_band: None,
            bar_rect: GuiIntRect::new(
                GUI_OVERLAY_LEFT_PX,
                GUI_MAIN_MENU_BAR_TOP_PX,
                GUI_OVERLAY_WIDTH_PX,
                GUI_TOGGLE_BAR_HEIGHT_PX,
            ),
            overlay_anchor: GuiIntRect::new(
                GUI_OVERLAY_LEFT_PX,
                GUI_MAIN_MENU_OVERLAY_TOP_PX,
                GUI_OVERLAY_WIDTH_PX,
                0,
            ),
        },
    }
}

/// Validates strict vertical separation between banter ticker, toggle bar, and modal overlay.
#[must_use]
pub const fn validate_screen_vertical_non_overlap_pure(screen: ArenaScreen) -> bool {
    let layout = gui_screen_band_layout_pure(screen);
    if !layout.bar_rect.is_strictly_above(layout.overlay_anchor) {
        return false;
    }
    if let Some(banter) = layout.banter_band
        && !banter.is_strictly_above(layout.bar_rect)
    {
        return false;
    }
    true
}

/// Clamps any modal rectangle cleanly inside `(vp_w, vp_h)` with overflow-safe integer math.
///
/// Guarantees `out.fits_within_viewport(vp_w, vp_h)` for all possible `u32` inputs.
#[must_use]
pub const fn clamp_modal_rect_to_viewport_pure(
    rect: GuiIntRect,
    vp_w: u32,
    vp_h: u32,
) -> GuiIntRect {
    let x = if rect.x <= vp_w { rect.x } else { vp_w };
    let y = if rect.y <= vp_h { rect.y } else { vp_h };
    let avail_w = vp_w - x;
    let avail_h = vp_h - y;
    let width = if rect.width <= avail_w {
        rect.width
    } else {
        avail_w
    };
    let height = if rect.height <= avail_h {
        rect.height
    } else {
        avail_h
    };
    GuiIntRect::new(x, y, width, height)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_screen_vertical_bands_strictly_non_overlapping() {
        let idx: u8 = kani::any();
        let screen = match idx % 6 {
            0 => ArenaScreen::MainMenu,
            1 => ArenaScreen::MultiplayerLobby,
            2 => ArenaScreen::MulliganModal,
            3 => ArenaScreen::LiveTabletop,
            4 => ArenaScreen::MatchSummary,
            _ => ArenaScreen::Deckbuilder,
        };
        assert!(validate_screen_vertical_non_overlap_pure(screen));
        let layout = gui_screen_band_layout_pure(screen);
        assert!(
            layout
                .bar_rect
                .fits_within_viewport(GUI_REF_VIEWPORT_1280X720_W, GUI_REF_VIEWPORT_1280X720_H)
        );
        assert!(
            layout
                .overlay_anchor
                .fits_within_viewport(GUI_REF_VIEWPORT_1440X900_W, GUI_REF_VIEWPORT_1440X900_H)
        );
    }

    #[kani::proof]
    fn kani_modal_rect_clamp_contained_and_overflow_safe() {
        let x: u32 = kani::any();
        let y: u32 = kani::any();
        let width: u32 = kani::any();
        let height: u32 = kani::any();
        let vp_w: u32 = kani::any();
        let vp_h: u32 = kani::any();
        let clamped =
            clamp_modal_rect_to_viewport_pure(GuiIntRect::new(x, y, width, height), vp_w, vp_h);
        assert!(clamped.fits_within_viewport(vp_w, vp_h));
        assert!(clamped.x <= vp_w);
        assert!(clamped.y <= vp_h);
    }
}
