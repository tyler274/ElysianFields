//! G142 integration QA tests for `ef-hoyo-model-catalog` covering PMX binary
//! bounds rejections, catalog JSON parsing, garter/skindentation rig audit
//! determinism, and Commercial replacement-prompt licensing parity.

#![forbid(unsafe_code)]

use ef_hoyo_model_catalog::pmx::PMX_MAGIC;
use ef_hoyo_model_catalog::{
    CommercialReplacementSpec, GameId, GarterAnchorSpec, GarterRigViolation, JiggleSpringSpec,
    MAX_GARTER_TENSION_BPS, MAX_SKINDENTATION_UM, MIN_COMMERCIAL_PROMPT_LEN,
    MIN_SPRING_DAMPING_BPS, PmxDistributionProfile, PmxError, PmxLimits,
    audit_skindentation_and_garter_rig, normalize_viewer_slug, parse_catalog_json,
    parse_pmx_with_limits, step_damped_spring_energy_bps,
};

#[test]
fn pmx_header_and_count_limits_reject_malformed_inputs() {
    let limits = PmxLimits::default();
    assert!(matches!(
        parse_pmx_with_limits(b"BAD!", limits),
        Err(PmxError::InvalidMagic(_))
    ));

    // Oversized file guard triggers before parsing.
    let tiny = PmxLimits {
        max_file_bytes: 4,
        ..limits
    };
    assert!(matches!(
        parse_pmx_with_limits(b"PMX 12345678", tiny),
        Err(PmxError::InputTooLarge {
            actual: 12,
            limit: 4
        })
    ));

    // Unsupported version fails closed.
    let mut bad_ver = Vec::new();
    bad_ver.extend_from_slice(&PMX_MAGIC);
    bad_ver.extend_from_slice(&3.0_f32.to_le_bytes());
    bad_ver.push(8);
    bad_ver.extend_from_slice(&[0u8; 8]);
    assert!(matches!(
        parse_pmx_with_limits(&bad_ver, limits),
        Err(PmxError::UnsupportedVersion(_))
    ));

    // Invalid encoding id fails closed.
    let mut bad_enc = Vec::new();
    bad_enc.extend_from_slice(&PMX_MAGIC);
    bad_enc.extend_from_slice(&2.0_f32.to_le_bytes());
    bad_enc.push(8);
    bad_enc.extend_from_slice(&[9, 0, 1, 1, 1, 1, 1, 1]);
    assert!(matches!(
        parse_pmx_with_limits(&bad_enc, limits),
        Err(PmxError::InvalidTextEncoding(9))
    ));
}

#[test]
fn catalog_json_rejects_malformed_payload_and_normalizes_slugs() {
    assert!(parse_catalog_json(GameId::Hsr, "{bad json", false).is_err());
    assert_eq!(normalize_viewer_slug("Kafka (Stellaron)"), "kafkastellaron");
    let entries = parse_catalog_json(
        GameId::Hsr,
        r#"[{"id": 1001, "name": "March 7th", "weaponType": "Preservation", "attribute": "Ice", "directory": "march_7th", "image": "march.png", "pmx": "march.pmx"}]"#,
        false,
    )
    .expect("valid probe json");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "March 7th");
}

#[test]
fn garter_rig_audit_digest_order_independent_and_commercial_gate() {
    let a1 = GarterAnchorSpec {
        anchor_id: 1,
        tension_bps: 4_500,
        skindentation_um: 1_800,
        strap_width_um: 12_000,
    };
    let a2 = GarterAnchorSpec {
        anchor_id: 2,
        tension_bps: 5_200,
        skindentation_um: 2_100,
        strap_width_um: 10_000,
    };
    let s1 = JiggleSpringSpec {
        bone_id: 10,
        stiffness_bps: 6_000,
        damping_bps: 1_200,
        max_energy_bps: 8_000,
    };
    let s2 = JiggleSpringSpec {
        bone_id: 11,
        stiffness_bps: 5_000,
        damping_bps: 900,
        max_energy_bps: 7_500,
    };
    let comm_ok = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: MIN_COMMERCIAL_PROMPT_LEN,
        uses_original_ip_mesh: false,
    };

    let r1 = audit_skindentation_and_garter_rig(&[a1, a2], &[s1, s2], &comm_ok);
    let r2 = audit_skindentation_and_garter_rig(&[a2, a1], &[s2, s1], &comm_ok);
    assert!(r1.is_clean);
    assert!(r1.commercial_parity_ok);
    assert_eq!(r1.audit_digest_hex.len(), 16);
    assert_eq!(r1.audit_digest_hex, r2.audit_digest_hex);

    // Out-of-bounds anchor, low-damping spring, duplicates, and original IP mesh under Commercial.
    let bad_anchor = GarterAnchorSpec {
        anchor_id: 1,
        tension_bps: MAX_GARTER_TENSION_BPS + 1,
        skindentation_um: MAX_SKINDENTATION_UM + 1,
        strap_width_um: 0,
    };
    let bad_spring = JiggleSpringSpec {
        bone_id: 10,
        stiffness_bps: 6_000,
        damping_bps: MIN_SPRING_DAMPING_BPS - 1,
        max_energy_bps: 8_000,
    };
    let comm_bad = CommercialReplacementSpec {
        uses_original_ip_mesh: true,
        ..comm_ok
    };
    let bad = audit_skindentation_and_garter_rig(&[a1, bad_anchor], &[s1, bad_spring], &comm_bad);
    assert!(!bad.is_clean);
    assert!(!bad.commercial_parity_ok);
    assert!(
        bad.violations
            .contains(&GarterRigViolation::DuplicateAnchorId { anchor_id: 1 })
    );
    assert!(
        bad.violations
            .contains(&GarterRigViolation::DuplicateSpringBoneId { bone_id: 10 })
    );
    assert!(
        bad.violations
            .contains(&GarterRigViolation::CommercialReplacementParityFailed)
    );

    // Strictly dissipative discrete spring energy step.
    assert!(step_damped_spring_energy_bps(10_000, 1_000) < 10_000);
    assert_eq!(step_damped_spring_energy_bps(10_000, u32::MAX), 0);
}
