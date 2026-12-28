//! Interactive targeting arrows, Bezier/segment geometry descriptors, and multi-target
//! selector overlay supporting min/max constraints and clean cancel/confirm flows.

use std::collections::{BTreeMap, HashSet};

use ef_arena_gui_state::CardZone;
use serde::{Deserialize, Serialize};

use crate::error::ArenaClientUxError;

/// Deterministic fixed-point 2D viewport coordinate in milli-units (`0..=1000` spans screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UiPoint {
    /// Horizontal position in normalized milli-units.
    pub x_milli: i32,
    /// Vertical position in normalized milli-units.
    pub y_milli: i32,
}

impl UiPoint {
    /// Constructs a new normalized milli-unit coordinate.
    #[must_use]
    pub const fn new(x_milli: i32, y_milli: i32) -> Self {
        Self { x_milli, y_milli }
    }

    /// Converts milli-units to normalized floating-point `(x, y)` coordinates for rendering.
    #[must_use]
    pub fn to_unit_f32(self) -> (f32, f32) {
        (self.x_milli as f32 / 1000.0, self.y_milli as f32 / 1000.0)
    }
}

/// Visual role driving arrow stroke tint, width, and dash style in the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ArrowColorRole {
    /// Confirmed spell/ability target arrow.
    #[default]
    SpellTarget,
    /// Transient arrow previewing the currently hovered legal target.
    HoverPreview,
    /// Persistent link drawn from a LIFO stack item to its chosen target.
    StackLink,
    /// Attacker-to-defender combat declaration arrow.
    AttackTarget,
    /// Blocker-to-attacker combat declaration arrow.
    BlockLink,
}

/// Curve shape for a rendered targeting arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ArrowCurveKind {
    /// Quadratic Bezier curve using `control_point`.
    #[default]
    QuadraticBezier,
    /// Straight segment from `start` to `end`.
    Segment,
}

/// Geometry and styling descriptor for a single targeting or stack-link arrow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetingArrowDescriptor {
    /// Source anchor identity.
    pub source: TargetAnchor,
    /// Destination anchor identity.
    pub target: TargetAnchor,
    /// Start viewport coordinate.
    pub start: UiPoint,
    /// Control point for quadratic Bezier curvature.
    pub control_point: UiPoint,
    /// End viewport coordinate.
    pub end: UiPoint,
    /// Curve representation.
    pub curve: ArrowCurveKind,
    /// Visual styling role.
    pub color_role: ArrowColorRole,
    /// Optional short label rendered near the arc midpoint.
    pub label: String,
    /// True when the arrow represents a locked/confirmed selection rather than a hover preview.
    pub confirmed: bool,
}

impl TargetingArrowDescriptor {
    /// Builds a deterministic quadratic Bezier arrow between two anchors with an upward arc lift.
    #[must_use]
    pub fn bezier(
        source: TargetAnchor,
        target: TargetAnchor,
        start: UiPoint,
        end: UiPoint,
        color_role: ArrowColorRole,
        label: String,
        confirmed: bool,
    ) -> Self {
        let mid_x = i32::midpoint(start.x_milli, end.x_milli);
        let mid_y = i32::midpoint(start.y_milli, end.y_milli);
        let dx = (i64::from(end.x_milli) - i64::from(start.x_milli)).abs();
        let dy = (i64::from(end.y_milli) - i64::from(start.y_milli)).abs();
        let arc_lift = ((dx + dy) / 8).clamp(35, 140) as i32;
        let control_point = UiPoint::new(mid_x, mid_y.saturating_sub(arc_lift));
        Self {
            source,
            target,
            start,
            control_point,
            end,
            curve: ArrowCurveKind::QuadraticBezier,
            color_role,
            label,
            confirmed,
        }
    }

    /// Evaluates a point along the arrow curve at parameter `t_milli` in `0..=1000`.
    #[must_use]
    pub fn sample_milli(&self, t_milli: i32) -> UiPoint {
        let t = i64::from(t_milli.clamp(0, 1_000));
        let inv = 1_000_i64 - t;
        match self.curve {
            ArrowCurveKind::Segment => {
                let x =
                    (inv * i64::from(self.start.x_milli) + t * i64::from(self.end.x_milli)) / 1_000;
                let y =
                    (inv * i64::from(self.start.y_milli) + t * i64::from(self.end.y_milli)) / 1_000;
                UiPoint::new(x as i32, y as i32)
            }
            ArrowCurveKind::QuadraticBezier => {
                let a = inv * inv;
                let b = 2 * inv * t;
                let c = t * t;
                let x = (a * i64::from(self.start.x_milli)
                    + b * i64::from(self.control_point.x_milli)
                    + c * i64::from(self.end.x_milli))
                    / 1_000_000;
                let y = (a * i64::from(self.start.y_milli)
                    + b * i64::from(self.control_point.y_milli)
                    + c * i64::from(self.end.y_milli))
                    / 1_000_000;
                UiPoint::new(x as i32, y as i32)
            }
        }
    }
}

