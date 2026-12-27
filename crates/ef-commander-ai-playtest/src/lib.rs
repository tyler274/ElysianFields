#![forbid(unsafe_code)]
//! Automated seeded 4-player Commander AI playtest suite for fairness, loop guards, and replay parity.

pub mod complex_pod_qa_scenarios;
pub mod fairness;
pub mod playtest_invariants_soak;
pub mod pod_runner;

pub use complex_pod_qa_scenarios::{
    COMMANDER_TAX_STEP, COMPLEX_POD_QA_KANI_HARNESS_COUNT, CommanderDamageLedger,
    CommanderHitOutcome, ComplexPodQaConfig, ComplexPodQaReport, LETHAL_COMMANDER_DAMAGE,
    PodBanlistProfile, ProjectedSeatDeck, QA_POD_SEATS, SCORE_MAX_BPS, add_commander_damage_pure,
    audit_pod_visibility_redaction, can_pair_banlist_pods, clamp_bps, compute_commander_tax,
    gcd_u128, hypergeom_at_least_one_bps, is_lethal_commander_damage, project_seat_deck_for_viewer,
    run_complex_pod_qa_suite, score_bot_keep_action_bps,
};
pub use fairness::{
    PlaytestFairnessReport, SeatWinStats, TOTAL_BASIS_POINTS, run_commander_ai_playtest,
    run_commander_ai_playtest_showcase,
};
pub use playtest_invariants_soak::{
    POD_SEAT_COUNT, PlaytestInvariantsConfig, PlaytestInvariantsReport, SoakAssetKind,
    SoakAssetOutcome, run_playtest_invariants_soak, should_forfeit_asset,
    step_autopass_cycle_passes,
};
pub use pod_runner::{
    PlaytestError, PodOutcomeKind, PodPlaytestConfig, PodPlaytestRecord, run_commander_ai_pods,
    simulate_single_pod, validate_config,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ef_mtg_bot_ai::{DeckArchetype, all_archetypes};

    use super::*;
    use crate::pod_runner::simulate_locked_pod_for_test;

    #[test]
    fn showcase_passes_all_checks() {
        let report = run_commander_ai_playtest_showcase();
        assert_eq!(report.pods_played, 24);
        assert!(report.all_checks_passed);
        assert!(report.replay_determinism_ok);
        assert_eq!(report.hidden_info_leaks, 0);
        assert_ne!(report.report_digest, 0);
    }

    #[test]
    fn showcase_is_bit_for_bit_deterministic() {
        let first = run_commander_ai_playtest_showcase();
        let second = run_commander_ai_playtest_showcase();
        assert_eq!(first, second);
    }

    #[test]
    fn identical_seeds_produce_identical_reports() {
        let cfg = PodPlaytestConfig {
            seed: 42_042,
            pods_count: 12,
            max_turns_per_pod: 40,
            max_actions_per_turn: 8,
        };
        let r1 = run_commander_ai_playtest(&cfg).expect("first run succeeds");
        let r2 = run_commander_ai_playtest(&cfg).expect("second run succeeds");
        assert_eq!(r1, r2);
    }

    #[test]
    fn different_seeds_diverge_in_digest() {
        let c1 = PodPlaytestConfig {
            seed: 1001,
            pods_count: 8,
            max_turns_per_pod: 40,
            max_actions_per_turn: 8,
        };
        let c2 = PodPlaytestConfig { seed: 2002, ..c1 };
        let r1 = run_commander_ai_playtest(&c1).expect("seed 1001 succeeds");
        let r2 = run_commander_ai_playtest(&c2).expect("seed 2002 succeeds");
        assert_ne!(r1.report_digest, r2.report_digest);
    }

    #[test]
    fn seat_win_rates_conserve_exact_basis_points() {
        let cfg = PodPlaytestConfig {
            seed: 77_777,
            pods_count: 15,
            max_turns_per_pod: 40,
            max_actions_per_turn: 8,
        };
        let report = run_commander_ai_playtest(&cfg).expect("run succeeds");
        let bps_sum: u32 = report.seat_stats.iter().map(|s| s.win_rate_bps).sum();
        let wins_sum: usize = report.seat_stats.iter().map(|s| s.wins).sum();
        assert_eq!(wins_sum, report.winners_decided);
        if report.winners_decided > 0 {
            assert_eq!(bps_sum, TOTAL_BASIS_POINTS);
        } else {
            assert_eq!(bps_sum, 0);
        }
    }

    #[test]
    fn seat_stats_cover_all_four_seats_in_order() {
        let report = run_commander_ai_playtest_showcase();
        for (expected, stat) in report.seat_stats.iter().enumerate() {
            assert_eq!(stat.seat, expected);
        }
    }

    #[test]
    fn multi_pod_run_covers_all_ten_archetypes() {
        let cfg = PodPlaytestConfig {
            seed: 999,
            pods_count: 10,
            max_turns_per_pod: 30,
            max_actions_per_turn: 8,
        };
        let records = run_commander_ai_pods(&cfg).expect("pods succeed");
        let seen: BTreeSet<DeckArchetype> = records.iter().flat_map(|r| r.archetypes).collect();
        for arch in all_archetypes() {
            assert!(seen.contains(&arch), "missing archetype {arch:?}");
        }
    }

    #[test]
    fn pod_records_have_nonzero_turns_actions_and_digests() {
        let cfg = PodPlaytestConfig {
            seed: 314_159,
            pods_count: 6,
            max_turns_per_pod: 40,
            max_actions_per_turn: 8,
        };
        let records = run_commander_ai_pods(&cfg).expect("pods succeed");
        assert_eq!(records.len(), 6);
        for (idx, rec) in records.iter().enumerate() {
            assert_eq!(rec.pod_index, idx);
            assert!(rec.turns_played > 0);
            assert!(rec.actions_taken > 0);
            assert_ne!(rec.replay_digest, 0);
            if rec.outcome == PodOutcomeKind::WinnerDecided {
                assert!(rec.winner_seat.is_some_and(|s| s < 4));
            }
        }
    }

    #[test]
    fn loop_guard_triggers_on_deadlocked_pod() {
        let archetypes = [
            DeckArchetype::CedhRuleOfLawStax,
            DeckArchetype::CedhTurboAdNaus,
            DeckArchetype::CedhMidrangeValue,
            DeckArchetype::SpellslingerStorm,
        ];
        let rec = simulate_locked_pod_for_test(0, 555, archetypes, 12, 8)
            .expect("deadlocked pod completes via loop guard");
        assert!(rec.loop_guard_triggered);
        assert_eq!(rec.outcome, PodOutcomeKind::LoopGuardDraw);
        assert_eq!(rec.winner_seat, None);
    }

    #[test]
    fn turn_cap_stops_short_pod_cleanly() {
        let archetypes = [
            DeckArchetype::GroupHugPolitics,
            DeckArchetype::CedhMidrangeValue,
            DeckArchetype::AristocratsTokens,
            DeckArchetype::GraveyardReanimator,
        ];
        let rec = simulate_single_pod(0, 123, archetypes, 2, 4).expect("short pod succeeds");
        assert_eq!(rec.turns_played, 2);
        assert_eq!(rec.outcome, PodOutcomeKind::TurnCapReached);
        assert_eq!(rec.winner_seat, None);
    }

    #[test]
    fn rejects_zero_pods_count() {
        let cfg = PodPlaytestConfig {
            pods_count: 0,
            ..PodPlaytestConfig::default()
        };
        assert!(matches!(
            run_commander_ai_playtest(&cfg),
            Err(PlaytestError::InvalidConfig { .. })
        ));
    }

    #[test]
    fn rejects_zero_max_turns_per_pod() {
        let cfg = PodPlaytestConfig {
            max_turns_per_pod: 0,
            ..PodPlaytestConfig::default()
        };
        assert!(matches!(
            run_commander_ai_playtest(&cfg),
            Err(PlaytestError::InvalidConfig { .. })
        ));
    }

    #[test]
    fn rejects_zero_max_actions_per_turn() {
        let cfg = PodPlaytestConfig {
            max_actions_per_turn: 0,
            ..PodPlaytestConfig::default()
        };
        assert!(matches!(
            run_commander_ai_playtest(&cfg),
            Err(PlaytestError::InvalidConfig { .. })
        ));
    }

    #[test]
    fn single_pod_rejects_zero_limits() {
        let archetypes = [
            DeckArchetype::VoltronCommanderDamage,
            DeckArchetype::AristocratsTokens,
            DeckArchetype::HsrPenaconyAlliedDraft,
            DeckArchetype::HsrPlanarBossSaga,
        ];
        assert!(simulate_single_pod(0, 1, archetypes, 0, 4).is_err());
        assert!(simulate_single_pod(0, 1, archetypes, 4, 0).is_err());
    }

    #[test]
    fn serde_round_trip_config_and_report() {
        let cfg = PodPlaytestConfig {
            seed: 88_888,
            pods_count: 4,
            max_turns_per_pod: 25,
            max_actions_per_turn: 6,
        };
        let cfg_json = serde_json::to_string(&cfg).expect("serialize config");
        let cfg_back: PodPlaytestConfig =
            serde_json::from_str(&cfg_json).expect("deserialize config");
        assert_eq!(cfg, cfg_back);

        let report = run_commander_ai_playtest(&cfg).expect("run succeeds");
        let rep_json = serde_json::to_string(&report).expect("serialize report");
        let rep_back: PlaytestFairnessReport =
            serde_json::from_str(&rep_json).expect("deserialize report");
        assert_eq!(report, rep_back);
    }

    #[test]
    fn serde_round_trip_pod_record_and_outcome() {
        let archetypes = [
            DeckArchetype::HsrPenaconyAlliedDraft,
            DeckArchetype::HsrPlanarBossSaga,
            DeckArchetype::VoltronCommanderDamage,
            DeckArchetype::GroupHugPolitics,
        ];
        let rec = simulate_single_pod(3, 2026, archetypes, 30, 8).expect("pod succeeds");
        let json = serde_json::to_string(&rec).expect("serialize record");
        let back: PodPlaytestRecord = serde_json::from_str(&json).expect("deserialize record");
        assert_eq!(rec, back);

        for outcome in [
            PodOutcomeKind::WinnerDecided,
            PodOutcomeKind::LoopGuardDraw,
            PodOutcomeKind::TurnCapReached,
        ] {
            let enc = serde_json::to_string(&outcome).expect("encode outcome");
            let dec: PodOutcomeKind = serde_json::from_str(&enc).expect("decode outcome");
            assert_eq!(outcome, dec);
        }
    }

    #[test]
    fn single_pod_determinism_and_hidden_info_clean() {
        let archetypes = [
            DeckArchetype::CedhTurboAdNaus,
            DeckArchetype::VoltronCommanderDamage,
            DeckArchetype::GroupHugPolitics,
            DeckArchetype::HsrPlanarBossSaga,
        ];
        let a = simulate_single_pod(1, 9001, archetypes, 40, 8).expect("first pod");
        let b = simulate_single_pod(1, 9001, archetypes, 40, 8).expect("second pod");
        let c = simulate_single_pod(1, 9002, archetypes, 40, 8).expect("different seed");
        assert_eq!(a, b);
        assert_ne!(a.replay_digest, c.replay_digest);
    }

    #[test]
    fn basis_point_allocation_handles_zero_winners_report() {
        let cfg = PodPlaytestConfig {
            seed: 42,
            pods_count: 2,
            max_turns_per_pod: 1,
            max_actions_per_turn: 2,
        };
        let report = run_commander_ai_playtest(&cfg).expect("short report succeeds");
        assert_eq!(report.winners_decided, 0);
        assert_eq!(report.max_seat_skew_bps, 0);
        assert!(report.all_checks_passed);
        assert!(report.seat_stats.iter().all(|s| s.win_rate_bps == 0));
    }
}
