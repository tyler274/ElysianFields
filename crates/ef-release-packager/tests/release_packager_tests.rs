use ef_release_packager::{
    ALLOWED_SPDX_LICENSES, ArtifactKind, BundleArtifactInput, BundleManifest, NIST_SHA256_ABC,
    NIST_SHA256_EMPTY, PackagerError, Platform, SbomComponent, Sha256, WASM_STATIC_MOUNT_PATH,
    audit_sbom, evaluate_spdx_expression, format_checksums_file, is_pinned_semver,
    render_cyclonedx_json, run_release_packager_showcase, run_release_packager_showcase_json,
    sha256_hex, validate_mount_path, validate_relative_bundle_path, validate_sha256_hex,
    validate_version, verify_nist_vectors, verify_sha256,
};
use std::collections::BTreeMap;

fn sample_artifact(
    path: &str,
    data: &[u8],
    kind: ArtifactKind,
    executable: bool,
) -> BundleArtifactInput {
    BundleArtifactInput {
        path: path.to_owned(),
        kind,
        contents: data.to_vec(),
        executable,
    }
}

fn artifact_map(items: &[BundleArtifactInput]) -> BTreeMap<String, Vec<u8>> {
    items
        .iter()
        .map(|item| (item.path.clone(), item.contents.clone()))
        .collect()
}

#[test]
fn sha256_matches_nist_empty_vector() {
    assert_eq!(sha256_hex(b""), NIST_SHA256_EMPTY);
    assert!(verify_nist_vectors());
}

#[test]
fn sha256_matches_nist_abc_vector() {
    assert_eq!(sha256_hex(b"abc"), NIST_SHA256_ABC);
}

#[test]
fn sha256_matches_nist_multiblock_and_streaming_boundaries() {
    let msg = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    let expected = "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1";
    assert_eq!(sha256_hex(msg), expected);

    // Byte-by-byte streaming update must match single-shot hashing.
    let mut h = Sha256::new();
    for chunk in msg.chunks(1) {
        h.update(chunk);
    }
    let digest = h.finalize();
    let streamed: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(streamed, expected);

    // Exercise 55, 56, 63, 64, and 65 byte padding boundaries against incremental chunking.
    for len in [55usize, 56, 63, 64, 65, 128] {
        let data: Vec<u8> = (0..len).map(|i| (i * 31 + 7) as u8).collect();
        let single = sha256_hex(&data);
        let mut inc = Sha256::new();
        inc.update(&data[..len / 3]);
        inc.update(&data[len / 3..]);
        let inc_hex: String = inc.finalize().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(inc_hex, single, "streaming mismatch at length {len}");
    }
}

#[test]
fn sha256_verification_rejects_mismatch_and_invalid_hex() {
    assert!(verify_sha256("a.bin", b"abc", NIST_SHA256_ABC).is_ok());

    let err = verify_sha256("a.bin", b"abd", NIST_SHA256_ABC).unwrap_err();
    assert!(matches!(err, PackagerError::ChecksumMismatch { .. }));

    for bad in [
        "",
        "abcd",
        "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
        "zzzz16bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ] {
        assert!(matches!(
            validate_sha256_hex(bad),
            Err(PackagerError::InvalidSha256Hex(_))
        ));
    }
}

#[test]
fn checksums_file_is_sorted_and_validates_digests() {
    let entries = vec![
        ("z/file.bin".to_owned(), NIST_SHA256_ABC.to_owned()),
        ("a/file.bin".to_owned(), NIST_SHA256_EMPTY.to_owned()),
    ];
    let text = format_checksums_file(&entries).unwrap();
    let expected = format!("{NIST_SHA256_EMPTY}  a/file.bin\n{NIST_SHA256_ABC}  z/file.bin\n");
    assert_eq!(text, expected);

    let bad = vec![("bad.bin".to_owned(), "not-a-digest".to_owned())];
    assert!(format_checksums_file(&bad).is_err());
}

