//! G141 QA suite for `ef-release-packager`.
//!
//! Covers manifest payload tamper checks, extended path-traversal and mount
//! guards, Commercial vs NonCommercial licensing gates, integrity-table and
//! SPDX allowlist enforcement, SBOM pinning, and incremental SHA-256 parity
//! against `ef_core::digest`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_release_packager::{
    ALLOWED_SPDX_LICENSES, ArtifactIntegrityTable, ArtifactKind, AssetLicenseClass,
    AssetLicenseMeta, BundleArtifactInput, BundleManifest, DistributionProfile,
    MAX_ARCHIVE_PATH_LEN, PackagerError, Platform, ReleaseArtifactSpec, ReleasePackager,
    ReleaseTarget, SbomComponent, Sha256, WASM_STATIC_MOUNT_PATH, WasmDeliveryConfig, audit_sbom,
    evaluate_spdx_expression, fnv1a64_hex, format_checksums_file, render_cyclonedx_json,
    sha256_hex, validate_mount_path, validate_relative_bundle_path,
};

fn build_linux_bundle() -> (BundleManifest, BTreeMap<String, Vec<u8>>) {
    let bin_bytes = b"ELF-dummy-binary-payload".to_vec();
    let doc_bytes = b"release-readme-text".to_vec();
    let artifacts = vec![
        BundleArtifactInput {
            path: "docs/README.md".to_owned(),
            kind: ArtifactKind::Documentation,
            contents: doc_bytes.clone(),
            executable: false,
        },
        BundleArtifactInput {
            path: "bin/elysian-fields".to_owned(),
            kind: ArtifactKind::Binary,
            contents: bin_bytes.clone(),
            executable: true,
        },
    ];
    let manifest = BundleManifest::build("1.2.3", Platform::Linux, None, &artifacts)
        .expect("build linux manifest");
    let mut payloads = BTreeMap::new();
    payloads.insert("bin/elysian-fields".to_owned(), bin_bytes);
    payloads.insert("docs/README.md".to_owned(), doc_bytes);
    (manifest, payloads)
}

#[test]
fn g141_bundle_manifest_tamper_unsorted_and_payload_replay() {
    let (manifest, payloads) = build_linux_bundle();
    assert_eq!(manifest.entries[0].path, "bin/elysian-fields");
    assert_eq!(manifest.entries[1].path, "docs/README.md");
    assert!(manifest.verify_payloads(&payloads).is_ok());

    // Missing payload fails closed.
    let mut missing = payloads.clone();
    missing.remove("docs/README.md");
    assert!(matches!(
        manifest.verify_payloads(&missing),
        Err(PackagerError::MissingArtifact(_))
    ));

    // Size mismatch fails closed.
    let mut resized = payloads.clone();
    resized
        .get_mut("docs/README.md")
        .expect("readme")
        .push(b'!');
    assert!(matches!(
        manifest.verify_payloads(&resized),
        Err(PackagerError::SizeMismatch { .. })
    ));

    // Same-length 1-byte flip triggers ChecksumMismatch.
    let mut flipped = payloads;
    let first = flipped
        .get_mut("bin/elysian-fields")
        .expect("binary")
        .first_mut()
        .expect("non-empty");
    *first ^= 0x01;
    assert!(matches!(
        manifest.verify_payloads(&flipped),
        Err(PackagerError::ChecksumMismatch { .. })
    ));

    // Manually unsorted entries fail verify_integrity.
    let mut unsorted = manifest.clone();
    unsorted.entries.swap(0, 1);
    assert!(matches!(
        unsorted.verify_integrity(),
        Err(PackagerError::UnsortedEntries(Platform::Linux))
    ));

    // Tampered total_size_bytes fails verify_integrity.
    let mut bad_total = manifest;
    bad_total.total_size_bytes += 1;
    assert!(matches!(
        bad_total.verify_integrity(),
        Err(PackagerError::TotalSizeMismatch { .. })
    ));

    // Duplicate path rejected during build.
    let dup = vec![
        BundleArtifactInput {
            path: "bin/app".to_owned(),
            kind: ArtifactKind::Binary,
            contents: b"a".to_vec(),
            executable: true,
        },
        BundleArtifactInput {
            path: "bin/app".to_owned(),
            kind: ArtifactKind::Binary,
            contents: b"b".to_vec(),
            executable: true,
        },
    ];
    assert!(matches!(
        BundleManifest::build("1.0.0", Platform::Linux, None, &dup),
        Err(PackagerError::DuplicatePath { .. })
    ));
}

