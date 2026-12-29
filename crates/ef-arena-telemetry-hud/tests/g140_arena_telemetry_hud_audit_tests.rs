#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_arena_telemetry_hud::{
    AccessibilityError, ColorVisionProfile, MAX_TELEMETRY_WINDOW_CAP, MIN_TELEMETRY_WINDOW_CAP,
    TelemetryFrameSample, TelemetryRingWindow, build_arena_telemetry_hud, parse_hex_rgb,
};

#[test]
fn parse_hex_rgb_rejects_multibyte_utf8_and_signed_pairs_without_panic() {
    for bad in [
        "#\u{00E9}abcd",
        "#\u{4E2D}ab",
        "#+1+2+3",
        "#-10000",
        "#12345",
        "1234567",
    ] {
        assert_eq!(
            parse_hex_rgb(bad),
            Err(AccessibilityError::InvalidHexColor {
                hex: bad.to_owned(),
            }),
            "expected InvalidHexColor for `{bad}`"
        );
    }
    assert_eq!(parse_hex_rgb("#0A1bFF"), Ok((0x0A, 0x1B, 0xFF)));
}

#[test]
fn deserialized_ring_window_with_zero_or_huge_cap_never_panics() {
    let raw_zero = r#"{"cap":0,"write_cursor":9,"total_recorded":0,"samples":[]}"#;
    let mut win_zero: TelemetryRingWindow =
        serde_json::from_str(raw_zero).expect("deserialize zero-cap window");
    win_zero.push_sample(TelemetryFrameSample {
        frame_time_us: 16_000,
        draw_calls: 100,
    });
    assert_eq!(win_zero.cap(), MIN_TELEMETRY_WINDOW_CAP);
    assert_eq!(win_zero.len(), MIN_TELEMETRY_WINDOW_CAP);

    let raw_huge = r#"{"cap":999999,"write_cursor":0,"total_recorded":0,"samples":[]}"#;
    let mut win_huge: TelemetryRingWindow =
        serde_json::from_str(raw_huge).expect("deserialize huge-cap window");
    for i in 0..(MAX_TELEMETRY_WINDOW_CAP + 10) {
        win_huge.push_sample(TelemetryFrameSample {
            frame_time_us: i as u32,
            draw_calls: 10,
        });
    }
    assert_eq!(win_huge.cap(), MAX_TELEMETRY_WINDOW_CAP);
    assert_eq!(win_huge.len(), MAX_TELEMETRY_WINDOW_CAP);
}

#[test]
fn critical_hesitation_headline_is_pure_ascii() {
    let report = build_arena_telemetry_hud(ColorVisionProfile::Standard, 1_000, 90)
        .expect("critical hesitation report");
    for hint in &report.hud_lod_telemetry.hint_priority_queue {
        assert!(
            hint.headline.is_ascii(),
            "non-ASCII headline detected: {:?}",
            hint.headline
        );
    }
}

#[test]
fn telemetry_hud_source_files_are_strictly_pure_ascii() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = fs::read_dir(&src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs source");
            assert!(
                content.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}
