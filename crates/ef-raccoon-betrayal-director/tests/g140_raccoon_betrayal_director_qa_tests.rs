#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    DEFAULT_BASE_BOSS_HP, DEFAULT_INITIAL_TEAM_VAULT, DEFAULT_LOOT_HEIST_PCT,
    DEFAULT_SEAT_STARTING_GOLD,
};
use ef_raccoon_betrayal_director::{
    BETRAYAL_BOUNTY_KANI_HARNESS_COUNT, BetrayalBoundsError, BountyPoolSplit, CUE_COOP_RAID_STEM,
    CUE_FINAL_HEIST_SHIFT, CUE_HEEL_TURN_SHIFT, DEFAULT_HEEL_TURN_HP_PCT, DEFAULT_SOAK_SEED,
    MAX_RAID_SEATS, MAX_TRUCE_COOLDOWN_TURNS, RaccoonBetrayalDirector,
    RaccoonBetrayalShowcaseReport, SOAK_RAID_COUNT, clamp_truce_turns_pure, run_fairness_soak,
    run_raccoon_betrayal_director_showcase, run_raccoon_betrayal_director_showcase_json,
    split_bounty_pool_exact_pure, split_bounty_shares_vec, tick_truce_cooldown_pure,
    validate_betrayal_target_pure, validate_truce_protection_pure,
};

#[test]
fn bounty_split_truce_cooldown_and_betrayal_target_extremes() {
    assert_eq!(BETRAYAL_BOUNTY_KANI_HARNESS_COUNT, 2);

    for recipients in 1..=MAX_RAID_SEATS {
        for pool in [0_u64, 1, 99, 1_000, u64::MAX] {
            let split = split_bounty_pool_exact_pure(pool, recipients).unwrap();
            assert_eq!(split.accounted_total(), u128::from(pool));
            assert!(split.remainder < u64::from(recipients));

            let (shares, rem) = split_bounty_shares_vec(pool, recipients).unwrap();
            assert_eq!(shares.len(), usize::from(recipients));
            let sum: u128 = shares.iter().map(|&x| u128::from(x)).sum::<u128>() + u128::from(rem);
            assert_eq!(sum, u128::from(pool));

            let json = serde_json::to_string(&split).unwrap();
            let rt: BountyPoolSplit = serde_json::from_str(&json).unwrap();
            assert_eq!(rt, split);
        }
    }

    // Truce duration clamping and monotonic decay.
    assert_eq!(
        clamp_truce_turns_pure(u8::MAX, u8::MAX),
        MAX_TRUCE_COOLDOWN_TURNS
    );
    assert_eq!(clamp_truce_turns_pure(10, 4), 4);
    assert_eq!(tick_truce_cooldown_pure(10, 0, 4), 4);
    assert_eq!(tick_truce_cooldown_pure(10, u8::MAX, 4), 0);
    assert_eq!(
        validate_truce_protection_pure(0),
        Err(BetrayalBoundsError::TruceExpired)
    );
    assert!(validate_truce_protection_pure(MAX_TRUCE_COOLDOWN_TURNS).is_ok());

    // Fail-closed seat_count, actor/target bounds, self-betrayal, and active truce guards.
    assert_eq!(
        validate_betrayal_target_pure(0, 1, 0, 0),
        Err(BetrayalBoundsError::InvalidRecipientCount { count: 0 })
    );
    assert_eq!(
        validate_betrayal_target_pure(0, 1, MAX_RAID_SEATS + 1, 0),
        Err(BetrayalBoundsError::InvalidRecipientCount {
            count: MAX_RAID_SEATS + 1
        })
    );
    assert_eq!(
        validate_betrayal_target_pure(0, 4, 4, 0),
        Err(BetrayalBoundsError::InvalidSeat { seat: 4 })
    );
    assert_eq!(
        validate_betrayal_target_pure(2, 2, 4, 0),
        Err(BetrayalBoundsError::SelfBetrayalForbidden { seat: 2 })
    );
    assert_eq!(
        validate_betrayal_target_pure(0, 3, 4, 5),
        Err(BetrayalBoundsError::TruceStillActive { remaining_turns: 5 })
    );

    for err in [
        BetrayalBoundsError::InvalidRecipientCount { count: 0 },
        BetrayalBoundsError::InvalidSeat { seat: 4 },
        BetrayalBoundsError::SelfBetrayalForbidden { seat: 1 },
        BetrayalBoundsError::TruceStillActive { remaining_turns: 3 },
        BetrayalBoundsError::TruceExpired,
    ] {
        assert!(err.to_string().is_ascii());
    }
}

