#![forbid(unsafe_code)]
//! Bridge data-transfer objects, Bevy resources, input events, and typed action
//! intents decoupling the live window/HUD layer from concrete duel sessions.

use std::collections::VecDeque;

use bevy::prelude::{Message, Resource};
use ef_playable_shell::{
    AssistAction, ColorVisionPreference, LaunchModeId, NavDirection, RawGamepadButton, RawKey,
    TouchGesture,
};
use serde::{Deserialize, Serialize};

/// Default maximum retained intents inside [`BridgeIntentQueue`].
pub const DEFAULT_MAX_RETAINED_INTENTS: usize = 256;

/// Interactive play modes exposed across the live window bridge.
///
/// Covers all six canonical play modes independently of upstream duel crates so
/// `G36.4` can bind `InteractiveSession` cleanly via an adapter.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum BridgeMode {
    /// Guided onboarding tutorial duel.
    #[default]
    Tutorial,
    /// Narrative HSR story campaign encounter.
    Story,
    /// 4-6 player Commander tabletop pod.
    Commander,
    /// Branching Divergent Universe roguelike run.
    Roguelike,
    /// 4-player Co-Op + betrayal PvPvE raid.
    PvPvE,
    /// 51-act Stage3D theater replay archive.
    Stage3d,
}

impl BridgeMode {
    /// All six interactive modes in deterministic display order.
    pub const ALL: [Self; 6] = [
        Self::Tutorial,
        Self::Story,
        Self::Commander,
        Self::Roguelike,
        Self::PvPvE,
        Self::Stage3d,
    ];

    /// Stable human-readable label for HUD banners and AccessKit announcements.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tutorial => "Tutorial Duel",
            Self::Story => "Story Campaign",
            Self::Commander => "Commander Pod",
            Self::Roguelike => "Roguelike Endgame",
            Self::PvPvE => "PvPvE Betrayal",
            Self::Stage3d => "Stage3D Theater",
        }
    }

    /// CLI/URL slug matching `--play-mode <slug>`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Tutorial => "tutorial",
            Self::Story => "story",
            Self::Commander => "commander",
            Self::Roguelike => "roguelike",
            Self::PvPvE => "pvpve",
            Self::Stage3d => "stage3d",
        }
    }

    /// Corresponding launcher mode in `ef-playable-shell`.
    #[must_use]
    pub const fn to_launch_mode(self) -> LaunchModeId {
        match self {
            Self::Tutorial => LaunchModeId::ArenaMatch,
            Self::Story => LaunchModeId::StoryCampaign,
            Self::Commander => LaunchModeId::CommanderPod,
            Self::Roguelike => LaunchModeId::RoguelikeEndgame,
            Self::PvPvE => LaunchModeId::PvpveBetrayal,
            Self::Stage3d => LaunchModeId::TheaterArchive,
        }
    }

    /// Maps an `ef-playable-shell` [`LaunchModeId`] into the closest [`BridgeMode`].
    #[must_use]
    pub const fn from_launch_mode(mode: LaunchModeId) -> Self {
        match mode {
            LaunchModeId::StoryCampaign => Self::Story,
            LaunchModeId::ArenaMatch => Self::Tutorial,
            LaunchModeId::CommanderPod => Self::Commander,
            LaunchModeId::RoguelikeEndgame => Self::Roguelike,
            LaunchModeId::PvpveBetrayal => Self::PvPvE,
            LaunchModeId::TheaterArchive => Self::Stage3d,
        }
    }

    /// Returns `true` for modes that use the adaptive multi-seat tabletop layout.
    #[must_use]
    pub const fn is_multiplayer(self) -> bool {
        matches!(self, Self::Commander | Self::PvPvE)
    }
}

/// Compact legal-action entry surfaced in the HUD and AccessKit tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeLegalAction {
    /// Stable action identifier forwarded back to the duel engine.
    pub action_id: String,
    /// Concise player-facing action label.
    pub label: String,
    /// Semantic category tag (e.g. `"land"`, `"spell"`, `"combat"`, `"priority"`, `"skip"`).
    pub category: String,
    /// Optional keyboard shortcut hint (e.g. `"Enter"`, `"S"`).
    pub shortcut_hint: Option<String>,
    /// Whether the action can currently be executed.
    pub enabled: bool,
    /// Optional extended description read by screen readers.
    pub detail: Option<String>,
}

