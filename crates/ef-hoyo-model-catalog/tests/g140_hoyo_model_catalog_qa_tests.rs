#![forbid(unsafe_code)]

//! Integration QA covering offline HoYoverse model catalog indexing determinism,
//! rigging/hosiery/garter/abyssal capability tags, Commercial replacement gating,
//! and fail-closed validation on invalid or missing inputs.

use std::path::Path;

use ef_hoyo_model_catalog::{
    BENCHMARK_SEMANTIC_TAGS, CatalogIndexOptions, CharacterRigArchetype, CommercialReplacementSpec,
    GameId, GarterAnchorSpec, GarterRigViolation, JiggleSpringSpec, MAX_GARTER_TENSION_BPS,
    MAX_SKINDENTATION_UM, MIN_SPRING_DAMPING_BPS, PmxDistributionProfile, RigCapabilityFlags,
    SemanticTag, archetype_preset, audit_skindentation_and_garter_rig, classify_bone,
    classify_material, index_mirror, normalize_viewer_slug, parse_catalog_json, parse_pmx,
    relaxed_search_key, resolve_pmx_archetype_license, semantic_tag_key, sha256_bytes,
    step_damped_spring_energy_bps,
};

#[test]
fn catalog_indexing_helpers_are_deterministic_and_fail_closed_on_missing_or_bad_input() {
    assert!(!BENCHMARK_SEMANTIC_TAGS.is_empty());

    // Slug, relaxed key, semantic tag key, and SHA-256 determinism.
    assert_eq!(
        normalize_viewer_slug("Skirk (Abyssal)"),
        normalize_viewer_slug("Skirk (Abyssal)")
    );
    assert_eq!(
        relaxed_search_key("Kafka - Hosiery"),
        relaxed_search_key("kafka hosiery")
    );
    assert_eq!(
        semantic_tag_key(SemanticTag::GarterStrap),
        semantic_tag_key(SemanticTag::GarterStrap)
    );
    assert_eq!(
        sha256_bytes(b"ef-catalog-qa"),
        sha256_bytes(b"ef-catalog-qa")
    );
    assert_ne!(
        sha256_bytes(b"ef-catalog-qa"),
        sha256_bytes(b"ef-catalog-qb")
    );

    // Fail closed on malformed JSON and missing mirror root.
    assert!(parse_catalog_json(GameId::Hsr, "", false).is_err());
    assert!(parse_catalog_json(GameId::Genshin, "{not valid json", false).is_err());
    let missing_root = Path::new("nonexistent-offline-mirror-root-g140-qa");
    if let Ok(idx) = index_mirror(missing_root, CatalogIndexOptions::default()) {
        assert!(idx.entries.is_empty());
        assert!(!idx.missing_catalogs.is_empty());
    }

    // Fail closed on empty, truncated, or bad-magic PMX payloads.
    assert!(parse_pmx(&[]).is_err());
    assert!(parse_pmx(b"PM").is_err());
    assert!(parse_pmx(b"BAD!\x00\x00\x00\x40\x00").is_err());
}

#[test]
fn archetype_rig_hosiery_garter_and_abyssal_tags_enforce_commercial_gate() {
    assert_eq!(CharacterRigArchetype::ALL.len(), 9);

    for arch in CharacterRigArchetype::ALL {
        let preset = archetype_preset(arch);
        assert!(preset.non_commercial_only);
        assert!(!preset.replacement_prompt_key.is_empty());
        assert!(preset.rig_capabilities.count() >= 2);

        let comm_a = resolve_pmx_archetype_license(arch, PmxDistributionProfile::Commercial, false);
        let comm_b = resolve_pmx_archetype_license(arch, PmxDistributionProfile::Commercial, false);
        assert!(!comm_a.pmx_allowed);
        assert!(comm_a.blocked_awaiting_swap);
        assert_eq!(comm_a.resolution_digest_hex, comm_b.resolution_digest_hex);
        assert_eq!(comm_a.resolution_digest_hex.len(), 16);

        let non_comm =
            resolve_pmx_archetype_license(arch, PmxDistributionProfile::NonCommercial, false);
        assert!(non_comm.pmx_allowed);
        assert!(!non_comm.blocked_awaiting_swap);
    }

    let skirk = archetype_preset(CharacterRigArchetype::Skirk).rig_capabilities;
    assert!(skirk.contains(RigCapabilityFlags::ABYSSAL_SUBSURFACE));
    assert!(skirk.contains(RigCapabilityFlags::GARTER_BELT_STRAPS));
    assert!(skirk.contains(RigCapabilityFlags::SKINDENTATION_RING));
    assert!(skirk.contains(RigCapabilityFlags::RAIN_WETNESS_RIVULETS));

    let kafka = archetype_preset(CharacterRigArchetype::Kafka).rig_capabilities;
    assert!(kafka.contains(RigCapabilityFlags::HOSIERY_SHEER));
    assert!(kafka.contains(RigCapabilityFlags::HOSIERY_FISHNET));
    assert!(kafka.contains(RigCapabilityFlags::SECONDARY_JIGGLE));

    // Semantic material and bone classification checks.
    let mat_tags = classify_material("garter_strap_lace", "garter_strap_lace");
    assert!(mat_tags.contains(&SemanticTag::GarterStrap));
    let bone_tags = classify_bone("breast_jiggle_L", "breast_jiggle_L");
    assert!(!bone_tags.is_empty());
}

