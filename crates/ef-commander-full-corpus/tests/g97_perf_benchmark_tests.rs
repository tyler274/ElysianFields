//! Deterministic hot-path benchmark & profiling regression suite for `[G97.4]`.
//!
//! Measures and verifies algorithmic op/bucket bounds with zero `Cargo.toml` changes:
//! 1. `1M` token swarm step (clustered `O(clusters)` aggregation, doubler, combat split)
//! 2. `100`-card Commander hypergeometric odds snapshot (exact `u128` Vandermonde identity)
//! 3. `CR 613` layer dependency solver (cycle detection & full 7-layer evaluation)
//! 4. 4-player Commander simulation & replay throughput (parity harness + JSON replay codec)
//!
//! Run with `--nocapture` to inspect exact baseline numbers for the active build profile.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use ef_commander_full_corpus::{
    CommanderParityReport, run_28_archetype_differential_suite, run_commander_parity_report,
    run_cr613_layer_cycle_parity,
};
use ef_mtg_corpus::fnv1a_64;
use ef_mtg_full_rules_audit::{
    eval_blood_moon_urborg, eval_full_seven_layers, eval_humility_opalescence, run_all_fixtures,
};
use ef_xmage_log_oracle::run_smart_autopass_parity_suite;

/// Generous debug-mode ceilings so shared CI/host contention never causes flakes.
const SWARM_BENCH_CEILING: Duration = Duration::from_secs(5);
const HYPERGEOM_BENCH_CEILING: Duration = Duration::from_secs(5);
const CR613_BENCH_CEILING: Duration = Duration::from_secs(10);
const REPLAY_BENCH_CEILING: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SwarmClusterKey {
    seat: u8,
    archetype: &'static str,
    power: i32,
    toughness: i32,
    flying: bool,
    tapped: bool,
}

#[derive(Debug, Clone, Default)]
struct SwarmBoard {
    clusters: BTreeMap<SwarmClusterKey, u64>,
}

impl SwarmBoard {
    fn seed_4p_balanced(&mut self, total_tokens: u64) -> Result<usize, &'static str> {
        self.clusters.clear();
        let archetypes: [(&'static str, i32, i32, bool); 4] = [
            ("Cloud Knight", 2, 2, true),
            ("Scute Swarm", 1, 1, false),
            ("Saproling", 1, 1, false),
            ("Treasure", 0, 0, false),
        ];
        let bucket_count = 16_u64;
        let base = total_tokens / bucket_count;
        let mut remainder = total_tokens % bucket_count;
        for seat in 0..4_u8 {
            for (name, power, toughness, flying) in archetypes {
                let extra = u64::from(remainder > 0);
                remainder = remainder.saturating_sub(1);
                let count = base.checked_add(extra).ok_or("swarm token seed overflow")?;
                let key = SwarmClusterKey {
                    seat,
                    archetype: name,
                    power,
                    toughness,
                    flying,
                    tapped: false,
                };
                self.clusters.insert(key, count);
            }
        }
        Ok(self.clusters.len())
    }

    /// Evaluates total tokens, per-seat power (`i128`), and per-seat count strictly in `O(clusters)`.
    fn step_evaluate(&self) -> (u64, [i128; 4], usize) {
        let mut total_tokens = 0_u64;
        let mut seat_power = [0_i128; 4];
        let mut ops = 0_usize;
        for (key, &count) in &self.clusters {
            ops += 1;
            total_tokens = total_tokens.saturating_add(count);
            if key.power > 0 {
                let seat = usize::from(key.seat) & 3;
                let contrib = i128::from(key.power).saturating_mul(i128::from(count));
                seat_power[seat] = seat_power[seat].saturating_add(contrib);
            }
        }
        (total_tokens, seat_power, ops)
    }

    /// Applies an in-place doubling effect (e.g., Doubling Season / Mondrak) to one cluster.
    fn apply_doubler_pass(&mut self) -> Result<(u64, usize), &'static str> {
        let mut ops = 0_usize;
        let mut added = 0_u64;
        for count in self.clusters.values_mut() {
            ops += 1;
            let prev = *count;
            *count = prev.checked_mul(2).ok_or("doubler overflow")?;
            added = added.saturating_add(prev);
        }
        Ok((added, ops))
    }

    fn digest(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for (key, &count) in &self.clusters {
            hash ^= u64::from(key.seat);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
            hash ^= fnv1a_64(key.archetype.as_bytes());
            hash = hash.wrapping_mul(0x0100_0000_01b3);
            hash ^= count;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }
}

