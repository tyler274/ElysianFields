#![forbid(unsafe_code)]
//! Integration tests for the `ef_art_cache` offline-first CLI binary.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ef-art-cache-cli-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn status_import_dir_plan_and_corruption_detection() {
    let bin = env!("CARGO_BIN_EXE_ef_art_cache");
    let root = unique_temp_dir("happy");
    let cache_dir = root.join("cache");
    let src_dir = root.join("imports");
    fs::create_dir_all(&src_dir).expect("mkdir src");

    // Empty cache status succeeds cleanly.
    let empty_status = Command::new(bin)
        .args(["status", "--cache-dir"])
        .arg(&cache_dir)
        .arg("--json")
        .output()
        .expect("run status");
    assert!(empty_status.status.success());
    let empty_json: Value = serde_json::from_slice(&empty_status.stdout).expect("json");
    assert_eq!(empty_json["total_entries"], json!(0));
    assert_eq!(empty_json["manifest_exists"], json!(false));

    // Import two valid image files offline.
    fs::write(
        src_dir.join("hbl__001__f0__Aegis_Sentinel.png"),
        b"synthetic-png-bytes-1",
    )
    .expect("write png");
    fs::write(src_dir.join("Sample_Art.jpg"), b"synthetic-jpg-bytes-2").expect("write jpg");

    let import_out = Command::new(bin)
        .arg("import-dir")
        .arg(&src_dir)
        .args(["--cache-dir"])
        .arg(&cache_dir)
        .args([
            "--origin",
            "hsr_ai_generated",
            "--resolution",
            "normal",
            "--json",
        ])
        .output()
        .expect("run import-dir");
    assert!(
        import_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&import_out.stderr)
    );
    let import_json: Value = serde_json::from_slice(&import_out.stdout).expect("json");
    assert_eq!(import_json["imported_count"], json!(2));

    // Status reflects imported entries with 0 corrupt/missing.
    let status_out = Command::new(bin)
        .args(["status", "--cache-dir"])
        .arg(&cache_dir)
        .arg("--json")
        .output()
        .expect("run status");
    assert!(status_out.status.success());
    let status_json: Value = serde_json::from_slice(&status_out.stdout).expect("json");
    assert_eq!(status_json["total_entries"], json!(2));
    assert_eq!(status_json["by_origin"]["hsr_ai_generated"], json!(2));
    assert_eq!(status_json["corrupt_entries"], json!(0));
    assert_eq!(status_json["missing_on_disk"], json!(0));

    // Plan detects missing cards and enforces >= 100 ms rate limit.
    let cards_path = root.join("cards.json");
    fs::write(
        &cards_path,
        serde_json::to_string_pretty(&json!([
            {
                "card_name": "Aegis Sentinel",
                "set_code": "hbl",
                "collector_number": "001",
                "face_idx": 0
            },
            {
                "card_name": "Solar Forge",
                "set_code": "hbl",
                "collector_number": "042",
                "face_idx": 0
            }
        ]))
        .expect("serialize cards"),
    )
    .expect("write cards");

    let plan_out = Command::new(bin)
        .args(["plan", "--cards"])
        .arg(&cards_path)
        .args(["--cache-dir"])
        .arg(&cache_dir)
        .args(["--rate-limit-ms", "5", "--json"])
        .output()
        .expect("run plan");
    assert!(plan_out.status.success());
    let plan_json: Value = serde_json::from_slice(&plan_out.stdout).expect("json");
    assert_eq!(plan_json["missing_count"], json!(1));
    assert_eq!(plan_json["rate_limit_ms"], json!(100));
    assert_eq!(plan_json["zero_runtime_http"], json!(true));
    assert!(plan_json["estimated_bytes"].as_u64().unwrap_or(0) > 0);

    // Corrupting a cached image causes status to fail closed with exit 1.
    let img_path = cache_dir.join("images/normal/hbl/001_f0.png");
    fs::write(&img_path, b"tampered-bytes").expect("tamper");
    let corrupt_status = Command::new(bin)
        .args(["status", "--cache-dir"])
        .arg(&cache_dir)
        .args(["--json"])
        .output()
        .expect("run corrupt status");
    assert!(!corrupt_status.status.success());
    let corrupt_json: Value = serde_json::from_slice(&corrupt_status.stdout).expect("json");
    assert_eq!(corrupt_json["corrupt_entries"], json!(1));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn import_dir_rejects_traversal_bad_extensions_and_symlinks() {
    let bin = env!("CARGO_BIN_EXE_ef_art_cache");
    let root = unique_temp_dir("reject");
    let cache_dir = root.join("cache");

    // Reject path traversal.
    let trav = Command::new(bin)
        .args(["import-dir", "../does-not-exist", "--cache-dir"])
        .arg(&cache_dir)
        .output()
        .expect("run traversal");
    assert!(!trav.status.success());
    assert!(String::from_utf8_lossy(&trav.stderr).contains("traversal"));

    // Reject invalid file extension.
    let bad_ext_dir = root.join("bad_ext");
    fs::create_dir_all(&bad_ext_dir).expect("mkdir");
    fs::write(bad_ext_dir.join("notes.txt"), b"not-an-image").expect("write txt");
    let bad_ext = Command::new(bin)
        .arg("import-dir")
        .arg(&bad_ext_dir)
        .args(["--cache-dir"])
        .arg(&cache_dir)
        .output()
        .expect("run bad ext");
    assert!(!bad_ext.status.success());
    assert!(String::from_utf8_lossy(&bad_ext.stderr).contains("extension"));

    // Reject symlinked files on Unix.
    #[cfg(unix)]
    {
        let sym_dir = root.join("sym");
        fs::create_dir_all(&sym_dir).expect("mkdir");
        let target = root.join("real.png");
        fs::write(&target, b"real-png").expect("write target");
        std::os::unix::fs::symlink(&target, sym_dir.join("link.png")).expect("symlink");
        let sym_out = Command::new(bin)
            .arg("import-dir")
            .arg(&sym_dir)
            .args(["--cache-dir"])
            .arg(&cache_dir)
            .output()
            .expect("run symlink");
        assert!(!sym_out.status.success());
        assert!(String::from_utf8_lossy(&sym_out.stderr).contains("symlink"));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn fetch_fails_closed_offline_without_confirm_network_and_allowlists_host() {
    let bin = env!("CARGO_BIN_EXE_ef_art_cache");
    let root = unique_temp_dir("fetch");
    let cache_dir = root.join("cache");
    let cards_path = root.join("cards.json");
    fs::write(&cards_path, "[]").expect("write empty cards");

    // Without --confirm-network, strictly refuses network activity (exit 2).
    let refused = Command::new(bin)
        .args(["fetch", "--cards"])
        .arg(&cards_path)
        .args(["--cache-dir"])
        .arg(&cache_dir)
        .output()
        .expect("run fetch without flag");
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--confirm-network"));

    // Even with --confirm-network, both allowlisted HTTPS prefixes pass on empty queue
    // while HTTP and off-allowlist URLs/templates/source_url entries fail closed.
    for allowed_template in [
        "https://api.scryfall.com/cards/{set_code}/{collector_number}?format=image&version={resolution}",
        "https://cards.scryfall.io/{resolution}/front/{set_code}/{collector_number}.jpg",
    ] {
        let ok = Command::new(bin)
            .args(["fetch", "--cards"])
            .arg(&cards_path)
            .args(["--cache-dir"])
            .arg(&cache_dir)
            .args(["--confirm-network", "--url-template", allowed_template])
            .output()
            .expect("run fetch allowed prefix");
        assert!(
            ok.status.success(),
            "expected allowed template '{allowed_template}' to succeed, stderr: {}",
            String::from_utf8_lossy(&ok.stderr)
        );
    }

    for rejected_template in [
        "https://untrusted.example.invalid/{set_code}/{collector_number}.png",
        "http://api.scryfall.com/cards/{set_code}/{collector_number}?format=image&version={resolution}",
        "http://cards.scryfall.io/{resolution}/front/{set_code}/{collector_number}.jpg",
    ] {
        let bad = Command::new(bin)
            .args(["fetch", "--cards"])
            .arg(&cards_path)
            .args(["--cache-dir"])
            .arg(&cache_dir)
            .args(["--confirm-network", "--url-template", rejected_template])
            .output()
            .expect("run fetch rejected template");
        assert!(
            !bad.status.success(),
            "expected rejected template '{rejected_template}' to fail"
        );
        assert!(String::from_utf8_lossy(&bad.stderr).contains("allowlisted"));
    }

    // Per-card source_url override accepts allowlisted CDN/API URLs and rejects others.
    let override_ok_path = root.join("override_ok.json");
    fs::write(
        &override_ok_path,
        serde_json::to_string_pretty(&json!([
            {
                "card_name": "Sol Ring",
                "set_code": "c21",
                "collector_number": "263",
                "source_url": "https://cards.scryfall.io/normal/front/a/b/ab1234.jpg"
            }
        ]))
        .expect("serialize"),
    )
    .expect("write");
    let plan_override = Command::new(bin)
        .args(["plan", "--cards"])
        .arg(&override_ok_path)
        .args(["--cache-dir"])
        .arg(&cache_dir)
        .arg("--json")
        .output()
        .expect("run plan override");
    assert!(plan_override.status.success());
    let plan_json: Value = serde_json::from_slice(&plan_override.stdout).expect("json");
    assert_eq!(
        plan_json["items"][0]["source_locator"],
        json!("https://cards.scryfall.io/normal/front/a/b/ab1234.jpg")
    );

    let override_bad_path = root.join("override_bad.json");
    fs::write(
        &override_bad_path,
        serde_json::to_string_pretty(&json!([
            {
                "card_name": "Sol Ring",
                "set_code": "c21",
                "collector_number": "263",
                "source_url": "http://cards.scryfall.io/normal/front/a/b/ab1234.jpg"
            }
        ]))
        .expect("serialize"),
    )
    .expect("write");
    let plan_bad = Command::new(bin)
        .args(["plan", "--cards"])
        .arg(&override_bad_path)
        .args(["--cache-dir"])
        .arg(&cache_dir)
        .output()
        .expect("run plan bad override");
    assert!(!plan_bad.status.success());
    assert!(String::from_utf8_lossy(&plan_bad.stderr).contains("allowlisted"));

    let _ = fs::remove_dir_all(&root);
}
