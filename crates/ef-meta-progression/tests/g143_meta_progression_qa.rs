#![forbid(unsafe_code)]

use ef_meta_progression::{
    AscensionModifiers, LadderRating, MAX_ASCENSION, MAX_MMR, MIN_MMR, MetaProfile,
    MetaProgressionError, RankTier, default_cosmetic_catalog, expected_win_bps,
    record_match_result,
};

#[test]
fn cosmetic_catalog_is_ascii_and_rejects_missing_locked_or_unaffordable_unlocks() {
    let catalog = default_cosmetic_catalog();
    assert!(!catalog.is_empty());
    for (key, item) in &catalog {
        assert_eq!(key, &item.id);
        assert!(item.id.is_ascii());
        assert!(item.name.is_ascii());
    }

    let mut profile = MetaProfile::with_starting_shards("g143-meta", 0);
    assert!(matches!(
        profile.unlock_cosmetic("nonexistent-cosmetic"),
        Err(MetaProgressionError::CosmeticNotFound { .. })
    ));

    let first_locked = catalog
        .values()
        .find(|item| !item.unlocked && item.shard_cost > 0)
        .expect("at least one paid locked cosmetic");
    assert!(matches!(
        profile.unlock_cosmetic(&first_locked.id),
        Err(MetaProgressionError::InsufficientShards { .. })
    ));
    assert!(matches!(
        profile.equip_cosmetic(&first_locked.id),
        Err(MetaProgressionError::CosmeticLocked { .. })
    ));
}

#[test]
fn ladder_and_ascension_stay_strictly_bounded_and_deterministic() {
    let mut a = LadderRating::new();
    let mut b = a.clone();
    for _ in 0..30 {
        let _ = record_match_result(&mut a, 1500, true);
        let _ = record_match_result(&mut b, 1500, true);
    }
    assert_eq!(a, b);
    assert!(a.mmr >= MIN_MMR && a.mmr <= MAX_MMR);
    assert_eq!(expected_win_bps(0), 5_000);
    assert_eq!(expected_win_bps(300) + expected_win_bps(-300), 10_000);
    assert_eq!(
        RankTier::tier_and_division_for_mmr(MIN_MMR).0,
        RankTier::Bronze
    );

    let a0 = AscensionModifiers::for_level(0);
    let a_max = AscensionModifiers::for_level(MAX_ASCENSION);
    let a_clamped = AscensionModifiers::for_level(u8::MAX);
    assert_eq!(a_max, a_clamped);
    assert!(a_max.enemy_hp_pct >= a0.enemy_hp_pct);
    assert!(a_max.elite_frequency_pct >= a0.elite_frequency_pct);
    assert!(a_max.shop_cost_pct >= a0.shop_cost_pct);
    assert!(a_max.curio_curse_risk >= a0.curio_curse_risk);
}