/// Exact integer binomial coefficient `C(n, k)` using GCD-reduced `u128` arithmetic.
fn binom_u128(n: u32, k: u32) -> u128 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut num = 1_u128;
    let mut den = 1_u128;
    for i in 1..=k {
        let mut a = u128::from(n - k + i);
        let mut b = u128::from(i);
        let g1 = gcd_u128(a, b);
        a /= g1;
        b /= g1;
        let g2 = gcd_u128(num, b);
        num /= g2;
        b /= g2;
        let g3 = gcd_u128(a, den);
        a /= g3;
        den /= g3;
        num = num.checked_mul(a).expect("binom numerator overflow");
        den = den.checked_mul(b).expect("binom denominator overflow");
    }
    num / den
}

const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HypergeomSnapshot {
    at_least_one_bps: u32,
    expected_x100: u32,
    vandermonde_verified: bool,
    buckets_evaluated: usize,
}

/// Computes an exact `u128` hypergeometric PMF/CDF snapshot for a 100-card Commander deck.
fn hypergeom_odds_snapshot(
    population: u32,
    successes: u32,
    draws: u32,
    target_at_least: u32,
) -> HypergeomSnapshot {
    let total_ways = binom_u128(population, draws);
    let k_min = draws.saturating_sub(population.saturating_sub(successes));
    let k_max = draws.min(successes);

    let mut sum_ways = 0_u128;
    let mut hit_ways = 0_u128;
    let mut weighted_ways = 0_u128;
    let mut buckets = 0_usize;

    for k in k_min..=k_max {
        buckets += 1;
        let ways = binom_u128(successes, k) * binom_u128(population - successes, draws - k);
        sum_ways += ways;
        weighted_ways += ways * u128::from(k);
        if k >= target_at_least {
            hit_ways += ways;
        }
    }

    let at_least_one_bps = ((hit_ways.saturating_mul(10_000)) / total_ways) as u32;
    let expected_x100 = ((weighted_ways.saturating_mul(100)) / total_ways) as u32;
    HypergeomSnapshot {
        at_least_one_bps,
        expected_x100,
        vandermonde_verified: sum_ways == total_ways,
        buckets_evaluated: buckets,
    }
}

#[test]
fn bench_1m_token_swarm_step_o_cluster_bounds() -> Result<(), &'static str> {
    let mut board = SwarmBoard::default();
    let mut ops_per_tier = Vec::new();
    for &tier in &[1_000_u64, 100_000_u64, 1_000_000_u64] {
        let cluster_count = board.seed_4p_balanced(tier)?;
        assert_eq!(cluster_count, 16);
        let (total, _power, ops) = board.step_evaluate();
        assert_eq!(total, tier);
        assert_eq!(ops, 16);
        ops_per_tier.push(ops);
    }
    assert_eq!(ops_per_tier, vec![16, 16, 16]);

    // Verify exact 500k -> 1M token doubler step conservation.
    let _ = board.seed_4p_balanced(500_000)?;
    let (added, doubler_ops) = board.apply_doubler_pass()?;
    assert_eq!(added, 500_000);
    assert_eq!(doubler_ops, 16);
    let (after_total, seat_power, eval_ops) = board.step_evaluate();
    assert_eq!(after_total, 1_000_000);
    assert_eq!(eval_ops, 16);
    // Each seat has 250k tokens split equally across 4 archetypes (62,500 each):
    // power = 62,500 * (2 + 1 + 1 + 0) = 250,000 per seat.
    assert_eq!(seat_power, [250_000, 250_000, 250_000, 250_000]);

    let iterations = 2_000_usize;
    let started = Instant::now();
    let mut sink = 0_u64;
    for _ in 0..iterations {
        let (total, power, ops) = board.step_evaluate();
        assert_eq!(ops, 16);
        sink ^= total ^ (power[0] as u64);
    }
    let elapsed = started.elapsed();
    let ns_per_step = elapsed.as_nanos() / (iterations as u128);
    let steps_per_sec = if elapsed.as_nanos() > 0 {
        ((iterations as u128) * 1_000_000_000) / elapsed.as_nanos()
    } else {
        0
    };
    let digest = board.digest();
    assert_ne!(digest, 0);
    assert_eq!(sink, 0);

    let line = format!(
        "[G97.4 BENCH] 1m_token_swarm_step: iters={iterations} clusters=16 ops_per_step=16 elapsed_us={} ns_per_step={ns_per_step} steps_per_sec={steps_per_sec} digest={digest:016x}",
        elapsed.as_micros()
    );
    assert!(line.is_ascii());
    println!("{line}");

    assert!(
        elapsed < SWARM_BENCH_CEILING,
        "1M token swarm bench exceeded debug ceiling: {elapsed:?}"
    );
    Ok(())
}

