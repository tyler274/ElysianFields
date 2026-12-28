use ef_release_packager::{
    AssetLicenseClass, AssetLicenseMeta, DistributionProfile, PackagerError, ReleaseArtifactSpec,
    ReleaseBundleManifest, ReleasePackager, ReleaseTarget, WasmDeliveryConfig,
    evaluate_wasm_delivery, fnv1a64, fnv1a64_hex, showcase_release_packager,
    synthetic_target_artifacts, validate_fnv1a64_hex,
};
use std::collections::BTreeMap;

fn payloads_from(artifacts: &[ReleaseArtifactSpec]) -> BTreeMap<String, Vec<u8>> {
    artifacts
        .iter()
        .map(|a| (a.path.clone(), a.bytes.clone()))
        .collect()
}

#[test]
fn target_all_contains_six_unique_targets() {
    assert_eq!(ReleaseTarget::ALL.len(), 6);
    assert!(ReleaseTarget::ALL.contains(&ReleaseTarget::DesktopLinux));
    assert!(ReleaseTarget::ALL.contains(&ReleaseTarget::DesktopMacOS));
    assert!(ReleaseTarget::ALL.contains(&ReleaseTarget::DesktopWindows));
    assert!(ReleaseTarget::ALL.contains(&ReleaseTarget::BrowserWasm));
    assert!(ReleaseTarget::ALL.contains(&ReleaseTarget::AndroidApk));
    assert!(ReleaseTarget::ALL.contains(&ReleaseTarget::IosIpa));
}

#[test]
fn target_desktop_linux_packages_cleanly() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect("linux bundle should pass");
    assert_eq!(m.target, ReleaseTarget::DesktopLinux);
    assert!(m.archive_filename.ends_with(".tar.gz"));
    assert!(m.within_size_budget);
    assert!(m.wasm_checklist.is_none());
}

#[test]
fn target_desktop_macos_packages_cleanly() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopMacOS, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::DesktopMacOS, &arts, None)
        .expect("macos bundle should pass");
    assert_eq!(m.target_triple, "aarch64-apple-darwin");
    assert!(m.offline_self_contained);
}

#[test]
fn target_desktop_windows_packages_cleanly() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopWindows, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::DesktopWindows, &arts, None)
        .expect("windows bundle should pass");
    assert!(m.archive_filename.ends_with(".zip"));
    assert_eq!(m.target_triple, "x86_64-pc-windows-msvc");
}

#[test]
fn target_browser_wasm_packages_with_compliant_config() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::BrowserWasm, "1.0.0");
    let cfg = WasmDeliveryConfig::compliant_default();
    let m = p
        .package_target(ReleaseTarget::BrowserWasm, &arts, Some(&cfg))
        .expect("wasm bundle should pass");
    assert!(m.wasm_checklist.expect("checklist present").all_passed);
}

#[test]
fn target_android_apk_packages_cleanly() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::AndroidApk, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::AndroidApk, &arts, None)
        .expect("android bundle should pass");
    assert!(m.archive_filename.ends_with(".apk"));
    assert_eq!(m.target_triple, "aarch64-linux-android");
}

#[test]
fn target_ios_ipa_packages_cleanly() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::IosIpa, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::IosIpa, &arts, None)
        .expect("ios bundle should pass");
    assert!(m.archive_filename.ends_with(".ipa"));
    assert_eq!(m.target_triple, "aarch64-apple-ios");
}

#[test]
fn rejects_missing_required_platform_entry() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let only_notice = vec![ReleaseArtifactSpec {
        path: "licenses/NOTICE.txt".to_owned(),
        bytes: b"notice".to_vec(),
        license: AssetLicenseMeta::first_party("MIT"),
        offline_self_contained: true,
    }];
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &only_notice, None)
        .expect_err("missing required binary should fail");
    assert!(matches!(err, PackagerError::MissingArtifact(_)));
}

#[test]
fn rejects_bundle_over_size_budget() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial)
        .with_size_budget(ReleaseTarget::DesktopLinux, 8);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect_err("over-budget bundle should fail");
    assert!(matches!(err, PackagerError::SizeMismatch { .. }));
}

#[test]
fn rejects_non_offline_external_artifact() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let mut arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    arts.push(ReleaseArtifactSpec {
        path: "assets/remote-stream.bin".to_owned(),
        bytes: b"stub".to_vec(),
        license: AssetLicenseMeta::first_party("MIT"),
        offline_self_contained: false,
    });
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect_err("non-offline artifact must fail");
    assert!(matches!(err, PackagerError::Serialization(_)));
}

#[test]
fn rejects_empty_bundle() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &[], None)
        .expect_err("empty bundle must fail");
    assert!(matches!(err, PackagerError::Serialization(_)));
}

#[test]
fn rejects_duplicate_artifact_paths() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let mut arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    arts.push(arts[0].clone());
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect_err("duplicate path must fail");
    assert!(matches!(err, PackagerError::Serialization(_)));
}

