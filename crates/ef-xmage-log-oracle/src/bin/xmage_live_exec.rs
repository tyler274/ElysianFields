//! Clean-room CLI runner for the Java-Test-to-IR Live Batch Executor.
//!
//! External corpus paths are supplied strictly via `--mage-tests-dir <PATH>`
//! or `EF_MAGE_TESTS_DIR` (zero hardcoded local filesystem paths).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use ef_mtg_oracle::ingest_atomic_cards_json;
use ef_xmage_log_oracle::{
    build_oracle_hydration_map, execute_corpus_dir_with_hydration, render_live_exec_markdown,
};

fn main() -> ExitCode {
    let mut mage_tests_dir: Option<PathBuf> = env::var_os("EF_MAGE_TESTS_DIR").map(PathBuf::from);
    let mut atomic_cards_path: Option<PathBuf> = None;
    let mut out_json: Option<PathBuf> = None;
    let mut out_md: Option<PathBuf> = None;
    let mut limit: Option<usize> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mage-tests-dir" => mage_tests_dir = args.next().map(PathBuf::from),
            "--atomic-cards" => atomic_cards_path = args.next().map(PathBuf::from),
            "--out-json" => out_json = args.next().map(PathBuf::from),
            "--out-md" => out_md = args.next().map(PathBuf::from),
            "--limit" => {
                let Some(val) = args.next() else {
                    eprintln!("missing value for --limit");
                    return ExitCode::FAILURE;
                };
                match val.parse::<usize>() {
                    Ok(n) => limit = Some(n),
                    Err(err) => {
                        eprintln!("invalid --limit value `{val}`: {err}");
                        return ExitCode::FAILURE;
                    }
                }
            }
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

    let hydration = if let Some(path) = atomic_cards_path {
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("failed to read --atomic-cards file: {err}");
                return ExitCode::FAILURE;
            }
        };
        let compiled = match ingest_atomic_cards_json(&raw) {
            Ok(c) => c,
            Err(err) => {
                eprintln!("failed to parse --atomic-cards JSON: {err}");
                return ExitCode::FAILURE;
            }
        };
        build_oracle_hydration_map(&compiled)
    } else {
        BTreeMap::new()
    };

    let report = match execute_corpus_dir_with_hydration(&dir, limit, &hydration) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("live batch execution failed: {err}");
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
    let md = render_live_exec_markdown(&report);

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

    println!(
        "files={} tests={} digest={}",
        report.files_scanned, report.tests_executed, report.digest_hex
    );
    for (bucket, count) in &report.bucket_counts {
        println!("  {bucket}={count}");
    }
    if !report.top_mismatch_signatures.is_empty() {
        println!("top_mismatches:");
        for item in report.top_mismatch_signatures.iter().take(10) {
            println!("  {}={}", item.key, item.count);
        }
    }

    ExitCode::SUCCESS
}