#[test]
fn bench_100_card_hypergeometric_odds_snapshot() {
    // Canonical 100-card Commander deck (99-card library + 1 commander in zone):
    // (label, population, successes, draws, target_at_least)
    let queries: [(&str, u32, u32, u32, u32); 4] = [
        ("opening_land_ge3", 99, 37, 7, 3),
        ("opening_ramp_ge1", 99, 12, 7, 1),
        ("turn4_removal_ge1", 99, 10, 11, 1),
        ("turn7_combo_piece_ge1", 99, 1, 14, 1),
    ];

    let iterations = 2_000_usize;
    let started = Instant::now();
    let mut total_buckets = 0_usize;
    let mut last_bps = [0_u32; 4];

    for iter in 0..iterations {
        for (idx, &(_label, pop, succ, draws, target)) in queries.iter().enumerate() {
            let snap = hypergeom_odds_snapshot(pop, succ, draws, target);
            assert!(snap.vandermonde_verified);
            assert!(snap.buckets_evaluated <= (draws as usize) + 1);
            if iter == 0 {
                total_buckets += snap.buckets_evaluated;
            }
            last_bps[idx] = snap.at_least_one_bps;
        }
    }
    let elapsed = started.elapsed();
    let total_queries = iterations * queries.len();
    let ns_per_snapshot = elapsed.as_nanos() / (iterations as u128);
    let queries_per_sec = if elapsed.as_nanos() > 0 {
        ((total_queries as u128) * 1_000_000_000) / elapsed.as_nanos()
    } else {
        0
    };

    // Sanity check exact integer Commander probabilities:
    // P(X >= 1) for 1 combo piece in 99 cards across 14 draws = 14/99 = 14.14% -> 1414 bps.
    assert_eq!(last_bps[3], 1_414);
    assert!(last_bps[0] > 4_000 && last_bps[0] < 6_000);
    assert!(last_bps[1] > 5_500 && last_bps[1] < 7_000);
    assert!(last_bps[2] > 6_500 && last_bps[2] < 8_000);

    let line = format!(
        "[G97.4 BENCH] 100card_hypergeometric_snapshot: snapshots={iterations} queries={total_queries} buckets_per_snapshot={total_buckets} elapsed_us={} ns_per_snapshot={ns_per_snapshot} queries_per_sec={queries_per_sec} bps={last_bps:?}",
        elapsed.as_micros()
    );
    assert!(line.is_ascii());
    println!("{line}");

    assert!(
        elapsed < HYPERGEOM_BENCH_CEILING,
        "hypergeometric bench exceeded debug ceiling: {elapsed:?}"
    );
}

#[test]
fn bench_cr613_layer_dependency_solver_throughput() {
    let suite_a = run_cr613_layer_cycle_parity();
    let suite_b = run_cr613_layer_cycle_parity();
    assert_eq!(suite_a, suite_b);
    assert!(suite_a.all_passed);
    assert_eq!(suite_a.total_cases, 5);

    let iterations = 1_000_usize;
    let started = Instant::now();
    let mut cycles_seen = 0_usize;

    for _ in 0..iterations {
        let (h_rep, h_ok) = eval_humility_opalescence(true);
        assert!(h_ok);
        cycles_seen += h_rep.detected_cycles.len();

        let (o_rep, o_ok) = eval_humility_opalescence(false);
        assert!(o_ok);
        cycles_seen += o_rep.detected_cycles.len();

        let (b1_rep, b1_ok) = eval_blood_moon_urborg(true);
        assert!(b1_ok && b1_rep.detected_cycles.is_empty());

        let (b2_rep, b2_ok) = eval_blood_moon_urborg(false);
        assert!(b2_ok && b2_rep.detected_cycles.is_empty());

        let (f_rep, f_ok) = eval_full_seven_layers();
        assert!(f_ok && f_rep.detected_cycles.is_empty());
    }
    let elapsed = started.elapsed();
    let total_solves = iterations * 5;
    assert_eq!(cycles_seen, iterations * 2);
    let ns_per_solve = elapsed.as_nanos() / (total_solves as u128);
    let solves_per_sec = if elapsed.as_nanos() > 0 {
        ((total_solves as u128) * 1_000_000_000) / elapsed.as_nanos()
    } else {
        0
    };

    let line = format!(
        "[G97.4 BENCH] cr613_layer_solver: iters={iterations} solves={total_solves} cycles_detected={cycles_seen} elapsed_us={} ns_per_solve={ns_per_solve} solves_per_sec={solves_per_sec} digest={}",
        elapsed.as_micros(),
        suite_a.digest_hex
    );
    assert!(line.is_ascii());
    println!("{line}");

    assert!(
        elapsed < CR613_BENCH_CEILING,
        "CR 613 bench exceeded debug ceiling: {elapsed:?}"
    );
}

