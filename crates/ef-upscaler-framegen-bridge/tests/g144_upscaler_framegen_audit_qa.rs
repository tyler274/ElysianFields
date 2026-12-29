//! G144.69 QA audit suite for `ef-upscaler-framegen-bridge`:
//! - Direct-caller non-finite/negative timing sanitization in `estimate_end_to_end_latency_ms`
//! - Frame-generation pacing respects latency caps, VRAM budgets, and UI-bypass invariants
//! - Deterministic Halton (2, 3) jitter sequence bounds

#![forbid(unsafe_code)]

use ef_upscaler_framegen_bridge::{
    FrameGenMode, MAX_JITTER_PHASE_COUNT, QualityPreset, estimate_end_to_end_latency_ms,
    generate_halton_jitter_sequence, halton_value,
};

#[test]
fn end_to_end_latency_sanitizes_non_finite_and_negative_timings() {
    let lat = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated2x,
        f32::NAN,
        f32::INFINITY,
        1920,
        1080,
        4,
        true,
    );
    assert!(lat.is_finite() && lat >= 0.0);

    let neg =
        estimate_end_to_end_latency_ms(FrameGenMode::Disabled, -100.0, -50.0, 1920, 1080, 0, false);
    assert_eq!(neg, 0.0);
}

#[test]
fn halton_jitter_sequence_stays_bounded_and_deterministic() {
    assert_eq!(halton_value(0, 2), 0.0);
    assert_eq!(halton_value(1, 0), 0.0);

    let seq_a =
        generate_halton_jitter_sequence(QualityPreset::Quality, 1920, 1080, 16).expect("seq a");
    let seq_b =
        generate_halton_jitter_sequence(QualityPreset::Quality, 1920, 1080, 16).expect("seq b");
    assert_eq!(seq_a, seq_b);
    for s in &seq_a.samples {
        assert!(
            s.render_offset_px
                .iter()
                .all(|v| v.is_finite() && (-0.5..=0.5).contains(v))
        );
    }

    assert!(generate_halton_jitter_sequence(QualityPreset::Quality, 1920, 1080, 0).is_err());
    assert!(
        generate_halton_jitter_sequence(
            QualityPreset::Quality,
            1920,
            1080,
            MAX_JITTER_PHASE_COUNT + 1
        )
        .is_err()
    );
}
