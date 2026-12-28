#![forbid(unsafe_code)]
//! Audit QA tests for `ef-hsr-set-amphoreus-cosmos` collector number bounds,
//! rarity distribution conservation, and deterministic showcase output.

use ef_hsr_set_amphoreus_cosmos::{
    MAX_SET_SIZE, RarityDistribution, SetCollectorBoundError, showcase_amphoreus_cosmos_sets,
    showcase_amphoreus_cosmos_sets_json, validate_collector_number_in_bounds_pure,
    validate_rarity_distribution_pure, validate_sequential_collector_numbers_pure,
    validate_set_rarity_summary_pure,
};

#[test]
fn collector_number_and_rarity_conservation_fail_closed() {
    assert!(matches!(
        validate_collector_number_in_bounds_pure(1, 0),
        Err(SetCollectorBoundError::InvalidSetSize { set_size: 0 })
    ));
    assert!(matches!(
        validate_collector_number_in_bounds_pure(1, MAX_SET_SIZE + 1),
        Err(SetCollectorBoundError::InvalidSetSize { .. })
    ));
    assert!(matches!(
        validate_collector_number_in_bounds_pure(0, 10),
        Err(SetCollectorBoundError::CollectorNumberOutOfRange { .. })
    ));
    assert!(matches!(
        validate_sequential_collector_numbers_pure(&[1, 2, 2], 3),
        Err(SetCollectorBoundError::DuplicateCollectorNumber {
            collector_number: 2,
        })
    ));
    assert!(matches!(
        validate_sequential_collector_numbers_pure(&[1, 3], 3),
        Err(SetCollectorBoundError::MissingCollectorNumber { expected_number: 2 })
    ));
    assert_eq!(
        validate_sequential_collector_numbers_pure(&[3, 1, 2], 3),
        Ok(3)
    );

    let overflow = RarityDistribution {
        common: u32::MAX,
        uncommon: 1,
        rare: 0,
        mythic: 0,
    };
    assert_eq!(
        validate_rarity_distribution_pure(overflow, u32::MAX),
        Err(SetCollectorBoundError::RarityCountOverflow)
    );
    let ok = RarityDistribution {
        common: 10,
        uncommon: 5,
        rare: 3,
        mythic: 2,
    };
    assert_eq!(validate_set_rarity_summary_pure(ok, 20), Ok(20));

    let s1 = showcase_amphoreus_cosmos_sets();
    let s2 = showcase_amphoreus_cosmos_sets();
    assert_eq!(s1, s2);
    assert_eq!(
        showcase_amphoreus_cosmos_sets_json(),
        showcase_amphoreus_cosmos_sets_json()
    );
}
