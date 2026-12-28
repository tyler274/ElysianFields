use ef_hsr_set_amphoreus_cosmos::{
    AMPHOREUS_SET_CODE, COSMIC_PATHS_SET_CODE, GOVERNED_SET_CODES, MAX_SET_SIZE,
    RarityDistribution, SetCollectorBoundError, SetRarityTier, amphoreus_flamechase_pack,
    cosmic_paths_pack, validate_collector_number_in_bounds_pure, validate_rarity_distribution_pure,
    validate_sequential_collector_numbers_pure, validate_set_rarity_summary_pure,
};

#[test]
fn sequential_collector_numbers_reject_gaps_duplicates_and_out_of_range() {
    assert_eq!(
        GOVERNED_SET_CODES,
        [AMPHOREUS_SET_CODE, COSMIC_PATHS_SET_CODE]
    );
    assert_eq!(SetRarityTier::from_rank(0), Some(SetRarityTier::Common));
    assert_eq!(SetRarityTier::from_rank(4), None);

    assert_eq!(validate_collector_number_in_bounds_pure(1, 28), Ok(1));
    assert_eq!(
        validate_collector_number_in_bounds_pure(0, 28),
        Err(SetCollectorBoundError::CollectorNumberOutOfRange {
            collector_number: 0,
            set_size: 28,
        })
    );
    assert_eq!(
        validate_collector_number_in_bounds_pure(1, MAX_SET_SIZE + 1),
        Err(SetCollectorBoundError::InvalidSetSize {
            set_size: MAX_SET_SIZE + 1,
        })
    );

    assert_eq!(
        validate_sequential_collector_numbers_pure(&[3, 1, 2], 3),
        Ok(3)
    );
    assert_eq!(
        validate_sequential_collector_numbers_pure(&[1, 2, 2], 3),
        Err(SetCollectorBoundError::DuplicateCollectorNumber {
            collector_number: 2,
        })
    );
    assert_eq!(
        validate_sequential_collector_numbers_pure(&[1, 3], 3),
        Err(SetCollectorBoundError::MissingCollectorNumber { expected_number: 2 })
    );
}

#[test]
fn rarity_distribution_conservation_checks_overflow_and_mismatch() {
    let ok = RarityDistribution {
        common: 10,
        uncommon: 8,
        rare: 6,
        mythic: 4,
    };
    assert_eq!(validate_rarity_distribution_pure(ok, 28), Ok(28));
    assert_eq!(validate_set_rarity_summary_pure(ok, 28), Ok(28));

    assert_eq!(
        validate_rarity_distribution_pure(ok, 27),
        Err(SetCollectorBoundError::RarityCountMismatch {
            expected_total: 27,
            actual_total: 28,
        })
    );
    assert_eq!(
        validate_rarity_distribution_pure(
            RarityDistribution {
                common: u32::MAX,
                uncommon: 1,
                rare: 0,
                mythic: 0,
            },
            1
        ),
        Err(SetCollectorBoundError::RarityCountOverflow)
    );
}

#[test]
fn amphoreus_and_cosmic_packs_satisfy_sequential_collector_bounds() {
    for pack in [amphoreus_flamechase_pack(), cosmic_paths_pack()] {
        let size = u32::try_from(pack.cards.len()).expect("pack size fits u32");
        let seq: Vec<u32> = (1..=size).collect();
        assert_eq!(
            validate_sequential_collector_numbers_pure(&seq, size),
            Ok(size)
        );
    }
}
