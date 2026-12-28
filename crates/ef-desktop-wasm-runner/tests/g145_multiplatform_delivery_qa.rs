#![forbid(unsafe_code)]

use ef_desktop_wasm_runner::{
    CANONICAL_WASM_SUBPATH, MAX_CANVAS_DIM, MIN_CANVAS_DIM, clamp_canvas_dim,
    compute_canvas_metrics_clamped, validate_elysianfields_subpath,
};

#[test]
fn desktop_wasm_runner_subpath_and_canvas_bounds_hold() {
    assert!(validate_elysianfields_subpath(CANONICAL_WASM_SUBPATH).is_ok());
    for bad in [
        "/elysianfields/../admin",
        "/elysianfields/%2e%2e",
        "/elysianfields/%00",
        "/elysianfields\\evil",
    ] {
        assert!(validate_elysianfields_subpath(bad).is_err());
    }

    assert_eq!(clamp_canvas_dim(0), MIN_CANVAS_DIM);
    assert_eq!(clamp_canvas_dim(u32::MAX), MAX_CANVAS_DIM);
    let metrics = compute_canvas_metrics_clamped(1920, 1080, 20_000);
    assert!(metrics.logical_width >= MIN_CANVAS_DIM);
    assert!(metrics.physical_width <= MAX_CANVAS_DIM);
}