impl BridgeLegalAction {
    /// Constructs an enabled legal action entry.
    #[must_use]
    pub fn enabled(
        action_id: impl Into<String>,
        label: impl Into<String>,
        category: impl Into<String>,
    ) -> Self {
        Self {
            action_id: action_id.into(),
            label: label.into(),
            category: category.into(),
            shortcut_hint: None,
            enabled: true,
            detail: None,
        }
    }

    /// Attaches a keyboard shortcut hint for visual/AccessKit discovery.
    #[must_use]
    pub fn with_shortcut(mut self, hint: impl Into<String>) -> Self {
        self.shortcut_hint = Some(hint.into());
        self
    }

    /// Attaches extended description text for screen readers.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Marks the action disabled while preserving it in the focus/HUD list.
    #[must_use]
    pub const fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

/// Display flags grouped inside [`BridgeFrameState`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent HUD presentation flags mirrored in AccessKit"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeHudFlags {
    /// Whether flat tactical clarity view is active (vs. 3D cinematic).
    pub flat_tactical_clarity: bool,
    /// Whether a skippable cutscene or animation is currently active.
    pub cutscene_active: bool,
    /// Whether the pause overlay is currently open.
    pub paused: bool,
    /// Whether adaptive tutorial guidance banners are enabled.
    pub tutorial_guidance_enabled: bool,
}

impl Default for BridgeHudFlags {
    fn default() -> Self {
        Self {
            flat_tactical_clarity: false,
            cutscene_active: false,
            paused: false,
            tutorial_guidance_enabled: true,
        }
    }
}

/// Synchronized frame snapshot pushed into the Bevy ECS window bridge each tick.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeFrameState {
    /// Currently active play mode.
    pub mode: BridgeMode,
    /// Current turn counter (`>= 1`).
    pub turn: u32,
    /// Human-readable phase/step label (e.g. `"Main Phase 1"`, `"Declare Attackers"`).
    pub phase_label: String,
    /// Display label of the active/priority player.
    pub active_player_label: String,
    /// Life totals as `(player_label, life_total)` pairs in seat order.
    pub life_totals: Vec<(String, i32)>,
    /// Number of spells/abilities currently on the stack.
    pub stack_depth: usize,
    /// Ordered legal actions available for selection and AccessKit exposure.
    pub legal_actions: Vec<BridgeLegalAction>,
    /// Index of the currently focused action inside `legal_actions`.
    pub focused_action_index: usize,
    /// Active WCAG color-vision profile from `ef-playable-shell`.
    pub color_vision: ColorVisionPreference,
    /// Presentation/interaction state flags.
    pub flags: BridgeHudFlags,
    /// Latest player-facing status or announcement message.
    pub status_message: String,
    /// Monotonic bridge frame counter.
    pub frame_index: u64,
    /// Most recent observed instant-skip blocking latency in milliseconds (`0` required).
    pub last_skip_latency_ms: Option<u64>,
    /// Tracks whether the AccessKit snapshot must be rebuilt on the next tick.
    pub a11y_dirty: bool,
}

impl Default for BridgeFrameState {
    fn default() -> Self {
        Self {
            mode: BridgeMode::Tutorial,
            turn: 1,
            phase_label: "Precombat Main Phase".to_owned(),
            active_player_label: "Stelle".to_owned(),
            life_totals: vec![
                ("Stelle".to_owned(), 20),
                ("Sparring Automaton".to_owned(), 20),
            ],
            stack_depth: 0,
            legal_actions: vec![
                BridgeLegalAction::enabled("play-land-plains", "Play Plains", "land")
                    .with_shortcut("1")
                    .with_detail("Put Plains onto the battlefield as your land drop for turn."),
                BridgeLegalAction::enabled(
                    "cast-trailblaze-strike",
                    "Cast Trailblaze Strike",
                    "spell",
                )
                .with_shortcut("2")
                .with_detail("Deal 2 damage to target creature or player."),
                BridgeLegalAction::enabled("pass-priority", "Pass Priority", "priority")
                    .with_shortcut("Enter")
                    .with_detail("Yield priority and advance to the next step."),
            ],
            focused_action_index: 0,
            color_vision: ColorVisionPreference::Standard,
            flags: BridgeHudFlags::default(),
            status_message: "Ready for player action.".to_owned(),
            frame_index: 0,
            last_skip_latency_ms: None,
            a11y_dirty: true,
        }
    }
}

