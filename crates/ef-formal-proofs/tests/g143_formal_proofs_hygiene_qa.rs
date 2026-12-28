//! Regression QA suite for `ef-formal-proofs` verifying zero assumption-escape
//! primitives across `src/*.rs`, exact `#[kani::proof]` harness counts, pure-ASCII
//! source hygiene, and cross-module boundary invariants.

#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_formal_proofs::{
    HAIR_MAX_SEG_UM, HAIR_MIN_SEG_UM, KANI_FV4_HARNESS_COUNT, KANI_FV5_HARNESS_COUNT,
    KANI_FV6_HARNESS_COUNT, KANI_HARNESS_COUNT, MAX_AUDIO_GAIN_BPS, MAX_DAMPING_BPS,
    MAX_HOLO_HITBOX_MM, MIN_HOLO_HITBOX_MM, RATING_CAP, RATING_FLOOR,
    apply_clamped_rating_transfer, ceil_div_checked, clamp_audio_gain_bps, clamp_damping_bps,
    clamp_hair_segment_um, clamp_heist_pct, clamp_holo_hitbox_mm, clamp_rating,
    compress_summon_duration_ms, halve_life_rounded_up, run_formal_proofs_showcase,
    scale_and_limit_audio_sample, subgame_life_loss_rounded_up,
};

#[test]
fn formal_proofs_source_tree_has_zero_assume_escapes_and_exact_harness_counts() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut proof_attr_count = 0usize;
    let mut files_scanned = 0usize;

    for entry in fs::read_dir(&src_dir).expect("read src dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        let content = fs::read_to_string(&path).expect("read rust source");
        assert!(
            content.is_ascii(),
            "source file must be pure ASCII: {path:?}"
        );
        assert!(
            !content.contains(concat!("kani", "::assume")),
            "assumption-escape primitive found in {path:?}"
        );
        proof_attr_count += content
            .lines()
            .filter(|line| line.trim() == "#[kani::proof]")
            .count();
        files_scanned += 1;
    }

    let expected_total = KANI_HARNESS_COUNT
        + KANI_FV4_HARNESS_COUNT
        + KANI_FV5_HARNESS_COUNT
        + KANI_FV6_HARNESS_COUNT;
    assert!(files_scanned >= 7);
    assert_eq!(expected_total, 31);
    assert_eq!(proof_attr_count, expected_total);
}

#[test]
fn formal_proofs_cross_module_models_preserve_bounds_and_showcase_digest() {
    assert_eq!(clamp_rating(0), RATING_FLOOR);
    assert_eq!(clamp_rating(u32::MAX), RATING_CAP);
    let (w, l, _clamped) = apply_clamped_rating_transfer(RATING_CAP, RATING_FLOOR, 500);
    assert!((RATING_FLOOR..=RATING_CAP).contains(&w));
    assert!((RATING_FLOOR..=RATING_CAP).contains(&l));

    assert_eq!(clamp_hair_segment_um(0), HAIR_MIN_SEG_UM);
    assert_eq!(clamp_hair_segment_um(u32::MAX), HAIR_MAX_SEG_UM);
    assert_eq!(clamp_damping_bps(u16::MAX), MAX_DAMPING_BPS);

    assert_eq!(clamp_audio_gain_bps(u16::MAX), MAX_AUDIO_GAIN_BPS);
    let clipped = scale_and_limit_audio_sample(i32::MAX, u16::MAX, 1_000);
    assert!((-1_000..=1_000).contains(&clipped));

    let heist = clamp_heist_pct(u8::MAX);
    assert!((1..=100).contains(&heist));
    assert_eq!(clamp_holo_hitbox_mm(0), MIN_HOLO_HITBOX_MM);
    assert_eq!(clamp_holo_hitbox_mm(u32::MAX), MAX_HOLO_HITBOX_MM);
    assert_eq!(compress_summon_duration_ms(10_000, 50, true), 600);
    assert!(compress_summon_duration_ms(10_000, 50, false) <= 600);

    assert_eq!(halve_life_rounded_up(40), 20);
    assert_eq!(halve_life_rounded_up(41), 20);
    assert_eq!(subgame_life_loss_rounded_up(41), 21);

    assert_eq!(ceil_div_checked(10, 0), None);
    assert_eq!(ceil_div_checked(u32::MAX, 1), Some(u32::MAX));
    assert_eq!(ceil_div_checked(10, 3), Some(4));

    let s1 = run_formal_proofs_showcase();
    let s2 = run_formal_proofs_showcase();
    assert_eq!(s1, s2);
    assert!(s1.all_models_verified);
}
