#![forbid(unsafe_code)]
//! Regression tests for `ef-arena-table-ux` audit findings.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    Board3dBudget, ClusterSplitRequest, CombatRole, ManaPoolSummary, PermanentVisualSnapshot,
    TacticalClarityMode, cluster_permanents, split_cluster,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId, SummoningSickness, TapState};

#[test]
fn mana_pool_summary_total_saturates_instead_of_overflowing() {
    let pool = ManaPoolSummary {
        white: u32::MAX,
        blue: 10,
        black: 20,
        red: 30,
        green: 40,
        colorless: 50,
    };
    assert_eq!(pool.total(), u32::MAX);

    let empty = ManaPoolSummary::default();
    assert_eq!(empty.total(), 0);
}

#[test]
fn split_cluster_assigns_unique_id_even_when_max_cluster_id_is_taken() {
    let snap = |id: u64| PermanentVisualSnapshot {
        object_id: ObjectId(id),
        owner: PlayerId(0),
        controller: PlayerId(0),
        card_def_id: CardDefId::new("token_soldier"),
        name: "Soldier".to_owned(),
        is_token: true,
        is_commander: false,
        is_mythic: false,
        is_land: false,
        is_creature: true,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        base_power: Some(1),
        base_toughness: Some(1),
        effective_power: Some(1),
        effective_toughness: Some(1),
        marked_damage: 0,
        counters: BTreeMap::new(),
        keywords: BTreeSet::new(),
        attachment_signature: Vec::new(),
        combat_role: CombatRole::Idle,
        path_aura_id: None,
    };

    let mut clusters = cluster_permanents(
        &[snap(10), snap(u64::MAX)],
        &Board3dBudget::default(),
        TacticalClarityMode::Cinematic3d,
    );
    assert_eq!(clusters.len(), 1);
    assert_eq!(clusters[0].count, 2);

    // Force an existing cluster ID at u64::MAX so preferred collides and max == u64::MAX.
    clusters[0].cluster_id = u64::MAX;
    let split = split_cluster(
        &clusters,
        &ClusterSplitRequest {
            cluster_id: u64::MAX,
            split_count: 1,
            new_role: CombatRole::AttackingPlayer(PlayerId(1)),
        },
    )
    .expect("split succeeds");
    assert_eq!(split.len(), 2);
    assert_ne!(split[0].cluster_id, split[1].cluster_id);
    assert_eq!(split.iter().map(|c| c.count).sum::<u64>(), 2);
}
