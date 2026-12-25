//! Hand fan arc geometry, peripheral cast dock, and horizontal 12-step phase strip.

use std::collections::BTreeSet;

use ef_arena_ux::{ControlMode, PriorityStopConfig, StackStopPolicy};
use ef_mtg_rules::{
    BeginningStep, CardDefId, CombatStep, EndingStep, ObjectId, Phase, PlayerId, StepOrPhase,
};
use serde::{Deserialize, Serialize};

use crate::layout::NormalizedRect;

/// Castability highlight ring displayed around cards in hand or peripheral zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CastabilityGlow {
    /// Immediately castable using currently floating mana.
    CastableNowBlue,
    /// Castable once the auto-tapper taps highlighted untapped sources.
    CastableWithAutoTapCyan,
    /// Legal timing window, but insufficient available mana.
    ManaShortAmber,
    /// Blocked by timing rules, restrictions, or not currently castable.
    #[default]
    TimingBlockedNone,
}

/// Input card snapshot for [`build_hand_fan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandCardInput {
    /// Card instance ID in hand.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Card display title.
    pub title: String,
    /// Short mana cost text (e.g., `"{2}{G}"`).
    pub mana_cost_label: String,
    /// Computed castability highlight glow.
    pub glow: CastabilityGlow,
    /// Whether the pointer is currently hovering this card.
    pub is_hovered: bool,
}

/// Positioned card slot inside the bottom-edge fanned hand arc.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandCardSlot {
    /// Card instance ID.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Card display title.
    pub title: String,
    /// Short mana cost text.
    pub mana_cost_label: String,
    /// Normalized X center coordinate (`0.0..=1.0`).
    pub x: f32,
    /// Normalized Y center coordinate (`0.0..=1.0`).
    pub y: f32,
    /// Fan rotation angle in degrees (negative left, positive right, `0.0` when detached).
    pub rotation_deg: f32,
    /// Render z-order (`hovered` card receives highest z-order).
    pub z_order: u32,
    /// Relative card scale.
    pub scale: f32,
    /// `true` when lifted straight up out of the fan due to hover/focus.
    pub is_hovered_detached: bool,
    /// Active castability glow.
    pub glow: CastabilityGlow,
}

/// Complete hand fan geometry snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HandFanLayout {
    /// Positioned hand card slots from left to right.
    pub slots: Vec<HandCardSlot>,
    /// Currently hovered/detached card ID, if any.
    pub hovered_object_id: Option<ObjectId>,
}

/// Computes symmetrical bottom-arc coordinates for the player's hand.
#[must_use]
pub fn build_hand_fan(cards: &[HandCardInput]) -> HandFanLayout {
    let count = cards.len();
    if count == 0 {
        return HandFanLayout::default();
    }

    let mut hovered_object_id = None;
    #[allow(clippy::cast_precision_loss)]
    let span = ((count.saturating_sub(1) as f32) * 0.085).clamp(0.0, 0.62);
    #[allow(clippy::cast_precision_loss)]
    let max_angle_deg = ((count.saturating_sub(1) as f32) * 3.5).clamp(0.0, 18.0);
    let base_y = 0.90_f32;
    let arc_drop = 0.048_f32;

    let slots = cards
        .iter()
        .enumerate()
        .map(|(idx, card)| {
            #[allow(clippy::cast_precision_loss)]
            let t = if count == 1 {
                0.0
            } else {
                (idx as f32 / (count - 1) as f32) * 2.0 - 1.0
            };

            let x = 0.50 + t * (span * 0.5);
            let arc_y = base_y + (t * t) * arc_drop;
            let (y, rotation_deg, z_order, scale, is_hovered_detached) = if card.is_hovered {
                hovered_object_id = Some(card.object_id);
                (
                    base_y - 0.14,
                    0.0,
                    u32::try_from(count + 10).unwrap_or(u32::MAX),
                    1.28,
                    true,
                )
            } else {
                (
                    arc_y,
                    t * max_angle_deg,
                    u32::try_from(idx + 1).unwrap_or(1),
                    1.0,
                    false,
                )
            };

            HandCardSlot {
                object_id: card.object_id,
                card_def_id: card.card_def_id.clone(),
                title: card.title.clone(),
                mana_cost_label: card.mana_cost_label.clone(),
                x,
                y,
                rotation_deg,
                z_order,
                scale,
                is_hovered_detached,
                glow: card.glow,
            }
        })
        .collect();

    HandFanLayout {
        slots,
        hovered_object_id,
    }
}

