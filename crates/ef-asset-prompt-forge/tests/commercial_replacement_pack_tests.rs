//! Integration tests for the clean-room commercial replacement prompt pack.

use std::collections::BTreeSet;

use ef_asset_prompt_forge::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, MAX_REPLACEMENT_PROMPT_CHARS, ReplacementAssetCategory,
    ReplacementPackError, bounded_char_len, build_commercial_replacement_pack,
    is_entry_commercial_permitted, verify_commercial_replacement_pack,
};

#[test]
fn replacement_pack_covers_all_domains_and_passes_verification() {
    let p1 = build_commercial_replacement_pack();
    let p2 = build_commercial_replacement_pack();
    assert_eq!(p1, p2);
    assert!(p1.all_commercial_safe);
    assert_eq!(p1.entries.len(), 12);
    assert_eq!(p1.pack_digest_hex.len(), 16);
    assert!(verify_commercial_replacement_pack(&p1).is_ok());

    let categories: BTreeSet<ReplacementAssetCategory> =
        p1.entries.iter().map(|e| e.category).collect();
    assert_eq!(categories.len(), 4);

    for e in &p1.entries {
        assert!(e.flags.commercial_safe);
        assert!(!e.flags.non_commercial_only);
        assert!(e.prompt_text.chars().count() <= MAX_REPLACEMENT_PROMPT_CHARS);
        assert_eq!(e.narrator_fallback_uuid, COMMERCIAL_NARRATOR_FALLBACK_UUID);
    }
}

#[test]
fn verification_fails_closed_on_non_commercial_flag_or_length_overflow() {
    let mut bad_flag = build_commercial_replacement_pack();
    bad_flag.entries[0].flags.non_commercial_only = true;
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_flag),
        Err(ReplacementPackError::NotCommercialSafe { .. })
    ));

    let mut too_long = build_commercial_replacement_pack();
    too_long.entries[0].prompt_text = "x".repeat(MAX_REPLACEMENT_PROMPT_CHARS + 1);
    assert!(matches!(
        verify_commercial_replacement_pack(&too_long),
        Err(ReplacementPackError::InvalidPromptLength { .. })
    ));

    let mut bad_uuid = build_commercial_replacement_pack();
    bad_uuid.entries[0].narrator_fallback_uuid = String::new();
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_uuid),
        Err(ReplacementPackError::MissingFallbackUuid { .. })
    ));

    assert!(!is_entry_commercial_permitted(true, true));
    assert!(!is_entry_commercial_permitted(false, false));
    assert!(is_entry_commercial_permitted(true, false));
    assert_eq!(bounded_char_len(500, 360), 360);
    assert_eq!(bounded_char_len(120, 360), 120);
}
