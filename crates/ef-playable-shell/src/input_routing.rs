#![forbid(unsafe_code)]
//! Unified cross-platform input routing across Keyboard, Gamepad, Touch, and
//! Assist/WCAG remapping into canonical [`ShellCommand`] actions.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ShellError;

/// The 6 top-level interactive game modes exposed by the playable shell launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchModeId {
    /// Complete Book 1–5B (`v1.0`–`v4.8`) HSR story campaign.
    StoryCampaign,
    /// Live headless Bevy playable arena slice.
    ArenaMatch,
    /// 4–6 player Commander pod setup.
    CommanderPod,
    /// Branching Divergent Universe roguelike endgame engine.
    RoguelikeEndgame,
    /// 4-player Co-Op + Trashy Raccoon betrayal PvPvE raid.
    PvpveBetrayal,
    /// 51-act stage-play replay archive honoring Spoiler Firewall & Commercial voice gate.
    TheaterArchive,
}

impl LaunchModeId {
    /// All 6 launcher modes in deterministic menu order.
    pub const ALL: [Self; 6] = [
        Self::StoryCampaign,
        Self::ArenaMatch,
        Self::CommanderPod,
        Self::RoguelikeEndgame,
        Self::PvpveBetrayal,
        Self::TheaterArchive,
    ];

    /// Stable human-readable label for UI display and telemetry.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::StoryCampaign => "Story Campaign",
            Self::ArenaMatch => "Arena Match",
            Self::CommanderPod => "Commander Pod",
            Self::RoguelikeEndgame => "Roguelike Endgame",
            Self::PvpveBetrayal => "PvPvE Betrayal",
            Self::TheaterArchive => "Theater Archive",
        }
    }

    /// Zero-based menu index (`0..6`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::StoryCampaign => 0,
            Self::ArenaMatch => 1,
            Self::CommanderPod => 2,
            Self::RoguelikeEndgame => 3,
            Self::PvpveBetrayal => 4,
            Self::TheaterArchive => 5,
        }
    }

    /// Lookup a mode from its zero-based menu index (`0..6`).
    #[must_use]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::StoryCampaign),
            1 => Some(Self::ArenaMatch),
            2 => Some(Self::CommanderPod),
            3 => Some(Self::RoguelikeEndgame),
            4 => Some(Self::PvpveBetrayal),
            5 => Some(Self::TheaterArchive),
            _ => None,
        }
    }
}

/// Cardinal focus navigation direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavDirection {
    /// Move focus up.
    Up,
    /// Move focus down.
    Down,
    /// Move focus left.
    Left,
    /// Move focus right.
    Right,
}

/// Canonical shell actions unified across every input device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellCommand {
    /// Confirm the currently focused control or menu item.
    Confirm,
    /// Navigate back or close an overlay.
    Back,
    /// Immediately skip active cutscene/animation (`latency_ms` MUST be `0`).
    SkipInstant {
        /// Guaranteed blocking latency in milliseconds (`0` required).
        latency_ms: u64,
    },
    /// Toggle between 3D cinematic and flat tactical clarity views.
    ToggleClarity,
    /// Cycle through the 5 WCAG color-vision profiles.
    CycleColorVision,
    /// Open or toggle the pause menu.
    OpenPause,
    /// Jump directly into one of the 6 shell modes.
    LaunchMode(LaunchModeId),
    /// Move menu/grid focus along a cardinal direction.
    Navigate(NavDirection),
}

impl ShellCommand {
    /// Canonical zero-latency instant skip command (`0 ms`).
    #[must_use]
    pub const fn skip_instant() -> Self {
        Self::SkipInstant { latency_ms: 0 }
    }

    /// Returns `true` iff this command is a zero-latency instant skip.
    #[must_use]
    pub const fn is_zero_ms_skip(&self) -> bool {
        matches!(self, Self::SkipInstant { latency_ms: 0 })
    }
}

/// Input device families normalized by [`InputRouter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputDeviceKind {
    /// Physical or virtual keyboard.
    Keyboard,
    /// Standard dual-stick controller/gamepad.
    Gamepad,
    /// Capacitive touch screen gestures.
    Touch,
    /// Assistive switch / WCAG accessibility controller.
    AssistWcag,
}

