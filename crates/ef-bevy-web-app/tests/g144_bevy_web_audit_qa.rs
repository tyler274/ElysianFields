#![forbid(unsafe_code)]

use ef_bevy_web_app::{
    ABSOLUTE_MAX_DPR_BPS, DEFAULT_MAX_DPR_BPS, MAX_CANVAS_HEIGHT, MAX_CANVAS_WIDTH,
    MIN_CANVAS_HEIGHT, MIN_CANVAS_WIDTH, WebStorageQuotaLedger, WebViewportDims,
    assert_ascii_hud_label, clamp_dpr_scale_factor, compute_responsive_canvas_size,
    sanitize_ascii_hud_label,
};

#[test]
fn hud_label_assert_rejects_control_chars_and_sanitize_strips_invisible_bidi() {
    for bad in [
        "Title\0Nul",
        "Title\x07Bell",
        "Title\x1bEsc",
        "Title\nNewline",
        "Title\x7fDel",
    ] {
        assert!(
            assert_ascii_hud_label(bad).is_err(),
            "expected control char rejection for {bad:?}"
        );
    }
    assert!(assert_ascii_hud_label("Elysian Fields - Web").is_ok());

    let cleaned = sanitize_ascii_hud_label("A\u{200B}B\u{202E}C\u{00AD}\u{FEFF}\x07\x1b\u{2014}D");
    assert_eq!(cleaned, "ABC-D");
}

#[test]
fn canvas_dpr_and_storage_quota_clamp_non_finite_and_extreme_values() {
    assert!((clamp_dpr_scale_factor(f32::NAN, DEFAULT_MAX_DPR_BPS) - 1.0).abs() < f32::EPSILON);
    assert!(
        (clamp_dpr_scale_factor(f32::INFINITY, DEFAULT_MAX_DPR_BPS) - 1.0).abs() < f32::EPSILON
    );
    assert!((clamp_dpr_scale_factor(-2.0, DEFAULT_MAX_DPR_BPS) - 1.0).abs() < f32::EPSILON);
    assert!((clamp_dpr_scale_factor(99.0, u32::MAX) - 4.0).abs() < f32::EPSILON);
    assert_eq!(ABSOLUTE_MAX_DPR_BPS, 40_000);

    let tiny = compute_responsive_canvas_size(0, 0, 0, 0);
    assert_eq!(tiny.logical_width_px, MIN_CANVAS_WIDTH);
    assert_eq!(tiny.logical_height_px, MIN_CANVAS_HEIGHT);

    let huge = compute_responsive_canvas_size(u32::MAX, u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(huge.backing_width_px, MAX_CANVAS_WIDTH);
    assert_eq!(huge.backing_height_px, MAX_CANVAS_HEIGHT);

    let dims = WebViewportDims::clamped(0, u32::MAX);
    assert!(dims.width >= MIN_CANVAS_WIDTH);
    assert!(dims.height <= 7_680);

    let ledger = WebStorageQuotaLedger::new(u64::MAX);
    assert!(ledger.is_conserved());
    let after = ledger.write_bytes(1_024).expect("write");
    assert!(after.is_conserved());
    assert!(after.free_bytes_checked(2_048).is_err());
}
