#![forbid(unsafe_code)]
//! Integration tests for PMX Commercial licensing gate, clean-room replacement
//! prompt slots, and typed optical/physics rig capability flags.

use ef_hoyo_model_catalog::{
    CharacterRigArchetype, PMX_LICENSE_GATE_KANI_HARNESS_COUNT, PmxDistributionProfile,
    RigCapabilityFlags, archetype_preset, resolve_pmx_archetype_license,
};

#[test]
fn all_nine_archetypes_fail_closed_under_commercial_with_replacement_keys() {
    assert_eq!(PMX_LICENSE_GATE_KANI_HARNESS_COUNT, 2);
    assert_eq!(CharacterRigArchetype::ALL.len(), 9);

    for arch in CharacterRigArchetype::ALL {
        let preset = archetype_preset(arch);
        assert!(preset.non_commercial_only);
        assert!(!preset.replacement_prompt_key.is_empty());
        assert!(preset.rig_capabilities.count() >= 2);

        let comm = resolve_pmx_archetype_license(arch, PmxDistributionProfile::Commercial, false);
        assert!(!comm.pmx_allowed);
        assert!(comm.blocked_awaiting_swap);
        assert_eq!(comm.replacement_prompt_key, preset.replacement_prompt_key);
        assert_eq!(comm.resolution_digest_hex.len(), 16);

        let comm_dup =
            resolve_pmx_archetype_license(arch, PmxDistributionProfile::Commercial, false);
        assert_eq!(comm.resolution_digest_hex, comm_dup.resolution_digest_hex);

        let nc = resolve_pmx_archetype_license(arch, PmxDistributionProfile::NonCommercial, false);
        assert!(nc.pmx_allowed);
        assert!(!nc.blocked_awaiting_swap);
    }
}

#[test]
fn skirk_and_kafka_presets_expose_expected_optical_and_physics_flags() {
    let skirk = archetype_preset(CharacterRigArchetype::Skirk).rig_capabilities;
    assert!(skirk.contains(RigCapabilityFlags::ABYSSAL_SUBSURFACE));
    assert!(skirk.contains(RigCapabilityFlags::GARTER_BELT_STRAPS));
    assert!(skirk.contains(RigCapabilityFlags::SKINDENTATION_RING));
    assert!(skirk.contains(RigCapabilityFlags::RAIN_WETNESS_RIVULETS));

    let kafka = archetype_preset(CharacterRigArchetype::Kafka).rig_capabilities;
    assert!(kafka.contains(RigCapabilityFlags::HOSIERY_SHEER));
    assert!(kafka.contains(RigCapabilityFlags::HOSIERY_FISHNET));
    assert!(kafka.contains(RigCapabilityFlags::SECONDARY_JIGGLE));
}
