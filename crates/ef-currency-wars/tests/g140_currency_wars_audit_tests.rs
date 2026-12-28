#![forbid(unsafe_code)]
//! Regression tests for `ef-currency-wars` audit findings.

use ef_currency_wars::{CoOpRaidLedger, CurrencyBoard, StarRank, UnitPosition, default_unit_pool};
use ef_mtg_rules::PlayerId;

#[test]
fn archenemy_boss_phase_2_threshold_does_not_saturate_below_two_thirds() {
    let ledger = CoOpRaidLedger::new(
        vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)],
        20,
        42,
    )
    .expect("ledger constructs");
    let plan = ledger.scale_archenemy_boss("Giant Boss", u32::MAX, u32::MAX);
    assert_eq!(plan.max_hp, u32::MAX);
    assert_eq!(plan.phase_3_hp_threshold, u32::MAX / 3);
    assert_eq!(
        plan.phase_2_hp_threshold,
        ((u64::from(u32::MAX) * 2) / 3) as u32
    );
    assert!(plan.phase_2_hp_threshold > plan.phase_3_hp_threshold);
}

#[test]
fn allocate_instance_id_avoids_duplicate_ids_at_u64_max() {
    let pool = default_unit_pool();
    let tmpl = pool[0].clone();
    let mut board = CurrencyBoard::with_pool(7, pool);
    let json = serde_json::json!({
        "unit_pool": board.unit_pool,
        "shop": [],
        "units": [{
            "instance_id": u64::MAX,
            "unit_id": tmpl.unit_id,
            "name": tmpl.name,
            "cost": tmpl.cost,
            "star": "One",
            "position": "Bench",
            "traits": tmpl.traits,
            "equipment": []
        }],
        "equipment_stash": [],
        "rng": { "state": 7 },
        "next_instance_id": u64::MAX
    });
    board = serde_json::from_value(json).expect("deserializes board");

    let new_id = board.add_unit_direct(&tmpl, StarRank::One, UnitPosition::Bench);
    assert_ne!(new_id, u64::MAX);
    assert_eq!(board.units.len(), 2);
}