#[test]
fn g141_path_traversal_and_mount_edge_cases() {
    let overlong = "a".repeat(MAX_ARCHIVE_PATH_LEN + 1);
    for bad in [
        "bin/",
        "bin//app",
        "./bin/app",
        "bin/./app",
        "bin/../etc/passwd",
        overlong.as_str(),
        "bin/app\nname",
        "bin/app\rname",
        "bin/app\x7fname",
        "bin/app%2Fname",
        "bin/app%5Cname",
    ] {
        assert!(
            matches!(
                validate_relative_bundle_path(bad),
                Err(PackagerError::PathTraversal { .. })
            ),
            "expected PathTraversal for {bad:?}"
        );
    }

    assert!(matches!(
        validate_mount_path(Platform::Linux, Some(WASM_STATIC_MOUNT_PATH)),
        Err(PackagerError::InvalidWasmMount { .. })
    ));
    assert!(matches!(
        validate_mount_path(Platform::Wasm, None),
        Err(PackagerError::InvalidWasmMount { .. })
    ));
}

#[test]
fn g141_packager_commercial_gate_and_wasm_checklist_enforcement() {
    let base_linux = vec![ReleaseArtifactSpec {
        path: "bin/elysian-fields".to_owned(),
        bytes: b"binary-bytes".to_vec(),
        license: AssetLicenseMeta::first_party("MIT"),
        offline_self_contained: true,
    }];

    let restricted_items = [
        AssetLicenseMeta::non_commercial_cloned_voice(
            "CC-BY-NC-4.0",
            "Wiki reference voice",
            "00613a3b-6460-4b4c-81df-13b06418310e",
        ),
        AssetLicenseMeta::non_commercial_font("OFL-NC-1.1", "Display font attribution"),
        AssetLicenseMeta::non_commercial_cosmetic("FAN-ART-NC", "Cosmetic attribution"),
    ];

    let commercial = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let non_commercial = ReleasePackager::new("1.0.0", DistributionProfile::NonCommercial);

    for (idx, license) in restricted_items.into_iter().enumerate() {
        let mut arts = base_linux.clone();
        arts.push(ReleaseArtifactSpec {
            path: format!("assets/restricted_{idx}.bin"),
            bytes: b"nc-data".to_vec(),
            license,
            offline_self_contained: true,
        });
        assert!(matches!(
            commercial.package_target(ReleaseTarget::DesktopLinux, &arts, None),
            Err(PackagerError::DisallowedLicense { .. })
        ));
        let nc_bundle = non_commercial
            .package_target(ReleaseTarget::DesktopLinux, &arts, None)
            .expect("NonCommercial allows restricted asset with ledger");
        assert_eq!(nc_bundle.license_report.attribution_ledger.len(), 1);
        assert!(nc_bundle.license_report.passed);
    }

    // Empty license identifier fails closed even under NonCommercial.
    let mut empty_lic = base_linux.clone();
    empty_lic[0].license = AssetLicenseMeta {
        class: AssetLicenseClass::FirstParty,
        license_id: "   ".to_owned(),
        non_commercial_only: false,
        attribution_notice: None,
        commercial_fallback: None,
    };
    assert!(matches!(
        non_commercial.package_target(ReleaseTarget::DesktopLinux, &empty_lic, None),
        Err(PackagerError::DisallowedLicense { .. })
    ));

    // Non-offline artifact fails closed.
    let mut non_offline = base_linux.clone();
    non_offline[0].offline_self_contained = false;
    assert!(
        commercial
            .package_target(ReleaseTarget::DesktopLinux, &non_offline, None)
            .is_err()
    );

    // Size budget overrun fails closed.
    let tight = ReleasePackager::new("1.0.0", DistributionProfile::Commercial)
        .with_size_budget(ReleaseTarget::DesktopLinux, 4);
    assert!(matches!(
        tight.package_target(ReleaseTarget::DesktopLinux, &base_linux, None),
        Err(PackagerError::SizeMismatch { .. })
    ));

    // BrowserWasm requires a compliant WasmDeliveryConfig.
    let wasm_arts = vec![
        ReleaseArtifactSpec {
            path: "index.html".to_owned(),
            bytes: b"<html></html>".to_vec(),
            license: AssetLicenseMeta::first_party("MIT"),
            offline_self_contained: true,
        },
        ReleaseArtifactSpec {
            path: "boot-manifest.json".to_owned(),
            bytes: b"{}".to_vec(),
            license: AssetLicenseMeta::first_party("MIT"),
            offline_self_contained: true,
        },
        ReleaseArtifactSpec {
            path: "pkg/elysian_fields.wasm".to_owned(),
            bytes: b"\0asm".to_vec(),
            license: AssetLicenseMeta::first_party("MIT"),
            offline_self_contained: true,
        },
    ];
    assert!(
        commercial
            .package_target(ReleaseTarget::BrowserWasm, &wasm_arts, None)
            .is_err()
    );
    let cfg = WasmDeliveryConfig::compliant_default();
    let wasm_bundle = commercial
        .package_target(ReleaseTarget::BrowserWasm, &wasm_arts, Some(&cfg))
        .expect("compliant BrowserWasm bundle");
    assert!(wasm_bundle.wasm_checklist.expect("checklist").all_passed);
}