#[test]
fn faction_alignment_threshold_and_heel_turn_reveal_invariants() {
    assert!((1..=99).contains(&DEFAULT_HEEL_TURN_HP_PCT));

    let mut director = RaccoonBetrayalDirector::new_1v3(
        "qa-faction-001",
        0x5EED_1234,
        "Stellaron Trash-Lord",
        DEFAULT_BASE_BOSS_HP,
        DEFAULT_SEAT_STARTING_GOLD,
        DEFAULT_INITIAL_TEAM_VAULT,
        DEFAULT_LOOT_HEIST_PCT,
    )
    .unwrap();
    let _ = director.start_raid().unwrap();

    let traitor = director.authoritative_traitor();
    let loyalists = director.living_loyalists();
    assert_eq!(loyalists.len(), 3);
    assert!(!loyalists.contains(&traitor));
    let mut union: BTreeSet<PlayerId> = loyalists.into_iter().collect();
    let _ = union.insert(traitor);
    assert_eq!(
        union,
        [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
            .into_iter()
            .collect()
    );

    // Pre-reveal redaction leaks zero traitor identity.
    assert!(!director.is_revealed());
    let _ = director.perform_covert_skim(traitor, 10).unwrap();
    assert!(director.verify_all_views_redacted().is_empty());

    // Heel turn transitions cleanly and reveals the traitor.
    let cue = director.trigger_mid_boss_heel_turn(true).unwrap();
    assert!(director.is_revealed());
    assert_eq!(cue.cue_id, CUE_HEEL_TURN_SHIFT);
}

#[test]
fn audio_cues_and_fairness_soak_are_deterministic_and_clean() {
    assert_eq!(SOAK_RAID_COUNT, 200);
    let cues = [
        CUE_COOP_RAID_STEM,
        CUE_HEEL_TURN_SHIFT,
        CUE_FINAL_HEIST_SHIFT,
    ];
    let unique: BTreeSet<&str> = cues.into_iter().collect();
    assert_eq!(unique.len(), 3);
    for cue in cues {
        assert!(!cue.is_empty() && cue.is_ascii());
    }

    let soak_a = run_fairness_soak(DEFAULT_SOAK_SEED, 25);
    let soak_b = run_fairness_soak(DEFAULT_SOAK_SEED, 25);
    assert_eq!(soak_a, soak_b);
    assert_eq!(soak_a.raid_count, 25);
    assert_eq!(soak_a.conservation_violations, 0);
    assert_eq!(soak_a.redaction_violations, 0);
    assert_ne!(soak_a.fnv1a_digest, 0);
}

#[test]
fn showcase_report_determinism_conservation_and_json_roundtrip() {
    let r1 = run_raccoon_betrayal_director_showcase();
    let r2 = run_raccoon_betrayal_director_showcase();
    assert_eq!(r1, r2);
    assert!(r1.all_invariants_passed);
    assert!(r1.sample_conservation_verified);
    assert_eq!(r1.sample_redaction_violations, 0);
    assert_eq!(r1.music_progression.len(), 3);
    assert_ne!(r1.fnv1a_digest, 0);

    let j1 = run_raccoon_betrayal_director_showcase_json();
    let j2 = run_raccoon_betrayal_director_showcase_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    let decoded: RaccoonBetrayalShowcaseReport = serde_json::from_str(&j1).unwrap();
    assert_eq!(decoded, r1);
}
