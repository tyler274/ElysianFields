//! Integration QA tests for `ef-roguelike-pvpve`.
//!
//! Covers betrayal/extraction window FSM and timer conservation, exact loot
//! splitting, 4-seat settlement and starter/design immunity, and checksummed
//! `ExtractionVaultProfileV1` persistence.
#![forbid(unsafe_code)]

use ef_lapidary_extraction::PlayerVault;
use ef_roguelike_pvpve::{
    BetrayalExtractionState, BetrayalWindowError, BetrayalWindowPhase,
    DEFAULT_EXTRACTION_TIMER_SECS, EXTRACTION_PROFILE_SCHEMA_V1, ExtractionProfileError,
    ExtractionVaultProfileV1, FourSeatRaidSettlementReport, MAX_EXTRACTION_TIMER_SECS,
    MIN_EXTRACTION_TIMER_SECS, RAID_SAFETY_KANI_HARNESS_COUNT, RaidSafetyError, RaidSeatOutcome,
    RaidSeatVaultState, clamp_extraction_timer_secs, settle_four_seat_raid,
    settle_raider_with_starter_immunity, split_loot_exact_conserved, tick_extraction_timer_pure,
};

#[test]
fn betrayal_extraction_fsm_guards_and_timer_conservation_edges() {
    assert_eq!(clamp_extraction_timer_secs(0), MIN_EXTRACTION_TIMER_SECS);
    assert_eq!(
        clamp_extraction_timer_secs(MIN_EXTRACTION_TIMER_SECS - 1),
        MIN_EXTRACTION_TIMER_SECS
    );
    assert_eq!(
        clamp_extraction_timer_secs(DEFAULT_EXTRACTION_TIMER_SECS),
        DEFAULT_EXTRACTION_TIMER_SECS
    );
    assert_eq!(
        clamp_extraction_timer_secs(MAX_EXTRACTION_TIMER_SECS + 1),
        MAX_EXTRACTION_TIMER_SECS
    );
    assert_eq!(
        clamp_extraction_timer_secs(u32::MAX),
        MAX_EXTRACTION_TIMER_SECS
    );

    assert_eq!(tick_extraction_timer_pure(10, 5, u32::MAX), (0, 15));
    assert_eq!(tick_extraction_timer_pure(0, 90, 10), (0, 90));

    let mut st = BetrayalExtractionState::default();
    assert_eq!(st.phase, BetrayalWindowPhase::LockedCoOp);
    assert!(st.is_timer_conserved());
    let d_locked = st.digest_u64();

    assert_eq!(
        st.start_extraction(),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::LockedCoOp
        })
    );
    assert_eq!(
        st.tick_extraction(1),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::LockedCoOp
        })
    );

    st.open_betrayal_window().expect("open");
    assert_eq!(
        st.open_betrayal_window(),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::BetrayalOpen
        })
    );
    let d_open = st.digest_u64();
    assert_ne!(d_locked, d_open);

    st.declare_betrayal(0).expect("seat 0");
    st.declare_betrayal(3).expect("seat 3");
    let d_betrayed = st.digest_u64();
    assert_ne!(d_open, d_betrayed);

    st.start_extraction().expect("start extraction");
    assert_eq!(
        st.declare_betrayal(1),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::ExtractionActive
        })
    );
    st.tick_extraction(DEFAULT_EXTRACTION_TIMER_SECS)
        .expect("complete countdown");
    assert_eq!(st.phase, BetrayalWindowPhase::Resolved);
    assert!(st.is_timer_conserved());
    assert_ne!(d_betrayed, st.digest_u64());

    for (phase, expected_json) in [
        (BetrayalWindowPhase::LockedCoOp, "\"locked_co_op\""),
        (BetrayalWindowPhase::BetrayalOpen, "\"betrayal_open\""),
        (
            BetrayalWindowPhase::ExtractionActive,
            "\"extraction_active\"",
        ),
        (BetrayalWindowPhase::Resolved, "\"resolved\""),
    ] {
        let encoded = serde_json::to_string(&phase).expect("serialize phase");
        assert_eq!(encoded, expected_json);
        let decoded: BetrayalWindowPhase = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded, phase);
    }

    let st_json = serde_json::to_string(&st).expect("serialize state");
    let st_back: BetrayalExtractionState = serde_json::from_str(&st_json).expect("deserialize");
    assert_eq!(st_back, st);
    assert_eq!(st_back.digest_u64(), st.digest_u64());

    for err in [
        BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::Resolved,
        },
        BetrayalWindowError::SeatOutOfBounds { seat: 4 },
        BetrayalWindowError::AlreadyBetrayed { seat: 0 },
        BetrayalWindowError::ZeroTotalWeights,
    ] {
        let msg = err.to_string();
        assert!(!msg.is_empty() && msg.is_ascii());
    }
}

#[test]
fn loot_split_exact_conservation_and_weight_permutations() {
    let cases = [
        (0_u64, [1_u32, 2, 3, 4]),
        (1, [0, 0, 1, 0]),
        (3, [1, 1, 1, 1]),
        (17, [3, 0, 5, 2]),
        (u64::MAX, [1, 0, 0, 0]),
        (u64::MAX, [u32::MAX, u32::MAX, u32::MAX, u32::MAX]),
    ];

    for (total, weights) in cases {
        let s1 = split_loot_exact_conserved(total, weights).expect("split 1");
        let s2 = split_loot_exact_conserved(total, weights).expect("split 2");
        assert_eq!(s1, s2);
        let sum: u128 = s1.iter().map(|&v| u128::from(v)).sum();
        assert_eq!(sum, u128::from(total));
        for i in 0..4 {
            if weights[i] == 0 {
                assert_eq!(s1[i], 0);
            }
        }
    }
}

