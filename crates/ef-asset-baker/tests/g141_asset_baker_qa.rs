//! G141 integration QA tests for `ef-asset-baker` covering Commercial vs
//! NonCommercial Voicebox licensing gates, SHA-256 and FNV-1a manifest
//! integrity, LOD chain bounds, and malformed bake config handling.

#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_asset_baker::{
    AssetBakerError, AssetManifestBoundsError, BakedManifestAsset, MAX_LOD_LEVELS,
    MAX_LOD_TRIS_CEILING, MAX_MANIFEST_TOTAL_BYTES, SHA256_HEX_LEN, bake_voicebox_pack,
    checked_accumulate_bytes_pure, digest_manifest_assets, records_to_asset_inputs,
    validate_lod_tris_chain, validate_manifest_entries, validate_sha256_lower_hex,
};
use ef_asset_pipeline::DistributionProfile;
use ef_hsr_sets::{PlanarSetId, records_for_planar_set};

static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct ScopedTempDir {
    path: PathBuf,
}

impl ScopedTempDir {
    fn new(tag: &str) -> Self {
        let id = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef_g141_asset_baker_{tag}_{pid}_{id}"));
        let _ = fs::remove_dir_all(&path);
        Self { path }
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn voicebox_commercial_gate_fails_closed_without_emitting_files() {
    let mut input =
        records_to_asset_inputs(&records_for_planar_set(PlanarSetId::PenaconySet1))[0].clone();
    input.voice_cue_id = Some("vo_cloned_unlicensed_probe".to_owned());
    input.cloned_voice = true;
    input.fallback_voice_id = None;

    let comm_dir = ScopedTempDir::new("comm_blocked");
    let err = bake_voicebox_pack(
        "PEN",
        std::slice::from_ref(&input),
        &comm_dir.path,
        24_000,
        DistributionProfile::Commercial,
    )
    .expect_err("commercial profile must reject cloned voice without fallback");
    assert!(matches!(
        err,
        AssetBakerError::AudioValidation {
            blocked_commercial_stems,
            ..
        } if !blocked_commercial_stems.is_empty()
    ));
    assert!(
        !comm_dir.path.exists(),
        "failed commercial gate must not create partial output directory"
    );

    let non_comm_dir = ScopedTempDir::new("non_comm_ok");
    let manifest_a = bake_voicebox_pack(
        "PEN",
        std::slice::from_ref(&input),
        &non_comm_dir.path,
        24_000,
        DistributionProfile::NonCommercial,
    )
    .expect("non-commercial profile allows cloned voice");
    assert!(manifest_a.validation_passed);
    assert_eq!(manifest_a.cues.len(), 1);
    assert!(manifest_a.cues[0].cloned_voice);

    let manifest_b = bake_voicebox_pack(
        "PEN",
        &[input],
        &non_comm_dir.path,
        24_000,
        DistributionProfile::NonCommercial,
    )
    .expect("repeat non-commercial bake");
    assert_eq!(manifest_a.pack_hash, manifest_b.pack_hash);
    assert_eq!(manifest_a.total_bytes, manifest_b.total_bytes);
}

#[test]
fn digest_sha_format_and_manifest_fnv1a_digest_sensitivity() {
    let valid_a = "0123456789abcdef".repeat(4);
    assert_eq!(validate_sha256_lower_hex(&valid_a), Ok(valid_a.as_str()));

    for bad_len in [0_usize, SHA256_HEX_LEN - 1, SHA256_HEX_LEN + 1] {
        assert_eq!(
            validate_sha256_lower_hex(&"0".repeat(bad_len)),
            Err(AssetManifestBoundsError::InvalidSha256Length { len: bad_len })
        );
    }
    for bad_byte in *b"gGF -_z" {
        let mut raw = "a".repeat(SHA256_HEX_LEN - 1);
        raw.push(char::from(bad_byte));
        assert_eq!(
            validate_sha256_lower_hex(&raw),
            Err(AssetManifestBoundsError::InvalidSha256Byte { byte: bad_byte })
        );
    }

    let base = vec![BakedManifestAsset {
        asset_id: "card_alpha".to_owned(),
        sha256_hex: valid_a.clone(),
        byte_size: 256,
        lod_tris: vec![12_000, 6_000, 3_000],
    }];
    let base_digest = digest_manifest_assets(&base);
    assert_eq!(base_digest, digest_manifest_assets(&base));

    let mut diff_id = base.clone();
    diff_id[0].asset_id = "card_beta".to_owned();
    assert_ne!(base_digest, digest_manifest_assets(&diff_id));

    let mut diff_sha = base.clone();
    diff_sha[0].sha256_hex = "fedcba9876543210".repeat(4);
    assert_ne!(base_digest, digest_manifest_assets(&diff_sha));

    let mut diff_size = base.clone();
    diff_size[0].byte_size = 257;
    assert_ne!(base_digest, digest_manifest_assets(&diff_size));

    let mut diff_lod = base;
    diff_lod[0].lod_tris.push(0);
    assert_ne!(base_digest, digest_manifest_assets(&diff_lod));
}

#[test]
fn lod_chain_edge_cases_and_manifest_global_cap_enforced() {
    assert!(validate_lod_tris_chain(&[MAX_LOD_TRIS_CEILING]).is_ok());
    assert!(validate_lod_tris_chain(&[1_000, 1_000, 500, 0, 0]).is_ok());
    assert_eq!(
        validate_lod_tris_chain(&[1_000; MAX_LOD_LEVELS + 1]),
        Err(AssetManifestBoundsError::InvalidLodLevelCount {
            count: MAX_LOD_LEVELS + 1
        })
    );
    assert_eq!(
        validate_lod_tris_chain(&[400, 401]),
        Err(AssetManifestBoundsError::LodNotMonotonic {
            prev_tris: 400,
            next_tris: 401
        })
    );

    assert_eq!(
        checked_accumulate_bytes_pure(MAX_MANIFEST_TOTAL_BYTES, 1, u64::MAX),
        Err(AssetManifestBoundsError::ByteTotalExceedsCap {
            attempted: MAX_MANIFEST_TOTAL_BYTES + 1,
            cap: MAX_MANIFEST_TOTAL_BYTES
        })
    );

    let sha = "a".repeat(SHA256_HEX_LEN);
    let oversized_entries = vec![
        BakedManifestAsset {
            asset_id: "big_a".to_owned(),
            sha256_hex: sha.clone(),
            byte_size: u64::MAX / 2 + 1,
            lod_tris: vec![1_000],
        },
        BakedManifestAsset {
            asset_id: "big_b".to_owned(),
            sha256_hex: sha.clone(),
            byte_size: u64::MAX / 2 + 1,
            lod_tris: vec![1_000],
        },
    ];
    assert_eq!(
        validate_manifest_entries(&oversized_entries, u64::MAX),
        Err(AssetManifestBoundsError::ByteTotalExceedsCap {
            attempted: u64::MAX / 2 + 1,
            cap: MAX_MANIFEST_TOTAL_BYTES
        })
    );

    let bad_sha_entry = [BakedManifestAsset {
        asset_id: "bad_sha".to_owned(),
        sha256_hex: "not-a-sha".to_owned(),
        byte_size: 10,
        lod_tris: vec![10],
    }];
    assert_eq!(
        validate_manifest_entries(&bad_sha_entry, 1_024),
        Err(AssetManifestBoundsError::InvalidSha256Length { len: 9 })
    );

    let empty_lod_entry = [BakedManifestAsset {
        asset_id: "no_lod".to_owned(),
        sha256_hex: sha,
        byte_size: 10,
        lod_tris: Vec::new(),
    }];
    assert_eq!(
        validate_manifest_entries(&empty_lod_entry, 1_024),
        Err(AssetManifestBoundsError::InvalidLodLevelCount { count: 0 })
    );
}
