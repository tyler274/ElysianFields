//! Targeted regression tests for `ef_commander_ai_playtest` audit hardening.

#![forbid(unsafe_code)]

use ef_commander_ai_playtest::{
    PlaytestInvariantsConfig, SCORE_MAX_BPS, hypergeom_at_least_one_bps,
    run_playtest_invariants_soak, simulate_single_pod,
};
use ef_mtg_bot_ai::DeckArchetype;

#[test]
fn hypergeom_large_population_avoids_u128_saturation_bug() {
    // Exact probability for population=1000, hits=1, draws=400 is 400/1000 = 4000 bps.
    // Prior u128 saturating_mul implementation overflowed to u128::MAX/u128::MAX and returned 9999.
    let p_one_hit = hypergeom_at_least_one_bps(1_000, 1, 400);
    assert!(
        (3_999..=4_001).contains(&p_one_hit),
        "expected ~4000 bps, got {p_one_hit}"
    );

    // Zero/boundary cases remain exact.
    assert_eq!(hypergeom_at_least_one_bps(0, 10, 7), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 0, 7), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 10, 0), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 99, 1), SCORE_MAX_BPS);
    assert_eq!(hypergeom_at_least_one_bps(99, 50, 50), SCORE_MAX_BPS);

    // Monotonicity holds across large populations.
    assert!(
        hypergeom_at_least_one_bps(1_000, 10, 200) < hypergeom_at_least_one_bps(1_000, 20, 200)
    );
}

#[test]
fn simulate_single_pod_handles_large_pod_index_without_overflow() {
    let archetypes = [
        DeckArchetype::CedhMidrangeValue,
        DeckArchetype::AristocratsTokens,
        DeckArchetype::GroupHugPolitics,
        DeckArchetype::VoltronCommanderDamage,
    ];
    let rec = simulate_single_pod(usize::MAX, 42, archetypes, 2, 4)
        .expect("large pod_index must not overflow");
    assert_eq!(rec.pod_index, usize::MAX);
    assert_eq!(rec.turns_played, 2);
}

#[test]
fn invariants_soak_reports_ascii_digest_and_zero_leaks_or_losses() {
    let report = run_playtest_invariants_soak(&PlaytestInvariantsConfig {
        seed: 0xABCD_1234,
        matches_count: 8,
        cycles_per_match: 8,
        decklists_visible: false,
        initial_starters_per_seat: 2,
        initial_designs_per_seat: 3,
    })
    .expect("soak succeeds");
    assert!(report.all_invariants_passed);
    assert_eq!(report.hidden_decklist_leaks, 0);
    assert_eq!(report.starter_losses, 0);
    assert_eq!(report.learned_design_losses, 0);
    assert!(report.max_consecutive_passes <= 4);
    assert!(report.digest_hex.is_ascii());
    assert_eq!(report.digest_hex.len(), 16);
}