#[test]
fn fnv1a64_known_vector_and_hex_validation() {
    assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a64_hex(b""), "cbf29ce484222325");
    assert!(validate_fnv1a64_hex(&fnv1a64_hex(b"elysian")).is_ok());
    assert!(validate_fnv1a64_hex("ABCD").is_err());
    assert!(validate_fnv1a64_hex("ZZZZZZZZZZZZZZZZ").is_err());
    assert!(validate_fnv1a64_hex("cbf29ce48422232500").is_err());
}

#[test]
fn integrity_table_verifies_unmodified_payloads() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .unwrap();
    let payloads = payloads_from(&arts);
    assert!(m.integrity_table.validate_formats().is_ok());
    assert!(m.integrity_table.verify_payloads(&payloads).is_ok());
}

#[test]
fn integrity_table_detects_tampered_sha256() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .unwrap();
    let mut payloads = payloads_from(&arts);
    let entry = payloads.get_mut("bin/elysian-fields").unwrap();
    entry[0] ^= 0xff;
    let err = m
        .integrity_table
        .verify_payloads(&payloads)
        .expect_err("tampered payload must fail");
    assert!(matches!(err, PackagerError::ChecksumMismatch { .. }));
}

#[test]
fn integrity_table_detects_tampered_fnv1a_record() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    let mut m = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .unwrap();
    let rec = m
        .integrity_table
        .records
        .get_mut("bin/elysian-fields")
        .unwrap();
    rec.fnv1a64_hex = "0000000000000000".to_owned();
    let payloads = payloads_from(&arts);
    let err = m
        .integrity_table
        .verify_payloads(&payloads)
        .expect_err("corrupted fnv1a must fail");
    assert!(matches!(err, PackagerError::ChecksumMismatch { .. }));
}

#[test]
fn integrity_table_detects_missing_artifact() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    let m = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .unwrap();
    let mut payloads = payloads_from(&arts);
    payloads.remove("licenses/NOTICE.txt");
    let err = m
        .integrity_table
        .verify_payloads(&payloads)
        .expect_err("missing payload must fail");
    assert!(matches!(err, PackagerError::MissingArtifact(_)));
}

#[test]
fn commercial_gate_rejects_non_commercial_cloned_voice() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let mut arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    arts.push(ReleaseArtifactSpec {
        path: "audio/voice_sample.wav".to_owned(),
        bytes: b"wav".to_vec(),
        license: AssetLicenseMeta::non_commercial_cloned_voice(
            "CC-BY-NC-4.0",
            "Voice sample non-commercial attribution",
            "aha-calibre-narrator",
        ),
        offline_self_contained: true,
    });
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect_err("commercial must reject cloned voice");
    assert!(matches!(err, PackagerError::DisallowedLicense { .. }));
}

#[test]
fn commercial_gate_rejects_non_commercial_font() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let mut arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    arts.push(ReleaseArtifactSpec {
        path: "fonts/display.otf".to_owned(),
        bytes: b"otf".to_vec(),
        license: AssetLicenseMeta::non_commercial_font("NC-FONT-1.0", "Personal use only font"),
        offline_self_contained: true,
    });
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect_err("commercial must reject nc font");
    assert!(matches!(err, PackagerError::DisallowedLicense { .. }));
}

#[test]
fn commercial_gate_rejects_non_commercial_cosmetic() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let mut arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    arts.push(ReleaseArtifactSpec {
        path: "cosmetics/playmat_fan.png".to_owned(),
        bytes: b"png".to_vec(),
        license: AssetLicenseMeta::non_commercial_cosmetic("CC-BY-NC-ND-4.0", "Fan playmat"),
        offline_self_contained: true,
    });
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect_err("commercial must reject nc cosmetic");
    assert!(matches!(err, PackagerError::DisallowedLicense { .. }));
}

#[test]
fn commercial_gate_rejects_missing_license_id() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let mut arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    arts.push(ReleaseArtifactSpec {
        path: "assets/unlicensed.dat".to_owned(),
        bytes: b"dat".to_vec(),
        license: AssetLicenseMeta::first_party(""),
        offline_self_contained: true,
    });
    let err = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect_err("missing license id must fail");
    assert!(matches!(err, PackagerError::DisallowedLicense { .. }));
}

#[test]
fn non_commercial_allows_nc_assets_with_attribution_ledger() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::NonCommercial);
    let mut arts = synthetic_target_artifacts(ReleaseTarget::DesktopLinux, "1.0.0");
    arts.push(ReleaseArtifactSpec {
        path: "audio/voice_sample.wav".to_owned(),
        bytes: b"wav".to_vec(),
        license: AssetLicenseMeta::non_commercial_cloned_voice(
            "CC-BY-NC-4.0",
            "Voice sample non-commercial attribution",
            "aha-calibre-narrator",
        ),
        offline_self_contained: true,
    });
    arts.push(ReleaseArtifactSpec {
        path: "fonts/display.otf".to_owned(),
        bytes: b"otf".to_vec(),
        license: AssetLicenseMeta::non_commercial_font("NC-FONT-1.0", "Personal use only font"),
        offline_self_contained: true,
    });
    let m = p
        .package_target(ReleaseTarget::DesktopLinux, &arts, None)
        .expect("non-commercial should allow nc assets");
    assert!(m.license_report.passed);
    assert_eq!(m.license_report.attribution_ledger.len(), 2);
    assert_eq!(
        m.license_report.attribution_ledger[0].class,
        AssetLicenseClass::NonCommercialClonedVoice
    );
    assert_eq!(
        m.license_report.attribution_ledger[1].class,
        AssetLicenseClass::NonCommercialFont
    );
}

