#![forbid(unsafe_code)]

//! Declarative CLI (`ef-perf-cli`) for executing the benchmark suite, writing
//! versioned JSON baselines, and running fail-closed differential ratchets.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ef_perf_bench_suite::{
    BenchConfig, DEFAULT_BENCH_ITERATIONS, DEFAULT_MAX_REGRESSION_PCT, DEFAULT_WARMUP_ITERATIONS,
    HardwareClass, MAX_REPORT_JSON_BYTES, compare_json_reports, run_all_benchmarks,
};

#[derive(Debug, Parser)]
#[command(
    name = "ef-perf-cli",
    version,
    about = "Standalone pure-Rust performance benchmark suite and fail-closed JSON ratchet"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run all six warmed-up deterministic benchmarks.
    Run {
        /// Number of measured iterations per benchmark.
        #[arg(long, default_value_t = DEFAULT_BENCH_ITERATIONS)]
        iterations: u32,
        /// Number of unmeasured warmup iterations per benchmark.
        #[arg(long, default_value_t = DEFAULT_WARMUP_ITERATIONS)]
        warmup: u32,
        /// Explicit hardware class label (headless-ci, software-webgpu, mobile-soc, desktop-rt-gpu).
        #[arg(long, default_value = "headless-ci")]
        hardware_class: HardwareClass,
        /// Device/environment label stored in the report.
        #[arg(long, default_value = "headless-cpu-deterministic")]
        device_label: String,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Run all six benchmarks and write a versioned JSON baseline file.
    WriteBaseline {
        /// Output path for the baseline JSON file.
        path: PathBuf,
        /// Number of measured iterations per benchmark.
        #[arg(long, default_value_t = DEFAULT_BENCH_ITERATIONS)]
        iterations: u32,
        /// Number of unmeasured warmup iterations per benchmark.
        #[arg(long, default_value_t = DEFAULT_WARMUP_ITERATIONS)]
        warmup: u32,
        /// Explicit hardware class label (headless-ci, software-webgpu, mobile-soc, desktop-rt-gpu).
        #[arg(long, default_value = "headless-ci")]
        hardware_class: HardwareClass,
        /// Device/environment label stored in the baseline.
        #[arg(long, default_value = "headless-cpu-deterministic")]
        device_label: String,
    },
    /// Compare a candidate report JSON against an accepted baseline JSON (fail-closed).
    CheckRatchet {
        /// Path to the accepted baseline JSON report.
        baseline: PathBuf,
        /// Path to the candidate JSON report to validate.
        candidate: PathBuf,
        /// Maximum allowed regression percentage on p50/p95/p99.
        #[arg(long, default_value_t = DEFAULT_MAX_REGRESSION_PCT)]
        max_pct: f64,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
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

fn execute(cli: Cli) -> Result<(), String> {
    match cli.command {
        Commands::Run {
            iterations,
            warmup,
            hardware_class,
            device_label,
            json,
        } => {
            let config = BenchConfig {
                warmup_iterations: warmup,
                iterations,
                hardware_class,
                device_label,
            };
            let report = run_all_benchmarks(&config).map_err(|err| err.to_string())?;
            if json {
                let out = serde_json::to_string_pretty(&report).map_err(|err| err.to_string())?;
                println!("{out}");
            } else {
                println!(
                    "hardware_class={} device={} schema={}",
                    report.hardware_class, report.device_label, report.schema_version
                );
                println!(
                    "{:30} {:>5} {:>10} {:>10} {:>10} {:>10} {:>12} {:>18}",
                    "benchmark",
                    "iters",
                    "p50_ms",
                    "p95_ms",
                    "p99_ms",
                    "max_ms",
                    "ops_per_sec",
                    "digest"
                );
                for m in &report.metrics {
                    println!(
                        "{:30} {:>5} {:>10.4} {:>10.4} {:>10.4} {:>10.4} {:>12.2} {:#018x}",
                        m.name,
                        m.iterations,
                        m.p50_ms,
                        m.p95_ms,
                        m.p99_ms,
                        m.max_ms,
                        m.ops_per_sec,
                        m.deterministic_digest
                    );
                }
            }
            Ok(())
        }
        Commands::WriteBaseline {
            path,
            iterations,
            warmup,
            hardware_class,
            device_label,
        } => {
            let config = BenchConfig {
                warmup_iterations: warmup,
                iterations,
                hardware_class,
                device_label,
            };
            let report = run_all_benchmarks(&config).map_err(|err| err.to_string())?;
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|err| err.to_string())?;
            }
            let out = serde_json::to_string_pretty(&report).map_err(|err| err.to_string())?;
            fs::write(&path, format!("{out}\n")).map_err(|err| err.to_string())?;
            println!(
                "wrote baseline ({} metric(s), hardware_class={}) to {}",
                report.metrics.len(),
                report.hardware_class,
                path.display()
            );
            Ok(())
        }
        Commands::CheckRatchet {
            baseline,
            candidate,
            max_pct,
            json,
        } => {
            let baseline_json = read_bounded_report_file(&baseline)?;
            let candidate_json = read_bounded_report_file(&candidate)?;
            let ratchet = compare_json_reports(&baseline_json, &candidate_json, max_pct)
                .map_err(|err| err.to_string())?;
            if json {
                let out = serde_json::to_string_pretty(&ratchet).map_err(|err| err.to_string())?;
                println!("{out}");
            } else {
                println!(
                    "ratchet PASSED: hardware_class={} metrics_checked={} max_pct={:.2}%",
                    ratchet.hardware_class, ratchet.metrics_checked, ratchet.max_regression_pct
                );
                for delta in &ratchet.deltas {
                    println!(
                        "  {:30} p50={:+7.2}% p95={:+7.2}% p99={:+7.2}% digest_ok={}",
                        delta.name,
                        delta.p50_delta_pct,
                        delta.p95_delta_pct,
                        delta.p99_delta_pct,
                        delta.digest_matched
                    );
                }
            }
            Ok(())
        }
    }
}

fn read_bounded_report_file(path: &PathBuf) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|err| err.to_string())?;
    let max_u64 = u64::try_from(MAX_REPORT_JSON_BYTES).unwrap_or(u64::MAX);
    if meta.len() > max_u64 {
        return Err(format!(
            "report file '{}' ({} bytes) exceeds maximum {MAX_REPORT_JSON_BYTES} bytes",
            path.display(),
            meta.len()
        ));
    }
    fs::read_to_string(path).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    #[test]
    fn cli_definition_passes_debug_assert() {
        Cli::command().debug_assert();
    }
}
