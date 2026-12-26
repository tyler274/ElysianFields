//! LIFO stack visualizer with controller seat color coding, target-arrow links, and
//! MTG Arena-style priority controls (`Respond`, `Resolve Top`, F2, F6, Hold Full Control).

use ef_arena_gui_state::StackItemView;
use serde::{Deserialize, Serialize};

use crate::targeting::TargetAnchor;

/// Returns a deterministic high-contrast hex accent color for a Commander pod seat.
#[must_use]
pub const fn seat_color_hex(seat: u8) -> &'static str {
    match seat {
        0 => "#38BDF8", // Sky Azure
        1 => "#F97316", // Solar Amber
        2 => "#A78BFA", // Void Violet
        3 => "#34D399", // Jade Emerald
        _ => "#94A3B8", // Neutral Slate
    }
}

/// Returns a readable color label for accessibility tooltips and logs.
#[must_use]
pub const fn seat_color_name(seat: u8) -> &'static str {
    match seat {
        0 => "Azure",
        1 => "Amber",
        2 => "Violet",
        3 => "Emerald",
        _ => "Neutral",
    }
}

/// Visual link from a stack item to one of its targets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackTargetLink {
    /// Owning stack item ID.
    pub source_stack_id: u64,
    /// Destination anchor (when known by object/seat ID).
    pub target_anchor: Option<TargetAnchor>,
    /// Human-readable target label displayed on hover.
    pub target_label: String,
    /// Stroke color matching the controlling seat.
    pub arrow_color_hex: String,
}

/// Ready-to-render LIFO stack card entry (`rank == 1` resolves next).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackCardView {
    /// 1-based LIFO resolution rank (`1` = top of stack).
    pub rank: usize,
    /// True when this entry sits on top of the stack and resolves next.
    pub resolves_next: bool,
    /// Unique stack entry ID.
    pub stack_id: u64,
    /// Source permanent/card object ID.
    pub source_object_id: u64,
    /// Entry title.
    pub label: String,
    /// Controlling seat index.
    pub controller_seat: u8,
    /// Seat hex accent tint.
    pub controller_color_hex: String,
    /// Seat accessible color name.
    pub controller_color_name: String,
    /// Human-readable kind (`"Spell"`, `"Triggered"`, `"Activated"`).
    pub kind_label: String,
    /// Mana cost string (empty for abilities).
    pub mana_cost: String,
    /// Short oracle preview text.
    pub oracle_preview: String,
    /// True for triggered/activated abilities rather than spells.
    pub is_ability: bool,
    /// Outgoing target links drawn when hovering or pinning this stack card.
    pub target_links: Vec<StackTargetLink>,
}

/// Priority auto-pass shortcut mode matching Arena/MTGO muscle memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PriorityYieldMode {
    /// Normal manual priority handling.
    #[default]
    None,
    /// Auto-pass until the current stack clears (`F2`).
    AutoPassStackF2,
    /// Auto-pass all priority windows until the End Step (`F6`).
    AutoPassUntilEndStepF6,
}

impl PriorityYieldMode {
    /// Short hotkey pill label displayed on the priority control strip.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::None => "Manual",
            Self::AutoPassStackF2 => "Auto-Pass Stack (F2)",
            Self::AutoPassUntilEndStepF6 => "Auto-Pass End (F6)",
        }
    }
}

/// Hold Full Control mode (`Ctrl`) preventing automatic passes on own actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FullControlHold {
    /// Normal automatic priority passing after casting own spells.
    #[default]
    Off,
    /// Hold full control for the current step/action (`Ctrl`).
    HoldStep,
    /// Locked full control until explicitly toggled off (`Shift+Ctrl`).
    Locked,
}

impl FullControlHold {
    /// Returns true whenever full control is active.
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Label rendered on the full-control indicator pill.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Off => "Full Control: Off",
            Self::HoldStep => "Full Control: Step (Ctrl)",
            Self::Locked => "Full Control: Locked",
        }
    }
}

/// Priority control button identifiers shown beside the stack visualizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityControlKind {
    /// Hold priority to cast an instant or activate an ability in response.
    Respond,
    /// Resolve the top entry of the stack (or pass priority if stack empty).
    ResolveTop,
    /// Toggle `F2` Auto-Pass Stack.
    AutoPassStackF2,
    /// Toggle `F6` Auto-Pass Until End Step.
    AutoPassUntilEndStepF6,
    /// Toggle `Ctrl` Hold Full Control.
    HoldFullControl,
}