/// Logical keyboard key tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawKey {
    /// Enter / Return.
    Enter,
    /// Space bar.
    Space,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// `V` key (clarity view toggle alias).
    KeyV,
    /// `C` key (color-vision profile cycle).
    KeyC,
    /// `P` key (pause toggle).
    KeyP,
    /// `S` key (instant `0 ms` skip).
    KeyS,
    /// Up arrow.
    ArrowUp,
    /// Down arrow.
    ArrowDown,
    /// Left arrow.
    ArrowLeft,
    /// Right arrow.
    ArrowRight,
    /// Top-row `1` (Story Campaign).
    Digit1,
    /// Top-row `2` (Arena Match).
    Digit2,
    /// Top-row `3` (Commander Pod).
    Digit3,
    /// Top-row `4` (Roguelike Endgame).
    Digit4,
    /// Top-row `5` (PvPvE Betrayal).
    Digit5,
    /// Top-row `6` (Theater Archive).
    Digit6,
    /// `F1` help/pause shortcut.
    F1,
}

/// Logical gamepad button tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawGamepadButton {
    /// Bottom face button (Confirm).
    South,
    /// Right face button (Back).
    East,
    /// Top face button (ToggleClarity).
    North,
    /// Left face button (SkipInstant `0 ms`).
    West,
    /// Start / Menu button (OpenPause).
    Start,
    /// Select / View button (CycleColorVision).
    Select,
    /// D-pad Up.
    DpadUp,
    /// D-pad Down.
    DpadDown,
    /// D-pad Left.
    DpadLeft,
    /// D-pad Right.
    DpadRight,
    /// Left shoulder bumper (previous mode shortcut -> StoryCampaign).
    LeftBumper,
    /// Right shoulder bumper (ArenaMatch shortcut).
    RightBumper,
}

/// Logical touch gesture tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchGesture {
    /// Single tap to confirm focused control.
    TapConfirm,
    /// Back swipe from screen edge.
    EdgeSwipeBack,
    /// Double tap anywhere during cutscene to skip instantaneously (`0 ms`).
    DoubleTapSkip,
    /// Two-finger tap to toggle clarity view.
    TwoFingerTapClarity,
    /// Pinch gesture to cycle WCAG color-vision profile.
    PinchColorVision,
    /// Long press on HUD header to open pause.
    LongPressPause,
    /// Directional swipe to navigate focus.
    Swipe(NavDirection),
    /// Direct tap on a launcher mode card.
    SelectModeCard(LaunchModeId),
}

/// Logical assistive/WCAG single-switch or remapped accessibility actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistAction {
    /// Single-switch activate / confirm.
    SwitchConfirm,
    /// Dedicated assistive back trigger.
    SwitchBack,
    /// Dedicated instant `0 ms` skip trigger.
    InstantSkipNow,
    /// Dedicated WCAG color-vision profile cycle trigger.
    HighContrastCycle,
    /// Dedicated flat tactical clarity toggle.
    FlatTacticalToggle,
    /// Dedicated pause menu trigger.
    PauseMenu,
    /// Step focus sequentially by direction.
    StepFocus(NavDirection),
    /// Jump directly to a named mode.
    JumpToMode(LaunchModeId),
}

/// Unified raw input event submitted to [`InputRouter::route_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawInputEvent {
    /// Keyboard event.
    Keyboard(RawKey),
    /// Gamepad event.
    Gamepad(RawGamepadButton),
    /// Touch gesture event.
    Touch(TouchGesture),
    /// Assistive/WCAG event.
    Assist(AssistAction),
}

impl RawInputEvent {
    /// Device family that produced this event.
    #[must_use]
    pub const fn device_kind(self) -> InputDeviceKind {
        match self {
            Self::Keyboard(_) => InputDeviceKind::Keyboard,
            Self::Gamepad(_) => InputDeviceKind::Gamepad,
            Self::Touch(_) => InputDeviceKind::Touch,
            Self::Assist(_) => InputDeviceKind::AssistWcag,
        }
    }
}

/// Deterministic remapping table translating raw device inputs to [`ShellCommand`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemapBindings {
    /// Keyboard bindings.
    pub keyboard: BTreeMap<RawKey, ShellCommand>,
    /// Gamepad bindings.
    pub gamepad: BTreeMap<RawGamepadButton, ShellCommand>,
    /// Assistive/WCAG bindings.
    pub assist: BTreeMap<AssistAction, ShellCommand>,
}