/// Non-hand origin zone for cards exposed in the [`PeripheralCastDock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastZoneSource {
    /// Flashback, Escape, or similar graveyard cast permission.
    Graveyard,
    /// Impulse draw or suspended exile cast permission.
    Exile,
    /// Adventure half waiting in exile.
    Adventure,
    /// Foretold card held face-down in exile.
    Foretell,
    /// Commander sitting in the command zone.
    CommandZone,
}

/// Castable card rendered in the peripheral side dock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeripheralCastItem {
    /// Object ID of the castable card.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Display title.
    pub title: String,
    /// Non-hand origin zone.
    pub source: CastZoneSource,
    /// Active castability glow.
    pub glow: CastabilityGlow,
    /// Accumulated commander tax (mana amount, typically `0`, `2`, `4`, ...).
    pub commander_tax: u32,
}

/// Peripheral dock surfacing castables from Graveyard, Exile, Adventure, Foretell, and Command Zone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeripheralCastDock {
    /// Castable items ordered deterministically by zone then object ID.
    pub items: Vec<PeripheralCastItem>,
    /// Normalized dock bounds anchored beside the local hand.
    pub bounds: NormalizedRect,
}

impl Default for PeripheralCastDock {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            bounds: NormalizedRect::new(0.84, 0.72, 0.14, 0.24),
        }
    }
}

/// Full-control hold mode bound to `Ctrl` and `Ctrl+Shift`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FullControlMode {
    /// Normal smart-pass priority handling.
    #[default]
    Off,
    /// Hold every priority window until the end of the current turn (`Ctrl`).
    SingleTurnCtrl,
    /// Hold every priority window persistently until toggled off (`Ctrl+Shift`).
    PermanentCtrlShift,
}

impl FullControlMode {
    /// Maps this UI hotkey mode directly onto `ef_arena_ux::ControlMode`.
    #[must_use]
    pub const fn to_control_mode(self) -> ControlMode {
        match self {
            Self::Off => ControlMode::SmartPass,
            Self::SingleTurnCtrl | Self::PermanentCtrlShift => ControlMode::FullControl,
        }
    }

    /// Interprets `Ctrl` / `Shift` modifier state into a [`FullControlMode`].
    #[must_use]
    pub const fn from_hotkeys(ctrl_pressed: bool, shift_pressed: bool) -> Self {
        if ctrl_pressed && shift_pressed {
            Self::PermanentCtrlShift
        } else if ctrl_pressed {
            Self::SingleTurnCtrl
        } else {
            Self::Off
        }
    }
}

/// Toggleable priority stop marker scoped to a `(PlayerId, StepOrPhase)` pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StopPip {
    /// Turn owner seat this stop applies to.
    pub player_id: PlayerId,
    /// Turn step or phase guarded by this pip.
    pub step: StepOrPhase,
    /// Whether this stop is currently enabled.
    pub enabled: bool,
}

/// Single step slot in the horizontal 12-step phase strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseStepSlot {
    /// Exact rules step/phase enum value.
    pub step: StepOrPhase,
    /// Compact label (e.g. `"UT"`, `"UP"`, `"DR"`, `"M1"`, `"BC"`, `"DA"`, `"DB"`, `"CD"`, `"EC"`, `"M2"`, `"EN"`, `"CL"`).
    pub short_label: String,
    /// `true` when this is the active step/phase glowing on the strip.
    pub is_active: bool,
    /// Whether players normally receive priority here.
    pub grants_normal_priority: bool,
    /// Toggleable stop pips bound to this step across players.
    pub stop_pips: Vec<StopPip>,
}

/// Complete horizontal 12-step phase strip, priority stops, auto-tap preview, and pre-tap queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseStripModel {
    /// All 12 canonical steps from `Untap` through `Cleanup`.
    pub steps: Vec<PhaseStepSlot>,
    /// Currently active step/phase.
    pub active_step: StepOrPhase,
    /// Currently active turn player.
    pub active_player: PlayerId,
    /// Current full control mode (`Off` / `Ctrl` / `Ctrl+Shift`).
    pub full_control: FullControlMode,
    /// Mana source object IDs highlighted by the auto-tapper preview.
    pub auto_tap_preview_ids: Vec<ObjectId>,
    /// Mana sources queued by manual pre-tap override.
    pub manual_pre_tap_queue: Vec<ObjectId>,
}