/// Renderable state for one priority control button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityControlView {
    /// Button action kind.
    pub kind: PriorityControlKind,
    /// User-facing button text.
    pub label: String,
    /// Keyboard shortcut hint.
    pub hotkey: String,
    /// Whether the control is clickable right now.
    pub enabled: bool,
    /// Whether the toggle is visually engaged/active.
    pub active: bool,
}

/// State for the LIFO stack visualizer and priority control strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackInspectorState {
    /// Ordered LIFO stack cards (`index 0` = top of stack / resolves next).
    pub entries: Vec<StackCardView>,
    /// Local player seat index.
    pub local_seat: u8,
    /// Seat currently holding priority (`None` while waiting for server snapshot).
    pub priority_seat: Option<u8>,
    /// Active auto-pass yield mode (`F2` / `F6`).
    pub yield_mode: PriorityYieldMode,
    /// Active full-control hold mode (`Ctrl`).
    pub full_control: FullControlHold,
    /// Whether the floating stack drawer is expanded.
    pub expanded: bool,
    /// Stack item currently highlighted/focused for target arrow inspection.
    pub focused_stack_id: Option<u64>,
}

impl Default for StackInspectorState {
    fn default() -> Self {
        Self::new(0)
    }
}

impl StackInspectorState {
    /// Creates an empty stack inspector for `local_seat`.
    #[must_use]
    pub const fn new(local_seat: u8) -> Self {
        Self {
            entries: Vec::new(),
            local_seat,
            priority_seat: None,
            yield_mode: PriorityYieldMode::None,
            full_control: FullControlHold::Off,
            expanded: true,
            focused_stack_id: None,
        }
    }