impl BridgeFrameState {
    /// Clamps `focused_action_index` to a valid range inside `legal_actions`.
    pub fn clamp_focus(&mut self) {
        if self.legal_actions.is_empty() {
            self.focused_action_index = 0;
        } else if self.focused_action_index >= self.legal_actions.len() {
            self.focused_action_index = self.legal_actions.len() - 1;
        }
    }

    /// Returns the currently focused legal action, if any exist.
    #[must_use]
    pub fn focused_action(&self) -> Option<&BridgeLegalAction> {
        self.legal_actions.get(self.focused_action_index)
    }

    /// Replaces the frame's legal action list, clamping focus and marking AccessKit dirty.
    pub fn set_legal_actions(&mut self, actions: Vec<BridgeLegalAction>) {
        self.legal_actions = actions;
        self.clamp_focus();
        self.a11y_dirty = true;
    }

    /// Marks the frame dirty so AccessKit rebuilds on the next ECS tick.
    pub fn mark_dirty(&mut self) {
        self.a11y_dirty = true;
    }
}

/// Mouse or pointer button identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerButtonKind {
    /// Primary left click / tap button.
    Primary,
    /// Secondary right click / inspect button.
    Secondary,
    /// Middle button / camera pan button.
    Middle,
}

/// Normalized pointer input event (logical viewport coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgePointerEvent {
    /// Pointer cursor moved to `(x, y)`.
    Move {
        /// Horizontal viewport coordinate.
        x: f32,
        /// Vertical viewport coordinate.
        y: f32,
    },
    /// Pointer button clicked at `(x, y)`.
    Click {
        /// Horizontal viewport coordinate.
        x: f32,
        /// Vertical viewport coordinate.
        y: f32,
        /// Clicked button.
        button: PointerButtonKind,
    },
    /// Scroll wheel delta (`> 0` zooms in / scrolls up).
    Wheel {
        /// Vertical scroll delta.
        delta_y: f32,
    },
}

/// Unified input event accepted by the live window bridge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeInputEvent {
    /// Keyboard key press routed via `ef-playable-shell`.
    Keyboard(RawKey),
    /// Gamepad button press routed via `ef-playable-shell`.
    Gamepad(RawGamepadButton),
    /// Pointer hover, click, or wheel gesture.
    Pointer(BridgePointerEvent),
    /// Touch gesture routed via `ef-playable-shell`.
    Touch(TouchGesture),
    /// Assistive/WCAG single-switch action routed via `ef-playable-shell`.
    Assist(AssistAction),
    /// Direct focus move to a specific legal-action index (e.g. from AccessKit `Action::Focus`).
    FocusAction {
        /// Target index inside `BridgeFrameState::legal_actions`.
        action_index: usize,
    },
    /// Direct `0 ms` instant tactical skip request.
    InstantSkip,
}

/// Screen-space axis-aligned hitbox mapping pointer clicks to legal actions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointerActionHitbox {
    /// Target index inside `BridgeFrameState::legal_actions`.
    pub action_index: usize,
    /// Minimum X coordinate (inclusive).
    pub min_x: f32,
    /// Minimum Y coordinate (inclusive).
    pub min_y: f32,
    /// Maximum X coordinate (inclusive).
    pub max_x: f32,
    /// Maximum Y coordinate (inclusive).
    pub max_y: f32,
}

impl PointerActionHitbox {
    /// Returns `true` iff `(x, y)` lies within this valid, finite axis-aligned rectangle.
    #[must_use]
    pub fn contains(self, x: f32, y: f32) -> bool {
        x.is_finite()
            && y.is_finite()
            && self.min_x.is_finite()
            && self.min_y.is_finite()
            && self.max_x.is_finite()
            && self.max_y.is_finite()
            && self.min_x <= self.max_x
            && self.min_y <= self.max_y
            && x >= self.min_x
            && x <= self.max_x
            && y >= self.min_y
            && y <= self.max_y
    }
}

