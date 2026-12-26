//! Deterministic showcase helper for CLI / MCP inspection.

use serde::{Deserialize, Serialize};

use crate::controller::CombatUxController;
use crate::predictor::CombatPrediction;
use crate::types::{
    AttackTarget, CombatCreature, DefenderState, Keyword, PlaneswalkerState, ViewportPoint,
};

/// Summary report emitted by [`showcase_combat_choreography_ux`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatChoreographyShowcase {
    pub attacker_count: usize,
    pub arrow_count: usize,
    pub lethal_commander_warning_present: bool,
    pub trample_arrow_present: bool,
    pub prediction_digest: String,
    pub prediction: CombatPrediction,
}

/// Builds a representative combat choreography showcase demonstrating commander
/// lethal warnings, trample spillover, lifelink, deathtouch, first strike,
/// planeswalker attacks, and Arena Bezier arrow overlays.
#[must_use]
pub fn showcase_combat_choreography_ux() -> CombatChoreographyShowcase {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 24, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(
        DefenderState::new(1, 16, ViewportPoint::new(5_000, 1_000))
            .with_commander_damage("cmd-1", 15),
    );
    ctrl.register_planeswalker(PlaneswalkerState::new(
        "pw-1",
        "Starlight Architect",
        1,
        4,
        ViewportPoint::new(7_800, 2_000),
    ));

    ctrl.register_creature(
        CombatCreature::new("cmd-1", "Solar Sovereign", 0, 6, 6)
            .with_commander(true)
            .with_keywords([Keyword::Flying, Keyword::Vigilance])
            .with_mana_value(5)
            .with_anchor(ViewportPoint::new(3_000, 6_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("atk-trample", "Blighted Colossus", 0, 5, 5)
            .with_keywords([Keyword::Deathtouch, Keyword::Trample, Keyword::Lifelink])
            .with_mana_value(4)
            .with_anchor(ViewportPoint::new(5_000, 6_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("atk-pw", "Astral Lancer", 0, 4, 3)
            .with_keyword(Keyword::FirstStrike)
            .with_mana_value(3)
            .with_anchor(ViewportPoint::new(7_000, 6_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("blk-ind", "Aegis Sentinel", 1, 2, 7)
            .with_keyword(Keyword::Indestructible)
            .with_mana_value(4)
            .with_anchor(ViewportPoint::new(5_000, 3_500)),
    );

    let _ = ctrl.declare_attacker("cmd-1", AttackTarget::Player { seat: 1 });
    let _ = ctrl.declare_attacker("atk-trample", AttackTarget::Player { seat: 1 });
    let _ = ctrl.declare_attacker(
        "atk-pw",
        AttackTarget::Planeswalker {
            planeswalker_id: "pw-1".to_owned(),
            controller: 1,
        },
    );
    let _ = ctrl.declare_blocker("blk-ind", "atk-trample");

    let prediction = ctrl.predict_combat_outcomes();
    let lethal_commander_warning_present = prediction
        .arrows
        .iter()
        .any(|a| a.kind == crate::arrows::CombatArrowKind::LethalCommanderWarning);
    let trample_arrow_present = prediction
        .arrows
        .iter()
        .any(|a| a.kind == crate::arrows::CombatArrowKind::TrampleSpillover);

    CombatChoreographyShowcase {
        attacker_count: ctrl.attackers().len(),
        arrow_count: prediction.arrows.len(),
        lethal_commander_warning_present,
        trample_arrow_present,
        prediction_digest: prediction.digest.clone(),
        prediction,
    }
}

/// Returns [`showcase_combat_choreography_ux`] serialized as deterministic JSON.
#[must_use]
pub fn showcase_combat_choreography_ux_json() -> String {
    serde_json::to_string_pretty(&showcase_combat_choreography_ux()).unwrap_or_default()
}