    /// Rebuilds the LIFO stack card views from an `ef-arena-gui-state` stack slice.
    pub fn sync_from_gui_stack(&mut self, stack: &[StackItemView], priority_seat: u8) {
        self.priority_seat = Some(priority_seat);
        self.entries = stack
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let color_hex = seat_color_hex(item.controller_seat).to_string();
                let target_links = item
                    .target_labels
                    .iter()
                    .map(|label| StackTargetLink {
                        source_stack_id: item.stack_id,
                        target_anchor: None,
                        target_label: label.clone(),
                        arrow_color_hex: color_hex.clone(),
                    })
                    .collect();
                StackCardView {
                    rank: idx + 1,
                    resolves_next: idx == 0,
                    stack_id: item.stack_id,
                    source_object_id: item.source_object_id,
                    label: item.label.clone(),
                    controller_seat: item.controller_seat,
                    controller_color_hex: color_hex,
                    controller_color_name: seat_color_name(item.controller_seat).to_string(),
                    kind_label: item.kind_label.clone(),
                    mana_cost: item.mana_cost.clone(),
                    oracle_preview: item.oracle_preview.clone(),
                    is_ability: item.is_ability,
                    target_links,
                }
            })
            .collect();

        // Automatically clear F2 Auto-Pass Stack once the stack empties.
        if self.entries.is_empty() && matches!(self.yield_mode, PriorityYieldMode::AutoPassStackF2)
        {
            self.yield_mode = PriorityYieldMode::None;
        }
        if let Some(focused) = self.focused_stack_id
            && !self.entries.iter().any(|e| e.stack_id == focused)
        {
            self.focused_stack_id = None;
        }
    }

    /// Attaches a concrete target anchor to an existing stack entry link so arrow overlays can
    /// draw directly from the stack card to the target object/seat.
    pub fn bind_target_anchor(&mut self, stack_id: u64, target_label: &str, anchor: TargetAnchor) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.stack_id == stack_id)
            && let Some(link) = entry
                .target_links
                .iter_mut()
                .find(|l| l.target_label == target_label)
        {
            link.target_anchor = Some(anchor);
        }
    }

    /// Returns true if the local seat currently holds priority.
    #[must_use]
    pub fn local_has_priority(&self) -> bool {
        self.priority_seat == Some(self.local_seat)
    }

    /// Returns the top-of-stack card that will resolve next.
    #[must_use]
    pub fn top_item(&self) -> Option<&StackCardView> {
        self.entries.first()
    }

    /// Returns outgoing target links for the focused stack card (or top item if none focused).
    #[must_use]
    pub fn active_target_links(&self) -> &[StackTargetLink] {
        let entry = self
            .focused_stack_id
            .and_then(|id| self.entries.iter().find(|e| e.stack_id == id))
            .or_else(|| self.entries.first());
        entry.map_or(&[], |e| e.target_links.as_slice())
    }

    /// Toggles `F2` Auto-Pass Stack (disables full control automatically when engaged).
    pub fn toggle_auto_pass_stack_f2(&mut self) -> PriorityYieldMode {
        if matches!(self.yield_mode, PriorityYieldMode::AutoPassStackF2) {
            self.yield_mode = PriorityYieldMode::None;
        } else {
            self.yield_mode = PriorityYieldMode::AutoPassStackF2;
            self.full_control = FullControlHold::Off;
        }
        self.yield_mode
    }

    /// Toggles `F6` Auto-Pass Until End Step (disables full control automatically when engaged).
    pub fn toggle_auto_pass_end_step_f6(&mut self) -> PriorityYieldMode {
        if matches!(self.yield_mode, PriorityYieldMode::AutoPassUntilEndStepF6) {
            self.yield_mode = PriorityYieldMode::None;
        } else {
            self.yield_mode = PriorityYieldMode::AutoPassUntilEndStepF6;
            self.full_control = FullControlHold::Off;
        }
        self.yield_mode
    }

    /// Cycles or toggles `Ctrl` Hold Full Control (cancels F2/F6 auto-pass when engaged).
    pub fn toggle_full_control(&mut self) -> FullControlHold {
        self.full_control = match self.full_control {
            FullControlHold::Off => {
                self.yield_mode = PriorityYieldMode::None;
                FullControlHold::HoldStep
            }
            FullControlHold::HoldStep => FullControlHold::Locked,
            FullControlHold::Locked => FullControlHold::Off,
        };
        self.full_control
    }

    /// Clears `F6` at the start of a new turn and clears single-step full control.
    pub fn on_new_turn(&mut self) {
        self.yield_mode = PriorityYieldMode::None;
        if matches!(self.full_control, FullControlHold::HoldStep) {
            self.full_control = FullControlHold::Off;
        }
    }

    /// Evaluates whether the client should automatically emit a pass-priority command right now.
    ///
    /// Full control always overrides F2/F6 auto-pass.
    #[must_use]
    pub fn should_auto_pass(&self, is_end_step: bool) -> bool {
        if !self.local_has_priority() || self.full_control.is_active() {
            return false;
        }
        match self.yield_mode {
            PriorityYieldMode::None => false,
            PriorityYieldMode::AutoPassStackF2 => !self.entries.is_empty(),
            PriorityYieldMode::AutoPassUntilEndStepF6 => !is_end_step,
        }
    }

    /// Returns the ordered strip of priority control buttons for UI rendering.
    #[must_use]
    pub fn control_buttons(&self) -> Vec<PriorityControlView> {
        let has_priority = self.local_has_priority();
        let has_stack = !self.entries.is_empty();
        vec![
            PriorityControlView {
                kind: PriorityControlKind::Respond,
                label: "Respond".to_string(),
                hotkey: "R".to_string(),
                enabled: has_priority && has_stack,
                active: self.full_control.is_active(),
            },
            PriorityControlView {
                kind: PriorityControlKind::ResolveTop,
                label: if has_stack {
                    "Resolve Top".to_string()
                } else {
                    "Pass Priority".to_string()
                },
                hotkey: "Space".to_string(),
                enabled: has_priority,
                active: false,
            },
            PriorityControlView {
                kind: PriorityControlKind::AutoPassStackF2,
                label: "Pass Stack".to_string(),
                hotkey: "F2".to_string(),
                enabled: true,
                active: matches!(self.yield_mode, PriorityYieldMode::AutoPassStackF2),
            },
            PriorityControlView {
                kind: PriorityControlKind::AutoPassUntilEndStepF6,
                label: "Pass End".to_string(),
                hotkey: "F6".to_string(),
                enabled: true,
                active: matches!(self.yield_mode, PriorityYieldMode::AutoPassUntilEndStepF6),
            },
            PriorityControlView {
                kind: PriorityControlKind::HoldFullControl,
                label: "Full Control".to_string(),
                hotkey: "Ctrl".to_string(),
                enabled: true,
                active: self.full_control.is_active(),
            },
        ]
    }
}
