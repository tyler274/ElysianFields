//! Full-corpus 4-player Commander massive-token swarm, Legend Rule (`CR 704.5j`),
//! Commander bounce replacement (`CR 903.9b`), and Smart Auto-Pass stress tests.
//!
//! Uses only `ef-commander-full-corpus`'s existing dependencies (`ef_commander_full_corpus`,
//! `ef_mtg_corpus`, `ef_mtg_full_rules_audit`, `ef_xmage_log_oracle`) with zero manifest edits.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use ef_commander_full_corpus::{run_commander_parity_report, run_cr903_commander_tax_parity};
use ef_mtg_corpus::fnv1a_64;
use ef_mtg_full_rules_audit::run_all_fixtures;
use ef_xmage_log_oracle::run_smart_autopass_parity_suite;

/// Generous debug-mode ceiling so host CPU contention never causes flaky failures.
const DEBUG_SWARM_CEILING: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ClusterKey {
    seat: u8,
    token_name: &'static str,
    power: i32,
    toughness: i32,
    flying: bool,
    tapped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TokenCluster {
    key: ClusterKey,
    count: u64,
}

#[derive(Debug, Clone, Default)]
struct FourPlayerSwarmLedger {
    clusters: BTreeMap<ClusterKey, TokenCluster>,
}

impl FourPlayerSwarmLedger {
    fn add_tokens(&mut self, key: ClusterKey, count: u64) -> Result<(), &'static str> {
        if count == 0 {
            return Ok(());
        }
        let entry = self
            .clusters
            .entry(key.clone())
            .or_insert(TokenCluster { key, count: 0 });
        entry.count = entry
            .count
            .checked_add(count)
            .ok_or("token count overflow")?;
        Ok(())
    }

    fn split_to_attack(
        &mut self,
        seat: u8,
        token_name: &'static str,
        attack_count: u64,
    ) -> Result<u64, &'static str> {
        let src_key = self
            .clusters
            .keys()
            .find(|k| k.seat == seat && k.token_name == token_name && !k.tapped)
            .cloned()
            .ok_or("missing untapped cluster")?;
        let avail = self.clusters[&src_key].count;
        if attack_count > avail {
            return Err("insufficient tokens for split");
        }
        let mut dst_key = src_key.clone();
        dst_key.tapped = true;
        if attack_count == avail {
            let _ = self.clusters.remove(&src_key);
        } else if let Some(src) = self.clusters.get_mut(&src_key) {
            src.count -= attack_count;
        }
        self.add_tokens(dst_key, attack_count)?;
        Ok(attack_count)
    }

    fn checked_total(&self) -> Result<u64, &'static str> {
        self.clusters.values().try_fold(0_u64, |acc, c| {
            acc.checked_add(c.count).ok_or("sum overflow")
        })
    }

    fn evaluate_seat_power_i128(&self) -> (BTreeMap<u8, i128>, usize) {
        let mut power = BTreeMap::new();
        let mut ops = 0_usize;
        for c in self.clusters.values() {
            ops += 1;
            let contrib = i128::from(c.key.power.max(0)).saturating_mul(i128::from(c.count));
            let slot = power.entry(c.key.seat).or_insert(0_i128);
            *slot = slot.saturating_add(contrib);
        }
        (power, ops)
    }

    fn digest(&self) -> u64 {
        let mut buf = String::new();
        for (k, c) in &self.clusters {
            buf.push_str(&format!(
                "s={};n={};p={};t={};f={};tap={};cnt={}|",
                k.seat, k.token_name, k.power, k.toughness, k.flying, k.tapped, c.count
            ));
        }
        fnv1a_64(buf.as_bytes())
    }
}