#[test]
fn garter_skindentation_and_spring_audit_validates_bounds_and_order_independence() {
    let a1 = GarterAnchorSpec {
        anchor_id: 1,
        tension_bps: 4_000,
        skindentation_um: 1_500,
        strap_width_um: 8_000,
    };
    let a2 = GarterAnchorSpec {
        anchor_id: 2,
        tension_bps: 6_200,
        skindentation_um: 2_400,
        strap_width_um: 9_000,
    };
    let s1 = JiggleSpringSpec {
        bone_id: 10,
        stiffness_bps: 5_000,
        damping_bps: 1_800,
        max_energy_bps: 8_000,
    };
    let s2 = JiggleSpringSpec {
        bone_id: 11,
        stiffness_bps: 3_600,
        damping_bps: 2_200,
        max_energy_bps: 6_000,
    };
    let commercial_ok = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: 48,
        uses_original_ip_mesh: false,
    };

    let r1 = audit_skindentation_and_garter_rig(&[a1, a2], &[s1, s2], &commercial_ok);
    let r2 = audit_skindentation_and_garter_rig(&[a2, a1], &[s2, s1], &commercial_ok);
    assert!(r1.is_clean && r1.commercial_parity_ok);
    assert_eq!(r1.audit_digest_hex, r2.audit_digest_hex);

    // Energy strictly dissipates under positive damping.
    let mut energy = 10_000u32;
    for _ in 0..16 {
        let next = step_damped_spring_energy_bps(energy, 1_500);
        assert!(next < energy || energy == 0);
        energy = next;
    }

    // Invalid anchors, springs, duplicates, and Commercial parity breach fail closed.
    let bad_anchors = [
        GarterAnchorSpec {
            anchor_id: 5,
            tension_bps: MAX_GARTER_TENSION_BPS + 1,
            skindentation_um: MAX_SKINDENTATION_UM + 1,
            strap_width_um: 0,
        },
        GarterAnchorSpec {
            anchor_id: 5,
            tension_bps: 2_000,
            skindentation_um: 800,
            strap_width_um: 4_000,
        },
    ];
    let bad_springs = [
        JiggleSpringSpec {
            bone_id: 9,
            stiffness_bps: 4_000,
            damping_bps: MIN_SPRING_DAMPING_BPS - 1,
            max_energy_bps: 5_000,
        },
        JiggleSpringSpec {
            bone_id: 9,
            stiffness_bps: 4_000,
            damping_bps: 500,
            max_energy_bps: 5_000,
        },
    ];
    let bad_commercial = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: false,
        replacement_prompt_len: 0,
        uses_original_ip_mesh: true,
    };
    let bad_report =
        audit_skindentation_and_garter_rig(&bad_anchors, &bad_springs, &bad_commercial);
    assert!(!bad_report.is_clean && !bad_report.commercial_parity_ok);
    assert!(bad_report.violations.iter().any(|v| matches!(
        v,
        GarterRigViolation::InvalidGarterAnchor { anchor_id: 5, .. }
    )));
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, GarterRigViolation::DuplicateAnchorId { anchor_id: 5 }))
    );
    assert!(bad_report.violations.iter().any(|v| matches!(
        v,
        GarterRigViolation::InvalidJiggleSpring { bone_id: 9, .. }
    )));
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, GarterRigViolation::DuplicateSpringBoneId { bone_id: 9 }))
    );
    assert!(
        bad_report
            .violations
            .contains(&GarterRigViolation::CommercialReplacementParityFailed)
    );
}
