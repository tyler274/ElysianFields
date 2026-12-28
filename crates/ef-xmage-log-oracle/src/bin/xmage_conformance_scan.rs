//! Clean-room CLI scanner generating a ranked XMage conformance Gap Ledger.
//!
//! External corpus paths are supplied strictly via `--mage-tests-dir <PATH>`
//! or `EF_MAGE_TESTS_DIR` (zero hardcoded local filesystem paths).

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use ef_xmage_log_oracle::{default_known_card_names, render_gap_ledger_markdown, scan_corpus_dir};

fn main() -> ExitCode {
    let mut mage_tests_dir: Option<PathBuf> = env::var_os("EF_MAGE_TESTS_DIR").map(PathBuf::from);
    let mut out_json: Option<PathBuf> = None;
    let mut out_md: Option<PathBuf> = None;
    let mut known_cards_file: Option<PathBuf> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mage-tests-dir" => mage_tests_dir = args.next().map(PathBuf::from),
            "--out-json" => out_json = args.next().map(PathBuf::from),
            "--out-md" => out_md = args.next().map(PathBuf::from),
            "--known-cards-file" => known_cards_file = args.next().map(PathBuf::from),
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

    let mut known_cards: BTreeSet<String> = default_known_card_names();
    if let Some(cards_path) = known_cards_file {
        match fs::read_to_string(&cards_path) {
            Ok(text) => {
                for line in text.lines() {
                    let norm = line.trim().to_ascii_lowercase();
                    if !norm.is_empty() {
                        known_cards.insert(norm);
                    }
                }
            }
            Err(err) => {
                eprintln!("failed to read known cards file: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    let report = match scan_corpus_dir(&dir, &known_cards) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("scan failed: {err}");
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
    let md = render_gap_ledger_markdown(&report);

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
        report.total_files_scanned, report.total_tests_classified, report.digest_hex
    );
    for (bucket, count) in &report.bucket_counts {
        println!("  {bucket}={count}");
    }

    ExitCode::SUCCESS
}
