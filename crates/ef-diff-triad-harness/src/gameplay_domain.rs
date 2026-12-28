//! Gameplay and rules domain differential runner composing `ef-diff-gameplay`,
//! `ef-xmage-log-oracle`, and `ef-mtg-full-rules-audit`.

use ef_diff_gameplay::{
    DiffFuzzConfig, StateDivergence, diff_json_values, fnv1a_json_hash, run_differential_fuzz,
    run_gameplay_diff_suite,
};
use ef_mtg_full_rules_audit::{LoopGuardOutcome, evaluate_mandatory_loop_guard};
use ef_xmage_log_oracle::run_xmage_log_oracle_showcase_result;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::DiffTriadError;
use crate::report::{DomainStatus, Fnv1a64, TriadDomainKind, TriadDomainSummary};

/// Hard ceiling on `loop_guard_max_steps` preventing unbounded runaway-sequence allocations.
const MAX_LOOP_GUARD_STEPS: usize = 4_096;

/// Configuration for the gameplay/rules differential verification domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameplayDomainConfig {
    /// Number of deterministic SplitMix64 seeds executed in the differential fuzz campaign.
    pub seed_count: u32,
    /// Number of differential steps executed per seed.
    pub steps_per_seed: u32,
    /// Base seed for reproducible SplitMix64 replay verification.
    pub base_seed: u64,
    /// Step limit enforced by the CR 104.4b mandatory-loop draw guard check.
    pub loop_guard_max_steps: usize,
    /// Optional pinned suite hash to catch silent gameplay digest drift.
    pub expected_suite_hash: Option<u64>,
    /// Optional injected digest override simulating non-deterministic drift.
    pub injected_replay_hash_override: Option<u64>,
}

impl Default for GameplayDomainConfig {
    fn default() -> Self {
        Self {
            seed_count: 4,
            steps_per_seed: 10,
            base_seed: 0xD1FF_F022,
            loop_guard_max_steps: 16,
            expected_suite_hash: None,
            injected_replay_hash_override: None,
        }
    }
}

/// Consolidated metrics and pass/fail verdict for the gameplay differential domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameplayDomainReport {
    /// Fail-closed verdict for the gameplay domain.
    pub status: DomainStatus,
    /// Number of sub-checks passed.
    pub checks_passed: usize,
    /// Total sub-checks evaluated.
    pub checks_total: usize,
    /// Number of detected regression deltas (must be `0` to pass).
    pub regression_delta_count: usize,
    /// Number of independent `ef-diff-gameplay` oracles executed (`5`).
    pub oracles_executed: usize,
    /// Number of XMage/Forge/MTGO/Cockatrice fixtures parsed cleanly.
    pub cross_log_fixtures_parsed: usize,
    /// Total divergences reported by `ef-diff-gameplay`.
    pub total_divergences: usize,
    /// Total SplitMix64 fuzz steps executed.
    pub fuzz_steps_executed: u64,
    /// Count of RFC 6901 pointer deltas surfaced on the synthetic diff self-check.
    pub rfc6901_probe_deltas: usize,
    /// Verified replay determinism across two identical SplitMix64 fuzz executions.
    pub replay_deterministic: bool,
    /// Verified CR 104.4b mandatory-loop draw guard (`DrawByLoop`, `OptionalExitAvailable`, `StepCapExceeded`).
    pub loop_guard_verified: bool,
    /// FNV-1a digest emitted by `ef-diff-gameplay`.
    pub gameplay_suite_hash: u64,
    /// FNV-1a digest emitted by the SplitMix64 fuzz pass.
    pub fuzz_hash: u64,
    /// FNV-1a digest emitted by `ef-xmage-log-oracle`.
    pub xmage_oracle_digest: u64,
    /// Combined deterministic FNV-1a digest for the gameplay domain.
    pub domain_digest: u64,
    /// Failure diagnostics (empty when passed).
    pub failure_reasons: Vec<String>,
}

