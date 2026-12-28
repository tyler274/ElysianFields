//! Drag-to-cast trajectory, drop-zone hit-testing, and targeting arrow state.

use serde::{Deserialize, Serialize};

use crate::layout::{CardKind, CardRole, HandCardInput, ViewportPoint};
use crate::mana::AutoTapPreview;

/// Action committed when a dragged card is released inside the play zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragActionKind {
    PlayLand,
    CastSpell,
    CastCommander,
}

impl DragActionKind {
    /// Derives the commit action kind from a card descriptor.
    #[must_use]
    pub const fn from_card(card: &HandCardInput) -> Self {
        if matches!(card.card_kind, CardKind::Land) {
            Self::PlayLand
        } else if card.role.is_commander() {
            Self::CastCommander
        } else {
            Self::CastSpell
        }
    }
}

/// Optional battlefield/player snap target anchor for targeted spells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapTarget {
    pub target_id: String,
    pub label: String,
    pub anchor_bps: ViewportPoint,
    pub radius_bps: i32,
}

/// Viewport zone boundaries separating the battlefield play zone from the hand return zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayZoneBounds {
    /// Cursors with `y_bps <= play_zone_y_max_bps` are considered inside the battlefield play zone.
    pub play_zone_y_max_bps: i32,
    /// Cursors with `y_bps >= hand_zone_y_min_bps` return the card to hand cleanly.
    pub hand_zone_y_min_bps: i32,
    /// Optional battlefield/player snap targets for targeted spells.
    #[serde(default)]
    pub snap_targets: Vec<SnapTarget>,
}

impl Default for PlayZoneBounds {
    fn default() -> Self {
        Self {
            play_zone_y_max_bps: 6_800,
            hand_zone_y_min_bps: 7_200,
            snap_targets: Vec::new(),
        }
    }
}

impl PlayZoneBounds {
    /// Returns true if `cursor` sits inside the battlefield play zone.
    #[must_use]
    pub const fn is_over_play_zone(&self, cursor: ViewportPoint) -> bool {
        cursor.y_bps <= self.play_zone_y_max_bps
    }

    /// Returns true if `cursor` sits inside the hand return zone.
    #[must_use]
    pub const fn is_in_hand_zone(&self, cursor: ViewportPoint) -> bool {
        cursor.y_bps >= self.hand_zone_y_min_bps
    }

    /// Finds the nearest snap target whose circular radius encloses `cursor`.
    #[must_use]
    pub fn find_snap_target(&self, cursor: ViewportPoint) -> Option<&SnapTarget> {
        let mut best: Option<(i64, &SnapTarget)> = None;
        for target in &self.snap_targets {
            let dx = i64::from(cursor.x_bps) - i64::from(target.anchor_bps.x_bps);
            let dy = i64::from(cursor.y_bps) - i64::from(target.anchor_bps.y_bps);
            let dist_sq = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));
            let radius = i64::from(target.radius_bps.max(0));
            if dist_sq <= radius.saturating_mul(radius) {
                match best {
                    Some((best_sq, best_t))
                        if dist_sq > best_sq
                            || (dist_sq == best_sq && target.target_id >= best_t.target_id) => {}
                    _ => best = Some((dist_sq, target)),
                }
            }
        }
        best.map(|(_, t)| t)
    }
}

/// Active drag-to-cast / targeting-arrow state machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragCastState {
    #[default]
    Idle,
    DraggingToPlay {
        card_id: String,
        origin_bps: ViewportPoint,
        cursor_bps: ViewportPoint,
        over_play_zone: bool,
        snap_target: Option<String>,
        action_kind: DragActionKind,
    },
    AimingTargetArrow {
        card_id: String,
        anchor_bps: ViewportPoint,
        cursor_bps: ViewportPoint,
        bezier_control_bps: ViewportPoint,
        hovered_target_id: Option<String>,
    },
}

/// Reason a drag gesture was cancelled cleanly without committing an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CancelReason {
    DroppedInHand,
    EscapePressed,
    CardNoLongerPlayable,
    NoTargetSelected,
}

/// Result produced when releasing a dragged card or pressing Escape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragOutcome {
    Idle,
    Cancelled {
        card_id: String,
        reason: CancelReason,
    },
    EnteredTargeting {
        card_id: String,
        anchor_bps: ViewportPoint,
        bezier_control_bps: ViewportPoint,
    },
    Committed {
        card_id: String,
        action: DragActionKind,
        target_id: Option<String>,
        auto_tap_preview: Option<AutoTapPreview>,
    },
}

/// Computes a smooth upward quadratic Bezier control point between `anchor` and `cursor`.
#[must_use]
pub fn compute_bezier_control(anchor: ViewportPoint, cursor: ViewportPoint) -> ViewportPoint {
    let mid_x = (i64::from(anchor.x_bps) + i64::from(cursor.x_bps)) / 2;
    let mid_y = (i64::from(anchor.y_bps) + i64::from(cursor.y_bps)) / 2;
    let dx = (i64::from(cursor.x_bps) - i64::from(anchor.x_bps)).abs();
    let dy = (i64::from(cursor.y_bps) - i64::from(anchor.y_bps)).abs();
    let arc_lift = ((dx / 3) + (dy / 4)).clamp(450, 2_200);
    let clamped_x = mid_x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let clamped_y = (mid_y - arc_lift).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    ViewportPoint::clamped(clamped_x, clamped_y)
}

/// Returns true if a card carries a commander role.
#[must_use]
pub const fn is_commander_card(card: &HandCardInput) -> bool {
    matches!(card.role, CardRole::Commander { .. })
}