#[test]
fn bench_4p_commander_simulation_and_replay_throughput() -> Result<(), String> {
    let report = run_commander_parity_report().map_err(|e| e.to_string())?;
    assert!(report.all_passed);
    assert_eq!(report.archetypes.total_archetypes, 28);
    assert_eq!(report.archetypes.total_divergences, 0);
    assert_eq!(report.smart_autopass.total_missed_responses, 0);
    assert_eq!(report.subgames_depth_1_to_4.depths_tested, 4);

    let fixtures = run_all_fixtures().map_err(|e| e.to_string())?;
    assert!(fixtures.all_passed);
    assert_eq!(fixtures.total_fixtures, 112);

    // Measure 28-archetype differential simulation throughput.
    let sim_iters = 50_usize;
    let sim_started = Instant::now();
    for _ in 0..sim_iters {
        let arch = run_28_archetype_differential_suite();
        assert!(arch.all_passed);
        assert_eq!(arch.total_divergences, 0);
    }
    let sim_elapsed = sim_started.elapsed();
    let total_pods = sim_iters * 28;

    // Measure Smart Auto-Pass parity evaluation throughput.
    let ap_iters = 100_usize;
    let ap_started = Instant::now();
    for _ in 0..ap_iters {
        let ap = run_smart_autopass_parity_suite();
        assert!(ap.all_passed);
        assert_eq!(ap.total_missed_responses, 0);
    }
    let ap_elapsed = ap_started.elapsed();

    // Measure JSON replay encode/decode round-trip throughput and byte-exact determinism.
    let replay_iters = 50_usize;
    let replay_started = Instant::now();
    let mut baseline_json = String::new();
    for iter in 0..replay_iters {
        let encoded = serde_json::to_string(&report).map_err(|e| e.to_string())?;
        let decoded: CommanderParityReport =
            serde_json::from_str(&encoded).map_err(|e| e.to_string())?;
        assert_eq!(decoded.report_digest_hex, report.report_digest_hex);
        assert!(encoded.is_ascii());
        if iter == 0 {
            baseline_json = encoded;
        } else {
            assert_eq!(encoded, baseline_json);
        }
    }
    let replay_elapsed = replay_started.elapsed();

    let sim_line = format!(
        "[G97.4 BENCH] 4p_commander_sim: iters={sim_iters} pods={total_pods} elapsed_us={} us_per_suite={} digest={}",
        sim_elapsed.as_micros(),
        sim_elapsed.as_micros() / (sim_iters as u128),
        report.archetypes.digest_hex
    );
    let ap_line = format!(
        "[G97.4 BENCH] 4p_smart_autopass: iters={ap_iters} elapsed_us={} us_per_suite={} digest={}",
        ap_elapsed.as_micros(),
        ap_elapsed.as_micros() / (ap_iters as u128),
        report.smart_autopass.digest_hex
    );
    let replay_line = format!(
        "[G97.4 BENCH] 4p_replay_codec: iters={replay_iters} json_bytes={} elapsed_us={} us_per_roundtrip={} digest={}",
        baseline_json.len(),
        replay_elapsed.as_micros(),
        replay_elapsed.as_micros() / (replay_iters as u128),
        report.report_digest_hex
    );
    assert!(sim_line.is_ascii() && ap_line.is_ascii() && replay_line.is_ascii());
    println!("{sim_line}");
    println!("{ap_line}");
    println!("{replay_line}");

    assert!(
        sim_elapsed + ap_elapsed + replay_elapsed < REPLAY_BENCH_CEILING,
        "4p commander replay bench exceeded debug ceiling"
    );
    Ok(())
}