impl GameplayDomainReport {
    /// Projects this domain report into a uniform [`TriadDomainSummary`].
    #[must_use]
    pub fn summary(&self) -> TriadDomainSummary {
        TriadDomainSummary {
            domain: TriadDomainKind::Gameplay,
            status: self.status,
            checks_passed: self.checks_passed,
            checks_total: self.checks_total,
            regression_delta_count: self.regression_delta_count,
            domain_digest: self.domain_digest,
            failure_reasons: self.failure_reasons.clone(),
        }
    }
}

/// Runs an RFC 6901 JSON-pointer diff self-check confirming both identical parity and drift capture.
#[must_use]
pub fn run_rfc6901_diff_probe() -> (bool, Vec<StateDivergence>) {
    let baseline = json!({
        "turn": 3,
        "players": [
            { "seat": 1, "life": 40, "zones/hand": ["Sol Ring"] },
            { "seat": 2, "life": 40, "zones/hand": ["Arcane Signet"] }
        ]
    });
    let identical_diffs = diff_json_values("triad_rfc6901_probe", 0, &baseline, &baseline);
    let mutated = json!({
        "turn": 3,
        "players": [
            { "seat": 1, "life": 37, "zones/hand": ["Sol Ring"] },
            { "seat": 2, "life": 40, "zones/hand": ["Arcane Signet"] }
        ]
    });
    let drift_diffs = diff_json_values("triad_rfc6901_probe", 1, &baseline, &mutated);
    let hash_changed = fnv1a_json_hash(&baseline) != fnv1a_json_hash(&mutated);
    let ok = identical_diffs.is_empty()
        && drift_diffs.len() == 1
        && drift_diffs[0].json_path == "/players/0/life"
        && hash_changed;
    (ok, drift_diffs)
}