/// Typed high-level intent emitted by the window bridge for downstream adapters.
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeActionIntent {
    /// Player confirmed a specific legal action.
    SelectAction {
        /// Stable action identifier from `BridgeLegalAction::action_id`.
        action_id: String,
        /// Index of the selected action in `BridgeFrameState::legal_actions`.
        action_index: usize,
    },
    /// Focus stepped along a cardinal direction.
    MoveFocus {
        /// Navigation direction requested.
        direction: NavDirection,
        /// Resulting focused action index.
        new_focus_index: usize,
    },
    /// Focus jumped directly to an action index (AccessKit or pointer focus).
    SetFocus {
        /// Resulting focused action index.
        action_index: usize,
    },
    /// Player pressed back/cancel.
    BackOrCancel,
    /// Cutscene or animation skipped immediately (`latency_ms` MUST be `0`).
    InstantSkip {
        /// Verified blocking latency in milliseconds (`0`).
        latency_ms: u64,
    },
    /// Toggled between 3D cinematic and flat tactical clarity view.
    ToggleClarity {
        /// New flat tactical clarity flag value.
        flat_tactical_clarity: bool,
    },
    /// Cycled the active WCAG color-vision profile.
    CycleColorVision {
        /// Newly selected WCAG color-vision profile.
        profile: ColorVisionPreference,
    },
    /// Toggled the pause overlay.
    TogglePause {
        /// New pause state.
        paused: bool,
    },
    /// Requested switching to another interactive mode.
    RequestModeSwitch {
        /// Target mode.
        mode: BridgeMode,
    },
    /// Pointer hovered over viewport coordinates.
    PointerHover {
        /// Horizontal viewport coordinate.
        x: f32,
        /// Vertical viewport coordinate.
        y: f32,
    },
    /// Pointer clicked at viewport coordinates with optional action hit.
    PointerClick {
        /// Horizontal viewport coordinate.
        x: f32,
        /// Vertical viewport coordinate.
        y: f32,
        /// Clicked button.
        button: PointerButtonKind,
        /// Matched legal-action hitbox index, if any.
        hit_action_index: Option<usize>,
    },
    /// Camera zoom or scroll wheel movement.
    CameraScroll {
        /// Vertical scroll delta.
        delta_y: f32,
    },
}

/// Bounded FIFO mailbox collecting pending [`BridgeInputEvent`]s for the next ECS tick.
#[derive(Resource, Debug, Clone)]
pub struct BridgeInputQueue {
    events: VecDeque<BridgeInputEvent>,
    capacity: usize,
    dropped_count: u64,
}

impl Default for BridgeInputQueue {
    fn default() -> Self {
        Self::with_capacity(crate::event_queue_and_resize_bounds::MAX_EVENT_QUEUE_CAPACITY)
    }
}

impl BridgeInputQueue {
    /// Creates a bounded input queue with capacity clamped to canonical bridge bounds.
    #[must_use]
    pub const fn with_capacity(capacity: usize) -> Self {
        Self {
            events: VecDeque::new(),
            capacity: crate::event_queue_and_resize_bounds::clamp_event_queue_capacity_pure(
                capacity,
            ),
            dropped_count: 0,
        }
    }

    /// Enqueues a raw input event for processing on the next `Update` tick.
    ///
    /// When full, non-skip events are dropped and counted via [`Self::dropped_count`].
    /// [`BridgeInputEvent::InstantSkip`] evicts the oldest queued event so the `0 ms`
    /// skip guarantee cannot be starved by input bursts.
    pub fn push(&mut self, event: BridgeInputEvent) {
        if self.events.len() >= self.capacity {
            if matches!(event, BridgeInputEvent::InstantSkip) {
                let _ = self.events.pop_front();
                self.dropped_count = self.dropped_count.saturating_add(1);
            } else {
                self.dropped_count = self.dropped_count.saturating_add(1);
                return;
            }
        }
        self.events.push_back(event);
    }

    /// Removes and returns the oldest queued input event.
    pub fn pop_front(&mut self) -> Option<BridgeInputEvent> {
        self.events.pop_front()
    }

    /// Configured maximum queue capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Cumulative number of events dropped due to capacity exhaustion.
    #[must_use]
    pub const fn dropped_count(&self) -> u64 {
        self.dropped_count
    }

