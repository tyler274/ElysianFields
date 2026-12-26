//! Stateful controller unifying arc hand-fan layout, drag-to-cast trajectory,
//! targeting arrow aiming, and pre-cast auto-tap mana preview.

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::drag::{
    CancelReason, DragActionKind, DragCastState, DragOutcome, PlayZoneBounds,
    compute_bezier_control,
};
use crate::error::HandLayoutError;
use crate::layout::{
    HandCardInput, HandFanConfig, HandFanLayout, PlayabilityGlow, TargetingRequirement,
    TurnContext, ViewportPoint, classify_card_playability, compute_hand_fan,
};
use crate::mana::{AutoTapPreview, preview_auto_tap};

/// Unified controller for MTG Arena-grade desktop & browser hand-fan interactions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandFanController {
    pub config: HandFanConfig,
    pub play_zone: PlayZoneBounds,
    pub hovered_card_id: Option<String>,
    pub drag_state: DragCastState,
    pub last_layout: Option<HandFanLayout>,
}

impl HandFanController {
    /// Creates a new controller with default viewport geometry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Overrides the arc hand-fan geometry config after validation.
    pub fn with_config(mut self, config: HandFanConfig) -> Result<Self, HandLayoutError> {
        config.validate()?;
        self.config = config;
        Ok(self)
    }

    /// Overrides the play/hand drop-zone boundaries and snap targets.
    #[must_use]
    pub fn with_play_zone(mut self, play_zone: PlayZoneBounds) -> Self {
        self.play_zone = play_zone;
        self
    }

    /// Updates which card is currently hovered (`None` clears hover).
    pub fn set_hover(&mut self, card_id: Option<String>) {
        self.hovered_card_id = card_id;
    }

    /// Computes and caches the current deterministic hand-fan layout.
    pub fn compute_layout(
        &mut self,
        hand: &[HandCardInput],
        command_zone_card: Option<&HandCardInput>,
        ctx: &TurnContext,
    ) -> HandFanLayout {
        let layout = compute_hand_fan(
            hand,
            command_zone_card,
            ctx,
            self.hovered_card_id.as_deref(),
            &self.config,
        );
        self.last_layout = Some(layout.clone());
        layout
    }

    /// Computes a pre-cast auto-tap mana preview for `card` without modifying state.
    #[must_use]
    pub fn preview_auto_tap_for(&self, card: &HandCardInput, ctx: &TurnContext) -> AutoTapPreview {
        preview_auto_tap(
            &card.mana_cost,
            card.role.commander_casts(),
            &ctx.mana_sources,
            ctx.available_life,
        )
    }

    /// Begins dragging a playable card from `origin_bps`.
    ///
    /// Rejects unplayable cards with [`HandLayoutError::CardUnplayable`].
    pub fn begin_drag(
        &mut self,
        card: &HandCardInput,
        origin_bps: ViewportPoint,
        ctx: &TurnContext,
    ) -> Result<DragCastState, HandLayoutError> {
        let origin = ViewportPoint::try_new(origin_bps.x_bps, origin_bps.y_bps)?;
        let (glow, _) = classify_card_playability(card, ctx);
        if let PlayabilityGlow::Unplayable { reason } = glow {
            return Err(HandLayoutError::CardUnplayable {
                card_id: card.card_id.clone(),
                reason_code: reason.reason_code(),
            });
        }
        let action_kind = DragActionKind::from_card(card);
        let over_play_zone = self.play_zone.is_over_play_zone(origin);
        let snap_target = self
            .play_zone
            .find_snap_target(origin)
            .map(|t| t.target_id.clone());

        self.hovered_card_id = Some(card.card_id.clone());
        self.drag_state = DragCastState::DraggingToPlay {
            card_id: card.card_id.clone(),
            origin_bps: origin,
            cursor_bps: origin,
            over_play_zone,
            snap_target,
            action_kind,
        };
        Ok(self.drag_state.clone())
    }