#[test]
fn wasm_checklist_requires_coop_and_coep_headers() {
    let mut cfg = WasmDeliveryConfig::compliant_default();
    cfg.headers.remove("Cross-Origin-Opener-Policy");
    let c = evaluate_wasm_delivery(&cfg);
    assert!(!c.all_passed);
    assert!(c.items.iter().any(|i| i.id == "wasm.coop" && !i.passed));

    let mut cfg2 = WasmDeliveryConfig::compliant_default();
    cfg2.headers.insert(
        "Cross-Origin-Embedder-Policy".to_owned(),
        "unsafe-none".to_owned(),
    );
    let c2 = evaluate_wasm_delivery(&cfg2);
    assert!(!c2.all_passed);
    assert!(c2.items.iter().any(|i| i.id == "wasm.coep" && !i.passed));
}

#[test]
fn wasm_checklist_requires_wasm_mime_and_cache_control() {
    let mut cfg = WasmDeliveryConfig::compliant_default();
    cfg.wasm_mime_type = "application/octet-stream".to_owned();
    cfg.headers.remove("Cache-Control");
    let c = evaluate_wasm_delivery(&cfg);
    assert!(!c.all_passed);
    assert!(
        c.items
            .iter()
            .any(|i| i.id == "wasm.mime_type" && !i.passed)
    );
    assert!(
        c.items
            .iter()
            .any(|i| i.id == "wasm.cache_control" && !i.passed)
    );
}

#[test]
fn wasm_checklist_rejects_external_cdn_urls() {
    let mut cfg = WasmDeliveryConfig::compliant_default();
    cfg.referenced_urls
        .push("https://cdn.example.com/lib.wasm".to_owned());
    cfg.referenced_urls
        .push("http://fonts.example.com/a.woff2".to_owned());
    cfg.referenced_urls
        .push("//static.example.com/app.js".to_owned());
    let c = evaluate_wasm_delivery(&cfg);
    assert!(!c.all_passed);
    assert_eq!(c.external_cdn_urls.len(), 3);
    assert!(
        c.items
            .iter()
            .any(|i| i.id == "wasm.no_external_cdn" && !i.passed)
    );
}

#[test]
fn wasm_checklist_requires_offline_boot_manifest() {
    let mut cfg = WasmDeliveryConfig::compliant_default();
    cfg.boot_manifest_path = None;
    let c = evaluate_wasm_delivery(&cfg);
    assert!(!c.all_passed);
    assert!(
        c.items
            .iter()
            .any(|i| i.id == "wasm.offline_boot_manifest" && !i.passed)
    );
}

#[test]
fn wasm_target_fails_closed_without_config() {
    let p = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::BrowserWasm, "1.0.0");
    let err = p
        .package_target(ReleaseTarget::BrowserWasm, &arts, None)
        .expect_err("wasm target requires config");
    assert!(matches!(err, PackagerError::Serialization(_)));
}

#[test]
fn json_manifest_roundtrip_is_lossless_and_deterministic() {
    let p = ReleasePackager::new("1.2.3", DistributionProfile::Commercial);
    let arts = synthetic_target_artifacts(ReleaseTarget::DesktopWindows, "1.2.3");
    let m1 = p
        .package_target(ReleaseTarget::DesktopWindows, &arts, None)
        .unwrap();
    let m2 = p
        .package_target(ReleaseTarget::DesktopWindows, &arts, None)
        .unwrap();
    assert_eq!(m1.bundle_sha256, m2.bundle_sha256);
    let json = m1.to_json().expect("serialize");
    let parsed = ReleaseBundleManifest::from_json(&json).expect("deserialize");
    assert_eq!(m1, parsed);
}

#[test]
fn showcase_release_packager_passes_all_six_targets_and_renders_reports() {
    let r1 = showcase_release_packager().expect("showcase should pass");
    let r2 = showcase_release_packager().expect("showcase should be deterministic");
    assert!(r1.all_ready);
    assert_eq!(r1.bundles.len(), 6);
    assert_eq!(r1.report_sha256, r2.report_sha256);
    let md = r1.to_markdown();
    assert!(md.contains("# Release Readiness Report v0.2.0"));
    assert!(md.contains("BrowserWasm"));
    assert!(md.contains("AndroidApk"));
    assert!(md.contains("IosIpa"));
    let json = r1.to_json().expect("json report");
    assert!(json.contains("\"all_ready\": true"));
}
