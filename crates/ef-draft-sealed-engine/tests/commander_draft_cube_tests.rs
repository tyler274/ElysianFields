//! Integration tests for 4-player 20-card / 2-pick Commander Draft, 6-pack Commander Sealed,
//! HSR Planar Cube, color-identity draft guidance, and extraction gem-shard rewards.

use std::collections::BTreeSet;

use ef_draft_sealed_engine::{
    COMMANDER_DRAFT_SEATS, COMMANDER_LEGENDARY_SLOTS_PER_PACK, COMMANDER_PACK_SIZE,
    COMMANDER_PACKS_PER_SEAT, COMMANDER_PICKS_PER_TURN, COMMANDER_POD_TOTAL_CARDS,
    COMMANDER_SEALED_PACK_COUNT, COMMANDER_SEALED_POOL_SIZE, CardPool, CommanderBotProfile,
    CommanderDraftEngine, CommanderDraftFormat, CommanderDraftPhase, build_hsr_planar_cube,
    compute_extraction_gem_rewards, generate_commander_packs, generate_commander_sealed_pool,
    is_eligible_limited_commander,
};

#[test]
fn commander_packs_guarantee_20_cards_and_two_legendary_slots() {
    let pool = CardPool::from_hsr_combined();
    let packs = generate_commander_packs(
        &pool,
        COMMANDER_DRAFT_SEATS * COMMANDER_PACKS_PER_SEAT,
        COMMANDER_DRAFT_SEATS,
        0xCAFE_BABE_1234_5678,
        false,
    )
    .unwrap();
    assert_eq!(packs.len(), 12);
    let mut all_uids = BTreeSet::new();
    for pack in &packs {
        assert_eq!(pack.len(), COMMANDER_PACK_SIZE);
        assert_eq!(
            pack.legendary_slot_uids.len(),
            COMMANDER_LEGENDARY_SLOTS_PER_PACK
        );
        for &cmd_uid in &pack.legendary_slot_uids {
            let found = pack.cards.iter().find(|c| c.uid == cmd_uid).unwrap();
            assert!(is_eligible_limited_commander(&found.template));
        }
        for card in &pack.cards {
            assert!(all_uids.insert(card.uid));
        }
    }
    assert_eq!(all_uids.len(), COMMANDER_POD_TOTAL_CARDS);
}

#[test]
fn four_player_20card_2pick_draft_runs_deterministically_to_240_cards() {
    let pool = CardPool::from_hsr_combined();
    let profiles = [
        CommanderBotProfile::CommanderFirst,
        CommanderBotProfile::ColorIdentityFocused,
        CommanderBotProfile::PathSynergy,
        CommanderBotProfile::Balanced,
    ];
    let mut engine_a = CommanderDraftEngine::new(
        &pool,
        CommanderDraftFormat::CommanderDraft20Card2Pick,
        42,
        &profiles,
    )
    .unwrap();
    let mut engine_b = CommanderDraftEngine::new(
        &pool,
        CommanderDraftFormat::CommanderDraft20Card2Pick,
        42,
        &profiles,
    )
    .unwrap();

    // First turn should pick 2 cards per seat and leave 18 in every pack.
    engine_a.step_all_bots().unwrap();
    for seat in &engine_a.seats {
        assert_eq!(seat.drafted_cards.len(), COMMANDER_PICKS_PER_TURN);
        assert_eq!(seat.active_pack.as_ref().unwrap().len(), 18);
    }

    let summary_a = engine_a.run_all_bots_to_completion().unwrap();
    let summary_b = engine_b.run_all_bots_to_completion().unwrap();
    assert_eq!(engine_a.phase, CommanderDraftPhase::Complete);
    assert_eq!(summary_a, summary_b);
    assert_eq!(summary_a.seat_count, 4);
    assert_eq!(summary_a.total_drafted_cards, COMMANDER_POD_TOTAL_CARDS);
    assert!(summary_a.commanders_per_seat.iter().all(|&n| n >= 1));
    for seat in &engine_a.seats {
        assert_eq!(seat.drafted_cards.len(), 60);
        assert!(!seat.locked_commanders.is_empty());
    }
}

#[test]
fn hsr_planar_cube_enforces_strict_singleton_across_entire_pod() {
    let cube = build_hsr_planar_cube(777).unwrap();
    assert!(cube.total_cards() >= COMMANDER_POD_TOTAL_CARDS);
    assert!(cube.commander_count() >= 24);

    let cube_pool = cube.to_card_pool();
    let mut engine =
        CommanderDraftEngine::new(&cube_pool, CommanderDraftFormat::HsrPlanarCube, 777, &[])
            .unwrap();
    let summary = engine.run_all_bots_to_completion().unwrap();
    assert_eq!(summary.total_drafted_cards, COMMANDER_POD_TOTAL_CARDS);
    assert_eq!(summary.unique_nonbasic_card_ids, COMMANDER_POD_TOTAL_CARDS);
    assert!(summary.singleton_verified);
}

#[test]
fn six_pack_commander_sealed_filters_color_identity_and_recommends_basics() {
    let pool = CardPool::from_hsr_combined();
    let sealed = generate_commander_sealed_pool(&pool, 9001).unwrap();
    assert_eq!(sealed.packs.len(), COMMANDER_SEALED_PACK_COUNT);
    assert_eq!(sealed.cards.len(), COMMANDER_SEALED_POOL_SIZE);

    let commanders = sealed.eligible_commanders();
    assert!(commanders.len() >= COMMANDER_SEALED_PACK_COUNT * COMMANDER_LEGENDARY_SLOTS_PER_PACK);
    let chosen_uid = commanders[0].uid;
    let chosen_mask = commanders[0].template.color_mask;

    let playables = sealed.on_identity_playables(&[chosen_uid]);
    for card in &playables {
        assert!(card.template.color_mask.is_subset_of(chosen_mask));
    }

    let basics = sealed.recommend_basic_lands_to_60(&[chosen_uid], 35);
    let total_basics: u32 = basics.values().sum();
    if !chosen_mask.is_empty() {
        assert_eq!(total_basics, 24);
    }
}

#[test]
fn extraction_gem_shard_rewards_scale_monotonically_with_placement_and_wins() {
    let first = compute_extraction_gem_rewards(CommanderDraftFormat::HsrPlanarCube, 1, 3);
    let second = compute_extraction_gem_rewards(CommanderDraftFormat::HsrPlanarCube, 2, 2);
    let fourth = compute_extraction_gem_rewards(CommanderDraftFormat::HsrPlanarCube, 4, 0);

    assert!(first.gem_shards > second.gem_shards);
    assert!(second.gem_shards > fourth.gem_shards);
    assert_eq!(first.bonus_packs, 3);
    assert_eq!(second.bonus_packs, 2);
    assert_eq!(fourth.bonus_packs, 0);
}
