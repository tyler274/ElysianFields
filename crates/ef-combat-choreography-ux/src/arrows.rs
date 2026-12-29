//! Deterministic normalized `0..=10000` bps quadratic Bezier combat arrows.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::predictor::{CreatureOutcome, DefenderOutcome};
use crate::types::{
    AttackTarget, CombatCreature, DefenderState, PlaneswalkerState, SeatId, ViewportPoint,
};

pub use crate::types::{VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS};

/// Semantic color palette for Arena-grade combat arrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ArrowColor {
    Crimson,
    Magenta,
    Sapphire,
    Amber,
    VioletGold,
}

impl ArrowColor {
    /// Returns the hex color token for rendering layers.
    #[must_use]
    pub const fn hex(self) -> &'static str {
        match self {
            Self::Crimson => "#E11D48",
            Self::Magenta => "#D946EF",
            Self::Sapphire => "#3B82F6",
            Self::Amber => "#F59E0B",
            Self::VioletGold => "#A855F7",
        }
    }
}

/// Visual role of a combat choreography arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CombatArrowKind {
    AttackPlayer,
    AttackPlaneswalker,
    BlockAttacker,
    TrampleSpillover,
    LethalCommanderWarning,
}

impl CombatArrowKind {
    /// Maps each arrow kind to its canonical Arena color.
    #[must_use]
    pub const fn color(self) -> ArrowColor {
        match self {
            Self::AttackPlayer => ArrowColor::Crimson,
            Self::AttackPlaneswalker => ArrowColor::Magenta,
            Self::BlockAttacker => ArrowColor::Sapphire,
            Self::TrampleSpillover => ArrowColor::Amber,
            Self::LethalCommanderWarning => ArrowColor::VioletGold,
        }
    }

    /// Default stroke thickness in normalized viewport basis points.
    #[must_use]
    pub const fn default_thickness_bps(self) -> u16 {
        match self {
            Self::AttackPlayer => 65,
            Self::AttackPlaneswalker => 65,
            Self::BlockAttacker => 55,
            Self::TrampleSpillover => 50,
            Self::LethalCommanderWarning => 95,
        }
    }

    /// Returns true if the arrow should pulse in the renderer.
    #[must_use]
    pub const fn is_pulsing(self) -> bool {
        matches!(self, Self::LethalCommanderWarning)
    }
}

/// Deterministic glowing quadratic Bezier arrow descriptor (`0..=10000` bps).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatArrowDescriptor {
    pub id: String,
    pub kind: CombatArrowKind,
    pub color: ArrowColor,
    pub source_id: String,
    pub target_id: String,
    pub start_bps: ViewportPoint,
    pub control_bps: ViewportPoint,
    pub end_bps: ViewportPoint,
    pub amount_label: Option<String>,
    pub thickness_bps: u16,
    pub pulsing: bool,
}

/// Computes a deterministic quadratic Bezier control point in `0..=10000` bps
/// using pure integer perpendicular arc offsetting.
#[must_use]
pub fn compute_quadratic_control_bps(
    start: ViewportPoint,
    end: ViewportPoint,
    kind: CombatArrowKind,
    lane_index: usize,
) -> ViewportPoint {
    let sx = i64::from(start.x_bps);
    let sy = i64::from(start.y_bps);
    let ex = i64::from(end.x_bps);
    let ey = i64::from(end.y_bps);

    let mid_x = (sx + ex) / 2;
    let mid_y = (sy + ey) / 2;

    let dx = ex - sx;
    let dy = ey - sy;
    let abs_sum = dx.abs() + dy.abs();

    // Base curvature per arrow role keeps overlapping attack/block/trample arcs distinct.
    let base_arc: i64 = match kind {
        CombatArrowKind::AttackPlayer => -380,
        CombatArrowKind::AttackPlaneswalker => -460,
        CombatArrowKind::BlockAttacker => 420,
        CombatArrowKind::TrampleSpillover => -820,
        CombatArrowKind::LethalCommanderWarning => -1_100,
    };
    let lane_step = (lane_index as i64 % 5) * 140;
    let signed_arc = if base_arc < 0 {
        base_arc - lane_step
    } else {
        base_arc + lane_step
    };

    if abs_sum == 0 {
        return ViewportPoint::from_clamped_i64(mid_x + signed_arc, mid_y + signed_arc);
    }

    // Integer approximation of perpendicular normal: (-dy, dx) scaled by abs_sum.
    let ox = (-dy * signed_arc) / abs_sum;
    let oy = (dx * signed_arc) / abs_sum;

    ViewportPoint::from_clamped_i64(mid_x + ox, mid_y + oy)
}

/// Evaluates a quadratic Bezier curve at `t_bps` (`0..=10000`) using exact integer math.
#[must_use]
pub fn sample_quadratic_bezier_bps(
    start: ViewportPoint,
    control: ViewportPoint,
    end: ViewportPoint,
    t_bps: u16,
) -> ViewportPoint {
    let t = i64::from(t_bps.min(VIEWPORT_MAX_BPS));
    let max = i64::from(VIEWPORT_MAX_BPS);
    let inv = max - t;

    let w0 = inv * inv;
    let w1 = 2 * inv * t;
    let w2 = t * t;
    let denom = max * max;

    let x = (w0 * i64::from(start.x_bps)
        + w1 * i64::from(control.x_bps)
        + w2 * i64::from(end.x_bps)
        + denom / 2)
        / denom;
    let y = (w0 * i64::from(start.y_bps)
        + w1 * i64::from(control.y_bps)
        + w2 * i64::from(end.y_bps)
        + denom / 2)
        / denom;

    ViewportPoint::from_clamped_i64(x, y)
}

