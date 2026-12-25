use std::fs;
use std::path::PathBuf;

use ef_diff_render::{CanonicalDiffScene, RenderMode};
use ef_gpu_golden::{
    DriverFingerprint, GOLDEN_MANIFEST_FILENAME, GOLDEN_MANIFEST_SCHEMA_VERSION, GoldenCaptureSpec,
    GoldenManifest, GoldenRatchetReport, GpuBackendTarget, GpuGoldenError, backend_render_mode,
    capture_golden_baseline, verify_against_goldens,
};
use ef_mtg_importer::canonical_gitattributes;
use ef_render_pathtrace::{GraphicsApiKind, RenderTier};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ef_gpu_golden_{label}_{}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("cleanup prior temp dir");
    }
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn backend_mapping_covers_all_targets() {
    assert_eq!(
        backend_render_mode(GpuBackendTarget::SoftwareReference),
        RenderMode::SupersampledReference
    );
    assert_eq!(
        backend_render_mode(GpuBackendTarget::VulkanRayQuery),
        RenderMode::Tier1PathTrace
    );
    assert_eq!(
        backend_render_mode(GpuBackendTarget::Dx12Dxr12),
        RenderMode::Tier1PathTrace
    );
    assert_eq!(
        backend_render_mode(GpuBackendTarget::Metal34Rt),
        RenderMode::Tier3NeuralAssisted
    );
    assert_eq!(
        backend_render_mode(GpuBackendTarget::WebGpuCompute),
        RenderMode::Tier4MobileWebGpu
    );

    assert_eq!(
        GpuBackendTarget::VulkanRayQuery.graphics_api(),
        GraphicsApiKind::VulkanRayQuery
    );
    assert_eq!(
        GpuBackendTarget::WebGpuCompute.default_render_tier(),
        RenderTier::Tier4MobileWebGpu
    );

    let fp = DriverFingerprint::new("mesa", GpuBackendTarget::VulkanRayQuery, "25.0", "linux");
    assert_eq!(fp.canonical_key(), "linux:vulkan_ray_query:mesa:25.0");
    let spec = GoldenCaptureSpec::new(
        CanonicalDiffScene::CardFoilTabletop,
        GpuBackendTarget::VulkanRayQuery,
        32,
    );
    assert_eq!(
        spec.relative_png_path(),
        "vulkan_ray_query/card_foil_tabletop.png"
    );
}