impl Default for RemapBindings {
    fn default() -> Self {
        let mut keyboard = BTreeMap::new();
        keyboard.insert(RawKey::Enter, ShellCommand::Confirm);
        keyboard.insert(RawKey::Space, ShellCommand::Confirm);
        keyboard.insert(RawKey::Escape, ShellCommand::Back);
        keyboard.insert(RawKey::Tab, ShellCommand::ToggleClarity);
        keyboard.insert(RawKey::KeyV, ShellCommand::ToggleClarity);
        keyboard.insert(RawKey::KeyC, ShellCommand::CycleColorVision);
        keyboard.insert(RawKey::KeyP, ShellCommand::OpenPause);
        keyboard.insert(RawKey::F1, ShellCommand::OpenPause);
        keyboard.insert(RawKey::KeyS, ShellCommand::skip_instant());
        keyboard.insert(RawKey::ArrowUp, ShellCommand::Navigate(NavDirection::Up));
        keyboard.insert(
            RawKey::ArrowDown,
            ShellCommand::Navigate(NavDirection::Down),
        );
        keyboard.insert(
            RawKey::ArrowLeft,
            ShellCommand::Navigate(NavDirection::Left),
        );
        keyboard.insert(
            RawKey::ArrowRight,
            ShellCommand::Navigate(NavDirection::Right),
        );
        keyboard.insert(
            RawKey::Digit1,
            ShellCommand::LaunchMode(LaunchModeId::StoryCampaign),
        );
        keyboard.insert(
            RawKey::Digit2,
            ShellCommand::LaunchMode(LaunchModeId::ArenaMatch),
        );
        keyboard.insert(
            RawKey::Digit3,
            ShellCommand::LaunchMode(LaunchModeId::CommanderPod),
        );
        keyboard.insert(
            RawKey::Digit4,
            ShellCommand::LaunchMode(LaunchModeId::RoguelikeEndgame),
        );
        keyboard.insert(
            RawKey::Digit5,
            ShellCommand::LaunchMode(LaunchModeId::PvpveBetrayal),
        );
        keyboard.insert(
            RawKey::Digit6,
            ShellCommand::LaunchMode(LaunchModeId::TheaterArchive),
        );

        let mut gamepad = BTreeMap::new();
        gamepad.insert(RawGamepadButton::South, ShellCommand::Confirm);
        gamepad.insert(RawGamepadButton::East, ShellCommand::Back);
        gamepad.insert(RawGamepadButton::North, ShellCommand::ToggleClarity);
        gamepad.insert(RawGamepadButton::West, ShellCommand::skip_instant());
        gamepad.insert(RawGamepadButton::Start, ShellCommand::OpenPause);
        gamepad.insert(RawGamepadButton::Select, ShellCommand::CycleColorVision);
        gamepad.insert(
            RawGamepadButton::DpadUp,
            ShellCommand::Navigate(NavDirection::Up),
        );
        gamepad.insert(
            RawGamepadButton::DpadDown,
            ShellCommand::Navigate(NavDirection::Down),
        );
        gamepad.insert(
            RawGamepadButton::DpadLeft,
            ShellCommand::Navigate(NavDirection::Left),
        );
        gamepad.insert(
            RawGamepadButton::DpadRight,
            ShellCommand::Navigate(NavDirection::Right),
        );
        gamepad.insert(
            RawGamepadButton::LeftBumper,
            ShellCommand::LaunchMode(LaunchModeId::StoryCampaign),
        );
        gamepad.insert(
            RawGamepadButton::RightBumper,
            ShellCommand::LaunchMode(LaunchModeId::ArenaMatch),
        );

        let mut assist = BTreeMap::new();
        assist.insert(AssistAction::SwitchConfirm, ShellCommand::Confirm);
        assist.insert(AssistAction::SwitchBack, ShellCommand::Back);
        assist.insert(AssistAction::InstantSkipNow, ShellCommand::skip_instant());
        assist.insert(
            AssistAction::HighContrastCycle,
            ShellCommand::CycleColorVision,
        );
        assist.insert(
            AssistAction::FlatTacticalToggle,
            ShellCommand::ToggleClarity,
        );
        assist.insert(AssistAction::PauseMenu, ShellCommand::OpenPause);
        for dir in [
            NavDirection::Up,
            NavDirection::Down,
            NavDirection::Left,
            NavDirection::Right,
        ] {
            assist.insert(AssistAction::StepFocus(dir), ShellCommand::Navigate(dir));
        }
        for mode in LaunchModeId::ALL {
            assist.insert(
                AssistAction::JumpToMode(mode),
                ShellCommand::LaunchMode(mode),
            );
        }

        Self {
            keyboard,
            gamepad,
            assist,
        }
    }
}

