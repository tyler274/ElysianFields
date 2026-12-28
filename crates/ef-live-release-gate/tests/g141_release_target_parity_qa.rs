#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_live_release_gate::{
    DEFAULT_MIN_SBOM_COMPONENTS, PackagingFindingKind, canonical_packaging_input,
    evaluate_packaging_gate,
};
use ef_release_packager::{CloudTargetPlatform, Platform, ReleaseTarget};

#[test]
fn release_target_mapping_bijects_core_platforms_and_flags_mobile_gaps() {
    let mut covered_core = BTreeSet::new();
    let mut mobile_targets = Vec::new();

    for target in ReleaseTarget::ALL {
        match target.to_core_platform() {
            Some(core) => {
                assert!(
                    !target.requires_separate_mobile_gate(),
                    "core target {target:?} must not be classified as mobile-only"
                );
                assert_eq!(
                    target.target_triple(),
                    core.target_triple(),
                    "target triple mismatch for {target:?} <-> {core:?}"
                );
                assert_eq!(
                    target.container_extension(),
                    core.archive_extension(),
                    "archive extension mismatch for {target:?} <-> {core:?}"
                );
                assert!(
                    covered_core.insert(core),
                    "duplicate ReleaseTarget mapping for core platform {core:?}"
                );
            }
            None => {
                assert!(
                    target.requires_separate_mobile_gate(),
                    "unmapped target {target:?} must explicitly require a separate mobile gate"
                );
                mobile_targets.push(target);
            }
        }
    }

    let expected_core: BTreeSet<Platform> = Platform::ALL.into_iter().collect();
    assert_eq!(covered_core, expected_core);
    assert_eq!(
        mobile_targets,
        vec![ReleaseTarget::AndroidApk, ReleaseTarget::IosIpa]
    );
}

#[test]
fn cloud_target_mapping_matches_core_platforms_and_documents_ios_gap() {
    let mut cloud_core = BTreeSet::new();
    let mut cloud_mobile = Vec::new();

    for cloud in CloudTargetPlatform::ALL {
        match cloud.to_core_platform() {
            Some(core) => {
                assert!(
                    cloud_core.insert(core),
                    "duplicate CloudTargetPlatform mapping for {core:?}"
                );
            }
            None => cloud_mobile.push(cloud),
        }
    }

    let expected_core: BTreeSet<Platform> = Platform::ALL.into_iter().collect();
    assert_eq!(cloud_core, expected_core);
    assert_eq!(cloud_mobile, vec![CloudTargetPlatform::AndroidApk]);
}

#[test]
fn packaging_gate_fails_closed_when_any_core_release_target_is_omitted() {
    let baseline = canonical_packaging_input();
    let baseline_report = evaluate_packaging_gate(&baseline, DEFAULT_MIN_SBOM_COMPONENTS);
    assert!(baseline_report.passed);
    assert_eq!(baseline_report.verified_platform_count, Platform::ALL.len());

    // Dropping any mapped core ReleaseTarget must fail the packaging gate with PlatformMissing.
    for target in ReleaseTarget::ALL {
        let Some(core) = target.to_core_platform() else {
            continue;
        };
        let mut partial = baseline.clone();
        partial.manifests.retain(|m| m.platform != core);
        let report = evaluate_packaging_gate(&partial, DEFAULT_MIN_SBOM_COMPONENTS);
        assert!(
            !report.passed,
            "packaging gate must fail when {target:?} ({core:?}) bundle is missing"
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.kind == PackagingFindingKind::PlatformMissing),
            "expected PlatformMissing finding for omitted {target:?}"
        );
    }
}
