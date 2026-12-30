#![forbid(unsafe_code)]
//! Integration tests for the `ef-prompt-forge regen-hsr-prompts` subcommand.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use ef_asset_prompt_forge::{CardArtReferenceInput, ManaColorTag, sha256_hex};
use serde_json::{Value, json};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ef-prompt-forge-regen-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn regen_hsr_prompts_emits_deterministic_clean_room_json_and_markdown() {
    let bin = env!("CARGO_BIN_EXE_ef-prompt-forge");
    let root = temp_dir("ok");
    let input_path = root.join("refs.json");
    let out_json_a = root.join("out_a.json");
    let out_json_b = root.join("out_b.json");
    let out_md = root.join("out.md");

    let refs = vec![CardArtReferenceInput {
        card_name_norm: "bastion sentinel".to_owned(),
        set_code: "hbl".to_owned(),
        collector_number: "012".to_owned(),
        face_idx: 0,
        resolution: "normal".to_owned(),
        reference_sha256: sha256_hex(b"ref-bastion"),
        display_name: "Bastion Sentinel".to_owned(),
        color_identity: vec![ManaColorTag::W, ManaColorTag::U],
        type_line: "Artifact Creature - Construct".to_owned(),
        oracle_keywords: vec!["Vigilance".to_owned()],
        composition_notes: "low-angle heroic silhouette".to_owned(),
    }];
    fs::write(
        &input_path,
        serde_json::to_string_pretty(&refs).expect("serialize refs"),
    )
    .expect("write refs");

    for out_path in [&out_json_a, &out_json_b] {
        let status = Command::new(bin)
            .args(["regen-hsr-prompts", "--input"])
            .arg(&input_path)
            .args(["--out"])
            .arg(out_path)
            .args(["--format", "json", "--batch-id", "batch-g151"])
            .output()
            .expect("run regen-hsr-prompts json");
        assert!(
            status.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }

    let bytes_a = fs::read_to_string(&out_json_a).expect("read a");
    let bytes_b = fs::read_to_string(&out_json_b).expect("read b");
    assert_eq!(bytes_a, bytes_b);
    let parsed: Value = serde_json::from_str(&bytes_a).expect("parse json");
    assert_eq!(parsed["total_jobs"], json!(1));
    assert_eq!(parsed["clean_room_pass_count"], json!(1));
    assert_eq!(
        parsed["jobs"][0]["output_origin"],
        json!("hsr_ai_generated")
    );
    assert_eq!(parsed["jobs"][0]["clean_room_lint_ok"], json!(true));

    let md_out = Command::new(bin)
        .args(["regen-hsr-prompts", "--input"])
        .arg(&input_path)
        .args(["--out"])
        .arg(&out_md)
        .args(["--format", "md", "--batch-id", "batch-g151"])
        .output()
        .expect("run regen-hsr-prompts md");
    assert!(md_out.status.success());
    let md_text = fs::read_to_string(&out_md).expect("read md");
    assert!(md_text.is_ascii());
    assert!(md_text.contains("# HSR Card Art Regeneration Batch: batch-g151"));
    assert!(md_text.contains("hsr_ai_generated"));

    // Clean-room linter rejects blocked franchise terms with non-zero exit.
    let bad_path = root.join("bad_refs.json");
    let bad_refs = vec![CardArtReferenceInput {
        card_name_norm: "bad sample".to_owned(),
        set_code: "tst".to_owned(),
        collector_number: "9".to_owned(),
        face_idx: 0,
        resolution: "normal".to_owned(),
        reference_sha256: sha256_hex(b"bad"),
        display_name: "Honkai Relic".to_owned(),
        color_identity: vec![ManaColorTag::B],
        type_line: "Artifact".to_owned(),
        oracle_keywords: vec![],
        composition_notes: String::new(),
    }];
    fs::write(
        &bad_path,
        serde_json::to_string_pretty(&bad_refs).expect("serialize bad"),
    )
    .expect("write bad");
    let bad_out = Command::new(bin)
        .args(["regen-hsr-prompts", "--input"])
        .arg(&bad_path)
        .output()
        .expect("run bad regen");
    assert!(!bad_out.status.success());
    assert!(String::from_utf8_lossy(&bad_out.stderr).contains("clean-room lint violation"));

    let _ = fs::remove_dir_all(&root);
}