impl RemapBindings {
    /// Reject non-zero blocking skip latencies on remapping attempts.
    fn validate_command(cmd: ShellCommand) -> Result<(), ShellError> {
        if let ShellCommand::SkipInstant { latency_ms } = cmd
            && latency_ms != 0
        {
            return Err(ShellError::SkipLatencyViolation { latency_ms });
        }
        Ok(())
    }

    /// Remap a keyboard key to `cmd`, failing closed if `cmd` violates `0 ms` skip latency.
    pub fn remap_key(&mut self, key: RawKey, cmd: ShellCommand) -> Result<(), ShellError> {
        Self::validate_command(cmd)?;
        self.keyboard.insert(key, cmd);
        Ok(())
    }

    /// Remap a gamepad button to `cmd`, failing closed if `cmd` violates `0 ms` skip latency.
    pub fn remap_gamepad(
        &mut self,
        button: RawGamepadButton,
        cmd: ShellCommand,
    ) -> Result<(), ShellError> {
        Self::validate_command(cmd)?;
        self.gamepad.insert(button, cmd);
        Ok(())
    }

    /// Remap an assistive/WCAG action to `cmd`, failing closed if `cmd` violates `0 ms` skip latency.
    pub fn remap_assist(
        &mut self,
        action: AssistAction,
        cmd: ShellCommand,
    ) -> Result<(), ShellError> {
        Self::validate_command(cmd)?;
        self.assist.insert(action, cmd);
        Ok(())
    }

    /// Resolve a raw input event into its canonical [`ShellCommand`], if bound.
    #[must_use]
    pub fn resolve(&self, event: RawInputEvent) -> Option<ShellCommand> {
        match event {
            RawInputEvent::Keyboard(key) => self.keyboard.get(&key).copied(),
            RawInputEvent::Gamepad(btn) => self.gamepad.get(&btn).copied(),
            RawInputEvent::Touch(gesture) => Some(match gesture {
                TouchGesture::TapConfirm => ShellCommand::Confirm,
                TouchGesture::EdgeSwipeBack => ShellCommand::Back,
                TouchGesture::DoubleTapSkip => ShellCommand::skip_instant(),
                TouchGesture::TwoFingerTapClarity => ShellCommand::ToggleClarity,
                TouchGesture::PinchColorVision => ShellCommand::CycleColorVision,
                TouchGesture::LongPressPause => ShellCommand::OpenPause,
                TouchGesture::Swipe(dir) => ShellCommand::Navigate(dir),
                TouchGesture::SelectModeCard(mode) => ShellCommand::LaunchMode(mode),
            }),
            RawInputEvent::Assist(action) => self.assist.get(&action).copied(),
        }
    }
}

/// Audit proving every shell interaction has a reachable keyboard-only path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardParityAudit {
    /// Total distinct canonical commands reachable via keyboard bindings.
    pub keyboard_bound_commands: usize,
    /// Required canonical commands missing a keyboard path.
    pub missing_commands: Vec<String>,
    /// `true` iff `missing_commands` is empty.
    pub all_interactions_keyboard_reachable: bool,
}

/// Audit proving all 4 device families guarantee instant `0 ms` cutscene/animation skip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstantSkipAudit {
    /// Devices verified capable of emitting `SkipInstant { latency_ms: 0 }`.
    pub verified_devices: Vec<InputDeviceKind>,
    /// Any binding found violating `latency_ms == 0`.
    pub max_skip_latency_ms: u64,
    /// `true` iff all 4 device families support `0 ms` skip and zero violations exist.
    pub zero_ms_skip_guaranteed: bool,
}

/// Stateful unified input router enforcing `0 ms` instant skip and keyboard-only parity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputRouter {
    /// Active remapping table.
    pub bindings: RemapBindings,
    /// Whether a skippable cutscene or animation is currently playing.
    pub cutscene_active: bool,
    /// Total raw events processed.
    pub routed_count: u64,
    /// Total instant skip triggers handled.
    pub instant_skip_count: u64,
    /// Most recent observed skip latency in milliseconds.
    pub last_skip_latency_ms: Option<u64>,
}

