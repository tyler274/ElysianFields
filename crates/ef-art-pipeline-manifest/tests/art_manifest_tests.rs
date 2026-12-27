// SPDX-License-Identifier: MIT
//! Integration tests for `ef-art-pipeline-manifest`: FIPS 180-4 SHA-256 vectors,
//! Git-LFS pointer round-trips and tamper rejection, deduplication, `Dev` allow
//! vs `Commercial` fail-closed gates, CLI subcommands, and stdio MCP framing.

use std::io::{Cursor, Write};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use ef_art_pipeline_manifest::{
    AssetSlotKind, DistributionGateReport, DistributionProfile, GIT_LFS_POINTER_VERSION,
    LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID, LfsAssetEntry, LfsManifestV1, LicenseTier,
    ReplacementAction, evaluate_distribution_gate, format_lfs_pointer, parse_lfs_pointer,
    serve_mcp, sha256_hex,
};
use serde_json::{Value, json};

fn temp_file_path(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "ef-art-manifest-{label}-{}-{nanos}.json",
        std::process::id()
    ))
}

fn make_entry(
    slot_id: &str,
    kind: AssetSlotKind,
    payload: &[u8],
    license_tier: LicenseTier,
    fallback: Option<&str>,
    prompt_ref_id: &str,
) -> LfsAssetEntry {
    LfsAssetEntry::with_formatted_pointer(
        slot_id,
        kind,
        sha256_hex(payload),
        payload.len() as u64,
        license_tier,
        fallback.map(str::to_owned),
        prompt_ref_id,
    )
    .expect("valid entry")
}

#[test]
fn fips_180_4_sha256_known_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn lfs_pointer_round_trip_and_tamper_rejection() {
    let digest = sha256_hex(b"synthetic-card-plate-v1");
    for size in [0u64, 1, 4096, u64::MAX] {
        let formatted = format_lfs_pointer(&digest, size).expect("format");
        let parsed = parse_lfs_pointer(&formatted).expect("parse");
        assert_eq!(parsed.version, GIT_LFS_POINTER_VERSION);
        assert_eq!(parsed.sha256, digest);
        assert_eq!(parsed.size_bytes, size);
    }

    assert!(format_lfs_pointer(&digest.to_ascii_uppercase(), 10).is_err());
    assert!(format_lfs_pointer("deadbeef", 10).is_err());
    assert!(parse_lfs_pointer("").is_err());
    assert!(
        parse_lfs_pointer(&format!(
            "version {GIT_LFS_POINTER_VERSION}\r\noid sha256:{digest}\r\nsize 10\r\n"
        ))
        .is_err()
    );
    assert!(
        parse_lfs_pointer(&format!(
            "version https://git-lfs.github.com/spec/v2\noid sha256:{digest}\nsize 10\n"
        ))
        .is_err()
    );
    assert!(
        parse_lfs_pointer(&format!(
            "version {GIT_LFS_POINTER_VERSION}\noid sha256:{}\nsize 10\n",
            digest.to_ascii_uppercase()
        ))
        .is_err()
    );
    assert!(
        parse_lfs_pointer(&format!(
            "version {GIT_LFS_POINTER_VERSION}\noid sha256:{digest}\nsize 10\nextra bad\n"
        ))
        .is_err()
    );
    assert!(
        parse_lfs_pointer(&format!(
            "version {GIT_LFS_POINTER_VERSION}\noid sha256:{digest}\n"
        ))
        .is_err()
    );

    let mut tampered = make_entry(
        "card-01",
        AssetSlotKind::CardArt2d,
        b"original-bytes",
        LicenseTier::CleanRoomOriginal,
        None,
        "pp-card-01",
    );
    tampered.size_bytes = 999;
    let report = LfsManifestV1::new(vec![tampered]).validate();
    assert!(!report.valid);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.code == "pointer_size_mismatch")
    );
}

