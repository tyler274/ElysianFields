//! G147.18 E2E QA suite for `ef-hoyo-model-catalog`:
//! - Garter-belt anchor tension, skindentation depth, and jiggle spring audit bounds
//! - Commercial replacement parity gate and deterministic order-independent digest

#![forbid(unsafe_code)]

use ef_hoyo_model_catalog::{
    CharacterRigArchetype, CommercialReplacementSpec, GarterAnchorSpec, JiggleSpringSpec,
    MAX_SKINDENTATION_UM, PmxDistributionProfile, audit_skindentation_and_garter_rig,
    is_valid_garter_anchor_pure, resolve_pmx_archetype_license,
};

#[test]
fn garter_skindentation_and_commercial_gate_contracts_hold() {
    assert!(is_valid_garter_anchor_pure(6_500, 1_800, 4_000));
    assert!(!is_valid_garter_anchor_pure(10_001, 1_800, 4_000));
    assert!(!is_valid_garter_anchor_pure(
        6_500,
        MAX_SKINDENTATION_UM + 1,
        4_000
    ));
    assert!(!is_valid_garter_anchor_pure(6_500, 1_800, 0));

    let anchors_a = vec![
        GarterAnchorSpec {
            anchor_id: 2,
            tension_bps: 7_200,
            skindentation_um: 1_500,
            strap_width_um: 5_000,
        },
        GarterAnchorSpec {
            anchor_id: 1,
            tension_bps: 5_400,
            skindentation_um: 900,
            strap_width_um: 4_000,
        },
    ];
    let anchors_b = vec![anchors_a[1], anchors_a[0]];
    let springs = vec![JiggleSpringSpec {
        bone_id: 1,
        stiffness_bps: 3_500,
        damping_bps: 2_000,
        max_energy_bps: 4_500,
    }];
    let comm = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: 28,
        uses_original_ip_mesh: false,
    };

    let rep_a = audit_skindentation_and_garter_rig(&anchors_a, &springs, &comm);
    let rep_b = audit_skindentation_and_garter_rig(&anchors_b, &springs, &comm);
    assert!(rep_a.is_clean);
    assert_eq!(rep_a.audit_digest_hex, rep_b.audit_digest_hex);
    assert_eq!(rep_a.max_observed_skindentation_um, 1_500);

    let lic = resolve_pmx_archetype_license(
        CharacterRigArchetype::Kafka,
        PmxDistributionProfile::Commercial,
        false,
    );
    assert!(!lic.pmx_allowed);
    assert!(lic.blocked_awaiting_swap);
}
