use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use ef_asset_prompt_forge::{
    AssetDomain, BuildDistributionMode, COMMERCIAL_NARRATOR_FALLBACK_UUID, DomainPromptSpec,
    StyleFusionEngine, WAVE1_DOMAIN_COUNTS, WAVE1_PACK_BRIEF_COUNT, build_wave1_pack_markdown,
    compute_wave1_pack_digest, generate_wave1_prompt_packs, is_valid_sha256_hex, lint_prompt_pack,
    lint_text_clean_room, render_prompt_pack_json, render_prompt_pack_markdown,
    wave1_briefs_by_domain, wave1_lifecycle_registry, wave1_replacement_briefs,
};

fn doc_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/game/REPLACEMENT_ASSET_PROMPT_PACK_V1.md")
}

#[test]
fn wave1_pack_has_50_unique_briefs_across_all_6_domains() {
    let briefs = wave1_replacement_briefs();
    assert_eq!(briefs.len(), WAVE1_PACK_BRIEF_COUNT);
    assert_eq!(briefs.len(), 50);

    let mut ids = BTreeSet::new();
    for brief in &briefs {
        assert!(
            ids.insert(brief.asset_id.clone()),
            "duplicate asset_id '{}'",
            brief.asset_id
        );
    }
    assert_eq!(ids.len(), 50);

    let mut total = 0usize;
    for (domain, expected) in WAVE1_DOMAIN_COUNTS {
        let actual = wave1_briefs_by_domain(domain).len();
        assert_eq!(actual, expected, "count mismatch for domain {domain}");
        total += actual;
    }
    assert_eq!(total, 50);

    let registry = wave1_lifecycle_registry().expect("seed wave1 registry");
    assert_eq!(registry.len(), 50);
    assert!(
        registry
            .evaluate_release_gate(BuildDistributionMode::Dev)
            .allowed
    );
    assert!(
        !registry
            .evaluate_release_gate(BuildDistributionMode::Commercial)
            .allowed
    );
}

#[test]
fn wave1_pack_passes_clean_room_lint_with_zero_violations() {
    let engine = StyleFusionEngine::default();
    let packs = generate_wave1_prompt_packs(&engine).expect("generate wave1 packs");
    assert_eq!(packs.len(), 50);

    let spoiler_token = ["nih", "ilux"].concat();
    for pack in &packs {
        assert!(
            pack.clean_room_lint_passed,
            "lint flag false for {}",
            pack.asset_id
        );
        assert!(
            is_valid_sha256_hex(&pack.determinism_digest),
            "bad digest for {}",
            pack.asset_id
        );
        let report = lint_prompt_pack(pack);
        assert!(
            report.passed && report.violations.is_empty(),
            "lint violations for {}: {:?}",
            pack.asset_id,
            report.violations
        );

        let json = render_prompt_pack_json(pack).expect("json");
        let md = render_prompt_pack_markdown(pack);
        assert!(json.is_ascii(), "non-ASCII JSON for {}", pack.asset_id);
        assert!(md.is_ascii(), "non-ASCII MD for {}", pack.asset_id);
        assert!(lint_text_clean_room("json", &json).is_empty());
        assert!(lint_text_clean_room("md", &md).is_empty());
        assert!(!json.to_ascii_lowercase().contains(&spoiler_token));
        assert!(!md.to_ascii_lowercase().contains(&spoiler_token));
    }

    let doc_md = build_wave1_pack_markdown().expect("build wave1 markdown");
    assert!(doc_md.is_ascii(), "wave1 markdown must be pure ASCII");
    assert!(lint_text_clean_room("wave1_doc", &doc_md).is_empty());
    assert!(!doc_md.to_ascii_lowercase().contains(&spoiler_token));
}

#[test]
fn wave1_garment_and_voice_domain_invariants_hold() {
    let engine = StyleFusionEngine::default();
    let packs = generate_wave1_prompt_packs(&engine).expect("generate wave1 packs");

    let mut deniers = BTreeSet::new();
    let mut saw_lace_cutout = false;
    let mut saw_abyssal_parallax = false;
    let mut saw_sheer_tulle = false;
    let mut saw_gloss_vinyl = false;
    let mut voice_count = 0usize;

    for pack in &packs {
        match &pack.spec {
            DomainPromptSpec::GarmentMaterialPreset(mat) => {
                if let Some(d) = mat.beer_lambert_denier {
                    let _ = deniers.insert(d);
                }
                if mat.lace_alpha_cutout && mat.skindentation_depth_mm >= 1.5 {
                    saw_lace_cutout = true;
                }
                if mat.abyssal_parallax_layers >= 4 {
                    saw_abyssal_parallax = true;
                }
                if mat.sheer_sleeve_falloff >= 0.8 && mat.beer_lambert_denier == Some(18) {
                    saw_sheer_tulle = true;
                }
                if mat.anisotropic_roughness[0] <= 0.1 && mat.metalness_range[1] >= 0.9 {
                    saw_gloss_vinyl = true;
                }
            }
            DomainPromptSpec::VoiceDesignProfile(voice) => {
                voice_count += 1;
                assert_eq!(
                    voice.commercial_narrator_fallback_uuid,
                    COMMERCIAL_NARRATOR_FALLBACK_UUID
                );
                assert!(!voice.non_commercial_clone_allowed);
            }
            _ => {}
        }
    }

    for expected_denier in [15u16, 18, 20, 25, 45, 50] {
        assert!(
            deniers.contains(&expected_denier),
            "missing garment denier regime {expected_denier}D (found: {deniers:?})"
        );
    }
    assert!(saw_lace_cutout, "missing scalloped lace cuff skindentation");
    assert!(saw_abyssal_parallax, "missing abyssal parallax limbs");
    assert!(saw_sheer_tulle, "missing sheer tulle sleeves");
    assert!(saw_gloss_vinyl, "missing glossy crimson vinyl + studs");
    assert_eq!(voice_count, 6);
    assert_eq!(wave1_briefs_by_domain(AssetDomain::CardArt2D).len(), 14);
}

#[test]
fn wave1_pack_digest_is_deterministic_across_runs() {
    let engine = StyleFusionEngine::default();
    let first_packs = generate_wave1_prompt_packs(&engine).expect("first emit");
    let second_packs = generate_wave1_prompt_packs(&engine).expect("second emit");

    let first_digest = compute_wave1_pack_digest(&first_packs).expect("first digest");
    let second_digest = compute_wave1_pack_digest(&second_packs).expect("second digest");
    assert!(is_valid_sha256_hex(&first_digest));
    assert_eq!(first_digest, second_digest);

    let first_md = build_wave1_pack_markdown().expect("first md");
    let second_md = build_wave1_pack_markdown().expect("second md");
    assert_eq!(first_md, second_md);
}

#[test]
fn wave1_markdown_doc_matches_generator_verbatim_and_is_pure_ascii() {
    let path = doc_path();
    let on_disk = fs::read_to_string(&path)
        .unwrap_or_else(|err| {
            panic!("failed to read '{}': {err}", path.display());
        })
        .replace("\r\n", "\n");
    let expected = build_wave1_pack_markdown().expect("build wave1 markdown");

    assert!(
        on_disk.is_ascii(),
        "docs/game/REPLACEMENT_ASSET_PROMPT_PACK_V1.md must be pure ASCII"
    );
    assert_eq!(
        on_disk, expected,
        "docs/game/REPLACEMENT_ASSET_PROMPT_PACK_V1.md is out of sync with build_wave1_pack_markdown()"
    );
}
