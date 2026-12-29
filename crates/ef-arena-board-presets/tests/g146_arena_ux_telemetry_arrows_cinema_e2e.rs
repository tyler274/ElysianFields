//! G146 E2E coverage for `ef-arena-board-presets`: runtime VRAM tier budgets,
//! reduced-motion wipe enforcement, and deterministic preset showcase parity.

#![forbid(unsafe_code)]

use ef_arena_board_presets::{
    DEFAULT_SLASH_WIPE_MS, RuntimeVramTier, apply_reduced_motion_pure, showcase_arena_board_presets,
};

#[test]
fn board_preset_tier_budgets_and_reduced_motion_hold() {
    assert!(RuntimeVramTier::Mobile.max_vram_mib() <= RuntimeVramTier::WasmWeb.max_vram_mib());
    assert!(RuntimeVramTier::WasmWeb.max_vram_mib() <= RuntimeVramTier::Desktop.max_vram_mib());
    let reduced = apply_reduced_motion_pure(true, u16::MAX, u16::MAX, u16::MAX);
    assert_eq!(reduced.slash_wipe_duration_ms, 0);
    assert_eq!(reduced.parallax_bps, 0);
    assert_eq!(reduced.shake_bps, 0);
    assert_eq!(reduced.flash_opacity_bps, 0);

    let full = apply_reduced_motion_pure(false, u16::MAX, u16::MAX, u16::MAX);
    assert_eq!(full.slash_wipe_duration_ms, DEFAULT_SLASH_WIPE_MS);

    let a = showcase_arena_board_presets();
    let b = showcase_arena_board_presets();
    assert_eq!(a, b);
}
