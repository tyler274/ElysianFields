#![forbid(unsafe_code)]

//! G144 QA suite verifying audio stem sample-rate/duration clamping, XML 1.0
//! control-char stripping, and path-traversal sanitization in `ef-card-assets`.

use ef_card_assets::{
    MAX_AUDIO_SAMPLE_RATE_HZ, MAX_SFX_DURATION_MS, build_audio_graph, penacony_asset_inputs,
    render_card_svg, sanitize_card_id,
};

#[test]
fn build_audio_graph_clamps_extreme_rate_and_duration_bounds() {
    let inputs = penacony_asset_inputs();
    let sample = vec![inputs[0].clone()];

    let (stems, _) = build_audio_graph("../PEN/Set", &sample, u32::MAX, u32::MAX);
    assert!(!stems.is_empty());
    let expected_frames =
        (u64::from(MAX_AUDIO_SAMPLE_RATE_HZ) * u64::from(MAX_SFX_DURATION_MS)) / 1_000;
    for stem in &stems {
        assert_eq!(stem.sample_rate_hz, MAX_AUDIO_SAMPLE_RATE_HZ);
        if stem.loop_start_frame.is_none() {
            assert_eq!(stem.frame_count, expected_frames);
        }
        assert!(stem.id.is_ascii());
        assert!(!stem.id.contains(".."));
    }
}

#[test]
fn card_svg_strips_xml10_control_chars_and_sanitizes_traversal_ids() {
    let inputs = penacony_asset_inputs();
    let mut dirty = inputs[0].clone();
    dirty.spec.name = "A\0stra\x07l \x0b<Edge>\x1f".to_owned();

    let svg = render_card_svg(&dirty);
    assert!(svg.contains("<title>Astra"));
    assert!(svg.contains("&lt;Edge&gt;</title>"));
    assert!(!svg.contains('\0'));
    assert!(!svg.contains('\x07'));
    assert!(!svg.contains('\x0b'));
    assert!(!svg.contains('\x1f'));

    for raw in [
        "../../../etc/passwd",
        "..\\..\\windows\\system32",
        "\0\x01\x02///...",
    ] {
        let safe = sanitize_card_id(raw);
        assert!(!safe.is_empty());
        assert!(!safe.contains(".."));
        assert!(!safe.contains('/'));
        assert!(!safe.contains('\\'));
        assert!(
            safe.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }
}