#[test]
fn g141_integrity_table_spdx_expression_and_sbom_guards() {
    let payload = b"integrity-check-payload".to_vec();
    let mut records = BTreeMap::new();
    records.insert(
        "wrong_key.bin".to_owned(),
        ef_release_packager::IntegrityRecord {
            path: "real_path.bin".to_owned(),
            size_bytes: payload.len() as u64,
            sha256_hex: sha256_hex(&payload),
            fnv1a64_hex: fnv1a64_hex(&payload),
            offline_self_contained: true,
        },
    );
    let table = ArtifactIntegrityTable { records };
    let mut payloads = BTreeMap::new();
    payloads.insert("wrong_key.bin".to_owned(), payload);
    assert!(matches!(
        table.verify_payloads(&payloads),
        Err(PackagerError::Serialization(_))
    ));

    // SPDX expression edge cases.
    assert_eq!(
        evaluate_spdx_expression("MIT OR GPL-3.0-only", ALLOWED_SPDX_LICENSES),
        Ok(true)
    );
    assert_eq!(
        evaluate_spdx_expression("MIT AND GPL-3.0-only", ALLOWED_SPDX_LICENSES),
        Ok(false)
    );
    assert!(
        evaluate_spdx_expression("Apache-2.0 WITH LLVM-exception", ALLOWED_SPDX_LICENSES).is_err()
    );
    assert!(evaluate_spdx_expression("(MIT", ALLOWED_SPDX_LICENSES).is_err());
    assert!(evaluate_spdx_expression("MIT Apache-2.0", ALLOWED_SPDX_LICENSES).is_err());
    assert!(evaluate_spdx_expression("   ", ALLOWED_SPDX_LICENSES).is_err());

    // SBOM audit rejects empty, unpinned, missing license, and duplicate entries.
    assert!(matches!(
        audit_sbom("1.0.0", &[]),
        Err(PackagerError::EmptySbom)
    ));
    for bad_ver in ["^1.0.0", ">=1.0.0", "1.0.*", "1.0"] {
        let comp = SbomComponent::cargo("demo", bad_ver, Some("MIT"), None, false);
        assert!(matches!(
            audit_sbom("1.0.0", &[comp]),
            Err(PackagerError::UnpinnedDependency { .. })
        ));
    }
    let no_lic = SbomComponent::cargo("demo", "1.0.0", None, None, false);
    assert!(matches!(
        audit_sbom("1.0.0", &[no_lic]),
        Err(PackagerError::MissingLicense(_))
    ));
    let dup_comp = SbomComponent::cargo("demo", "1.0.0", Some("MIT"), None, false);
    assert!(matches!(
        audit_sbom("1.0.0", &[dup_comp.clone(), dup_comp]),
        Err(PackagerError::DuplicateComponent { .. })
    ));

    let valid = audit_sbom(
        "1.0.0",
        &[
            SbomComponent::cargo("zeta", "2.0.0", Some("Apache-2.0"), None, false),
            SbomComponent::cargo("alpha", "0.1.0", Some("MIT"), None, true),
        ],
    )
    .expect("valid sbom");
    let cdx = render_cyclonedx_json(&valid).expect("cyclonedx json");
    assert!(cdx.is_ascii());
    assert!(cdx.find("alpha").expect("alpha") < cdx.find("zeta").expect("zeta"));
}

#[test]
fn g141_incremental_sha256_matches_ef_core_and_checksums_file_sorts() {
    let long_buf: Vec<u8> = (0_u32..140_000).map(|i| (i % 251) as u8).collect();
    let samples: [&[u8]; 6] = [
        b"",
        b"abc",
        &[b'a'; 55],
        &[b'b'; 56],
        &[b'c'; 64],
        &long_buf,
    ];
    for data in samples {
        let mut inc = Sha256::new();
        for chunk in data.chunks(1_021) {
            inc.update(chunk);
        }
        let digest = inc.finalize();
        let mut hex = String::with_capacity(64);
        for b in digest {
            hex.push_str(&format!("{b:02x}"));
        }
        assert_eq!(hex, sha256_hex(data));
    }

    let h_a = sha256_hex(b"a");
    let h_b = sha256_hex(b"b");
    let text = format_checksums_file(&[
        ("z.bin".to_owned(), h_b.clone()),
        ("a.bin".to_owned(), h_a.clone()),
    ])
    .expect("format checksums");
    assert_eq!(text, format!("{h_a}  a.bin\n{h_b}  z.bin\n"));
    assert!(matches!(
        format_checksums_file(&[("bad.bin".to_owned(), "XYZ".to_owned())]),
        Err(PackagerError::InvalidSha256Hex(_))
    ));
}
