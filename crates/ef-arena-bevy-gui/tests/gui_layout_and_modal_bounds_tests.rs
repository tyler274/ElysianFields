//! Integration tests verifying pure-integer screen-layout non-overlap and modal
//! viewport containment bounds match `modal_parity_layout_for_screen`.

#![forbid(unsafe_code)]

use bevy::ui::Display;
use ef_arena_bevy_gui::modal_parity_panels::modal_parity_layout_for_screen;
use ef_arena_bevy_gui::{
    GUI_BANTER_TICKER_HEIGHT_PX, GUI_BANTER_TICKER_TOP_PX, GUI_LAYOUT_BOUNDS_KANI_HARNESS_COUNT,
    GUI_REF_VIEWPORT_1280X720_H, GUI_REF_VIEWPORT_1280X720_W, GUI_REF_VIEWPORT_1440X900_H,
    GUI_REF_VIEWPORT_1440X900_W, GuiIntRect, clamp_modal_rect_to_viewport_pure,
    gui_screen_band_layout_pure, validate_screen_vertical_non_overlap_pure,
};
use ef_arena_gui_state::ArenaScreen;

#[test]
fn screen_band_layout_matches_runtime_helper_and_never_overlaps() {
    assert_eq!(GUI_LAYOUT_BOUNDS_KANI_HARNESS_COUNT, 2);

    for screen in [
        ArenaScreen::MainMenu,
        ArenaScreen::MultiplayerLobby,
        ArenaScreen::MulliganModal,
        ArenaScreen::LiveTabletop,
        ArenaScreen::MatchSummary,
        ArenaScreen::Deckbuilder,
    ] {
        let layout = gui_screen_band_layout_pure(screen);
        let (runtime_disp, runtime_bar_top, runtime_ov_top) =
            modal_parity_layout_for_screen(screen);

        assert_eq!(
            layout.bar_visible,
            matches!(runtime_disp, Display::Flex),
            "bar visibility mismatch on {screen:?}"
        );
        assert_eq!(layout.bar_rect.y as f32, runtime_bar_top);
        assert_eq!(layout.overlay_anchor.y as f32, runtime_ov_top);
        assert!(validate_screen_vertical_non_overlap_pure(screen));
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

    let live = gui_screen_band_layout_pure(ArenaScreen::LiveTabletop);
    let banter = live.banter_band.expect("LiveTabletop banter band");
    assert_eq!(banter.y, GUI_BANTER_TICKER_TOP_PX);
    assert_eq!(
        banter.y + banter.height,
        GUI_BANTER_TICKER_TOP_PX + GUI_BANTER_TICKER_HEIGHT_PX
    );
    assert!(banter.is_strictly_above(live.bar_rect));
    assert!(live.bar_rect.is_strictly_above(live.overlay_anchor));
}

#[test]
fn clamp_modal_rect_enforces_overflow_safe_viewport_containment() {
    let cases = [
        (GuiIntRect::new(12, 74, 340, 280), 1_280, 720),
        (GuiIntRect::new(12, 114, 340, 800), 1_280, 720),
        (GuiIntRect::new(2_000, 1_500, 500, 500), 1_440, 900),
        (
            GuiIntRect::new(u32::MAX, u32::MAX, u32::MAX, u32::MAX),
            1_280,
            720,
        ),
        (GuiIntRect::new(50, 50, 100, 100), 0, 0),
    ];
    for (rect, vp_w, vp_h) in cases {
        let clamped = clamp_modal_rect_to_viewport_pure(rect, vp_w, vp_h);
        assert!(clamped.fits_within_viewport(vp_w, vp_h));
    }
}
