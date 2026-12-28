#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-roguelike-run-engine`:
//! extraction raid loot conservation, starter-deck and learned-design immunity
//! under both Extracted and Eliminated outcomes, and deterministic daily seeds.

use ef_roguelike_run_engine::{
    ChallengeKind, RaidPhase, derive_challenge_seed, next_raid_phase_pure, settle_raid_pure,
};

#[test]
fn extraction_raid_conserves_assets_and_protects_starters_and_designs() {
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Infil, 0),
        Some(RaidPhase::Battle)
    );
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Battle, 1),
        Some(RaidPhase::Loot)
    );
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Loot, 2),
        Some(RaidPhase::Extracted)
    );
    assert_eq!(next_raid_phase_pure(RaidPhase::Extracted, 0), None);

    // Extracted moves all pending satchel loot safely into banked stash.
    let extracted = settle_raid_pure(100, 40, 5, 1, true);
    assert_eq!(extracted.banked_after, 140);
    assert_eq!(extracted.satchel_after, 0);
    assert_eq!(extracted.transferred, 40);
    assert_eq!(extracted.forfeited, 0);
    assert_eq!(extracted.starters_after, 1);
    assert_eq!(extracted.designs_after, 5);

    // Eliminated forfeits ONLY pending loot; banked, starters, and designs remain untouched.
    let wiped = settle_raid_pure(100, 40, 5, 1, false);
    assert_eq!(wiped.banked_after, 100);
    assert_eq!(wiped.satchel_after, 0);
    assert_eq!(wiped.transferred, 0);
    assert_eq!(wiped.forfeited, 40);
    assert_eq!(wiped.starters_after, 1);
    assert_eq!(wiped.designs_after, 5);
}

#[test]
fn challenge_seed_derivation_is_deterministic_and_cadence_distinct() {
    let d1 = derive_challenge_seed(ChallengeKind::Daily, "2026-12-27");
    let d2 = derive_challenge_seed(ChallengeKind::Daily, " 2026-12-27 ");
    let w1 = derive_challenge_seed(ChallengeKind::Weekly, "2026-12-27");
    assert_eq!(d1.seed, d2.seed);
    assert_eq!(d1.mutators, d2.mutators);
    assert_ne!(d1.seed, w1.seed);
}
