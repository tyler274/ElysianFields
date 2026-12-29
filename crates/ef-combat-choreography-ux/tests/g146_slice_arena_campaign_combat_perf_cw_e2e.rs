//! G146 E2E coverage for `ef-combat-choreography-ux`: regression guard for
//! `u32::MAX` incoming damage vs blocker survival (`as i32` wrap bug).

#![forbid(unsafe_code)]

use ef_combat_choreography_ux::{
    AttackTarget, CombatCreature, CombatUxController, DefenderState, Keyword, ViewportPoint,
};

#[test]
fn combat_blocker_survives_handles_huge_damage_without_i32_wrap() {
    let mut attacker = CombatCreature::new("atk-1", "Colossus", 0, i32::MAX, 10);
    attacker.keywords.insert(Keyword::Trample);
    let mut blocker = CombatCreature::new("blk-1", "Guard", 1, 1, 4);
    blocker.marked_damage = 10;

    let mut ctrl = CombatUxController::new();
    ctrl.register_creature(attacker);
    ctrl.register_creature(blocker);
    ctrl.register_defender(DefenderState::new(1, 40, ViewportPoint::new(5000, 1000)));
    ctrl.declare_attacker("atk-1", AttackTarget::Player { seat: 1 })
        .expect("attack should declare");
    let _ = ctrl.auto_block_optimal(1);
    let pred = ctrl.predict_combat_outcomes();
    let blk_out = pred
        .creatures
        .iter()
        .find(|o| o.creature_id == "blk-1")
        .expect("blocker outcome present");
    assert!(blk_out.dies, "blocker must not survive i32::MAX damage");
}
