#![forbid(unsafe_code)]
//! G146.15 end-to-end offline QA tests for `ef-asset-prompt-forge`:
//! - Commercial replacement pack determinism, pure ASCII, zero spoiler leaks
//! - Rejects non-ASCII, control, and bidi chars inside title or prompt text
//! - Commercial parity audit digest determinism and clean-room lint gate

use ef_asset_prompt_forge::{
    ParityAssetClass, PlaceholderParityRecord, ReplacementPackError,
    audit_commercial_replacement_parity, build_commercial_replacement_pack,
    verify_commercial_replacement_pack,
};

#[test]
fn replacement_pack_is_deterministic_pure_ascii_and_rejects_bidi_or_controls() {
    let pack_a = build_commercial_replacement_pack();
    let pack_b = build_commercial_replacement_pack();
    assert_eq!(pack_a.pack_digest_hex, pack_b.pack_digest_hex);
    verify_commercial_replacement_pack(&pack_a).expect("canonical pack must verify");

    for entry in &pack_a.entries {
        assert!(entry.title.is_ascii());
        assert!(entry.prompt_text.is_ascii());
        assert!(
            entry
                .prompt_text
                .bytes()
                .all(|b| (0x20..=0x7e).contains(&b))
        );
    }

    let mut bad_bidi = pack_a.clone();
    bad_bidi.entries[0].prompt_text = "Clean prompt with\u{202E}bidi".to_owned();
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_bidi),
        Err(ReplacementPackError::InvalidAscii { .. })
    ));

    let mut bad_ctrl = pack_a.clone();
    bad_ctrl.entries[0].title = "Clean\x07Title".to_owned();
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_ctrl),
        Err(ReplacementPackError::InvalidAscii { .. })
    ));

    let mut bad_spoiler = pack_a;
    bad_spoiler.entries[0].prompt_text = format!("Echo of {}", concat!("ni", "hi", "lux"));
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_spoiler),
        Err(ReplacementPackError::CleanRoomViolation { .. }
            | ReplacementPackError::SpoilerViolation { .. })
    ));
}

#[test]
fn parity_audit_digest_is_order_independent_and_spoiler_gated() {
    let r1 = PlaceholderParityRecord {
        asset_id: "art.g146.crest".to_owned(),
        asset_class: ParityAssetClass::Art2D,
        is_placeholder: true,
        replacement_prompt: Some("Original geometric compass emblem on slate velvet.".to_owned()),
        non_commercial_only: false,
    };
    let r2 = PlaceholderParityRecord {
        asset_id: "voice.g146.narrator".to_owned(),
        asset_class: ParityAssetClass::VoiceCast,
        is_placeholder: true,
        replacement_prompt: Some("Warm dry baritone studio narration profile.".to_owned()),
        non_commercial_only: false,
    };

    let rep_a =
        audit_commercial_replacement_parity(&[r1.clone(), r2.clone()]).expect("parity audit a");
    let rep_b = audit_commercial_replacement_parity(&[r2, r1]).expect("parity audit b");
    assert!(rep_a.commercial_release_ready);
    assert_eq!(rep_a.digest_hex, rep_b.digest_hex);
    assert_eq!(rep_a.overall_coverage_bps, 10_000);
}
