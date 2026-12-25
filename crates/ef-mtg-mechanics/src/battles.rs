//! Battle permanents, defense counters, and defeat SBAs (CR 310, CR 704.5v).

use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

/// Comprehensive Rules citation for zero-defense battle SBA.
pub const RULE_BATTLE_DEFEAT: &str = "CR 704.5v";

/// Authoritative runtime state for a Siege/Battle permanent (CR 310).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleState {
    /// Permanent object identifier.
    pub object_id: ObjectId,
    /// Owner of the battle card.
    pub owner: PlayerId,
    /// Controller of the battle permanent.
    pub controller: PlayerId,
    /// Designated protector defending this battle (CR 310.8).
    pub protector: PlayerId,
    /// Remaining defense counters (CR 310.4b).
    pub defense: u32,
    /// Card definition identifier for the transformed back face cast on defeat.
    pub transformed_back_face: CardDefId,
}

/// State-based action emitted when a battle has zero defense counters (CR 704.5v).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleSbaAction {
    /// CR 704.5v / CR 310.7: battle with 0 defense is defeated, exiled, and its owner may
    /// cast its transformed back face without paying its mana cost.
    DefeatAndCastTransformed {
        /// Battle object identifier.
        object_id: ObjectId,
        /// Owner of the battle card.
        owner: PlayerId,
        /// Controller at the time of defeat.
        controller: PlayerId,
        /// Protector defending the battle at the time of defeat.
        protector: PlayerId,
        /// Transformed back face definition eligible to be cast.
        transformed_back_face: CardDefId,
        /// Rule citation (`CR 704.5v`).
        rule: String,
    },
}

/// Removes defense counters equal to damage dealt to a battle (CR 310.6).
///
/// Returns the remaining defense counter count (saturating at `0`).
pub fn deal_damage_to_battle(state: &mut BattleState, damage: u32) -> u32 {
    state.defense = state.defense.saturating_sub(damage);
    state.defense
}

/// Checks battles for zero defense counters and emits `CR 704.5v` defeat actions.
#[must_use]
pub fn check_battle_sba(battles: &[BattleState]) -> Vec<BattleSbaAction> {
    battles
        .iter()
        .filter(|battle| battle.defense == 0)
        .map(|battle| BattleSbaAction::DefeatAndCastTransformed {
            object_id: battle.object_id,
            owner: battle.owner,
            controller: battle.controller,
            protector: battle.protector,
            transformed_back_face: battle.transformed_back_face.clone(),
            rule: RULE_BATTLE_DEFEAT.to_owned(),
        })
        .collect()
}
