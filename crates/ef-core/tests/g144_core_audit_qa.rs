#![forbid(unsafe_code)]

use ef_core::{
    SPOILER_BOOK_5A_INDEX, SplitMix64, constant_power_pan_gains, contains_gated_spoiler,
    fold_confusable_ascii, scrub_gated_spoiler, soft_knee_limit, wav_from_pcm_i16_le,
};

#[test]
fn spoiler_norm_drops_mongolian_vowel_separator_and_invisible_math_operators() {
    for ch in [
        '\u{00AD}', '\u{061C}', '\u{180E}', '\u{200B}', '\u{200F}', '\u{202A}', '\u{202E}',
        '\u{2060}', '\u{2061}', '\u{2062}', '\u{2063}', '\u{2064}', '\u{2065}', '\u{2066}',
        '\u{2069}', '\u{FEFF}',
    ] {
        assert_eq!(fold_confusable_ascii(ch), None);
    }

    let obfuscated = concat!(
        "n\u{180E}i",
        "\u{2061}h\u{2062}i\u{2063}l\u{2064}u\u{2065}x"
    );
    assert!(contains_gated_spoiler(
        obfuscated,
        SPOILER_BOOK_5A_INDEX - 1
    ));
    assert!(!contains_gated_spoiler(obfuscated, SPOILER_BOOK_5A_INDEX));
    let (scrubbed, did_redact) = scrub_gated_spoiler(obfuscated, SPOILER_BOOK_5A_INDEX - 1);
    assert!(did_redact);
    assert!(!contains_gated_spoiler(
        &scrubbed,
        SPOILER_BOOK_5A_INDEX - 1
    ));
}

#[test]
fn pcm_and_prng_handle_non_finite_values_safely() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(soft_knee_limit(bad), 0.0);
        let (l, r) = constant_power_pan_gains(bad);
        assert!(l.is_finite() && r.is_finite());
        assert!((0.0..=1.0).contains(&l));
        assert!((0.0..=1.0).contains(&r));
    }

    let wav = wav_from_pcm_i16_le(&[0, 100, -100], 48_000, 1).expect("valid wav");
    assert_eq!(wav.len(), 44 + 6);

    let mut rng_a = SplitMix64::new(42);
    let mut rng_b = SplitMix64::new(42);
    assert_eq!(rng_a.next_u64(), rng_b.next_u64());
}