#[test]
fn baseline_capture_and_clean_verify_pass_with_lfs_audit() {
    let dir = temp_dir("clean_pass");
    let backends = GpuBackendTarget::ALL;
    let resolution = 32_u32;

    let manifest =
        capture_golden_baseline(&dir, resolution, &backends).expect("capture golden baseline");
    assert_eq!(manifest.schema_version, GOLDEN_MANIFEST_SCHEMA_VERSION);
    assert_eq!(manifest.resolution, resolution);
    assert_eq!(
        manifest.entries.len(),
        CanonicalDiffScene::ALL.len() * backends.len()
    );
    assert!(dir.join(GOLDEN_MANIFEST_FILENAME).is_file());
    for entry in &manifest.entries {
        assert_eq!(entry.sha256_oid.len(), 64);
        assert!(dir.join(&entry.relative_png_path).is_file());
    }

    let report = verify_against_goldens(&dir, resolution, 0.0, canonical_gitattributes())
        .expect("verify clean baseline");
    assert!(report.passed, "expected clean verify to pass: {report:?}");
    assert!(report.lfs_audit_passed);
    assert_eq!(report.captured_count, manifest.entries.len());
    assert!(report.outcomes.iter().all(|o| o.passed));
    assert!(report.outcomes.iter().all(|o| o.heatmap_path.is_none()));
    assert!(report.outcomes.iter().all(|o| o.nan_or_inf_count == 0));
    assert!(
        report
            .outcomes
            .iter()
            .all(|o| (o.psnr_db - 100.0).abs() < 1e-4)
    );
    assert!(report.outcomes.iter().all(|o| (o.ssim - 1.0).abs() < 1e-4));
    assert!(
        report
            .outcomes
            .iter()
            .all(|o| o.perceptual_edge_err.abs() < 1e-4)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn regression_perturbation_fails_closed_and_emits_heatmaps() {
    let dir = temp_dir("regression_heatmap");
    let backends = [
        GpuBackendTarget::SoftwareReference,
        GpuBackendTarget::VulkanRayQuery,
        GpuBackendTarget::WebGpuCompute,
    ];
    let resolution = 32_u32;

    capture_golden_baseline(&dir, resolution, &backends).expect("capture golden baseline");

    let report = verify_against_goldens(&dir, resolution, 0.25, canonical_gitattributes())
        .expect("verify perturbed renders");
    assert!(!report.passed, "expected perturbed verify to fail closed");
    assert!(
        report.lfs_audit_passed,
        "emitted heatmap PNGs must stay LFS-compliant"
    );

    let failed: Vec<_> = report.outcomes.iter().filter(|o| !o.passed).collect();
    assert!(!failed.is_empty(), "expected at least one failing outcome");
    for outcome in failed {
        assert!(!outcome.regression_reasons.is_empty());
        let rel_heatmap = outcome
            .heatmap_path
            .as_deref()
            .expect("regression must emit heatmap path");
        let full_heatmap = dir.join(rel_heatmap);
        assert!(
            full_heatmap.is_file(),
            "missing heatmap at {}",
            full_heatmap.display()
        );
        let bytes = fs::read(&full_heatmap).expect("read heatmap png");
        assert_eq!(&bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn manifest_hash_is_repeatable_and_serde_roundtrips() {
    let dir_a = temp_dir("repeat_a");
    let dir_b = temp_dir("repeat_b");
    let order_a = [
        GpuBackendTarget::SoftwareReference,
        GpuBackendTarget::WebGpuCompute,
        GpuBackendTarget::Metal34Rt,
    ];
    let order_b = [
        GpuBackendTarget::Metal34Rt,
        GpuBackendTarget::SoftwareReference,
        GpuBackendTarget::WebGpuCompute,
    ];

    let manifest_a = capture_golden_baseline(&dir_a, 16, &order_a).expect("capture a");
    let manifest_b = capture_golden_baseline(&dir_b, 16, &order_b).expect("capture b");
    assert_eq!(manifest_a.manifest_hash, manifest_b.manifest_hash);
    assert_eq!(manifest_a, manifest_b);

    let json = serde_json::to_string(&manifest_a).expect("serialize manifest");
    let decoded: GoldenManifest = serde_json::from_str(&json).expect("deserialize manifest");
    assert_eq!(decoded, manifest_a);

    let report =
        verify_against_goldens(&dir_a, 16, 0.0, canonical_gitattributes()).expect("verify report");
    let report_json = serde_json::to_string(&report).expect("serialize report");
    let report_decoded: GoldenRatchetReport =
        serde_json::from_str(&report_json).expect("deserialize report");
    assert_eq!(report_decoded, report);

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}

#[test]
fn missing_lfs_rule_and_tampered_png_fail_closed() {
    let dir = temp_dir("lfs_and_tamper");
    let backends = [GpuBackendTarget::SoftwareReference];
    let manifest = capture_golden_baseline(&dir, 16, &backends).expect("capture baseline");

    let empty_gitattributes = "*.json -filter text eol=lf\n";
    let report = verify_against_goldens(&dir, 16, 0.0, empty_gitattributes)
        .expect("verify without lfs rule");
    assert!(!report.lfs_audit_passed);
    assert!(!report.passed);

    let target_png = dir.join(&manifest.entries[0].relative_png_path);
    let mut bytes = fs::read(&target_png).expect("read golden png");
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    fs::write(&target_png, bytes).expect("tamper golden png");

    let err = verify_against_goldens(&dir, 16, 0.0, canonical_gitattributes())
        .expect_err("tampered PNG must fail closed");
    assert!(matches!(
        err,
        GpuGoldenError::GoldenIntegrityMismatch { .. }
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rejects_empty_backends_and_invalid_resolution() {
    let dir = temp_dir("invalid_args");
    let err_empty = capture_golden_baseline(&dir, 16, &[]).expect_err("empty backends must fail");
    assert!(matches!(err_empty, GpuGoldenError::EmptyBackends));

    let err_res = capture_golden_baseline(&dir, 0, &[GpuBackendTarget::SoftwareReference])
        .expect_err("zero resolution must fail");
    assert!(matches!(err_res, GpuGoldenError::InvalidResolution(0)));

    let _ = fs::remove_dir_all(&dir);
}