#[test]
fn deterministic_sorting_deduplication_and_size_conflict() {
    let shared_payload = b"shared-weather-lut-blob";
    let e_zeta = make_entry(
        "weather-zeta",
        AssetSlotKind::WeatherTexture,
        shared_payload,
        LicenseTier::CleanRoomOriginal,
        None,
        "pp-weather-zeta",
    );
    let e_alpha = make_entry(
        "weather-alpha",
        AssetSlotKind::WeatherTexture,
        shared_payload,
        LicenseTier::CleanRoomOriginal,
        None,
        "pp-weather-alpha",
    );
    let e_rig = make_entry(
        "rig-01",
        AssetSlotKind::CharacterRig3d,
        b"unique-rig-bytes",
        LicenseTier::DevPlaceholderOnly,
        None,
        "pp-rig-01",
    );

    let manifest = LfsManifestV1::new(vec![e_zeta, e_rig, e_alpha]);
    let slot_order: Vec<&str> = manifest
        .entries
        .iter()
        .map(|e| e.slot_id.as_str())
        .collect();
    assert_eq!(slot_order, vec!["rig-01", "weather-alpha", "weather-zeta"]);
    assert!(manifest.validate().valid);

    let stats = manifest.stats();
    assert_eq!(stats.total_entries, 3);
    assert_eq!(stats.unique_objects, 2);
    assert_eq!(stats.duplicate_groups, 1);
    assert_eq!(stats.reclaimable_bytes, shared_payload.len() as u64);

    let (deduped, groups) = manifest.deduplicate_by_sha256();
    assert_eq!(deduped.entries.len(), 2);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].slot_ids, vec!["weather-alpha", "weather-zeta"]);

    // Same SHA-256 with conflicting byte length fails integrity validation.
    let bad_dup = LfsAssetEntry::with_formatted_pointer(
        "weather-conflict",
        AssetSlotKind::WeatherTexture,
        sha256_hex(shared_payload),
        (shared_payload.len() + 7) as u64,
        LicenseTier::CleanRoomOriginal,
        None,
        "pp-weather-conflict",
    )
    .expect("formatted");
    let conflict_manifest = LfsManifestV1::new(vec![manifest.entries[1].clone(), bad_dup]);
    let report = conflict_manifest.validate();
    assert!(!report.valid);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.code == "sha256_size_conflict")
    );
}

#[test]
fn gitattributes_covers_all_eight_asset_slot_kinds() {
    let manifest = LfsManifestV1::default();
    let attrs = manifest.generate_gitattributes();
    assert_eq!(attrs.covered_kinds.len(), AssetSlotKind::ALL.len());
    assert!(attrs.content.is_ascii());
    assert!(!attrs.content.contains('\r'));
    for rule in &attrs.rules {
        assert!(rule.ends_with("filter=lfs diff=lfs merge=lfs -text"));
    }
    assert!(
        attrs
            .rules
            .iter()
            .any(|r| r.contains("assets/models/**/*.glb"))
    );
    assert!(
        attrs
            .rules
            .iter()
            .any(|r| r.contains("assets/audio/voice/**/*.ogg"))
    );
}