#[test]
fn builds_and_verifies_all_four_platform_manifests() {
    let cases = [
        (
            Platform::Linux,
            None,
            "x86_64-unknown-linux-gnu",
            "elysian-fields-1.2.3-linux-x86_64.tar.gz",
            "bin/ef-game-app",
        ),
        (
            Platform::MacOs,
            None,
            "aarch64-apple-darwin",
            "elysian-fields-1.2.3-macos-arm64.tar.gz",
            "Elysian Fields.app/Contents/MacOS/ef-game-app",
        ),
        (
            Platform::Windows,
            None,
            "x86_64-pc-windows-msvc",
            "elysian-fields-1.2.3-windows-x86_64.zip",
            "ef-game-app.exe",
        ),
        (
            Platform::Wasm,
            Some(WASM_STATIC_MOUNT_PATH),
            "wasm32-unknown-unknown",
            "elysian-fields-1.2.3-wasm32-web.tar.gz",
            "elysianfields/ef_game_app_bg.wasm",
        ),
    ];

    for (platform, mount, triple, archive, entry_path) in cases {
        let items = vec![
            sample_artifact(entry_path, b"payload-main", ArtifactKind::Binary, true),
            sample_artifact("SHA256SUMS", b"checksums", ArtifactKind::Checksum, false),
        ];
        let manifest = BundleManifest::build("1.2.3", platform, mount, &items).unwrap();
        assert_eq!(manifest.target_triple, triple);
        assert_eq!(manifest.archive_name, archive);
        assert_eq!(manifest.static_mount_path.as_deref(), mount);
        assert_eq!(manifest.entries.len(), 2);
        assert_eq!(manifest.total_size_bytes, 21);
        manifest.verify_payloads(&artifact_map(&items)).unwrap();
    }
}

#[test]
fn wasm_elysianfields_mount_contract_is_fail_closed() {
    assert!(validate_mount_path(Platform::Wasm, Some("/elysianfields")).is_ok());
    for bad in [
        None,
        Some(""),
        Some("/"),
        Some("/elysianfields/"),
        Some("/other"),
        Some("/elysianfields/../x"),
    ] {
        assert!(
            matches!(
                validate_mount_path(Platform::Wasm, bad),
                Err(PackagerError::InvalidWasmMount { .. })
            ),
            "expected mount rejection for {bad:?}"
        );
    }
    for native in [Platform::Linux, Platform::MacOs, Platform::Windows] {
        assert!(validate_mount_path(native, None).is_ok());
        assert!(matches!(
            validate_mount_path(native, Some("/elysianfields")),
            Err(PackagerError::InvalidWasmMount { .. })
        ));
    }
}

#[test]
fn path_traversal_and_unsafe_paths_are_rejected() {
    let overlong = "a/".repeat(130);
    let bad_paths = [
        "",
        "../etc/passwd",
        "bin/../../escape",
        "./bin/app",
        "bin/./app",
        "/etc/passwd",
        "\\windows\\system32\\cmd.exe",
        "bin\\ef-cli.exe",
        "bin//ef-cli",
        "bin/",
        "C:/Windows/win.ini",
        "file://etc/passwd",
        "assets/%2e%2e/secret",
        "assets/%2Fsecret",
        "assets/%5csecret",
        "bin/app\0.exe",
        "bin/app\n",
        &overlong,
    ];
    for bad in bad_paths {
        assert!(
            matches!(
                validate_relative_bundle_path(bad),
                Err(PackagerError::PathTraversal { .. })
            ),
            "expected path rejection for {bad:?}"
        );
    }
    assert!(validate_relative_bundle_path("Elysian Fields.app/Contents/Info.plist").is_ok());
    assert!(validate_relative_bundle_path("elysianfields/ef_game_app_bg.wasm").is_ok());
}

#[test]
fn manifest_rejects_duplicates_empty_bundles_and_bad_versions() {
    let dup = vec![
        sample_artifact("bin/ef-cli", b"a", ArtifactKind::Binary, true),
        sample_artifact("bin/ef-cli", b"b", ArtifactKind::Binary, true),
    ];
    assert!(matches!(
        BundleManifest::build("0.1.0", Platform::Linux, None, &dup),
        Err(PackagerError::DuplicatePath { .. })
    ));

    assert!(matches!(
        BundleManifest::build("0.1.0", Platform::Linux, None, &[]),
        Err(PackagerError::EmptyBundle(Platform::Linux))
    ));

    for bad_ver in ["", "../1.0", "1.0 2", ".0.1", "1..0", "v1/2"] {
        assert!(matches!(
            validate_version(bad_ver),
            Err(PackagerError::InvalidVersion(_))
        ));
    }
    assert!(validate_version("0.1.0-rc.1").is_ok());
}

