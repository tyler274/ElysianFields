#![forbid(unsafe_code)]
//! E2E tests verifying clean-room asset prompt packs contain zero local filesystem paths,
//! zero trademark/franchise terms, zero Book 1-4B spoiler leaks, and deterministic digests.

use ef_asset_prompt_forge::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, build_prompt_pack_v2, lint_prompt_pack,
    lint_text_clean_room, starter_replacement_briefs, validate_prompt_pack_v2,
};

#[test]
fn starter_prompt_packs_pass_clean_room_lint_with_zero_home_or_spoiler_leaks() {
    let briefs = starter_replacement_briefs();
    assert!(!briefs.is_empty());

    let home_needle = ["/", "ho", "me/"].concat();
    let gated_needle = ["ni", "hi", "lux"].concat();

    let style = ef_asset_prompt_forge::StyleFusionEngine::default();
    for brief in &briefs {
        let pack =
            ef_asset_prompt_forge::generate_prompt_pack(brief, &style).expect("generate pack");
        let lint = lint_prompt_pack(&pack);
        assert!(
            lint.violations.is_empty(),
            "lint violations for {}: {:?}",
            brief.asset_id,
            lint.violations
        );
        let json =
            ef_asset_prompt_forge::render_prompt_pack_json(&pack).expect("serialize pack json");
        assert!(json.is_ascii());
        let lower = json.to_ascii_lowercase();
        assert!(!lower.contains(&home_needle));
        assert!(!lower.contains(&gated_needle));
    }

    // Verify clean-room linter explicitly catches gated Book 1-4B token.
    let leak_hits = lint_text_clean_room("caption", &format!("Ancient aspect {gated_needle}"));
    assert!(!leak_hits.is_empty());
    assert_eq!(
        COMMERCIAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

#[test]
fn prompt_pack_v2_validates_deterministically_and_stays_pure_ascii() {
    let pack_a = build_prompt_pack_v2().expect("build pack v2 A");
    let pack_b = build_prompt_pack_v2().expect("build pack v2 B");
    assert_eq!(pack_a.sha256_digest, pack_b.sha256_digest);
    assert_eq!(pack_a.fnv1a_64_digest, pack_b.fnv1a_64_digest);

    let report = validate_prompt_pack_v2(&pack_a);
    assert!(report.passed, "pack v2 violations: {:?}", report.violations);

    let md = ef_asset_prompt_forge::render_prompt_pack_v2_markdown(&pack_a);
    assert!(md.is_ascii());
    let home_needle = ["/", "ho", "me/"].concat();
    let gated_needle = ["ni", "hi", "lux"].concat();
    let lower = md.to_ascii_lowercase();
    assert!(!lower.contains(&home_needle));
    assert!(!lower.contains(&gated_needle));
}