impl PhaseStripModel {
    /// Toggles the stop pip for `(player_id, step)`.
    pub fn toggle_stop(&mut self, player_id: PlayerId, step: StepOrPhase) {
        let Some(slot) = self.steps.iter_mut().find(|s| s.step == step) else {
            return;
        };
        if let Some(pip) = slot.stop_pips.iter_mut().find(|p| p.player_id == player_id) {
            pip.enabled = !pip.enabled;
        } else {
            slot.stop_pips.push(StopPip {
                player_id,
                step,
                enabled: true,
            });
        }
    }

    /// Returns `true` if a stop pip is enabled for `(player_id, step)`.
    #[must_use]
    pub fn is_stop_enabled(&self, player_id: PlayerId, step: StepOrPhase) -> bool {
        self.steps
            .iter()
            .find(|s| s.step == step)
            .and_then(|slot| slot.stop_pips.iter().find(|p| p.player_id == player_id))
            .is_some_and(|pip| pip.enabled)
    }

    /// Updates the active full control mode.
    pub fn set_full_control(&mut self, mode: FullControlMode) {
        self.full_control = mode;
    }

    /// Appends a mana source ID to the manual pre-tap override queue if not already queued.
    pub fn queue_manual_pre_tap(&mut self, object_id: ObjectId) {
        if !self.manual_pre_tap_queue.contains(&object_id) {
            self.manual_pre_tap_queue.push(object_id);
        }
    }

    /// Clears all queued manual pre-tap overrides.
    pub fn clear_manual_pre_tap(&mut self) {
        self.manual_pre_tap_queue.clear();
    }

    /// Converts stop pips and full-control state directly into an `ef_arena_ux::PriorityStopConfig`.
    #[must_use]
    pub fn to_priority_stop_config(&self, local_player: PlayerId) -> PriorityStopConfig {
        let mut own_turn_stops = BTreeSet::new();
        let mut opponent_turn_stops = BTreeSet::new();

        for slot in &self.steps {
            for pip in &slot.stop_pips {
                if !pip.enabled {
                    continue;
                }
                if pip.player_id == local_player {
                    let _ = own_turn_stops.insert(slot.step);
                } else {
                    let _ = opponent_turn_stops.insert(slot.step);
                }
            }
        }

        PriorityStopConfig {
            control_mode: self.full_control.to_control_mode(),
            own_turn_stops,
            opponent_turn_stops,
            stack_stop_policy: StackStopPolicy::PauseOnlyIfLegalResponse,
        }
    }
}

/// Builds a fresh 12-step [`PhaseStripModel`] covering `Phase::ALL_IN_ORDER`.
#[must_use]
pub fn build_phase_strip(
    active_step: StepOrPhase,
    active_player: PlayerId,
    enabled_stops: &[(PlayerId, StepOrPhase)],
    full_control: FullControlMode,
    auto_tap_preview_ids: Vec<ObjectId>,
    manual_pre_tap_queue: Vec<ObjectId>,
) -> PhaseStripModel {
    let steps = Phase::ALL_IN_ORDER
        .into_iter()
        .map(|step| {
            let stop_pips = enabled_stops
                .iter()
                .filter(|(_, s)| *s == step)
                .map(|(player_id, _)| StopPip {
                    player_id: *player_id,
                    step,
                    enabled: true,
                })
                .collect();

            PhaseStepSlot {
                step,
                short_label: step_short_label(step).to_owned(),
                is_active: step == active_step,
                grants_normal_priority: step.grants_normal_priority(),
                stop_pips,
            }
        })
        .collect();

    PhaseStripModel {
        steps,
        active_step,
        active_player,
        full_control,
        auto_tap_preview_ids,
        manual_pre_tap_queue,
    }
}

/// Short 2-letter display code for each of the 12 canonical steps/phases.
#[must_use]
pub const fn step_short_label(step: StepOrPhase) -> &'static str {
    match step {
        Phase::Beginning(BeginningStep::Untap) => "UT",
        Phase::Beginning(BeginningStep::Upkeep) => "UP",
        Phase::Beginning(BeginningStep::Draw) => "DR",
        Phase::PrecombatMain => "M1",
        Phase::Combat(CombatStep::BeginningOfCombat) => "BC",
        Phase::Combat(CombatStep::DeclareAttackers) => "DA",
        Phase::Combat(CombatStep::DeclareBlockers) => "DB",
        Phase::Combat(CombatStep::CombatDamage) => "CD",
        Phase::Combat(CombatStep::EndOfCombat) => "EC",
        Phase::PostcombatMain => "M2",
        Phase::Ending(EndingStep::End) => "EN",
        Phase::Ending(EndingStep::Cleanup) => "CL",
    }
}