#[test]
fn manifest_integrity_detects_tampering_unsorted_entries_and_missing_payloads() {
    let items = vec![
        sample_artifact("a/first", b"111", ArtifactKind::Documentation, false),
        sample_artifact("b/second", b"2222", ArtifactKind::Binary, true),
    ];
    let manifest = BundleManifest::build("0.1.0", Platform::Linux, None, &items).unwrap();

    // Tampered payload bytes.
    let mut bad_bytes = artifact_map(&items);
    bad_bytes.insert("a/first".to_owned(), b"999".to_vec());
    assert!(matches!(
        manifest.verify_payloads(&bad_bytes),
        Err(PackagerError::ChecksumMismatch { .. })
    ));

    // Size mismatch.
    let mut bad_size = artifact_map(&items);
    bad_size.insert("a/first".to_owned(), b"11".to_vec());
    assert!(matches!(
        manifest.verify_payloads(&bad_size),
        Err(PackagerError::SizeMismatch { .. })
    ));

    // Missing artifact.
    let mut missing = artifact_map(&items);
    missing.remove("b/second");
    assert!(matches!(
        manifest.verify_payloads(&missing),
        Err(PackagerError::MissingArtifact(_))
    ));

    // Tampered manifest digest.
    let mut tampered = manifest.clone();
    tampered.version = "0.2.0".to_owned();
    assert!(matches!(
        tampered.verify_integrity(),
        Err(PackagerError::ChecksumMismatch { .. })
    ));

    // Unsorted entries.
    let mut unsorted = manifest;
    unsorted.entries.reverse();
    assert!(matches!(
        unsorted.verify_integrity(),
        Err(PackagerError::UnsortedEntries(Platform::Linux))
    ));
}

#[test]
fn manifest_is_deterministic_independent_of_input_order() {
    let a = sample_artifact(
        "share/app.desktop",
        b"desk",
        ArtifactKind::DesktopEntry,
        false,
    );
    let b = sample_artifact("bin/ef-game-app", b"game", ArtifactKind::Binary, true);
    let c = sample_artifact("bin/ef-cli", b"cli", ArtifactKind::Binary, true);

    let m1 = BundleManifest::build(
        "0.1.0",
        Platform::Linux,
        None,
        &[a.clone(), b.clone(), c.clone()],
    )
    .unwrap();
    let m2 = BundleManifest::build("0.1.0", Platform::Linux, None, &[c, a, b]).unwrap();
    assert_eq!(m1, m2);
    assert_eq!(m1.manifest_sha256, m2.manifest_sha256);
    assert_eq!(
        serde_json::to_string(&m1).unwrap(),
        serde_json::to_string(&m2).unwrap()
    );
}

#[test]
fn sbom_accepts_every_allowed_spdx_identifier() {
    assert_eq!(
        ALLOWED_SPDX_LICENSES,
        &[
            "MIT",
            "Apache-2.0",
            "BSD-3-Clause",
            "BSD-2-Clause",
            "ISC",
            "MPL-2.0",
            "Zlib",
            "Unicode-3.0",
        ]
    );
    let comps: Vec<SbomComponent> = ALLOWED_SPDX_LICENSES
        .iter()
        .enumerate()
        .map(|(i, lic)| {
            SbomComponent::cargo(&format!("crate-{i}"), "1.0.0", Some(lic), None, false)
        })
        .collect();
    let report = audit_sbom("0.1.0", &comps).unwrap();
    assert!(report.compliant);
    assert_eq!(report.component_count, ALLOWED_SPDX_LICENSES.len());
}

