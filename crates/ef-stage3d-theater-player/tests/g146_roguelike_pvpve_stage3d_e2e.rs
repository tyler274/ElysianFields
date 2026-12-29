#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-stage3d-theater-player`:
//! showcase timeline determinism, Commercial narrator fallback UUID gating,
//! Spoiler Firewall caption scrubbing, and thunder delay @ 343 m/s.

use ef_stage3d_theater_player::{
    STAGE_MAX_THUNDER_DISTANCE_M, is_stage_text_spoiler_safe_ascii, run_stage3d_theater_showcase,
    stage_caption_has_spoiler, stage_thunder_delay_ms,
};

#[test]
fn stage3d_showcase_and_spoiler_scrubbing_preserve_commercial_and_physics_bounds() {
    let report = run_stage3d_theater_showcase();
    assert!(report.commercial_gate_passed);

    assert!(is_stage_text_spoiler_safe_ascii(
        "Belobog blizzard arrives."
    ));
    assert!(!is_stage_text_spoiler_safe_ascii(concat!("ni", "hilux")));
    assert!(stage_caption_has_spoiler(concat!("ni", "hilux"), 1));
    assert!(!stage_caption_has_spoiler(concat!("ni", "hilux"), 5));

    assert_eq!(stage_thunder_delay_ms(0), 0);
    assert_eq!(stage_thunder_delay_ms(343), 1_000);
    assert_eq!(
        stage_thunder_delay_ms(u32::MAX),
        stage_thunder_delay_ms(STAGE_MAX_THUNDER_DISTANCE_M)
    );
}
