//! Declarative CLI (`ef-corpus-cli`) for the offline multi-format corpus harness.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ef_mtg_corpus_verifier::{
    CorpusError, CorpusFormat, build_coverage_matrix, list_fixture_summaries,
    run_permutation_matrix, run_verification,
};

#[derive(Debug, Parser)]
#[command(
    name = "ef-corpus-cli",
    version,
    about = "Offline multi-format Commander and tournament decklist corpus verifier"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// List built-in offline corpus fixtures.
    List {
        /// Optional format filter (commander, standard, modern, pauper).
        #[arg(long)]
        format: Option<String>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Verify built-in fixtures through importer, Rule-0, and ruleset gates.
    Verify {
        /// Optional format filter (commander, standard, modern, pauper).
        #[arg(long)]
        format: Option<String>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Emit corpus coverage matrix and deterministic digests.
    Coverage {
        /// Optional format filter (commander, standard, modern, pauper).
        #[arg(long)]
        format: Option<String>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Execute deterministic 4-player pod rotations and pairwise format matchups.
    Permutations {
        /// Optional format filter (commander, standard, modern, pauper).
        #[arg(long)]
        format: Option<String>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
}

fn parse_format_filter(raw: Option<&str>) -> Result<Option<CorpusFormat>, CorpusError> {
    match raw {
        None => Ok(None),
        Some(s) => CorpusFormat::parse_slug(s)
            .map(Some)
            .ok_or_else(|| CorpusError::UnknownFormat(s.to_owned())),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match execute(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn execute(cli: Cli) -> Result<(), CorpusError> {
    match cli.command {
        Commands::List { format, json } => {
            let filter = parse_format_filter(format.as_deref())?;
            let items = list_fixture_summaries(filter);
            if json {
                let out = serde_json::to_string_pretty(&items)
                    .map_err(|err| CorpusError::Serialization(err.to_string()))?;
                println!("{out}");
            } else {
                for item in &items {
                    let kind = if item.is_negative { "NEG" } else { "POS" };
                    println!(
                        "[{kind}] {:28} {:10} {:16} cards={} {}",
                        item.id,
                        item.format.slug(),
                        item.importer_format.as_str(),
                        item.expected_cards,
                        item.title
                    );
                }
            }
            Ok(())
        }
        Commands::Verify { format, json } => {
            let filter = parse_format_filter(format.as_deref())?;
            let report = run_verification(filter);
            if json {
                let out = serde_json::to_string_pretty(&report)
                    .map_err(|err| CorpusError::Serialization(err.to_string()))?;
                println!("{out}");
            } else {
                println!(
                    "verified {} fixture(s): {} passed, {} failed (unique cards: {}, sha256: {})",
                    report.total_fixtures,
                    report.passed_fixtures,
                    report.failed_fixtures,
                    report.coverage.unique_card_count,
                    report.coverage.sha256_digest
                );
                for res in &report.results {
                    let status = if res.passed { "PASS" } else { "FAIL" };
                    println!(
                        "  [{status}] {:28} fmt={} importer={} cmd={} main={} side={} comp={}",
                        res.id,
                        res.format.slug(),
                        res.importer_format.as_str(),
                        res.commander_count,
                        res.mainboard_count,
                        res.sideboard_count,
                        res.companion_count
                    );
                    for fail in &res.failures {
                        println!("         - {fail}");
                    }
                }
            }
            if !report.all_passed {
                return Err(CorpusError::InvariantFailure {
                    failed: report.failed_fixtures,
                    total: report.total_fixtures,
                });
            }
            Ok(())
        }
        Commands::Coverage { format, json } => {
            let filter = parse_format_filter(format.as_deref())?;
            let matrix = build_coverage_matrix(filter);
            if json {
                let out = serde_json::to_string_pretty(&matrix)
                    .map_err(|err| CorpusError::Serialization(err.to_string()))?;
                println!("{out}");
            } else {
                println!(
                    "coverage: positive={} negative={} unique_cards={} formats={} importers={} archetypes={} fnv1a={:#018x} sha256={}",
                    matrix.positive_fixtures_count,
                    matrix.negative_fixtures_count,
                    matrix.unique_card_count,
                    matrix.formats_covered.len(),
                    matrix.importer_formats_covered.len(),
                    matrix.archetypes_covered.len(),
                    matrix.fnv1a_digest,
                    matrix.sha256_digest
                );
                for (bucket, count) in &matrix.mechanic_buckets {
                    println!("  bucket {bucket}: {count}");
                }
            }
            Ok(())
        }
        Commands::Permutations { format, json } => {
            let filter = parse_format_filter(format.as_deref())?;
            let matrix = run_permutation_matrix(filter);
            if json {
                let out = serde_json::to_string_pretty(&matrix)
                    .map_err(|err| CorpusError::Serialization(err.to_string()))?;
                println!("{out}");
            } else {
                println!(
                    "permutations: total={} pod_rotations={} pairwise={} leaks={} ci_failures={} fnv1a={:#018x} sha256={}",
                    matrix.total_permutations,
                    matrix.pod_rotations.len(),
                    matrix.pairwise_matchups.len(),
                    matrix.hidden_zone_leaks,
                    matrix.color_identity_failures,
                    matrix.fnv1a_digest,
                    matrix.sha256_digest
                );
            }
            if !matrix.all_invariants_passed {
                return Err(CorpusError::InvariantFailure {
                    failed: matrix
                        .hidden_zone_leaks
                        .saturating_add(matrix.color_identity_failures),
                    total: matrix.total_permutations,
                });
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