#[test]
fn four_seat_raid_settlement_and_starter_immunity_extremes() {
    assert_eq!(RAID_SAFETY_KANI_HARNESS_COUNT, 2);

    // Out-of-range slot in unchecked helper is a no-op.
    let base = RaidSeatVaultState::new(0, 3);
    assert_eq!(base.with_learned_design(64).learned_design_mask, 0);

    // Extreme u64::MAX saturation keeps starter decks and learned designs intact.
    let extreme = RaidSeatVaultState {
        seat_index: 2,
        starter_decks_count: u32::MAX,
        learned_design_mask: u64::MAX,
        banked_materials: u64::MAX,
        pending_raid_materials: 500,
        forfeited_raid_materials: u64::MAX,
    };
    for outcome in [
        RaidSeatOutcome::Extracted,
        RaidSeatOutcome::Eliminated,
        RaidSeatOutcome::Betrayed,
    ] {
        let (settled, immune) = settle_raider_with_starter_immunity(extreme, outcome);
        assert!(immune);
        assert_eq!(settled.starter_decks_count, u32::MAX);
        assert_eq!(settled.learned_design_mask, u64::MAX);
        assert_eq!(settled.banked_materials, u64::MAX);
        assert_eq!(settled.pending_raid_materials, 0);
    }

    // Distinct seats supplied in non-sorted order [3, 1, 0, 2].
    let seats = [
        RaidSeatVaultState {
            pending_raid_materials: 10,
            ..RaidSeatVaultState::new(3, 1)
        },
        RaidSeatVaultState {
            pending_raid_materials: 20,
            ..RaidSeatVaultState::new(1, 2)
        },
        RaidSeatVaultState {
            pending_raid_materials: 30,
            ..RaidSeatVaultState::new(0, 3)
        },
        RaidSeatVaultState {
            pending_raid_materials: 40,
            ..RaidSeatVaultState::new(2, 4)
        },
    ];
    let outcomes = [
        RaidSeatOutcome::Extracted,
        RaidSeatOutcome::Betrayed,
        RaidSeatOutcome::Eliminated,
        RaidSeatOutcome::Extracted,
    ];
    let report = settle_four_seat_raid(seats, outcomes).expect("settle");
    assert_eq!(report.total_materials_banked, 50);
    assert_eq!(report.total_materials_forfeited, 50);
    assert_eq!(report.starters_lost, 0);
    assert_eq!(report.learned_designs_lost, 0);
    assert_eq!(report.settlement_digest_hex.len(), 16);

    let json = serde_json::to_string(&report).expect("serialize report");
    assert!(json.is_ascii());
    let back: FourSeatRaidSettlementReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(back, report);

    for (outcome, expected_json) in [
        (RaidSeatOutcome::Extracted, "\"extracted\""),
        (RaidSeatOutcome::Eliminated, "\"eliminated\""),
        (RaidSeatOutcome::Betrayed, "\"betrayed\""),
    ] {
        let enc = serde_json::to_string(&outcome).expect("serialize outcome");
        assert_eq!(enc, expected_json);
    }

    for err in [
        RaidSafetyError::DesignSlotOutOfRange { slot: 64 },
        RaidSafetyError::SeatIndexOutOfRange { seat_index: 4 },
        RaidSafetyError::DuplicateSeatIndex { seat_index: 2 },
    ] {
        let msg = err.to_string();
        assert!(!msg.is_empty() && msg.is_ascii());
    }
}

#[test]
fn extraction_vault_profile_envelope_checksum_and_tamper_rejection() {
    let vault = PlayerVault::new_with_starter_deck(
        "stelle-qa",
        10,
        "Starter",
        vec![(1001, "starter:basic".to_owned())],
    );

    assert!(matches!(
        ExtractionVaultProfileV1::new("   ", 1, vault.clone()),
        Err(ExtractionProfileError::EmptyPlayerId)
    ));

    let profile = ExtractionVaultProfileV1::new("stelle-qa", 1, vault).expect("profile");
    assert_eq!(profile.schema_version, EXTRACTION_PROFILE_SCHEMA_V1);
    let json = profile.to_json().expect("compact json");
    let pretty = profile.to_pretty_json().expect("pretty json");
    assert!(json.is_ascii() && pretty.is_ascii());

    let restored = ExtractionVaultProfileV1::from_json(&json).expect("restore");
    assert_eq!(restored, profile);

    let mut bad_schema = profile.clone();
    bad_schema.schema_version = EXTRACTION_PROFILE_SCHEMA_V1 + 1;
    let bad_schema_json = serde_json::to_string(&bad_schema).expect("encode bad schema");
    assert!(matches!(
        ExtractionVaultProfileV1::from_json(&bad_schema_json),
        Err(ExtractionProfileError::UnsupportedSchema { .. })
    ));

    let mut bad_checksum = profile;
    bad_checksum.checksum_fnv1a64 ^= 0x3C;
    let bad_checksum_json = serde_json::to_string(&bad_checksum).expect("encode bad checksum");
    assert!(matches!(
        ExtractionVaultProfileV1::from_json(&bad_checksum_json),
        Err(ExtractionProfileError::ChecksumMismatch { .. })
    ));
}
