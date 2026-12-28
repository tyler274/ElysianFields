//! G146.79 E2E tests for `ef-core`.
//!
//! Covers control/invisible/bidi rejection in typed IDs, subpath and loopback
//! override hardening (`blob:`, `%25`, `%3a`, `%40`, invisible/bidi), spoiler
//! confusable normalization, non-finite PCM limiting/panning, and SplitMix64
//! determinism.

#![forbid(unsafe_code)]

use ef_core::{
    IdError, LoopbackApiOverride, PhysicianId, SPOILER_BOOK_5A_INDEX, SplitMix64, Subpath,
    SubpathError, WorkspaceId, constant_power_pan_gains, contains_gated_spoiler,
    scrub_gated_spoiler, soft_knee_limit, wav_from_pcm_i16_le,
};

#[test]
fn typed_ids_subpaths_and_loopback_reject_invisible_bidi_and_encoded_attacks() {
    for bad in ["\u{200B}\u{202E}", "\u{FEFF}\x00"] {
        assert_eq!(
            WorkspaceId::new(bad),
            Err(IdError::Empty {
                kind: "WorkspaceId"
            })
        );
    }
    for bad in ["dr\u{202E}1", "dr\u{200B}1", "dr\u{00AD}1", "dr\x1b1"] {
        assert_eq!(
            PhysicianId::new(bad),
            Err(IdError::ControlCharacter {
                kind: "PhysicianId"
            })
        );
    }

    for bad_api in [
        "http://127.0.0.1:8080\u{202E}",
        "http://127.0.0.1:8080/\u{200B}",
        "http://127.0.0.1:8080/%3a",
        "http://127.0.0.1:8080/%40",
        "http://127.0.0.1:8080/%252e",
    ] {
        assert_eq!(
            LoopbackApiOverride::parse(bad_api),
            Err(SubpathError::NonLoopbackOverrideRejected),
            "expected rejection for {bad_api:?}"
        );
    }

    assert_eq!(
        Subpath::resolve_asset("blob:https://example.invalid/x"),
        Err(SubpathError::ExternalUrlNotAllowed)
    );
    assert_eq!(
        Subpath::resolve_asset("a\u{202E}b.js"),
        Err(SubpathError::InvalidCharacters)
    );
    for bad_rel in ["a%2fb.js", "a%00b.js", "a%25b.js", "a%3ab.js", "a%40b.js"] {
        assert_eq!(
            Subpath::resolve_asset(bad_rel),
            Err(SubpathError::PathTraversal),
            "expected traversal rejection for {bad_rel:?}"
        );
    }
}

#[test]
fn core_spoiler_pcm_and_prng_invariants_hold() {
    let obfuscated =
        "\u{1D40D}\u{1D422}\u{200B}\u{1D421}\u{0301}\u{1D422}\u{1D425}\u{1D42E}\u{1D431}";
    assert!(contains_gated_spoiler(
        obfuscated,
        SPOILER_BOOK_5A_INDEX - 1
    ));
    assert!(!contains_gated_spoiler(obfuscated, SPOILER_BOOK_5A_INDEX));
    let (_, redacted) = scrub_gated_spoiler(obfuscated, SPOILER_BOOK_5A_INDEX - 1);
    assert!(redacted);

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e25, -1e25] {
        assert!(soft_knee_limit(bad).is_finite());
        let (l, r) = constant_power_pan_gains(bad);
        assert!(l.is_finite() && r.is_finite());
        assert!((0.0..=1.0).contains(&l) && (0.0..=1.0).contains(&r));
    }
    assert_eq!(
        wav_from_pcm_i16_le(&[0, -1, 1], 48_000, 1)
            .expect("wav")
            .len(),
        50
    );

    let mut a = SplitMix64::new(99);
    let mut b = SplitMix64::new(99);
    assert_eq!(a.next_u64(), b.next_u64());
}
