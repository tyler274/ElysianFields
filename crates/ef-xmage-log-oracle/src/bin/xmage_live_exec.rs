//! Clean-room CLI runner for the Java-Test-to-IR Live Batch Executor.
//!
//! External corpus paths are supplied strictly via `--mage-tests-dir <PATH>`
//! or `EF_MAGE_TESTS_DIR` (zero hardcoded local filesystem paths).

#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use ef_xmage_log_oracle::{execute_corpus_dir, render_live_exec_markdown};

fn main() -> ExitCode {
    let mut mage_tests_dir: Option<PathBuf> = env::var_os("EF_MAGE_TESTS_DIR").map(PathBuf::from);
    let mut out_json: Option<PathBuf> = None;
    let mut out_md: Option<PathBuf> = None;
    let mut limit: Option<usize> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mage-tests-dir" => mage_tests_dir = args.next().map(PathBuf::from),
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

    let report = match execute_corpus_dir(&dir, limit) {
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