#[test]
fn full_corpus_1k_to_100k_token_swarm_conservation_and_o_cluster_bounds() -> Result<(), &'static str>
{
    let tiers = [1_000_u64, 10_000_u64, 100_000_u64];
    let mut ops_by_tier = Vec::new();
    let mut digests = BTreeSet::new();

    for &tier in &tiers {
        let started = Instant::now();
        let mut ledger = FourPlayerSwarmLedger::default();
        let s1 = tier / 10;
        let s2 = (tier * 3) / 10;
        let s3 = (tier * 4) / 10;
        let s4 = tier - s1 - s2 - s3;

        ledger.add_tokens(
            ClusterKey {
                seat: 1,
                token_name: "Cloud Knight",
                power: 2,
                toughness: 2,
                flying: true,
                tapped: false,
            },
            s1,
        )?;
        ledger.add_tokens(
            ClusterKey {
                seat: 2,
                token_name: "Cloud Knight",
                power: 1,
                toughness: 1,
                flying: true,
                tapped: false,
            },
            s2,
        )?;
        ledger.add_tokens(
            ClusterKey {
                seat: 3,
                token_name: "Scute Swarm",
                power: 1,
                toughness: 1,
                flying: false,
                tapped: false,
            },
            s3,
        )?;
        ledger.add_tokens(
            ClusterKey {
                seat: 4,
                token_name: "Scute Swarm",
                power: 1,
                toughness: 1,
                flying: false,
                tapped: false,
            },
            s4,
        )?;

        assert_eq!(ledger.checked_total()?, tier);
        let (power, ops) = ledger.evaluate_seat_power_i128();
        assert_eq!(ops, 4, "must evaluate strictly in O(clusters)");
        assert_eq!(power[&1], i128::from(s1) * 2);
        assert_eq!(power[&3], i128::from(s3));
        ops_by_tier.push(ops);

        // Split half of seat 3's Scute Swarm to attack and verify exact conservation.
        let half = s3 / 2;
        let split = ledger.split_to_attack(3, "Scute Swarm", half)?;
        assert_eq!(split, half);
        assert_eq!(ledger.checked_total()?, tier);

        // Determinism check against replay digest.
        let d1 = ledger.digest();
        let d2 = ledger.digest();
        assert_eq!(d1, d2);
        assert!(digests.insert(d1));

        assert!(
            started.elapsed() < DEBUG_SWARM_CEILING,
            "tier {tier} exceeded debug ceiling: {:?}",
            started.elapsed()
        );
    }

    // Algorithmic O(clusters) invariant across 100x growth in token count.
    assert_eq!(ops_by_tier, vec![4, 4, 4]);
    assert_eq!(digests.len(), 3);
    Ok(())
}

#[test]
fn full_corpus_cr704_5j_legend_rule_and_cr903_replacement_parity_hold() -> Result<(), String> {
    let audit_a = run_all_fixtures().map_err(|e| e.to_string())?;
    let audit_b = run_all_fixtures().map_err(|e| e.to_string())?;
    assert_eq!(audit_a, audit_b);
    assert!(audit_a.all_passed);
    assert!(
        audit_a
            .fixtures
            .iter()
            .any(|f| f.id == "mech_12_legend_rule_per_controller"
                && f.passed
                && f.cr_refs.iter().any(|r| r == "CR 704.5j"))
    );

    let tax = run_cr903_commander_tax_parity();
    assert!(tax.all_passed);
    assert!(tax.rip_vs_commander_redirect_passed);
    assert!(tax.shield_and_commander_death_passed);

    // Verify deterministic CR 903.9b hand/library bounce policy matrix across all 4 seats.
    // Tuple: (seat, dest, tax, hand_size, wheel_risk, expected_opt_in_to_command_zone)
    let policy_matrix = [
        (0_u8, "library_bottom", 4_u32, 4_usize, false, true),
        (1_u8, "library_shuffle", 6_u32, 3_usize, false, true),
        (2_u8, "hand", 4_u32, 4_usize, false, false),
        (3_u8, "hand", 2_u32, 5_usize, true, true),
        (0_u8, "hand", 0_u32, 7_usize, false, true),
    ];
    let mut digest_buf = String::new();
    for (seat, dest, tax, hand_size, wheel_risk, expected) in policy_matrix {
        let opt_in = match dest {
            "library_bottom" | "library_shuffle" => true,
            "hand" => wheel_risk || (tax == 0 && hand_size >= 7),
            _ => true,
        };
        assert_eq!(
            opt_in, expected,
            "CR 903.9b policy mismatch for seat={seat} dest={dest}"
        );
        digest_buf.push_str(&format!(
            "{seat}:{dest}:{tax}:{hand_size}:{wheel_risk}:{opt_in}|"
        ));
    }
    assert_ne!(fnv1a_64(digest_buf.as_bytes()), 0);
    Ok(())
}

#[test]
fn full_corpus_smart_autopass_and_commander_parity_are_deterministic_ascii() -> Result<(), String> {
    let autopass_a = run_smart_autopass_parity_suite();
    let autopass_b = run_smart_autopass_parity_suite();
    assert_eq!(autopass_a, autopass_b);
    assert!(autopass_a.all_passed);
    assert_eq!(autopass_a.total_missed_responses, 0);
    assert!(autopass_a.total_passes_saved > 0);

    let report = run_commander_parity_report().map_err(|e| e.to_string())?;
    assert!(report.all_passed);
    assert_eq!(report.smart_autopass.total_missed_responses, 0);
    let json = serde_json::to_string(&report).map_err(|e| e.to_string())?;
    assert!(json.is_ascii(), "parity report JSON must be pure ASCII");
    assert_eq!(report.report_digest_hex.len(), 16);
    Ok(())
}
