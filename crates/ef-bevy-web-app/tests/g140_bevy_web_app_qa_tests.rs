#![forbid(unsafe_code)]

//! Integration QA covering Bevy Web WASM app configuration validation,
//! responsive canvas and DPR clamping, primary window mount settings,
//! viewport/storage quota conservation, and headless bootstrap invariants.

use ef_bevy_web_app::{
    ABSOLUTE_MAX_DPR_BPS, BevyWebAppConfig, BevyWebAppError, DEFAULT_CANVAS_SELECTOR,
    DEFAULT_MAX_DPR_BPS, DEFAULT_MIN_DPR_BPS, DEFAULT_STORAGE_QUOTA_BYTES, MAX_CANVAS_HEIGHT,
    MAX_CANVAS_WIDTH, MAX_STORAGE_QUOTA_BYTES, MAX_WEB_VIEWPORT_DIM, MIN_CANVAS_HEIGHT,
    MIN_CANVAS_WIDTH, MIN_WEB_VIEWPORT_DIM, PlatformTarget, WebRenderBackend,
    WebStorageQuotaLedger, WebViewportDims, WebViewportStorageError, assert_ascii_hud_label,
    build_headless_web_app, clamp_dpr_bps, clamp_dpr_scale_factor, clamp_storage_quota_bytes,
    clamp_web_viewport_dim, compute_responsive_canvas_size, configure_primary_window,
    sanitize_ascii_hud_label, validate_storage_ledger,
};

#[test]
fn config_validation_mount_selector_and_ascii_labels_fail_closed() {
    let web_cfg = BevyWebAppConfig::browser_wasm_solo();
    assert_eq!(web_cfg.platform, PlatformTarget::BrowserWasm);
    assert_eq!(web_cfg.canvas_selector, DEFAULT_CANVAS_SELECTOR);
    assert_eq!(web_cfg.canvas_element_id(), "bevy-canvas");
    assert!(web_cfg.validate().is_ok());

    let mut bad_title = web_cfg.clone();
    bad_title.title = "   ".to_owned();
    assert!(matches!(
        bad_title.validate(),
        Err(BevyWebAppError::InvalidConfig(_))
    ));

    let mut non_ascii_title = web_cfg.clone();
    non_ascii_title.title = "Elysian \u{2014} Web".to_owned();
    assert!(matches!(
        non_ascii_title.validate(),
        Err(BevyWebAppError::InvalidConfig(_))
    ));
    assert_eq!(
        sanitize_ascii_hud_label("Elysian \u{2014} Web \u{2605}"),
        "Elysian - Web ?"
    );
    assert!(assert_ascii_hud_label("Elysian - Web").is_ok());

    let mut bad_selector = web_cfg.clone();
    bad_selector.canvas_selector = "bevy-canvas".to_owned();
    assert!(matches!(
        bad_selector.validate(),
        Err(BevyWebAppError::InvalidConfig(_))
    ));

    let mut bad_dims = web_cfg.clone();
    bad_dims.width = 0;
    assert!(matches!(
        bad_dims.validate(),
        Err(BevyWebAppError::InvalidConfig(_))
    ));

    let mut bad_dpr = web_cfg;
    bad_dpr.max_dpr_bps = ABSOLUTE_MAX_DPR_BPS + 1;
    assert!(matches!(
        bad_dpr.validate(),
        Err(BevyWebAppError::InvalidConfig(_))
    ));

    for backend in [
        WebRenderBackend::WebGl2,
        WebRenderBackend::WebGpu,
        WebRenderBackend::Headless,
    ] {
        let profile = backend.safety_profile();
        assert!(backend.label().is_ascii() && backend.hud_label().is_ascii());
        assert!(profile.hud_label.is_ascii());
        assert!(profile.max_texture_dimension_2d >= 2048);
    }
    assert!(
        WebRenderBackend::WebGl2
            .safety_profile()
            .requires_aces_fitted_tonemapping
    );
    assert!(
        !WebRenderBackend::WebGl2
            .safety_profile()
            .allows_storage_textures
    );
}

