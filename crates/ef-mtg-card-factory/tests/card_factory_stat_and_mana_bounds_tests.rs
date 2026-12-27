use ef_mtg_card_factory::{
    CardFactoryBoundsError, CreatureStatsInt, MAX_CREATURE_STAT, MAX_TOTAL_MANA_VALUE,
    MIN_CREATURE_STAT, ManaPipBreakdown, clamp_creature_stats_pure, validate_creature_stats,
    validate_mana_pip_breakdown, validate_unique_card_ids,
};

#[test]
fn mana_value_conservation_overflow_and_cap_guards() {
    let wubrg_plus = ManaPipBreakdown {
        white: 1,
        blue: 1,
        black: 1,
        red: 1,
        green: 1,
        colorless: 1,
        generic: 3,
    };
    assert_eq!(validate_mana_pip_breakdown(wubrg_plus, 9), Ok(9));
    assert_eq!(
        validate_mana_pip_breakdown(wubrg_plus, 8),
        Err(CardFactoryBoundsError::ManaValueMismatch {
            expected: 8,
            computed: 9,
        })
    );

    let over_cap = ManaPipBreakdown {
        generic: MAX_TOTAL_MANA_VALUE + 1,
        ..ManaPipBreakdown::default()
    };
    assert_eq!(
        validate_mana_pip_breakdown(over_cap, MAX_TOTAL_MANA_VALUE + 1),
        Err(CardFactoryBoundsError::ManaValueExceedsCap {
            mana_value: MAX_TOTAL_MANA_VALUE + 1,
            max_allowed: MAX_TOTAL_MANA_VALUE,
        })
    );

    let overflow = ManaPipBreakdown {
        white: u32::MAX,
        blue: 1,
        ..ManaPipBreakdown::default()
    };
    assert_eq!(
        validate_mana_pip_breakdown(overflow, 0),
        Err(CardFactoryBoundsError::ManaValueOverflow)
    );
}

#[test]
fn creature_stats_clamping_and_unique_card_ids() {
    assert_eq!(
        clamp_creature_stats_pure(i32::MIN, i32::MAX),
        CreatureStatsInt {
            power: MIN_CREATURE_STAT,
            toughness: MAX_CREATURE_STAT,
        }
    );
    assert_eq!(
        validate_creature_stats(4, 5),
        Ok(CreatureStatsInt {
            power: 4,
            toughness: 5,
        })
    );
    assert_eq!(
        validate_creature_stats(4, MAX_CREATURE_STAT + 1),
        Err(CardFactoryBoundsError::StatOutOfBounds {
            power: 4,
            toughness: MAX_CREATURE_STAT + 1,
        })
    );

    assert_eq!(
        validate_unique_card_ids(&["shw-001", "shw-002", "efx-003"]),
        Ok(3)
    );
    assert_eq!(
        validate_unique_card_ids(&["shw-001", "   "]),
        Err(CardFactoryBoundsError::EmptyCardId)
    );
    assert_eq!(
        validate_unique_card_ids(&["shw-001", "shw-002", "shw-001"]),
        Err(CardFactoryBoundsError::DuplicateCardId {
            card_id: "shw-001".to_owned(),
        })
    );
}