    /// Number of queued input events waiting to be drained.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Returns `true` when no input events are pending.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// Bounded history queue mirroring emitted [`BridgeActionIntent`] messages for tests/adapters.
#[derive(Resource, Debug, Clone)]
pub struct BridgeIntentQueue {
    intents: VecDeque<BridgeActionIntent>,
    max_retained: usize,
    total_emitted: u64,
}

impl Default for BridgeIntentQueue {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_RETAINED_INTENTS)
    }
}

impl BridgeIntentQueue {
    /// Creates a bounded queue retaining up to `max_retained` most recent intents,
    /// clamped into canonical bridge capacity bounds.
    #[must_use]
    pub fn new(max_retained: usize) -> Self {
        Self {
            intents: VecDeque::new(),
            max_retained: crate::event_queue_and_resize_bounds::clamp_event_queue_capacity_pure(
                max_retained,
            ),
            total_emitted: 0,
        }
    }

    /// Configured maximum retained intent count.
    #[must_use]
    pub const fn max_retained(&self) -> usize {
        self.max_retained
    }

    /// Records a newly emitted intent, evicting the oldest if at capacity.
    pub fn push(&mut self, intent: BridgeActionIntent) {
        if self.intents.len() >= self.max_retained {
            let _ = self.intents.pop_front();
        }
        self.intents.push_back(intent);
        self.total_emitted = self.total_emitted.saturating_add(1);
    }

    /// Drains all retained intents in emission order.
    pub fn drain_all(&mut self) -> Vec<BridgeActionIntent> {
        self.intents.drain(..).collect()
    }

    /// Returns a snapshot iterator over currently retained intents.
    pub fn iter(&self) -> impl Iterator<Item = &BridgeActionIntent> {
        self.intents.iter()
    }

    /// Number of retained intents currently stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.intents.len()
    }

    /// Returns `true` when no intents are currently retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.intents.is_empty()
    }

    /// Cumulative count of all intents emitted since creation.
    #[must_use]
    pub const fn total_emitted(&self) -> u64 {
        self.total_emitted
    }
}

/// Active screen-space hitboxes matching `BridgeFrameState::legal_actions`.
#[derive(Resource, Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointerHitboxTable {
    /// Ordered list of active legal-action rectangles.
    pub hitboxes: Vec<PointerActionHitbox>,
}

impl PointerHitboxTable {
    /// Returns the first action index whose rectangle contains `(x, y)`.
    #[must_use]
    pub fn hit_test(&self, x: f32, y: f32) -> Option<usize> {
        self.hitboxes
            .iter()
            .find(|rect| rect.contains(x, y))
            .map(|rect| rect.action_index)
    }

    /// Generates stacked default hitboxes for `action_count` legal-action buttons.
    #[must_use]
    pub fn stacked_defaults(action_count: usize) -> Self {
        let mut hitboxes = Vec::with_capacity(action_count);
        for idx in 0..action_count {
            let y0 = 100.0 + (idx as f32) * 56.0;
            hitboxes.push(PointerActionHitbox {
                action_index: idx,
                min_x: 32.0,
                min_y: y0,
                max_x: 352.0,
                max_y: y0 + 44.0,
            });
        }
        Self { hitboxes }
    }
}

/// Per-frame telemetry accumulated by [`crate::LiveWindowBridgePlugin`].
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeTelemetry {
    /// Total ECS `Update` ticks executed by the bridge plugin.
    pub bridge_ticks: u64,
    /// Total raw input events processed across all device families.
    pub inputs_processed: u64,
    /// Total typed intents emitted.
    pub intents_emitted: u64,
    /// Total AccessKit HUD tree snapshots rebuilt.
    pub a11y_rebuilds: u64,
    /// Total `0 ms` instant tactical skips triggered.
    pub instant_skip_count: u64,
    /// Maximum observed instant skip blocking latency in milliseconds (`0` invariant).
    pub max_skip_latency_ms: u64,
    /// Total clarity toggle events processed.
    pub clarity_toggles: u64,
    /// Total color-vision profile cycles processed.
    pub color_vision_cycles: u64,
    /// Total pointer click events processed.
    pub pointer_clicks: u64,
    /// Total rejected non-zero skip latency attempts (expected `0`).
    pub skip_latency_violations: u64,
    /// Current `ef-bevy-table-3d` tabletop sync tick count observed.
    pub tabletop_sync_ticks: u64,
    /// Current `ef-bevy-renderer` double-buffer swap count observed.
    pub renderer_swaps: u64,
}
