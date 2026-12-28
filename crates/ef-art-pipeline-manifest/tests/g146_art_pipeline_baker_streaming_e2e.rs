//! G146.44 E2E QA suite for `ef-art-pipeline-manifest`:
//! - Control, C1, invisible/bidi format char rejection in manifest fields
//! - Forbidden percent-encoding (`%3a`, `%40`, `%25`, `%2e`, `%2f`, `%5c`, `%00`) rejection

#![forbid(unsafe_code)]

use ef_art_pipeline_manifest::{
    AssetSlotKind, LFS_MANIFEST_SCHEMA_VERSION, LfsAssetEntry, LfsManifestV1, LicenseTier,
};

#[test]
fn manifest_rejects_invisible_bidi_and_extended_percent_encodings() {
    let valid_sha = "a".repeat(64);
    for bad in [
        "slot\u{0085}id",
        "slot\u{200b}id",
        "slot\u{202e}id",
        "slot\u{00ad}id",
        "slot%3afoo",
        "slot%40host",
        "slot%252e",
        "../escape",
    ] {
        let entry = LfsAssetEntry::with_formatted_pointer(
            bad,
            AssetSlotKind::CardArt2d,
            valid_sha.clone(),
            1_024,
            LicenseTier::CleanRoomOriginal,
            None,
            "prompt-ref-01",
        )
        .expect("entry builds");
        let manifest = LfsManifestV1 {
            schema_version: LFS_MANIFEST_SCHEMA_VERSION,
            entries: vec![entry],
        };
        let report = manifest.validate();
        assert!(
            !report.valid,
            "manifest validation must reject hostile slot_id {bad:?}"
        );
    }
}