/// Anchorable UI entity for targeting arrows and stack links.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TargetAnchor {
    /// Card or permanent identified by object ID.
    Card { object_id: u64 },
    /// Spell or ability currently on the LIFO stack.
    StackItem { stack_id: u64 },
    /// Seated player portrait / life total frame.
    PlayerSeat { seat: u8 },
    /// Specific card inside an inspected zone drawer.
    ZoneCard {
        seat: u8,
        zone: CardZone,
        object_id: u64,
    },
}

impl TargetAnchor {
    /// Canonical string key used in anchor coordinate maps.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Card { object_id } => format!("card:{object_id}"),
            Self::StackItem { stack_id } => format!("stack:{stack_id}"),
            Self::PlayerSeat { seat } => format!("seat:{seat}"),
            Self::ZoneCard {
                seat,
                zone,
                object_id,
            } => format!("zone:{seat}:{zone:?}:{object_id}"),
        }
    }

    /// Returns the object ID if this anchor points directly at a card or zone card.
    #[must_use]
    pub const fn object_id(&self) -> Option<u64> {
        match self {
            Self::Card { object_id } | Self::ZoneCard { object_id, .. } => Some(*object_id),
            Self::StackItem { .. } | Self::PlayerSeat { .. } => None,
        }
    }
}

/// Cardinality rules governing a targeting prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetingConstraints {
    /// Minimum number of targets required to confirm (`0` for "up to N").
    pub min_targets: u8,
    /// Maximum number of targets permitted.
    pub max_targets: u8,
    /// Whether the same target anchor may be chosen more than once (e.g. damage division).
    pub allow_duplicates: bool,
}

impl Default for TargetingConstraints {
    fn default() -> Self {
        Self {
            min_targets: 1,
            max_targets: 1,
            allow_duplicates: false,
        }
    }
}

impl TargetingConstraints {
    /// Exact single-target constraint (`1..=1`).
    #[must_use]
    pub const fn single() -> Self {
        Self {
            min_targets: 1,
            max_targets: 1,
            allow_duplicates: false,
        }
    }

    /// Range constraint (`min..=max`, distinct targets).
    #[must_use]
    pub const fn range(min_targets: u8, max_targets: u8) -> Self {
        Self {
            min_targets,
            max_targets: if max_targets < min_targets {
                min_targets
            } else {
                max_targets
            },
            allow_duplicates: false,
        }
    }
}

/// Result returned when confirming an active targeting selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmedTargetingSelection {
    /// Origin anchor that initiated targeting.
    pub source: TargetAnchor,
    /// Ordered list of chosen targets.
    pub selected_targets: Vec<TargetAnchor>,
}

/// Interactive targeting overlay state with legal-target highlights and Bezier arrows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TargetingOverlay {
    /// Whether target selection mode is currently active.
    pub active: bool,
    /// Source card, permanent, or stack entry anchor.
    pub source: Option<TargetAnchor>,
    /// Display name of the targeting source.
    pub source_name: String,
    /// Prompt text shown in the targeting banner.
    pub prompt: String,
    /// All legal target anchors highlighted on the tabletop or in open zone drawers.
    pub legal_targets: Vec<TargetAnchor>,
    /// Targets currently locked in by the player.
    pub selected_targets: Vec<TargetAnchor>,
    /// Legal target currently hovered for live arrow preview.
    pub hovered_target: Option<TargetAnchor>,
    /// Min/max target cardinality rules.
    pub constraints: TargetingConstraints,
    /// Registered screen-space anchor coordinates keyed by [`TargetAnchor::key`].
    pub anchor_coords: BTreeMap<String, UiPoint>,
    /// Materialized arrow descriptors ready for Bevy 2D/UI overlay rendering.
    pub arrows: Vec<TargetingArrowDescriptor>,
}

impl TargetingOverlay {
    /// Creates an inactive targeting overlay.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or updates the viewport coordinate of an anchor for arrow geometry.
    pub fn register_anchor(&mut self, anchor: &TargetAnchor, point: UiPoint) {
        self.anchor_coords.insert(anchor.key(), point);
        if self.active {
            self.rebuild_arrows();
        }
    }