#[test]
fn responsive_canvas_dpr_and_primary_window_mount_stay_bounded() {
    assert_eq!(clamp_dpr_bps(0, DEFAULT_MAX_DPR_BPS), DEFAULT_MIN_DPR_BPS);
    assert_eq!(
        clamp_dpr_bps(u32::MAX, DEFAULT_MAX_DPR_BPS),
        DEFAULT_MAX_DPR_BPS
    );
    assert!((clamp_dpr_scale_factor(f32::NAN, DEFAULT_MAX_DPR_BPS) - 1.0).abs() <= f32::EPSILON);
    assert!((clamp_dpr_scale_factor(-2.0, DEFAULT_MAX_DPR_BPS) - 1.0).abs() <= f32::EPSILON);
    assert!((clamp_dpr_scale_factor(9.0, DEFAULT_MAX_DPR_BPS) - 2.0).abs() <= f32::EPSILON);

    let tiny = compute_responsive_canvas_size(0, 0, 5_000, DEFAULT_MAX_DPR_BPS);
    assert_eq!(tiny.logical_width_px, MIN_CANVAS_WIDTH);
    assert_eq!(tiny.logical_height_px, MIN_CANVAS_HEIGHT);
    assert_eq!(tiny.dpr_bps, DEFAULT_MIN_DPR_BPS);

    let huge = compute_responsive_canvas_size(9_999, 9_999, 30_000, ABSOLUTE_MAX_DPR_BPS);
    assert_eq!(huge.logical_width_px, MAX_CANVAS_WIDTH);
    assert_eq!(huge.logical_height_px, MAX_CANVAS_HEIGHT);
    assert!(huge.backing_width_px <= MAX_CANVAS_WIDTH);
    assert!(huge.backing_height_px <= MAX_CANVAS_HEIGHT);

    let web_cfg = BevyWebAppConfig::browser_wasm_solo();
    let web_win = configure_primary_window(&web_cfg);
    assert_eq!(web_win.canvas.as_deref(), Some(DEFAULT_CANVAS_SELECTOR));
    assert!(web_win.fit_canvas_to_parent);
    assert!(web_win.prevent_default_event_handling);
    assert_eq!(web_win.title, web_cfg.title);

    let mobile_cfg = BevyWebAppConfig::mobile_touch_default();
    let mobile_win = configure_primary_window(&mobile_cfg);
    assert!(!mobile_win.decorations);
    assert!(mobile_win.prevent_default_event_handling);
}

#[test]
fn viewport_storage_quota_conservation_and_headless_bootstrap_hold() {
    assert_eq!(clamp_web_viewport_dim(0), MIN_WEB_VIEWPORT_DIM);
    assert_eq!(clamp_web_viewport_dim(u32::MAX), MAX_WEB_VIEWPORT_DIM);
    assert_eq!(
        WebViewportDims::validate(MIN_WEB_VIEWPORT_DIM - 1, 720),
        Err(WebViewportStorageError::ViewportDimensionOutOfRange {
            width: MIN_WEB_VIEWPORT_DIM - 1,
            height: 720,
        })
    );
    let clamped = WebViewportDims::clamped(1_318, 768);
    assert_eq!(clamped.pixel_count_u64(), 1_318 * 768);

    assert_eq!(clamp_storage_quota_bytes(u64::MAX), MAX_STORAGE_QUOTA_BYTES);
    let ledger = WebStorageQuotaLedger::new(DEFAULT_STORAGE_QUOTA_BYTES);
    assert!(ledger.is_conserved());
    let after_write = ledger.write_bytes(1_024).expect("write 1024 bytes");
    assert!(after_write.is_conserved());
    assert_eq!(after_write.used_bytes, 1_024);
    assert_eq!(after_write.free_bytes, DEFAULT_STORAGE_QUOTA_BYTES - 1_024);
    assert!(matches!(
        after_write.free_bytes_checked(2_048),
        Err(WebViewportStorageError::StorageReleaseUnderflow { .. })
    ));
    let after_free = after_write.free_bytes_checked(1_024).expect("free 1024");
    assert_eq!(after_free, ledger);
    assert!(matches!(
        ledger.write_bytes(DEFAULT_STORAGE_QUOTA_BYTES + 1),
        Err(WebViewportStorageError::StorageInsufficientSpace { .. })
    ));
    assert!(matches!(
        validate_storage_ledger(1, 2, 4),
        Err(WebViewportStorageError::StorageConservationMismatch { .. })
    ));
    assert!(matches!(
        validate_storage_ledger(u64::MAX, 1, MAX_STORAGE_QUOTA_BYTES),
        Err(WebViewportStorageError::StorageUsageOverflow)
    ));

    let mut app =
        build_headless_web_app(BevyWebAppConfig::browser_wasm_solo()).expect("build headless app");
    app.update();
    app.update();
}
