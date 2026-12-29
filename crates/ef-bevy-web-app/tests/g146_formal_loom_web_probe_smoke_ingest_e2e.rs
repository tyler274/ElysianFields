//! G146 E2E coverage for `ef-bevy-web-app`: DPR clamping on extreme/non-finite
//! inputs and HUD label invisible/BiDi/control stripping.

#![forbid(unsafe_code)]

use ef_bevy_web_app::{clamp_dpr_scale_factor, sanitize_ascii_hud_label};

#[test]
fn bevy_web_app_clamps_dpr_and_sanitizes_hud_labels() {
    let nan_dpr = clamp_dpr_scale_factor(f32::NAN, 20_000);
    assert!(nan_dpr.is_finite() && nan_dpr >= 1.0);
    let huge_dpr = clamp_dpr_scale_factor(f32::MAX, 20_000);
    assert!(huge_dpr.is_finite() && huge_dpr <= 2.0 + f32::EPSILON);

    assert_eq!(
        sanitize_ascii_hud_label("Turn\u{200B} 1\u{202E}\x07\u{FEFF}"),
        "Turn 1"
    );
}