    /// Begins a new targeting session after verifying sufficient legal targets exist.
    pub fn begin(
        &mut self,
        source: TargetAnchor,
        source_name: String,
        prompt: String,
        legal_targets: Vec<TargetAnchor>,
        constraints: TargetingConstraints,
    ) -> Result<(), ArenaClientUxError> {
        if !constraints.allow_duplicates {
            let distinct_count = legal_targets.iter().collect::<HashSet<_>>().len();
            if distinct_count < constraints.min_targets as usize {
                return Err(ArenaClientUxError::InvalidInteraction {
                    reason: format!(
                        "'{source_name}' requires at least {} legal targets, but only {} available.",
                        constraints.min_targets, distinct_count
                    ),
                });
            }
        }
        if constraints.allow_duplicates && constraints.min_targets > 0 && legal_targets.is_empty() {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: format!("'{source_name}' has no legal targets available."),
            });
        }
        self.active = true;
        self.source = Some(source);
        self.source_name = source_name;
        self.prompt = prompt;
        self.legal_targets = legal_targets;
        self.selected_targets.clear();
        self.hovered_target = None;
        self.constraints = constraints;
        self.rebuild_arrows();
        Ok(())
    }

    /// Returns true if `anchor` is currently highlighted as a legal target.
    #[must_use]
    pub fn is_legal_target(&self, anchor: &TargetAnchor) -> bool {
        self.active && self.legal_targets.contains(anchor)
    }

    /// Returns true if `anchor` is already among the selected targets.
    #[must_use]
    pub fn is_selected(&self, anchor: &TargetAnchor) -> bool {
        self.selected_targets.contains(anchor)
    }

    /// Updates the hovered target for live Bezier preview arrows.
    pub fn hover_target(&mut self, anchor: Option<TargetAnchor>) {
        self.hovered_target = anchor.filter(|a| self.is_legal_target(a));
        if self.active {
            self.rebuild_arrows();
        }
    }

    /// Toggles or adds a legal target while enforcing min/max and duplicate rules.
    ///
    /// Returns `Ok(true)` if the target was selected, `Ok(false)` if deselected.
    pub fn toggle_target(&mut self, anchor: TargetAnchor) -> Result<bool, ArenaClientUxError> {
        if !self.active {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: "No targeting prompt is active.".to_string(),
            });
        }
        if !self.legal_targets.contains(&anchor) {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: "Selected entity is not a legal target.".to_string(),
            });
        }
        if !self.constraints.allow_duplicates
            && let Some(pos) = self.selected_targets.iter().position(|t| *t == anchor)
        {
            self.selected_targets.remove(pos);
            self.rebuild_arrows();
            return Ok(false);
        }
        if self.selected_targets.len() >= self.constraints.max_targets as usize {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: format!(
                    "Maximum of {} target(s) already selected.",
                    self.constraints.max_targets
                ),
            });
        }
        self.selected_targets.push(anchor);
        self.rebuild_arrows();
        Ok(true)
    }

    /// Returns true when the selected target count satisfies `[min_targets, max_targets]`.
    #[must_use]
    pub fn can_confirm(&self) -> bool {
        self.active
            && self.source.is_some()
            && self.selected_targets.len() >= self.constraints.min_targets as usize
            && self.selected_targets.len() <= self.constraints.max_targets as usize
    }

    /// Finalizes the active targeting selection and resets the overlay.
    pub fn confirm(&mut self) -> Result<ConfirmedTargetingSelection, ArenaClientUxError> {
        if !self.can_confirm() {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: format!(
                    "Need between {} and {} target(s); {} selected.",
                    self.constraints.min_targets,
                    self.constraints.max_targets,
                    self.selected_targets.len()
                ),
            });
        }
        let source = self
            .source
            .clone()
            .ok_or_else(|| ArenaClientUxError::InvalidInteraction {
                reason: "Missing targeting source anchor.".to_string(),
            })?;
        let selected_targets = std::mem::take(&mut self.selected_targets);
        self.reset_state();
        Ok(ConfirmedTargetingSelection {
            source,
            selected_targets,
        })
    }

    /// Cancels targeting mode cleanly, removing all highlights and arrows.
    pub fn cancel(&mut self) {
        self.selected_targets.clear();
        self.reset_state();
    }

    /// Recomputes deterministic arrow descriptors for confirmed selections and hover previews.
    pub fn rebuild_arrows(&mut self) {
        self.arrows.clear();
        let Some(source) = self.source.clone() else {
            return;
        };
        let start = self
            .anchor_coords
            .get(&source.key())
            .copied()
            .unwrap_or_else(|| UiPoint::new(500, 820));

        for (idx, target) in self.selected_targets.iter().enumerate() {
            let end = self.lookup_target_point(target, idx);
            let label = if self.constraints.max_targets > 1 {
                format!("#{}", idx + 1)
            } else {
                self.source_name.clone()
            };
            self.arrows.push(TargetingArrowDescriptor::bezier(
                source.clone(),
                target.clone(),
                start,
                end,
                ArrowColorRole::SpellTarget,
                label,
                true,
            ));
        }

        if let Some(hovered) = self.hovered_target.clone()
            && (self.constraints.allow_duplicates || !self.selected_targets.contains(&hovered))
        {
            let end = self.lookup_target_point(&hovered, self.selected_targets.len());
            self.arrows.push(TargetingArrowDescriptor::bezier(
                source,
                hovered,
                start,
                end,
                ArrowColorRole::HoverPreview,
                "Preview".to_string(),
                false,
            ));
        }
    }

    fn lookup_target_point(&self, target: &TargetAnchor, fallback_index: usize) -> UiPoint {
        if let Some(pt) = self.anchor_coords.get(&target.key()) {
            return *pt;
        }
        let spread = ((fallback_index % 5) as i32 - 2) * 110;
        UiPoint::new((500 + spread).clamp(80, 920), 220)
    }

    fn reset_state(&mut self) {
        self.active = false;
        self.source = None;
        self.source_name.clear();
        self.prompt.clear();
        self.legal_targets.clear();
        self.hovered_target = None;
        self.arrows.clear();
    }
}