impl Default for InputRouter {
    fn default() -> Self {
        Self::new(RemapBindings::default())
    }
}

impl InputRouter {
    /// Create a router configured with `bindings`.
    #[must_use]
    pub const fn new(bindings: RemapBindings) -> Self {
        Self {
            bindings,
            cutscene_active: false,
            routed_count: 0,
            instant_skip_count: 0,
            last_skip_latency_ms: None,
        }
    }

    /// Translate `event` into a canonical [`ShellCommand`] and enforce instant `0 ms` skip invariants.
    pub fn route_event(
        &mut self,
        event: RawInputEvent,
    ) -> Result<Option<ShellCommand>, ShellError> {
        let cmd = self.bindings.resolve(event);
        self.routed_count = self.routed_count.saturating_add(1);
        if let Some(ShellCommand::SkipInstant { latency_ms }) = cmd {
            if latency_ms != 0 {
                return Err(ShellError::SkipLatencyViolation { latency_ms });
            }
            self.instant_skip_count = self.instant_skip_count.saturating_add(1);
            self.last_skip_latency_ms = Some(0);
            self.cutscene_active = false;
        }
        Ok(cmd)
    }

    /// Verify that every canonical shell command (including all 4 directions and all 6 modes)
    /// has a keyboard-only path.
    #[must_use]
    pub fn audit_keyboard_only_parity(&self) -> KeyboardParityAudit {
        let bound: BTreeSet<ShellCommand> = self.bindings.keyboard.values().copied().collect();
        let mut required = vec![
            ShellCommand::Confirm,
            ShellCommand::Back,
            ShellCommand::skip_instant(),
            ShellCommand::ToggleClarity,
            ShellCommand::CycleColorVision,
            ShellCommand::OpenPause,
            ShellCommand::Navigate(NavDirection::Up),
            ShellCommand::Navigate(NavDirection::Down),
            ShellCommand::Navigate(NavDirection::Left),
            ShellCommand::Navigate(NavDirection::Right),
        ];
        for mode in LaunchModeId::ALL {
            required.push(ShellCommand::LaunchMode(mode));
        }

        let missing_commands: Vec<String> = required
            .into_iter()
            .filter(|cmd| !bound.contains(cmd))
            .map(|cmd| format!("{cmd:?}"))
            .collect();

        KeyboardParityAudit {
            keyboard_bound_commands: bound.len(),
            all_interactions_keyboard_reachable: missing_commands.is_empty(),
            missing_commands,
        }
    }

    /// Verify that Keyboard, Gamepad, Touch, and Assist/WCAG all emit `0 ms` instant skip
    /// and that no binding anywhere carries a non-zero skip latency.
    #[must_use]
    pub fn audit_instant_skip_guarantee(&self) -> InstantSkipAudit {
        let mut max_skip_latency_ms = 0_u64;
        for cmd in self
            .bindings
            .keyboard
            .values()
            .chain(self.bindings.gamepad.values())
            .chain(self.bindings.assist.values())
        {
            if let ShellCommand::SkipInstant { latency_ms } = *cmd {
                max_skip_latency_ms = max_skip_latency_ms.max(latency_ms);
            }
        }

        let mut verified_devices = Vec::new();
        if self
            .bindings
            .keyboard
            .values()
            .any(ShellCommand::is_zero_ms_skip)
        {
            verified_devices.push(InputDeviceKind::Keyboard);
        }
        if self
            .bindings
            .gamepad
            .values()
            .any(ShellCommand::is_zero_ms_skip)
        {
            verified_devices.push(InputDeviceKind::Gamepad);
        }
        if self
            .bindings
            .resolve(RawInputEvent::Touch(TouchGesture::DoubleTapSkip))
            .is_some_and(|c| c.is_zero_ms_skip())
        {
            verified_devices.push(InputDeviceKind::Touch);
        }
        if self
            .bindings
            .assist
            .values()
            .any(ShellCommand::is_zero_ms_skip)
        {
            verified_devices.push(InputDeviceKind::AssistWcag);
        }

        InstantSkipAudit {
            zero_ms_skip_guaranteed: verified_devices.len() == 4 && max_skip_latency_ms == 0,
            verified_devices,
            max_skip_latency_ms,
        }
    }
}