#[test]
fn sbom_spdx_expression_evaluator_handles_and_or_and_parens() {
    assert_eq!(
        evaluate_spdx_expression("MIT OR Apache-2.0", ALLOWED_SPDX_LICENSES),
        Ok(true)
    );
    assert_eq!(
        evaluate_spdx_expression("MIT OR GPL-3.0-only", ALLOWED_SPDX_LICENSES),
        Ok(true)
    );
    assert_eq!(
        evaluate_spdx_expression("(MIT OR Apache-2.0) AND Unicode-3.0", ALLOWED_SPDX_LICENSES),
        Ok(true)
    );
    assert_eq!(
        evaluate_spdx_expression("MIT AND GPL-3.0-only", ALLOWED_SPDX_LICENSES),
        Ok(false)
    );
    assert_eq!(
        evaluate_spdx_expression("GPL-3.0-only OR AGPL-3.0-only", ALLOWED_SPDX_LICENSES),
        Ok(false)
    );

    assert!(evaluate_spdx_expression("", ALLOWED_SPDX_LICENSES).is_err());
    assert!(evaluate_spdx_expression("MIT AND", ALLOWED_SPDX_LICENSES).is_err());
    assert!(evaluate_spdx_expression("(MIT OR Apache-2.0", ALLOWED_SPDX_LICENSES).is_err());
    assert!(
        evaluate_spdx_expression("Apache-2.0 WITH LLVM-exception", ALLOWED_SPDX_LICENSES).is_err()
    );
}

#[test]
fn sbom_fails_closed_on_copyleft_and_unknown_licenses() {
    for bad in [
        "GPL-3.0-only",
        "GPL-2.0-or-later",
        "LGPL-2.1-only",
        "AGPL-3.0-only",
        "SSPL-1.0",
        "UNLICENSED",
        "LicenseRef-Proprietary",
        "MIT AND GPL-3.0-only",
        "Apache-2.0 WITH LLVM-exception",
    ] {
        let comp = SbomComponent::cargo("bad-crate", "1.0.0", Some(bad), None, false);
        assert!(
            matches!(
                audit_sbom("0.1.0", &[comp]),
                Err(PackagerError::DisallowedLicense { .. })
            ),
            "expected disallowed license for {bad}"
        );
    }

    let missing = SbomComponent::cargo("no-lic", "1.0.0", None, None, false);
    assert!(matches!(
        audit_sbom("0.1.0", &[missing]),
        Err(PackagerError::MissingLicense(_))
    ));

    let blank = SbomComponent::cargo("blank-lic", "1.0.0", Some("   "), None, false);
    assert!(matches!(
        audit_sbom("0.1.0", &[blank]),
        Err(PackagerError::MissingLicense(_))
    ));
}

#[test]
fn sbom_fails_closed_on_unpinned_versions() {
    for unpinned in [
        "", "*", "^1.0.0", "~1.0.0", ">=1.0.0", "1.0", "1.x.0", "latest", "git:main", "1.0.0 ",
    ] {
        assert!(
            !is_pinned_semver(unpinned),
            "expected unpinned for {unpinned:?}"
        );
        let comp = SbomComponent::cargo("dep", unpinned, Some("MIT"), None, false);
        assert!(matches!(
            audit_sbom("0.1.0", &[comp]),
            Err(PackagerError::UnpinnedDependency { .. })
        ));
    }

    for pinned in ["0.1.0", "1.2.3", "2.0.0-rc.1", "0.20.1+build.42"] {
        assert!(is_pinned_semver(pinned), "expected pinned for {pinned:?}");
    }
}

#[test]
fn sbom_rejects_empty_duplicates_bad_names_and_bad_hashes() {
    assert!(matches!(
        audit_sbom("0.1.0", &[]),
        Err(PackagerError::EmptySbom)
    ));

    let dup = vec![
        SbomComponent::cargo("serde", "1.0.228", Some("MIT"), None, false),
        SbomComponent::cargo("serde", "1.0.228", Some("MIT"), None, false),
    ];
    assert!(matches!(
        audit_sbom("0.1.0", &dup),
        Err(PackagerError::DuplicateComponent { .. })
    ));

    let bad_name = SbomComponent::cargo("../evil", "1.0.0", Some("MIT"), None, false);
    assert!(matches!(
        audit_sbom("0.1.0", &[bad_name]),
        Err(PackagerError::InvalidPackageName(_))
    ));

    let bad_hash = SbomComponent::cargo("serde", "1.0.228", Some("MIT"), Some("deadbeef"), false);
    assert!(matches!(
        audit_sbom("0.1.0", &[bad_hash]),
        Err(PackagerError::InvalidSha256Hex(_))
    ));
}