/// Executes all gameplay domain checks: 5 differential oracles, SplitMix64 fuzz replay
/// determinism, RFC 6901 JSON diff probe, XMage/Forge/MTGO/Cockatrice cross-log oracle parity,
/// and CR 104.4b mandatory-loop draw guard verification.
pub fn run_gameplay_domain(
    cfg: &GameplayDomainConfig,
) -> Result<GameplayDomainReport, DiffTriadError> {
    let fuzz_cfg = DiffFuzzConfig {
        seed_count: cfg.seed_count,
        steps_per_seed: cfg.steps_per_seed,
        base_seed: cfg.base_seed,
    };

    let suite = run_gameplay_diff_suite(&fuzz_cfg);
    let replay_fuzz = run_differential_fuzz(&fuzz_cfg);
    let observed_replay_hash = cfg
        .injected_replay_hash_override
        .unwrap_or(replay_fuzz.fuzz_hash);
    let replay_deterministic = suite.fuzz.fuzz_hash == observed_replay_hash;

    let xmage = run_xmage_log_oracle_showcase_result()?;
    let (rfc6901_ok, rfc6901_deltas) = run_rfc6901_diff_probe();

    let loop_guard_verified = if cfg.loop_guard_max_steps == 0
        || cfg.loop_guard_max_steps > MAX_LOOP_GUARD_STEPS
    {
        false
    } else {
        let mandatory_loop = evaluate_mandatory_loop_guard(
            &[0x11, 0x22, 0x33, 0x22],
            false,
            cfg.loop_guard_max_steps,
        );
        let optional_loop = evaluate_mandatory_loop_guard(
            &[0x11, 0x22, 0x33, 0x22],
            true,
            cfg.loop_guard_max_steps,
        );
        let runaway_seq: Vec<u64> = (0..=(cfg.loop_guard_max_steps as u64)).collect();
        let step_cap = evaluate_mandatory_loop_guard(&runaway_seq, false, cfg.loop_guard_max_steps);
        matches!(
            mandatory_loop,
            LoopGuardOutcome::DrawByLoop {
                cycle_start: 1,
                repeat_at: 3
            }
        ) && matches!(
            optional_loop,
            LoopGuardOutcome::OptionalExitAvailable {
                cycle_start: 1,
                repeat_at: 3
            }
        ) && matches!(step_cap, LoopGuardOutcome::StepCapExceeded { .. })
    };

    let mut checks_total = 0_usize;
    let mut checks_passed = 0_usize;
    let mut regression_delta_count = 0_usize;
    let mut failure_reasons = Vec::new();

    // Check 1: Five independent differential oracles + SplitMix64 fuzz campaign.
    checks_total += 1;
    let expected_hash_ok = cfg
        .expected_suite_hash
        .is_none_or(|expected| expected == suite.suite_hash);
    if suite.passed && suite.total_divergences == 0 && expected_hash_ok {
        checks_passed += 1;
    } else {
        let delta = suite.total_divergences.max(usize::from(!expected_hash_ok));
        regression_delta_count = regression_delta_count.saturating_add(delta);
        if !suite.passed || suite.total_divergences > 0 {
            failure_reasons.push(format!(
                "gameplay diff suite failed with {} divergence(s)",
                suite.total_divergences
            ));
        }
        if !expected_hash_ok {
            failure_reasons.push(format!(
                "gameplay digest drift: expected {:#018x}, got {:#018x}",
                cfg.expected_suite_hash.unwrap_or(0),
                suite.suite_hash
            ));
        }
    }

    // Check 2: SplitMix64 replay determinism.
    checks_total += 1;
    if replay_deterministic && replay_fuzz.passed {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push(format!(
            "SplitMix64 replay digest drift: baseline={:#018x}, replay={:#018x}",
            suite.fuzz.fuzz_hash, observed_replay_hash
        ));
    }

    // Check 3: XMage / Forge / MTGO / Cockatrice cross-log oracle parity.
    checks_total += 1;
    let xmage_ok = xmage.cross_log_parity_passed && xmage.divergence_detection_verified;
    if xmage_ok {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push(format!(
            "cross-log oracle parity failed (parity={}, divergence_detection={})",
            xmage.cross_log_parity_passed, xmage.divergence_detection_verified
        ));
    }

    // Check 4: RFC 6901 JSON-pointer diff self-check.
    checks_total += 1;
    if rfc6901_ok {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push("RFC 6901 JSON-pointer diff probe failed".to_owned());
    }

    // Check 5: CR 104.4b loop guard enforcement.
    checks_total += 1;
    if loop_guard_verified {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push("CR 104.4b mandatory-loop guard verification failed".to_owned());
    }

    let status = DomainStatus::from_outcome(checks_passed == checks_total, regression_delta_count);

    let mut hasher = Fnv1a64::new();
    hasher.write_str(TriadDomainKind::Gameplay.as_str());
    hasher.write_bool(status.is_passed());
    hasher.write_u32(cfg.seed_count);
    hasher.write_u32(cfg.steps_per_seed);
    hasher.write_u64(cfg.base_seed);
    hasher.write_usize(suite.oracles.len());
    hasher.write_usize(suite.total_divergences);
    hasher.write_u64(suite.fuzz.total_steps);
    hasher.write_bool(replay_deterministic);
    hasher.write_usize(xmage.fixtures_parsed);
    hasher.write_bool(loop_guard_verified);
    hasher.write_u64(suite.suite_hash);
    hasher.write_u64(suite.fuzz.fuzz_hash);
    hasher.write_u64(xmage.report_digest);
    hasher.write_usize(regression_delta_count);

    Ok(GameplayDomainReport {
        status,
        checks_passed,
        checks_total,
        regression_delta_count,
        oracles_executed: suite.oracles.len(),
        cross_log_fixtures_parsed: xmage.fixtures_parsed,
        total_divergences: suite.total_divergences,
        fuzz_steps_executed: suite.fuzz.total_steps,
        rfc6901_probe_deltas: rfc6901_deltas.len(),
        replay_deterministic,
        loop_guard_verified,
        gameplay_suite_hash: suite.suite_hash,
        fuzz_hash: suite.fuzz.fuzz_hash,
        xmage_oracle_digest: xmage.report_digest,
        domain_digest: hasher.finish(),
        failure_reasons,
    })
}
