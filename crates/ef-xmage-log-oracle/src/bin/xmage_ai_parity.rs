//! CLI runner for XMage AI-specific test parity (`org/mage/test/AI/`).
//!
//! External corpus paths are supplied strictly via `--mage-tests-dir <PATH>` or
//! `EF_MAGE_TESTS_DIR` (zero hardcoded local filesystem paths). When
//! `--atomic-cards` is omitted, `EF_ATOMIC_CARDS_PATH` or
//! `$HOME/.cache/elysian-fields/AtomicCards.json` is auto-detected if present.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::PathBuf;
use std::process::ExitCode;

use ef_xmage_log_oracle::ai_runner::{
    AiRunnerConfig, render_ai_parity_markdown, run_ai_corpus_dir,
};
use ef_xmage_log_oracle::live_batch_executor::{
    install_atomic_card_specs, load_atomic_cards_specs_reader,
};

fn detect_default_atomic_cards_path() -> Option<PathBuf> {
    if let Some(env_path) = env::var_os("EF_ATOMIC_CARDS_PATH") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(home) = env::var_os("HOME") {
        let candidate = PathBuf::from(home)
            .join(".cache")
            .join("elysian-fields")
            .join("AtomicCards.json");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn main() -> ExitCode {
    let mut mage_tests_dir: Option<PathBuf> = env::var_os("EF_MAGE_TESTS_DIR").map(PathBuf::from);
    let mut atomic_cards_path: Option<PathBuf> = None;
    let mut out_json: Option<PathBuf> = None;
    let mut out_md: Option<PathBuf> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mage-tests-dir" => mage_tests_dir = args.next().map(PathBuf::from),
            "--atomic-cards" => atomic_cards_path = args.next().map(PathBuf::from),
            "--out-json" => out_json = args.next().map(PathBuf::from),
            "--out-md" => out_md = args.next().map(PathBuf::from),
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(dir) = mage_tests_dir else {
        eprintln!("missing --mage-tests-dir <PATH> (or EF_MAGE_TESTS_DIR env var)");
        return ExitCode::FAILURE;
    };

    let resolved_atomic_path = atomic_cards_path.or_else(detect_default_atomic_cards_path);
    let (specs, atomic_cards_loaded) = if let Some(path) = resolved_atomic_path {
        let file = match File::open(&path) {
            Ok(f) => f,
            Err(err) => {
                eprintln!("failed to open --atomic-cards file: {err}");
                return ExitCode::FAILURE;
            }
        };
        let reader = BufReader::new(file);
        match load_atomic_cards_specs_reader(reader) {
            Ok((map, count)) => {
                install_atomic_card_specs(map.clone());
                (map, count)
            }
            Err(err) => {
                eprintln!("failed to parse --atomic-cards JSON: {err}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        (BTreeMap::new(), 0)
    };

    let config = AiRunnerConfig::from_env();
    let report = match run_ai_corpus_dir(&dir, &specs, atomic_cards_loaded, &config) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("ai parity execution failed: {err}");
            return ExitCode::FAILURE;
        }
    };

    let json = match serde_json::to_string_pretty(&report) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("JSON encode failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let md = render_ai_parity_markdown(&report);

    if let Some(path) = out_json
        && let Err(err) = fs::write(&path, &json)
    {
        eprintln!("failed to write JSON output: {err}");
        return ExitCode::FAILURE;
    }
    if let Some(path) = out_md
        && let Err(err) = fs::write(&path, &md)
    {
        eprintln!("failed to write Markdown output: {err}");
        return ExitCode::FAILURE;
    }

    println!("atomic_cards_loaded={atomic_cards_loaded}");
    println!(
        "files={} tests={} PASS={} MISMATCH={} UNSUPPORTED={} minimax_decisions={} digest={}",
        report.files_scanned,
        report.total_tests,
        report.passed,
        report.mismatch,
        report.unsupported,
        report.minimax_decisions,
        report.digest_hex
    );
    for row in &report.per_file {
        println!(
            "  {}: {}/{} pass ({} mismatch, {} unsupported)",
            row.file_name, row.passed, row.total_tests, row.mismatch, row.unsupported
        );
    }

    ExitCode::SUCCESS
}