#[test]
fn sbom_report_is_sorted_deterministic_and_renders_cyclonedx() {
    let a = SbomComponent::cargo("zeta", "1.0.0", Some("MIT"), Some(NIST_SHA256_EMPTY), false);
    let b = SbomComponent::cargo("alpha", "0.2.0", Some("Apache-2.0"), None, true);

    let r1 = audit_sbom("0.1.0", &[a.clone(), b.clone()]).unwrap();
    let r2 = audit_sbom("0.1.0", &[b, a]).unwrap();
    assert_eq!(r1, r2);
    assert_eq!(r1.components[0].name, "alpha");
    assert_eq!(r1.components[1].name, "zeta");
    assert_eq!(r1.components[0].purl, "pkg:cargo/alpha@0.2.0");

    let cdx1 = render_cyclonedx_json(&r1).unwrap();
    let cdx2 = render_cyclonedx_json(&r2).unwrap();
    assert_eq!(cdx1, cdx2);
    assert!(cdx1.contains("\"bomFormat\": \"CycloneDX\""));
    assert!(cdx1.contains("\"specVersion\": \"1.5\""));
    assert!(cdx1.contains(&r1.sbom_sha256));
}

#[test]
fn showcase_covers_all_four_platforms_and_is_deterministic() {
    let r1 = run_release_packager_showcase();
    let r2 = run_release_packager_showcase();

    assert!(r1.all_checks_passed, "checks failed: {:?}", r1.checks);
    assert!(r1.nist_sha256_vectors_ok);
    assert!(r1.sbom_compliant);
    assert!(r1.sbom_component_count >= 10);
    assert_eq!(r1.wasm_mount_path, "/elysianfields");
    assert_eq!(r1.platforms.len(), 4);
    assert_eq!(r1.manifests.len(), 4);
    assert!(r1.platforms.iter().all(|p| p.checksums_verified));
    assert_eq!(r1, r2);
    assert_eq!(r1.report_sha256, r2.report_sha256);
    assert!(validate_sha256_hex(&r1.report_sha256).is_ok());

    let j1 = run_release_packager_showcase_json();
    let j2 = run_release_packager_showcase_json();
    assert_eq!(j1, j2);
    let parsed: serde_json::Value = serde_json::from_str(&j1).unwrap();
    assert_eq!(parsed["all_checks_passed"], true);
    assert_eq!(parsed["wasm_mount_path"], "/elysianfields");
}

#[test]
fn platform_enum_roundtrips_via_serde_and_preserves_order() {
    assert_eq!(Platform::ALL.len(), 4);
    for (idx, platform) in Platform::ALL.iter().enumerate() {
        let json = serde_json::to_string(platform).unwrap();
        let back: Platform = serde_json::from_str(&json).unwrap();
        assert_eq!(*platform, back);
        if idx > 0 {
            assert!(Platform::ALL[idx - 1] < *platform);
        }
    }
    assert_eq!(Platform::Wasm.archive_extension(), "tar.gz");
    assert_eq!(Platform::Windows.archive_extension(), "zip");
}

#[test]
fn manifest_integrity_rejects_total_size_mismatch_and_bad_entry_digest() {
    let items = vec![sample_artifact(
        "bin/ef-cli",
        b"hello",
        ArtifactKind::Binary,
        true,
    )];
    let manifest = BundleManifest::build("0.1.0", Platform::Linux, None, &items).unwrap();

    let mut bad_total = manifest.clone();
    bad_total.total_size_bytes += 1;
    assert!(matches!(
        bad_total.verify_integrity(),
        Err(PackagerError::TotalSizeMismatch { .. })
    ));

    let mut bad_digest = manifest;
    bad_digest.entries[0].sha256 = "NOTHEX".to_owned();
    assert!(matches!(
        bad_digest.verify_integrity(),
        Err(PackagerError::InvalidSha256Hex(_))
    ));
}