    /// Updates cursor position during an active drag or targeting arrow aim.
    pub fn update_drag(&mut self, cursor_bps: ViewportPoint) -> DragCastState {
        let clamped = ViewportPoint::clamped(cursor_bps.x_bps, cursor_bps.y_bps);
        match &mut self.drag_state {
            DragCastState::Idle => {}
            DragCastState::DraggingToPlay {
                cursor_bps: pos,
                over_play_zone,
                snap_target,
                ..
            } => {
                *pos = clamped;
                *over_play_zone = self.play_zone.is_over_play_zone(clamped);
                *snap_target = self
                    .play_zone
                    .find_snap_target(clamped)
                    .map(|t| t.target_id.clone());
            }
            DragCastState::AimingTargetArrow {
                anchor_bps,
                cursor_bps: pos,
                bezier_control_bps,
                hovered_target_id,
                ..
            } => {
                *pos = clamped;
                *bezier_control_bps = compute_bezier_control(*anchor_bps, clamped);
                *hovered_target_id = self
                    .play_zone
                    .find_snap_target(clamped)
                    .map(|t| t.target_id.clone());
            }
        }
        self.drag_state.clone()
    }

    /// Releases the currently dragged card or confirms a targeted spell.
    pub fn release_drag(&mut self, card: &HandCardInput, ctx: &TurnContext) -> DragOutcome {
        let current = std::mem::take(&mut self.drag_state);
        match current {
            DragCastState::Idle => DragOutcome::Idle,
            DragCastState::DraggingToPlay {
                card_id,
                cursor_bps,
                over_play_zone,
                snap_target,
                action_kind,
                ..
            } => {
                if self.play_zone.is_in_hand_zone(cursor_bps) || !over_play_zone {
                    return DragOutcome::Cancelled {
                        card_id,
                        reason: CancelReason::DroppedInHand,
                    };
                }
                let (glow, auto_tap_preview) = classify_card_playability(card, ctx);
                if !glow.is_playable() {
                    return DragOutcome::Cancelled {
                        card_id,
                        reason: CancelReason::CardNoLongerPlayable,
                    };
                }

                // If spell requires a target and player hasn't snapped directly onto one yet,
                // transition cleanly into AimingTargetArrow mode with curved Bezier arrow.
                if matches!(
                    card.targeting,
                    TargetingRequirement::RequiresTarget {
                        has_legal_targets: true
                    }
                ) && snap_target.is_none()
                {
                    let anchor_bps = ViewportPoint::clamped(cursor_bps.x_bps, cursor_bps.y_bps);
                    let bezier_control_bps = compute_bezier_control(anchor_bps, cursor_bps);
                    self.drag_state = DragCastState::AimingTargetArrow {
                        card_id: card_id.clone(),
                        anchor_bps,
                        cursor_bps,
                        bezier_control_bps,
                        hovered_target_id: None,
                    };
                    return DragOutcome::EnteredTargeting {
                        card_id,
                        anchor_bps,
                        bezier_control_bps,
                    };
                }

                DragOutcome::Committed {
                    card_id,
                    action: action_kind,
                    target_id: snap_target,
                    auto_tap_preview,
                }
            }
            DragCastState::AimingTargetArrow {
                card_id,
                hovered_target_id,
                ..
            } => {
                let (glow, auto_tap_preview) = classify_card_playability(card, ctx);
                if !glow.is_playable() {
                    return DragOutcome::Cancelled {
                        card_id,
                        reason: CancelReason::CardNoLongerPlayable,
                    };
                }
                let Some(target_id) = hovered_target_id else {
                    return DragOutcome::Cancelled {
                        card_id,
                        reason: CancelReason::NoTargetSelected,
                    };
                };
                DragOutcome::Committed {
                    card_id,
                    action: DragActionKind::from_card(card),
                    target_id: Some(target_id),
                    auto_tap_preview,
                }
            }
        }
    }

    /// Cancels any active drag or targeting arrow cleanly on `Escape`.
    pub fn cancel_escape(&mut self) -> DragOutcome {
        let current = std::mem::take(&mut self.drag_state);
        match current {
            DragCastState::Idle => DragOutcome::Idle,
            DragCastState::DraggingToPlay { card_id, .. }
            | DragCastState::AimingTargetArrow { card_id, .. } => DragOutcome::Cancelled {
                card_id,
                reason: CancelReason::EscapePressed,
            },
        }
    }

    /// Computes a deterministic hex digest over the controller state.
    #[must_use]
    pub fn digest(&self) -> String {
        json_digest(self)
    }
}
