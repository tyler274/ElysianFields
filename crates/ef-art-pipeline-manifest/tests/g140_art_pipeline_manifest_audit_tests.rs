#![forbid(unsafe_code)]

//! Targeted audit regression tests for control-character field rejection,
//! `MAX_MANIFEST_SLOT_CAP` enforcement in `LfsManifestV1::validate`, oversized
//! incoming MCP request rejection, and locked commercial narrator UUID parity.

use ef_art_pipeline_manifest::mcp::MAX_MCP_PAYLOAD_BYTES;
use ef_art_pipeline_manifest::{
    AssetSlotKind, DistributionProfile, JSONRPC_INVALID_REQUEST, LFS_MANIFEST_SCHEMA_VERSION,
    LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID, LfsAssetEntry, LfsManifestV1, LicenseTier,
    MAX_MANIFEST_SLOT_CAP, evaluate_distribution_gate, format_lfs_pointer, handle_json_line,
    sha256_hex,
};
use serde_json::Value;

fn make_entry(
    slot_id: &str,
    kind: AssetSlotKind,
    license_tier: LicenseTier,
    prompt_ref_id: &str,
    commercial_fallback_id: Option<&str>,
) -> LfsAssetEntry {
    let sha = sha256_hex(slot_id.as_bytes());
    let size_bytes = 256;
    let lfs_pointer_text = format_lfs_pointer(&sha, size_bytes).expect("valid lfs pointer");
    LfsAssetEntry {
        slot_id: slot_id.to_owned(),
        kind,
        lfs_object_sha256: sha,
        size_bytes,
        license_tier,
        lfs_pointer_text,
        commercial_fallback_id: commercial_fallback_id.map(str::to_owned),
        prompt_ref_id: prompt_ref_id.to_owned(),
    }
}

#[test]
fn control_chars_rejected_in_slot_prompt_and_fallback_fields() {
    let cases = [
        (
            "bad\nslot",
            "prompt/ok",
            Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID),
            "slot_id",
        ),
        (
            "slot/tab",
            "prompt\tbad",
            Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID),
            "prompt_ref_id",
        ),
        ("slot/del", "prompt/ok", Some("fallback\x7fid"), "fallback"),
        (
            "slot\0nul",
            "prompt/ok",
            Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID),
            "slot_id_nul",
        ),
    ];

    for (slot_id, prompt_ref_id, fallback_id, label) in cases {
        let manifest = LfsManifestV1 {
            schema_version: LFS_MANIFEST_SCHEMA_VERSION,
            entries: vec![make_entry(
                slot_id,
                AssetSlotKind::VoiceStem,
                LicenseTier::NonCommercialClone,
                prompt_ref_id,
                fallback_id,
            )],
        };
        let report = manifest.validate();
        assert!(!report.valid, "case {label} must fail validation");
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.code == "control_char_in_field"),
            "case {label} expected control_char_in_field, got {:?}",
            report.issues
        );
    }
}

#[test]
fn validate_rejects_entries_above_max_manifest_slot_cap() {
    let count = (MAX_MANIFEST_SLOT_CAP as usize) + 1;
    let shared_sha = sha256_hex(b"shared-card-art");
    let shared_pointer = format_lfs_pointer(&shared_sha, 128).expect("valid lfs pointer");
    let entries = (0..count)
        .map(|i| LfsAssetEntry {
            slot_id: format!("card/{i:05}"),
            kind: AssetSlotKind::CardArt2d,
            lfs_object_sha256: shared_sha.clone(),
            size_bytes: 128,
            license_tier: LicenseTier::CleanRoomOriginal,
            lfs_pointer_text: shared_pointer.clone(),
            commercial_fallback_id: None,
            prompt_ref_id: "prompt/card".to_owned(),
        })
        .collect();

    let manifest = LfsManifestV1 {
        schema_version: LFS_MANIFEST_SCHEMA_VERSION,
        entries,
    };
    let report = manifest.validate();
    assert!(!report.valid);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| { issue.slot_id == "<manifest>" && issue.code == "slot_cap_exceeded" })
    );
}

#[test]
fn mcp_rejects_oversized_request_line_before_parsing() {
    let oversized = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"pad\":\"{}\"}}",
        "a".repeat(MAX_MCP_PAYLOAD_BYTES)
    );
    assert!(oversized.len() > MAX_MCP_PAYLOAD_BYTES);

    let raw_response = handle_json_line(&oversized).expect("must return JSON-RPC error");
    let parsed: Value = serde_json::from_str(&raw_response).expect("valid JSON error response");
    assert_eq!(parsed["jsonrpc"], "2.0");
    assert!(parsed["id"].is_null());
    assert_eq!(parsed["error"]["code"], JSONRPC_INVALID_REQUEST);
    let msg = parsed["error"]["message"].as_str().unwrap_or_default();
    assert!(
        msg.contains("max payload cap"),
        "unexpected error message: {msg}"
    );
}

#[test]
fn locked_commercial_narrator_fallback_uuid_is_preserved() {
    assert_eq!(
        LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let ok_manifest = LfsManifestV1 {
        schema_version: LFS_MANIFEST_SCHEMA_VERSION,
        entries: vec![make_entry(
            "voice/narrator_line_01",
            AssetSlotKind::VoiceStem,
            LicenseTier::NonCommercialClone,
            "prompt/narrator",
            Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID),
        )],
    };
    let report = ok_manifest.validate();
    assert!(report.valid, "unexpected issues: {:?}", report.issues);

    let commercial = evaluate_distribution_gate(&ok_manifest, DistributionProfile::Commercial);
    assert!(commercial.allowed);
    assert_eq!(commercial.blocker_count, 0);
    assert_eq!(commercial.fallback_routed_count, 1);

    let missing_fallback = LfsManifestV1 {
        schema_version: LFS_MANIFEST_SCHEMA_VERSION,
        entries: vec![make_entry(
            "voice/narrator_line_02",
            AssetSlotKind::VoiceStem,
            LicenseTier::NonCommercialClone,
            "prompt/narrator",
            Some("00000000-0000-0000-0000-000000000000"),
        )],
    };
    let blocked = evaluate_distribution_gate(&missing_fallback, DistributionProfile::Commercial);
    assert!(!blocked.allowed);
    assert_eq!(blocked.blocker_count, 1);
    assert_eq!(blocked.blockers[0].code, "missing_narrator_fallback_uuid");
}
