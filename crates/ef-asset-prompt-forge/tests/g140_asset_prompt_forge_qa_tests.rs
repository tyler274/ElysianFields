//! Integration QA tests for `ef-asset-prompt-forge` covering deterministic
//! Wave 1 and Pack V2 prompt generation, clean-room and spoiler-firewall
//! linting, commercial parity checks, and style-fusion bounds.

#![forbid(unsafe_code)]

use ef_asset_prompt_forge::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, MAX_PARITY_PROMPT_BYTES, PACK_V2_TOTAL_COUNT,
    PARITY_AUDIT_KANI_HARNESS_COUNT, PARITY_COVERAGE_FULL_BPS, StyleFusionEngine, StyleWeights,
    WAVE1_PACK_BRIEF_COUNT, build_commercial_replacement_pack, build_prompt_pack_v2,
    compute_coverage_bps_pure, compute_prompt_pack_v2_digests, compute_wave1_pack_digest,
    generate_wave1_prompt_packs, is_commercial_parity_ready_pure, is_valid_sha256_hex,
    lint_text_clean_room, render_prompt_pack_v2_json, render_prompt_pack_v2_markdown,
    render_wave1_pack_markdown, sha256_hex, starter_lifecycle_registry, starter_replacement_briefs,
    validate_printable_ascii_prompt, validate_prompt_pack_v2, verify_commercial_replacement_pack,
    wave1_replacement_briefs,
};

#[test]
fn wave1_and_pack_v2_generation_determinism_and_validation() {
    let engine = StyleFusionEngine::with_min_active_weight(0.05).expect("style fusion engine");
    assert_eq!(wave1_replacement_briefs().len(), WAVE1_PACK_BRIEF_COUNT);
    let wave1_a = generate_wave1_prompt_packs(&engine).expect("wave1 A");
    let wave1_b = generate_wave1_prompt_packs(&engine).expect("wave1 B");
    assert_eq!(wave1_a.len(), WAVE1_PACK_BRIEF_COUNT);
    assert_eq!(wave1_b.len(), WAVE1_PACK_BRIEF_COUNT);

    let digest_a = compute_wave1_pack_digest(&wave1_a).expect("digest A");
    let digest_b = compute_wave1_pack_digest(&wave1_b).expect("digest B");
    assert_eq!(digest_a, digest_b);
    assert!(is_valid_sha256_hex(&digest_a));

    let wave1_md = render_wave1_pack_markdown(&wave1_a).expect("wave1 markdown");
    assert!(wave1_md.is_ascii());

    let p2_a = build_prompt_pack_v2().expect("pack v2 A");
    let p2_b = build_prompt_pack_v2().expect("pack v2 B");
    assert_eq!(p2_a, p2_b);
    let report = validate_prompt_pack_v2(&p2_a);
    assert!(report.passed);
    assert_eq!(report.total_items, PACK_V2_TOTAL_COUNT);
    assert!(report.violations.is_empty());

    let d1 = compute_prompt_pack_v2_digests(&p2_a).expect("digests A");
    let d2 = compute_prompt_pack_v2_digests(&p2_b).expect("digests B");
    assert_eq!(d1, d2);
    let p2_json = render_prompt_pack_v2_json(&p2_a).expect("pack v2 json");
    let p2_md = render_prompt_pack_v2_markdown(&p2_a);
    assert!(p2_json.is_ascii());
    assert!(p2_md.is_ascii());
}

#[test]
fn clean_room_and_spoiler_firewall_reject_gated_and_non_ascii_text() {
    const {
        assert!(PARITY_AUDIT_KANI_HARNESS_COUNT == 2);
        assert!(PARITY_COVERAGE_FULL_BPS == 10_000);
    }

    let clean = "Original brass lantern suspended above a quiet slate tabletop.";
    assert!(lint_text_clean_room("prompt", clean).is_empty());
    assert!(validate_printable_ascii_prompt(clean).is_ok());

    let gated = format!("Study portrait of {}", concat!("ni", "hi", "lux"));
    assert!(!lint_text_clean_room("prompt", &gated).is_empty());

    assert!(validate_printable_ascii_prompt("").is_err());
    assert!(validate_printable_ascii_prompt("   \t  ").is_err());
    assert!(validate_printable_ascii_prompt("Non-ASCII \u{2014} dash").is_err());
    let oversized = "a".repeat(MAX_PARITY_PROMPT_BYTES + 1);
    assert!(validate_printable_ascii_prompt(&oversized).is_err());

    assert!(is_commercial_parity_ready_pure(4, 4, 0));
    assert!(!is_commercial_parity_ready_pure(3, 4, 0));
    assert!(!is_commercial_parity_ready_pure(4, 4, 1));
    assert_eq!(compute_coverage_bps_pure(0, 0), PARITY_COVERAGE_FULL_BPS);
    assert_eq!(compute_coverage_bps_pure(3, 4), 7_500);
    assert_eq!(compute_coverage_bps_pure(5, 4), PARITY_COVERAGE_FULL_BPS);
}

#[test]
fn starter_lifecycle_registry_commercial_gate_and_style_fusion_bounds() {
    let briefs = starter_replacement_briefs();
    let registry = starter_lifecycle_registry().expect("starter lifecycle registry");
    assert!(!briefs.is_empty());
    assert!(registry.records().next().is_some());

    let comm_pack = build_commercial_replacement_pack();
    assert!(comm_pack.all_commercial_safe);
    assert!(verify_commercial_replacement_pack(&comm_pack).is_ok());
    for entry in &comm_pack.entries {
        assert_eq!(
            entry.narrator_fallback_uuid,
            COMMERCIAL_NARRATOR_FALLBACK_UUID
        );
        assert!(entry.prompt_text.is_ascii());
    }

    let sample_sha = sha256_hex(b"prompt-forge-qa");
    assert!(is_valid_sha256_hex(&sample_sha));
    assert!(!is_valid_sha256_hex("SHORT"));

    let engine = StyleFusionEngine::with_min_active_weight(0.05).expect("engine");
    let valid_weights = StyleWeights::new(1.0, 2.0, 1.0, 0.5, 0.5).expect("valid weights");
    let profile = engine.blend(&valid_weights).expect("valid blend");
    assert!((profile.normalized.sum() - 1.0).abs() < 1.0e-5);

    let zero_weights = StyleWeights {
        cosmic_rail: 0.0,
        resonant_kinetic: 0.0,
        victorian_noir: 0.0,
        elemental_rift: 0.0,
        urban_tactile: 0.0,
    };
    assert!(engine.blend(&zero_weights).is_err());
}