/// Builds the complete sorted list of combat arrows from declared assignments
/// and predicted combat outcomes.
#[must_use]
pub fn build_combat_arrows(
    creatures: &BTreeMap<String, CombatCreature>,
    defenders: &BTreeMap<SeatId, DefenderState>,
    planeswalkers: &BTreeMap<String, PlaneswalkerState>,
    attackers: &BTreeMap<String, AttackTarget>,
    blockers: &BTreeMap<String, Vec<String>>,
    creature_outcomes: &BTreeMap<String, CreatureOutcome>,
    defender_outcomes: &BTreeMap<SeatId, DefenderOutcome>,
) -> Vec<CombatArrowDescriptor> {
    let mut arrows = Vec::new();
    let mut lane = 0usize;

    for (attacker_id, target) in attackers {
        let Some(attacker) = creatures.get(attacker_id) else {
            continue;
        };
        let (kind, target_id, end_bps) = match target {
            AttackTarget::Player { seat } => {
                let end = defenders
                    .get(seat)
                    .map_or(ViewportPoint::new(5_000, 1_000), |d| d.anchor_bps);
                (CombatArrowKind::AttackPlayer, format!("seat-{seat}"), end)
            }
            AttackTarget::Planeswalker {
                planeswalker_id, ..
            } => {
                let end = planeswalkers
                    .get(planeswalker_id)
                    .map_or(ViewportPoint::new(7_500, 2_000), |p| p.anchor_bps);
                (
                    CombatArrowKind::AttackPlaneswalker,
                    planeswalker_id.clone(),
                    end,
                )
            }
        };

        let outcome = creature_outcomes.get(attacker_id);
        let projected_player_dmg = outcome.map_or(0, |o| o.damage_to_player);
        let projected_pw_dmg = outcome.map_or(0, |o| o.damage_to_planeswalker);
        let label_dmg = match target {
            AttackTarget::Player { .. } => projected_player_dmg,
            AttackTarget::Planeswalker { .. } => projected_pw_dmg,
        };

        let attack_label = if label_dmg > 0 {
            Some(format!("{label_dmg} dmg"))
        } else {
            None
        };

        arrows.push(make_arrow(
            format!("atk-{attacker_id}"),
            kind,
            attacker_id.clone(),
            target_id.clone(),
            attacker.anchor_bps,
            end_bps,
            lane,
            attack_label,
        ));
        lane = lane.saturating_add(1);

        if let Some(o) = outcome {
            if o.trample_damage > 0 {
                arrows.push(make_arrow(
                    format!("trample-{attacker_id}"),
                    CombatArrowKind::TrampleSpillover,
                    attacker_id.clone(),
                    target_id.clone(),
                    attacker.anchor_bps,
                    end_bps,
                    lane,
                    Some(format!("{} trample", o.trample_damage)),
                ));
                lane = lane.saturating_add(1);
            }

            if let AttackTarget::Player { seat } = target
                && attacker.is_commander
                && let Some(def_out) = defender_outcomes.get(seat)
                && let Some(&total_cmdr) = def_out.commander_damage_totals.get(attacker_id)
                && total_cmdr >= crate::types::COMMANDER_LETHAL_DAMAGE
            {
                arrows.push(make_arrow(
                    format!("cmdr-lethal-{attacker_id}-seat-{seat}"),
                    CombatArrowKind::LethalCommanderWarning,
                    attacker_id.clone(),
                    target_id,
                    attacker.anchor_bps,
                    end_bps,
                    lane,
                    Some(format!("{total_cmdr} CMD")),
                ));
                lane = lane.saturating_add(1);
            }
        }

        if let Some(assigned_blockers) = blockers.get(attacker_id) {
            for (idx, blocker_id) in assigned_blockers.iter().enumerate() {
                if let Some(blocker) = creatures.get(blocker_id) {
                    let label = if assigned_blockers.len() > 1 {
                        Some(format!("#{}", idx + 1))
                    } else {
                        None
                    };
                    arrows.push(make_arrow(
                        format!("blk-{blocker_id}-{attacker_id}"),
                        CombatArrowKind::BlockAttacker,
                        blocker_id.clone(),
                        attacker_id.clone(),
                        blocker.anchor_bps,
                        attacker.anchor_bps,
                        idx,
                        label,
                    ));
                }
            }
        }
    }

    arrows
}

#[allow(clippy::too_many_arguments)]
fn make_arrow(
    id: String,
    kind: CombatArrowKind,
    source_id: String,
    target_id: String,
    start_bps: ViewportPoint,
    end_bps: ViewportPoint,
    lane_index: usize,
    amount_label: Option<String>,
) -> CombatArrowDescriptor {
    CombatArrowDescriptor {
        id,
        kind,
        color: kind.color(),
        source_id,
        target_id,
        start_bps,
        control_bps: compute_quadratic_control_bps(start_bps, end_bps, kind, lane_index),
        end_bps,
        amount_label,
        thickness_bps: kind.default_thickness_bps(),
        pulsing: kind.is_pulsing(),
    }
}
