#![forbid(unsafe_code)]

use ef_hsr_set_luofu_penacony::{
    LUOFU_PENACONY_PACK_CARD_COUNT, MAX_SET_COLLECTOR_SIZE, RarityDistribution, SetBoundsError,
    all_luofu_penacony_packs, clamp_set_size_pure, parse_collector_number_ascii,
    showcase_luofu_penacony_sets, validate_collector_number_pure,
    validate_pack_collector_and_rarity,
};
use ef_hsr_sets::CardRarity;

#[test]
fn luofu_and_penacony_packs_pass_collector_rarity_and_spoiler_checks() {
    let packs = all_luofu_penacony_packs();
    assert_eq!(packs.len(), 2);
    for pack in &packs {
        let dist = validate_pack_collector_and_rarity(pack).expect("valid pack bounds");
        assert_eq!(dist.total_u32(), u32::from(LUOFU_PENACONY_PACK_CARD_COUNT));
    }

    let showcase = showcase_luofu_penacony_sets();
    assert!(showcase.merge_valid);
    assert!(showcase.all_precons_legal);
    assert_eq!(showcase.total_cards, 56);
}

#[test]
fn collector_number_and_rarity_helpers_fail_closed_on_bounds_and_overflow() {
    assert_eq!(clamp_set_size_pure(0), 1);
    assert_eq!(clamp_set_size_pure(u16::MAX), MAX_SET_COLLECTOR_SIZE);
    assert_eq!(
        validate_collector_number_pure(1, 0),
        Err(SetBoundsError::EmptySet)
    );
    assert!(matches!(
        validate_collector_number_pure(29, 28),
        Err(SetBoundsError::CollectorOutOfRange {
            number: 29,
            set_size: 28
        })
    ));

    for bad in ["", "0", "000", "1a", "99999", "\u{200B}1"] {
        assert_eq!(
            parse_collector_number_ascii(bad),
            Err(SetBoundsError::InvalidCollectorString),
            "expected rejection for {bad:?}"
        );
    }
    assert_eq!(parse_collector_number_ascii("007"), Ok(7));

    let maxed = RarityDistribution {
        common: u16::MAX,
        uncommon: 0,
        rare: 0,
        mythic: 0,
    };
    assert_eq!(
        maxed.checked_add_rarity(CardRarity::Common),
        Err(SetBoundsError::CounterOverflow)
    );
}