#[test]
fn dev_allows_and_commercial_fails_closed_with_fallback_uuid() {
    let unswapped = LfsManifestV1::new(vec![
        make_entry(
            "card-placeholder",
            AssetSlotKind::CardArt2d,
            b"placeholder-card",
            LicenseTier::DevPlaceholderOnly,
            None,
            "pp-card-placeholder",
        ),
        make_entry(
            "rig-clone",
            AssetSlotKind::CharacterRig3d,
            b"clone-rig",
            LicenseTier::NonCommercialClone,
            None,
            "pp-rig-clone",
        ),
        make_entry(
            "voice-clone",
            AssetSlotKind::VoiceStem,
            b"clone-voice",
            LicenseTier::NonCommercialClone,
            Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID),
            "pp-voice-clone",
        ),
        make_entry(
            "music-clean",
            AssetSlotKind::MusicStem,
            b"clean-music",
            LicenseTier::CleanRoomOriginal,
            None,
            "pp-music-clean",
        ),
    ]);

    let dev_report = evaluate_distribution_gate(&unswapped, DistributionProfile::Dev);
    assert!(dev_report.allowed);
    assert_eq!(dev_report.dev_placeholder_count, 1);
    assert_eq!(dev_report.non_commercial_clone_count, 2);
    assert_eq!(dev_report.replacement_required_count, 3);
    assert_eq!(dev_report.blocker_count, 0);

    let comm_report = evaluate_distribution_gate(&unswapped, DistributionProfile::Commercial);
    assert!(!comm_report.allowed);
    assert_eq!(comm_report.blocker_count, 2);
    assert_eq!(comm_report.fallback_routed_count, 1);
    assert!(
        comm_report
            .decisions
            .iter()
            .any(|d| d.slot_id == "voice-clone"
                && d.action == ReplacementAction::FallbackNarratorUuid)
    );

    // Commercial voice without locked narrator fallback UUID must fail closed.
    let bad_voice = LfsManifestV1::new(vec![make_entry(
        "voice-missing-fallback",
        AssetSlotKind::VoiceStem,
        b"voice-bytes",
        LicenseTier::NonCommercialClone,
        Some("11111111-2222-3333-4444-555555555555"),
        "pp-voice-bad",
    )]);
    let bad_voice_report = evaluate_distribution_gate(&bad_voice, DistributionProfile::Commercial);
    assert!(!bad_voice_report.allowed);
    assert!(
        bad_voice_report
            .blockers
            .iter()
            .any(|b| b.code == "missing_narrator_fallback_uuid")
    );

    // Commercial manifest with verified CleanRoomOriginal replacements and locked voice UUID passes.
    let ready = LfsManifestV1::new(vec![
        make_entry(
            "card-clean",
            AssetSlotKind::CardArt2d,
            b"clean-card",
            LicenseTier::CleanRoomOriginal,
            None,
            "pp-card-clean",
        ),
        make_entry(
            "card-placeholder",
            AssetSlotKind::CardArt2d,
            b"placeholder-card",
            LicenseTier::DevPlaceholderOnly,
            Some("card-clean"),
            "pp-card-placeholder",
        ),
        make_entry(
            "voice-clone",
            AssetSlotKind::VoiceStem,
            b"clone-voice",
            LicenseTier::NonCommercialClone,
            Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID),
            "pp-voice-clone",
        ),
        make_entry(
            "hair-clean",
            AssetSlotKind::HairGroomAtlas,
            b"clean-hair",
            LicenseTier::CleanRoomOriginal,
            None,
            "pp-hair-clean",
        ),
        make_entry(
            "gem-clean",
            AssetSlotKind::GemIntaglioRelief,
            b"clean-gem",
            LicenseTier::CleanRoomOriginal,
            None,
            "pp-gem-clean",
        ),
        make_entry(
            "ui-clean",
            AssetSlotKind::KineticUiPlate,
            b"clean-ui",
            LicenseTier::CleanRoomOriginal,
            None,
            "pp-ui-clean",
        ),
    ]);
    let ready_report = evaluate_distribution_gate(&ready, DistributionProfile::Commercial);
    assert!(ready_report.allowed, "expected pass: {ready_report:?}");
    assert_eq!(ready_report.fallback_routed_count, 2);
}

