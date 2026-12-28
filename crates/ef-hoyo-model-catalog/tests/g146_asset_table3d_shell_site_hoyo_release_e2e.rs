#![forbid(unsafe_code)]

use ef_hoyo_model_catalog::{
    CharacterRigArchetype, CommercialReplacementSpec, GarterAnchorSpec, JiggleSpringSpec,
    MIN_COMMERCIAL_PROMPT_LEN, PmxDistributionProfile, audit_skindentation_and_garter_rig,
    is_commercial_replacement_parity_ok, normalize_viewer_slug, pmx_allows_selection,
    resolve_pmx_archetype_license, sha256_bytes, step_damped_spring_energy_bps,
};

#[test]
fn commercial_pmx_gate_and_garter_rig_audit_fail_closed() {
    for arch in CharacterRigArchetype::ALL {
        assert!(pmx_allows_selection(
            PmxDistributionProfile::NonCommercial,
            true,
            true,
            false,
        ));
        assert!(!pmx_allows_selection(
            PmxDistributionProfile::Commercial,
            true,
            true,
            false,
        ));
        let nc = resolve_pmx_archetype_license(arch, PmxDistributionProfile::NonCommercial, false);
        assert!(nc.pmx_allowed);
        let comm = resolve_pmx_archetype_license(arch, PmxDistributionProfile::Commercial, false);
        assert!(!comm.pmx_allowed);
        assert!(comm.blocked_awaiting_swap);
        assert!(!comm.replacement_prompt_key.is_empty());
    }

    assert!(!is_commercial_replacement_parity_ok(
        &CommercialReplacementSpec {
            profile: PmxDistributionProfile::Commercial,
            has_replacement_prompt: true,
            replacement_prompt_len: MIN_COMMERCIAL_PROMPT_LEN,
            uses_original_ip_mesh: true,
        }
    ));

    let anchors = [GarterAnchorSpec {
        anchor_id: 1,
        tension_bps: 7_500,
        skindentation_um: 2_000,
        strap_width_um: 10_000,
    }];
    let springs = [JiggleSpringSpec {
        bone_id: 1,
        stiffness_bps: 5_000,
        damping_bps: 800,
        max_energy_bps: 9_000,
    }];
    let comm_ok = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: MIN_COMMERCIAL_PROMPT_LEN,
        uses_original_ip_mesh: false,
    };
    let r1 = audit_skindentation_and_garter_rig(&anchors, &springs, &comm_ok);
    let r2 = audit_skindentation_and_garter_rig(&anchors, &springs, &comm_ok);
    assert!(r1.is_clean);
    assert_eq!(r1.audit_digest_hex, r2.audit_digest_hex);

    // Damped spring energy is strictly non-increasing even for u32::MAX / u32::MAX.
    let e0 = u32::MAX;
    assert!(step_damped_spring_energy_bps(e0, u32::MAX) == 0);
    assert!(step_damped_spring_energy_bps(10_000, 500) < 10_000);
}

#[test]
fn catalog_slug_normalization_and_sha256_are_deterministic() {
    let s1 = normalize_viewer_slug("  Kafka\u{202E} (Trailblazer)  ");
    assert!(!s1.contains('\u{202E}'));
    assert_eq!(
        sha256_bytes(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
