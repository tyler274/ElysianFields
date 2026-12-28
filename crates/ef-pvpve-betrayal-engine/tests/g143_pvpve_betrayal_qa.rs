#![forbid(unsafe_code)]

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    BetrayalPlan, DEFAULT_LOOT_HEIST_PCT, MAX_LOOT_HEIST_PCT, MIN_LOOT_HEIST_PCT, RaidError,
    simulate_pvpve_raccoon_betrayal,
};

#[test]
fn betrayal_plan_enforces_heist_pct_bounds_and_preserves_cue() {
    assert_eq!(
        BetrayalPlan::new(PlayerId(1), MIN_LOOT_HEIST_PCT - 1, "cue"),
        Err(RaidError::InvalidLootHeistPct {
            pct: MIN_LOOT_HEIST_PCT - 1
        })
    );
    assert_eq!(
        BetrayalPlan::new(PlayerId(1), MAX_LOOT_HEIST_PCT + 1, "cue"),
        Err(RaidError::InvalidLootHeistPct {
            pct: MAX_LOOT_HEIST_PCT + 1
        })
    );
    let plan = BetrayalPlan::new(PlayerId(1), DEFAULT_LOOT_HEIST_PCT, "aha-cue")
        .expect("valid default heist pct");
    assert_eq!(plan.loot_heist_pct, DEFAULT_LOOT_HEIST_PCT);
    assert_eq!(plan.aha_announcement_cue, "aha-cue");
    assert!(BetrayalPlan::new(PlayerId(1), MIN_LOOT_HEIST_PCT, "aha-min").is_ok());
    assert!(BetrayalPlan::new(PlayerId(1), MAX_LOOT_HEIST_PCT, "aha-max").is_ok());
}

#[test]
fn betrayal_simulation_conserves_economy_across_all_three_branches_deterministically() {
    for branch_seed in [0u64, 256, 512] {
        let a = simulate_pvpve_raccoon_betrayal(branch_seed);
        let b = simulate_pvpve_raccoon_betrayal(branch_seed);
        assert_eq!(a, b);
        assert!(a.economy_conserved);
        assert_eq!(a.player_count, 4);
        assert!(serde_json::to_string(&a).expect("json").is_ascii());
    }
}