#[test]
fn cli_subcommands_json_and_exit_codes() {
    let manifest_path = temp_file_path("manifest");
    let raw_file_path = temp_file_path("blob");
    let manifest = LfsManifestV1::new(vec![
        make_entry(
            "card-dev",
            AssetSlotKind::CardArt2d,
            b"dev-art-blob",
            LicenseTier::DevPlaceholderOnly,
            None,
            "pp-card-dev",
        ),
        make_entry(
            "voice-main",
            AssetSlotKind::VoiceStem,
            b"voice-blob",
            LicenseTier::CleanRoomOriginal,
            Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID),
            "pp-voice-main",
        ),
    ]);
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).expect("serialize"),
    )
    .expect("write manifest");
    std::fs::write(&raw_file_path, b"abc").expect("write blob");

    let bin = env!("CARGO_BIN_EXE_ef-asset-manifest-cli");

    let validate = Command::new(bin)
        .args(["validate", "--manifest"])
        .arg(&manifest_path)
        .arg("--json")
        .output()
        .expect("run validate");
    assert_eq!(validate.status.code(), Some(0));
    let val_json: Value = serde_json::from_slice(&validate.stdout).expect("json");
    assert_eq!(val_json["valid"], json!(true));

    let stats = Command::new(bin)
        .args(["stats", "--manifest"])
        .arg(&manifest_path)
        .arg("--json")
        .output()
        .expect("run stats");
    assert_eq!(stats.status.code(), Some(0));
    let stats_json: Value = serde_json::from_slice(&stats.stdout).expect("json");
    assert_eq!(stats_json["total_entries"], json!(2));

    let gate_dev = Command::new(bin)
        .args(["gate", "--manifest"])
        .arg(&manifest_path)
        .args(["--profile", "dev", "--json"])
        .output()
        .expect("run gate dev");
    assert_eq!(gate_dev.status.code(), Some(0));

    let gate_comm = Command::new(bin)
        .args(["gate", "--manifest"])
        .arg(&manifest_path)
        .args(["--profile", "commercial", "--json"])
        .output()
        .expect("run gate commercial");
    assert_eq!(gate_comm.status.code(), Some(1));
    let comm_report: DistributionGateReport =
        serde_json::from_slice(&gate_comm.stdout).expect("json");
    assert!(!comm_report.allowed);
    assert_eq!(comm_report.blocker_count, 1);

    let ptr = Command::new(bin)
        .args(["format-pointer", "--file"])
        .arg(&raw_file_path)
        .arg("--json")
        .output()
        .expect("run format-pointer");
    assert_eq!(ptr.status.code(), Some(0));
    let ptr_json: Value = serde_json::from_slice(&ptr.stdout).expect("json");
    assert_eq!(
        ptr_json["sha256"],
        json!("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );

    let attrs = Command::new(bin)
        .args(["generate-gitattributes", "--manifest"])
        .arg(&manifest_path)
        .arg("--json")
        .output()
        .expect("run generate-gitattributes");
    assert_eq!(attrs.status.code(), Some(0));
    let attrs_json: Value = serde_json::from_slice(&attrs.stdout).expect("json");
    assert_eq!(
        attrs_json["covered_kinds"].as_array().map(Vec::len),
        Some(2)
    );

    let missing = Command::new(bin)
        .args(["validate", "--manifest", "does-not-exist-987654.json"])
        .output()
        .expect("run missing");
    assert_eq!(missing.status.code(), Some(2));

    // Subprocess stdio MCP round-trip check.
    let mut child = Command::new(bin)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn mcp");
    {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
            .expect("write ping");
    }
    let mcp_out = child.wait_with_output().expect("mcp output");
    assert_eq!(mcp_out.status.code(), Some(0));
    let ping_resp: Value = serde_json::from_slice(&mcp_out.stdout).expect("ping json");
    assert_eq!(ping_resp["id"], json!(1));
    assert_eq!(ping_resp["result"], json!({}));

    let _ = std::fs::remove_file(&manifest_path);
    let _ = std::fs::remove_file(&raw_file_path);
}

#[test]
fn mcp_in_memory_stdio_framing_and_error_codes() {
    let manifest = LfsManifestV1::new(vec![make_entry(
        "ui-plate-01",
        AssetSlotKind::KineticUiPlate,
        b"kinetic-plate",
        LicenseTier::DevPlaceholderOnly,
        None,
        "pp-ui-01",
    )]);
    let digest = sha256_hex(b"abc");

    let requests = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}).to_string(),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string(),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {"name": "lfs_manifest_stats", "arguments": {"manifest": manifest}}
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {"name": "lfs_manifest_validate", "arguments": {"manifest": manifest}}
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "lfs_distribution_gate",
                "arguments": {"manifest": manifest, "profile": "commercial"}
            }
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "lfs_format_pointer",
                "arguments": {"sha256": digest, "size_bytes": 3}
            }
        })
        .to_string(),
        "{not valid json".to_owned(),
        json!({"jsonrpc": "1.0", "id": 7, "method": "ping"}).to_string(),
        json!({"jsonrpc": "2.0", "id": 8, "method": "unknown/method"}).to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": {"name": "no_such_tool", "arguments": {}}
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {"name": "lfs_format_pointer", "arguments": {"sha256": "bad", "size_bytes": 1}}
        })
        .to_string(),
    ];

    let input = format!("{}\n", requests.join("\n"));
    let mut output = Vec::new();
    serve_mcp(Cursor::new(input.as_bytes()), &mut output).expect("serve_mcp");

    let text = String::from_utf8(output).expect("utf8");
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("single-line json"))
        .collect();
    // Notification produced no response, so 12 inputs yield 11 responses.
    assert_eq!(lines.len(), 11);

    assert_eq!(lines[0]["id"], json!(1));
    assert_eq!(lines[1]["id"], json!(2));
    let tool_names: Vec<&str> = lines[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().expect("name"))
        .collect();
    assert_eq!(
        tool_names,
        vec![
            "lfs_distribution_gate",
            "lfs_format_pointer",
            "lfs_manifest_stats",
            "lfs_manifest_validate",
        ]
    );

    assert_eq!(lines[2]["result"]["isError"], json!(false));
    assert_eq!(lines[3]["result"]["isError"], json!(false));
    // Commercial gate fails closed on DevPlaceholderOnly without replacement.
    assert_eq!(lines[4]["result"]["isError"], json!(true));
    assert_eq!(lines[5]["result"]["isError"], json!(false));
    assert_eq!(lines[6]["error"]["code"], json!(-32700));
    assert_eq!(lines[7]["error"]["code"], json!(-32600));
    assert_eq!(lines[8]["error"]["code"], json!(-32601));
    assert_eq!(lines[9]["error"]["code"], json!(-32601));
    assert_eq!(lines[10]["error"]["code"], json!(-32602));
}
