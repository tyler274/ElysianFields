#![forbid(unsafe_code)]
//! Tabletop keyboard shortcuts, live rebinding with duplicate-chord conflict
//! detection, 8-wedge directional gamepad radial menu, pure-integer WCAG
//! contrast ratio calculator (AA/AAA gates), colorblind-safe mana palettes, and
//! a bounded priority-ordered screen-reader announcement queue.
//!
//! All arithmetic is pure integer math (zero floating point), deterministic,
//! `serde` JSON round-trip compatible, and `wasm32-unknown-unknown` clean.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use thiserror::Error;

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod keybind_conflict_and_focus_ring_bounds;

pub use keybind_conflict_and_focus_ring_bounds::{
    AriaLiveThrottle, ColorblindParityReport, DEFAULT_ARIA_COOLDOWN_MS, EXPECTED_MANA_SWATCH_COUNT,
    KEYBIND_A11Y_BOUNDS_KANI_HARNESS_COUNT, KeybindA11yBoundsError, MAX_ARIA_COOLDOWN_MS,
    MIN_ARIA_COOLDOWN_MS, aria_emit_allowed_pure, audit_all_colorblind_palettes,
    audit_colorblind_palette_parity, clamp_aria_cooldown_ms_pure, is_keybind_conflict_pure,
    pack_chord_pure, queue_slot_within_cap_pure, verify_binding_map_unique,
};

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    A11yLiveRegionMarker, A11yPaletteSwatchNode, A11yRadialMenuNode, EnqueueAnnouncementEvent,
    FlushAnnouncementsEvent, RadialStickInputEvent, RebindShortcutEvent, ShortcutFocusAnchor,
    ShortcutTriggeredEvent, ShortcutsA11yErrorEvent, SwitchColorblindModeEvent,
    TabletopShortcutsA11yBevyPlugin, TabletopShortcutsA11yState, cycle_focus_anchor,
};

/// Canonical 64-bit FNV-1a constants re-exported from `ef-core`.
pub use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64 as FNV1A_OFFSET_BASIS, FNV1A_PRIME_64 as FNV1A_PRIME,
};

/// Modifier bitflag: none.
pub const MOD_NONE: u8 = 0;
/// Modifier bitflag: Shift.
pub const MOD_SHIFT: u8 = 1 << 0;
/// Modifier bitflag: Control.
pub const MOD_CTRL: u8 = 1 << 1;
/// Modifier bitflag: Alt / Option.
pub const MOD_ALT: u8 = 1 << 2;
/// Modifier bitflag: Meta / Super / Command.
pub const MOD_META: u8 = 1 << 3;
/// Mask of all recognized modifier bits.
pub const MOD_ALL_MASK: u8 = MOD_SHIFT | MOD_CTRL | MOD_ALT | MOD_META;

/// Minimum WCAG 2.1 AA normal-text contrast ratio scaled by 100 (`4.50:1`).
pub const WCAG_AA_MIN_X100: u32 = 450;
/// Minimum WCAG 2.1 AAA normal-text contrast ratio scaled by 100 (`7.00:1`).
pub const WCAG_AAA_MIN_X100: u32 = 700;

/// Exact integer sRGB (0..=255) to linear luminance (0..=1_000_000) LUT.
///
/// Computed from the IEC 61966-2-1 / WCAG 2.1 transfer function:
/// - `c <= 0.04045 => c / 12.92`
/// - `else         => ((c + 0.055) / 1.055)^2.4`
const SRGB_LINEAR_LUT: [u32; 256] = [
    0, 304, 607, 911, 1214, 1518, 1821, 2125, 2428, 2732, 3035, 3347, 3677, 4025, 4391, 4777, 5182,
    5605, 6049, 6512, 6995, 7499, 8023, 8568, 9134, 9721, 10330, 10960, 11612, 12286, 12983, 13702,
    14444, 15209, 15996, 16807, 17642, 18500, 19382, 20289, 21219, 22174, 23153, 24158, 25187,
    26241, 27321, 28426, 29557, 30713, 31896, 33105, 34340, 35601, 36889, 38204, 39546, 40915,
    42311, 43735, 45186, 46665, 48172, 49707, 51269, 52861, 54480, 56128, 57805, 59511, 61246,
    63010, 64803, 66626, 68478, 70360, 72272, 74214, 76185, 78187, 80220, 82283, 84376, 86500,
    88656, 90842, 93059, 95307, 97587, 99899, 102242, 104616, 107023, 109462, 111932, 114435,
    116971, 119538, 122139, 124772, 127438, 130136, 132868, 135633, 138432, 141263, 144128, 147027,
    149960, 152926, 155926, 158961, 162029, 165132, 168269, 171441, 174647, 177888, 181164, 184475,
    187821, 191202, 194618, 198069, 201556, 205079, 208637, 212231, 215861, 219526, 223228, 226966,
    230740, 234551, 238398, 242281, 246201, 250158, 254152, 258183, 262251, 266356, 270498, 274677,
    278894, 283149, 287441, 291771, 296138, 300544, 304987, 309469, 313989, 318547, 323143, 327778,
    332452, 337164, 341914, 346704, 351533, 356400, 361307, 366253, 371238, 376262, 381326, 386429,
    391572, 396755, 401978, 407240, 412543, 417885, 423268, 428690, 434154, 439657, 445201, 450786,
    456411, 462077, 467784, 473531, 479320, 485150, 491021, 496933, 502886, 508881, 514918, 520996,
    527115, 533276, 539479, 545724, 552011, 558340, 564712, 571125, 577580, 584078, 590619, 597202,
    603827, 610496, 617207, 623960, 630757, 637597, 644480, 651406, 658375, 665387, 672443, 679542,
    686685, 693872, 701102, 708376, 715694, 723055, 730461, 737910, 745404, 752942, 760525, 768151,
    775822, 783538, 791298, 799103, 806952, 814847, 822786, 830770, 838799, 846873, 854993, 863157,
    871367, 879622, 887923, 896269, 904661, 913099, 921582, 930111, 938686, 947307, 955973, 964686,
    973445, 982251, 991102, 1000000,
];

/// Domain errors returned by shortcut, radial menu, palette, and queue APIs.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ShortcutsA11yError {
    /// `PlayHandSlot(slot)` must be in `1..=9`.
    #[error("hand slot {slot} is out of range (expected 1..=9)")]
    InvalidHandSlot { slot: u8 },
    /// Modifier mask contains unknown bits outside `MOD_ALL_MASK`.
    #[error("modifier mask 0x{modifiers:02x} contains unsupported bits")]
    InvalidModifiers { modifiers: u8 },
    /// Attempted to bind a chord already assigned to another action.
    #[error(
        "key chord {chord} is already bound to {existing_action:?}; cannot bind {requested_action:?}"
    )]
    BindingConflict {
        chord: String,
        existing_action: ShortcutAction,
        requested_action: ShortcutAction,
    },
    /// Radial menu does not contain exactly 8 unique directional wedges.
    #[error("radial menu must contain exactly 8 unique sectors, found {count}")]
    InvalidRadialMenu { count: usize },
    /// Hex color string is not formatted as `#RRGGBB`.
    #[error("invalid hex color '{hex}' (expected #RRGGBB)")]
    InvalidHexColor { hex: String },
    /// Colorblind palette is missing mana colors, duplicates hex values, or duplicates glyph tags.
    #[error("invalid colorblind palette ({mode:?}): {reason}")]
    InvalidPalette {
        mode: ColorblindMode,
        reason: String,
    },
    /// Queue capacity must be greater than zero.
    #[error("screen-reader queue capacity must be >= 1")]
    InvalidQueueCapacity,
    /// JSON serialization or deserialization error.
    #[error("json error: {0}")]
    Json(String),
}

/// Maximum accepted JSON payload size for [`TabletopShortcutsA11yBundle::from_json`] (1 MiB).
pub const MAX_A11Y_BUNDLE_JSON_BYTES: usize = 1024 * 1024;

/// Canonical 64-bit FNV-1a digest helpers re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64, fnv1a_hex_u64 as fnv1a_hex};

#[inline]
fn hash_bytes(hash: &mut u64, bytes: &[u8]) {
    *hash = ef_core::digest::fnv1a_64_update(*hash, bytes);
}

#[inline]
fn hash_u8(hash: &mut u64, value: u8) {
    hash_bytes(hash, &[value]);
}

#[inline]
fn hash_u64(hash: &mut u64, value: u64) {
    hash_bytes(hash, &value.to_le_bytes());
}

#[inline]
fn hash_str(hash: &mut u64, text: &str) {
    hash_u64(hash, text.len() as u64);
    hash_bytes(hash, text.as_bytes());
}

/// Semantic tabletop actions addressable via keyboard shortcuts or radial wedges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ShortcutAction {
    PassPriority,
    PassTurn,
    ToggleFullControl,
    ToggleAutoPass,
    Undo,
    TapAllMana,
    AttackAll,
    ConfirmTargets,
    Cancel,
    ToggleArrows,
    InspectHovered,
    OpenZones,
    ToggleEmotes,
    PlayHandSlot(u8),
}

impl ShortcutAction {
    /// Validates action invariants (`PlayHandSlot` in `1..=9`).
    pub fn validate(self) -> Result<(), ShortcutsA11yError> {
        if let Self::PlayHandSlot(slot) = self
            && !(1..=9).contains(&slot)
        {
            return Err(ShortcutsA11yError::InvalidHandSlot { slot });
        }
        Ok(())
    }

    /// Returns a stable canonical tag for hashing and diagnostics.
    #[must_use]
    pub fn tag(self) -> String {
        match self {
            Self::PassPriority => "pass_priority".to_owned(),
            Self::PassTurn => "pass_turn".to_owned(),
            Self::ToggleFullControl => "toggle_full_control".to_owned(),
            Self::ToggleAutoPass => "toggle_auto_pass".to_owned(),
            Self::Undo => "undo".to_owned(),
            Self::TapAllMana => "tap_all_mana".to_owned(),
            Self::AttackAll => "attack_all".to_owned(),
            Self::ConfirmTargets => "confirm_targets".to_owned(),
            Self::Cancel => "cancel".to_owned(),
            Self::ToggleArrows => "toggle_arrows".to_owned(),
            Self::InspectHovered => "inspect_hovered".to_owned(),
            Self::OpenZones => "open_zones".to_owned(),
            Self::ToggleEmotes => "toggle_emotes".to_owned(),
            Self::PlayHandSlot(slot) => format!("play_hand_slot_{slot}"),
        }
    }
}

/// Physical/logical key codes used in tabletop keyboard bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    Space,
    Enter,
    Escape,
    Tab,
    Backquote,
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

impl KeyCode {
    /// Returns the human-readable key label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Space => "Space",
            Self::Enter => "Enter",
            Self::Escape => "Escape",
            Self::Tab => "Tab",
            Self::Backquote => "`",
            Self::KeyA => "A",
            Self::KeyB => "B",
            Self::KeyC => "C",
            Self::KeyD => "D",
            Self::KeyE => "E",
            Self::KeyF => "F",
            Self::KeyG => "G",
            Self::KeyH => "H",
            Self::KeyI => "I",
            Self::KeyJ => "J",
            Self::KeyK => "K",
            Self::KeyL => "L",
            Self::KeyM => "M",
            Self::KeyN => "N",
            Self::KeyO => "O",
            Self::KeyP => "P",
            Self::KeyQ => "Q",
            Self::KeyR => "R",
            Self::KeyS => "S",
            Self::KeyT => "T",
            Self::KeyU => "U",
            Self::KeyV => "V",
            Self::KeyW => "W",
            Self::KeyX => "X",
            Self::KeyY => "Y",
            Self::KeyZ => "Z",
            Self::Digit0 => "0",
            Self::Digit1 => "1",
            Self::Digit2 => "2",
            Self::Digit3 => "3",
            Self::Digit4 => "4",
            Self::Digit5 => "5",
            Self::Digit6 => "6",
            Self::Digit7 => "7",
            Self::Digit8 => "8",
            Self::Digit9 => "9",
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowRight => "ArrowRight",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
        }
    }
}

/// Key combination pairing a primary `KeyCode` with a modifier bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct KeyChord {
    pub key: KeyCode,
    pub modifiers: u8,
}

impl KeyChord {
    /// Creates a chord without modifiers.
    #[must_use]
    pub const fn plain(key: KeyCode) -> Self {
        Self {
            key,
            modifiers: MOD_NONE,
        }
    }

    /// Creates a chord with explicit modifier bitflags.
    #[must_use]
    pub const fn with_modifiers(key: KeyCode, modifiers: u8) -> Self {
        Self { key, modifiers }
    }

    /// Validates that only recognized modifier bits are set.
    pub fn validate(self) -> Result<(), ShortcutsA11yError> {
        if self.modifiers & !MOD_ALL_MASK != 0 {
            return Err(ShortcutsA11yError::InvalidModifiers {
                modifiers: self.modifiers,
            });
        }
        Ok(())
    }

    /// Formats the chord as a stable human-readable string (e.g. `Ctrl+Shift+F`).
    #[must_use]
    pub fn display_string(self) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(5);
        if self.modifiers & MOD_CTRL != 0 {
            parts.push("Ctrl");
        }
        if self.modifiers & MOD_ALT != 0 {
            parts.push("Alt");
        }
        if self.modifiers & MOD_SHIFT != 0 {
            parts.push("Shift");
        }
        if self.modifiers & MOD_META != 0 {
            parts.push("Meta");
        }
        parts.push(self.key.label());
        parts.join("+")
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_string())
    }
}

/// Report describing two actions bound to the same `KeyChord`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingConflict {
    pub chord: KeyChord,
    pub first_action: ShortcutAction,
    pub second_action: ShortcutAction,
}

/// Deterministic, conflict-checked mapping from `ShortcutAction` to `KeyChord`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingMap {
    bindings: BTreeMap<ShortcutAction, KeyChord>,
}

impl Serialize for BindingMap {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries: Vec<(ShortcutAction, KeyChord)> = self
            .bindings
            .iter()
            .map(|(action, chord)| (*action, *chord))
            .collect();
        entries.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for BindingMap {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries: Vec<(ShortcutAction, KeyChord)> = Vec::deserialize(deserializer)?;
        let mut bindings = BTreeMap::new();
        for (action, chord) in entries {
            let _ = bindings.insert(action, chord);
        }
        Ok(Self { bindings })
    }
}

impl BindingMap {
    /// Returns the default Arena-style desktop shortcut layout.
    #[must_use]
    pub fn default_arena() -> Self {
        let mut bindings = BTreeMap::new();
        let _ = bindings.insert(
            ShortcutAction::PassPriority,
            KeyChord::plain(KeyCode::Space),
        );
        let _ = bindings.insert(
            ShortcutAction::PassTurn,
            KeyChord::with_modifiers(KeyCode::Enter, MOD_SHIFT),
        );
        let _ = bindings.insert(
            ShortcutAction::ToggleFullControl,
            KeyChord::with_modifiers(KeyCode::KeyF, MOD_CTRL),
        );
        let _ = bindings.insert(
            ShortcutAction::ToggleAutoPass,
            KeyChord::plain(KeyCode::KeyA),
        );
        let _ = bindings.insert(ShortcutAction::Undo, KeyChord::plain(KeyCode::KeyZ));
        let _ = bindings.insert(ShortcutAction::TapAllMana, KeyChord::plain(KeyCode::KeyM));
        let _ = bindings.insert(
            ShortcutAction::AttackAll,
            KeyChord::with_modifiers(KeyCode::KeyA, MOD_SHIFT),
        );
        let _ = bindings.insert(
            ShortcutAction::ConfirmTargets,
            KeyChord::plain(KeyCode::Enter),
        );
        let _ = bindings.insert(ShortcutAction::Cancel, KeyChord::plain(KeyCode::Escape));
        let _ = bindings.insert(ShortcutAction::ToggleArrows, KeyChord::plain(KeyCode::KeyV));
        let _ = bindings.insert(
            ShortcutAction::InspectHovered,
            KeyChord::plain(KeyCode::Tab),
        );
        let _ = bindings.insert(ShortcutAction::OpenZones, KeyChord::plain(KeyCode::KeyG));
        let _ = bindings.insert(ShortcutAction::ToggleEmotes, KeyChord::plain(KeyCode::KeyE));
        let digit_keys = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        for (idx, key) in digit_keys.into_iter().enumerate() {
            let slot = u8::try_from(idx + 1).unwrap_or(9);
            let _ = bindings.insert(ShortcutAction::PlayHandSlot(slot), KeyChord::plain(key));
        }
        Self { bindings }
    }

    /// Returns the number of bound actions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    /// Returns `true` if no actions are bound.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// Looks up the chord assigned to `action`.
    #[must_use]
    pub fn chord_for(&self, action: ShortcutAction) -> Option<KeyChord> {
        self.bindings.get(&action).copied()
    }

    /// Looks up the action assigned to `chord`.
    #[must_use]
    pub fn action_for_chord(&self, chord: KeyChord) -> Option<ShortcutAction> {
        self.bindings
            .iter()
            .find(|(_, bound)| **bound == chord)
            .map(|(action, _)| *action)
    }

    /// Live-rebinds `action` to `chord`, rejecting duplicates already bound to another action.
    ///
    /// Rebinding an action to the chord it already holds is a valid no-op returning `Ok(previous)`.
    pub fn rebind(
        &mut self,
        action: ShortcutAction,
        chord: KeyChord,
    ) -> Result<Option<KeyChord>, ShortcutsA11yError> {
        action.validate()?;
        chord.validate()?;
        if let Some((existing_action, _)) = self
            .bindings
            .iter()
            .find(|(existing, bound)| **bound == chord && **existing != action)
        {
            return Err(ShortcutsA11yError::BindingConflict {
                chord: chord.display_string(),
                existing_action: *existing_action,
                requested_action: action,
            });
        }
        Ok(self.bindings.insert(action, chord))
    }

    /// Detects any duplicate chord assignments currently present (e.g., after deserializing untrusted JSON).
    #[must_use]
    pub fn detect_conflicts(&self) -> Vec<BindingConflict> {
        let mut seen: BTreeMap<KeyChord, ShortcutAction> = BTreeMap::new();
        let mut conflicts = Vec::new();
        for (action, chord) in &self.bindings {
            if let Some(first_action) = seen.get(chord).copied() {
                conflicts.push(BindingConflict {
                    chord: *chord,
                    first_action,
                    second_action: *action,
                });
            } else {
                let _ = seen.insert(*chord, *action);
            }
        }
        conflicts
    }

    /// Resets all bindings back to the default Arena preset.
    pub fn reset_to_default(&mut self) {
        *self = Self::default_arena();
    }

    /// Returns a read-only view of all bindings in deterministic order.
    #[must_use]
    pub const fn bindings(&self) -> &BTreeMap<ShortcutAction, KeyChord> {
        &self.bindings
    }

    /// Computes a deterministic FNV-1a 64-bit digest over all bindings.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        hash_str(&mut hash, "binding_map_v1");
        hash_u64(&mut hash, self.bindings.len() as u64);
        for (action, chord) in &self.bindings {
            hash_str(&mut hash, &action.tag());
            hash_str(&mut hash, &chord.display_string());
        }
        hash
    }
}

impl Default for BindingMap {
    fn default() -> Self {
        Self::default_arena()
    }
}

/// Eight compass sectors for a gamepad radial action wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RadialSector {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

impl RadialSector {
    /// All 8 sectors in clockwise order starting at `North`.
    pub const ALL: [Self; 8] = [
        Self::North,
        Self::NorthEast,
        Self::East,
        Self::SouthEast,
        Self::South,
        Self::SouthWest,
        Self::West,
        Self::NorthWest,
    ];

    /// Sector index in `0..=7`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::North => 0,
            Self::NorthEast => 1,
            Self::East => 2,
            Self::SouthEast => 3,
            Self::South => 4,
            Self::SouthWest => 5,
            Self::West => 6,
            Self::NorthWest => 7,
        }
    }

    /// Center angle of the sector in integer degrees (`0` = North, clockwise).
    #[must_use]
    pub const fn center_degrees(self) -> u16 {
        match self {
            Self::North => 0,
            Self::NorthEast => 45,
            Self::East => 90,
            Self::SouthEast => 135,
            Self::South => 180,
            Self::SouthWest => 225,
            Self::West => 270,
            Self::NorthWest => 315,
        }
    }

    /// Returns the next clockwise sector, wrapping `NorthWest` -> `North`.
    #[must_use]
    pub const fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    /// Returns the previous counter-clockwise sector, wrapping `North` -> `NorthWest`.
    #[must_use]
    pub const fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// A single directional wedge inside a `GamepadRadialMenu`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadialWedge {
    pub sector: RadialSector,
    pub label: String,
    pub action: ShortcutAction,
    pub enabled: bool,
}

/// Eight-wedge directional radial menu for gamepad input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamepadRadialMenu {
    wedges: Vec<RadialWedge>,
}

impl GamepadRadialMenu {
    /// Default 8-wedge radial mapping for tabletop play.
    #[must_use]
    pub fn default_arena() -> Self {
        let wedges = vec![
            RadialWedge {
                sector: RadialSector::North,
                label: "Pass Priority".to_owned(),
                action: ShortcutAction::PassPriority,
                enabled: true,
            },
            RadialWedge {
                sector: RadialSector::NorthEast,
                label: "Tap All Mana".to_owned(),
                action: ShortcutAction::TapAllMana,
                enabled: true,
            },
            RadialWedge {
                sector: RadialSector::East,
                label: "Attack All".to_owned(),
                action: ShortcutAction::AttackAll,
                enabled: true,
            },
            RadialWedge {
                sector: RadialSector::SouthEast,
                label: "Confirm Targets".to_owned(),
                action: ShortcutAction::ConfirmTargets,
                enabled: true,
            },
            RadialWedge {
                sector: RadialSector::South,
                label: "Pass Turn".to_owned(),
                action: ShortcutAction::PassTurn,
                enabled: true,
            },
            RadialWedge {
                sector: RadialSector::SouthWest,
                label: "Cancel".to_owned(),
                action: ShortcutAction::Cancel,
                enabled: true,
            },
            RadialWedge {
                sector: RadialSector::West,
                label: "Undo".to_owned(),
                action: ShortcutAction::Undo,
                enabled: true,
            },
            RadialWedge {
                sector: RadialSector::NorthWest,
                label: "Inspect".to_owned(),
                action: ShortcutAction::InspectHovered,
                enabled: true,
            },
        ];
        Self { wedges }
    }

    /// Validates that all 8 unique directional sectors exist and actions are valid.
    pub fn validate(&self) -> Result<(), ShortcutsA11yError> {
        if self.wedges.len() != 8 {
            return Err(ShortcutsA11yError::InvalidRadialMenu {
                count: self.wedges.len(),
            });
        }
        let mut seen_mask: u8 = 0;
        for wedge in &self.wedges {
            wedge.action.validate()?;
            let bit = 1u8 << wedge.sector.index();
            if seen_mask & bit != 0 {
                return Err(ShortcutsA11yError::InvalidRadialMenu {
                    count: self.wedges.len(),
                });
            }
            seen_mask |= bit;
        }
        if seen_mask != 0xff {
            return Err(ShortcutsA11yError::InvalidRadialMenu {
                count: seen_mask.count_ones() as usize,
            });
        }
        Ok(())
    }

    /// Maps an integer analog stick vector (`-1000..=1000` per axis, `+y` up)
    /// to one of the 8 radial sectors using pure integer octant classification.
    ///
    /// Uses `tan(22.5 deg) = sqrt(2) - 1 ~= 414 / 1000` with zero floating point math.
    #[must_use]
    pub fn sector_from_stick(
        x_milli: i32,
        y_milli: i32,
        deadzone_milli: i32,
    ) -> Option<RadialSector> {
        let x = i128::from(x_milli);
        let y = i128::from(y_milli);
        let dz = i128::from(deadzone_milli.max(0));
        if x * x + y * y < dz * dz {
            return None;
        }

        let ax = x.unsigned_abs();
        let ay = y.unsigned_abs();
        // Compare minor/major axis against 414/1000 (~tan(22.5 deg)).
        let near_horizontal = ay * 1000 < ax * 414;
        let near_vertical = ax * 1000 < ay * 414;

        let sector = if near_vertical {
            if y >= 0 {
                RadialSector::North
            } else {
                RadialSector::South
            }
        } else if near_horizontal {
            if x >= 0 {
                RadialSector::East
            } else {
                RadialSector::West
            }
        } else if x >= 0 && y >= 0 {
            RadialSector::NorthEast
        } else if x >= 0 && y < 0 {
            RadialSector::SouthEast
        } else if x < 0 && y < 0 {
            RadialSector::SouthWest
        } else {
            RadialSector::NorthWest
        };
        Some(sector)
    }

    /// Returns the wedge assigned to `sector`.
    #[must_use]
    pub fn wedge(&self, sector: RadialSector) -> Option<&RadialWedge> {
        self.wedges.iter().find(|w| w.sector == sector)
    }

    /// Resolves an analog stick input to the enabled `ShortcutAction`, if any.
    #[must_use]
    pub fn action_for_stick(
        &self,
        x_milli: i32,
        y_milli: i32,
        deadzone_milli: i32,
    ) -> Option<ShortcutAction> {
        let sector = Self::sector_from_stick(x_milli, y_milli, deadzone_milli)?;
        self.wedge(sector).filter(|w| w.enabled).map(|w| w.action)
    }

    /// Rebinds a radial sector to a new action and label.
    pub fn rebind_sector(
        &mut self,
        sector: RadialSector,
        action: ShortcutAction,
        label: impl Into<String>,
    ) -> Result<(), ShortcutsA11yError> {
        action.validate()?;
        if let Some(wedge) = self.wedges.iter_mut().find(|w| w.sector == sector) {
            wedge.action = action;
            wedge.label = label.into();
            return Ok(());
        }
        Err(ShortcutsA11yError::InvalidRadialMenu {
            count: self.wedges.len(),
        })
    }

    /// Enables or disables a radial wedge.
    pub fn set_sector_enabled(&mut self, sector: RadialSector, enabled: bool) {
        if let Some(wedge) = self.wedges.iter_mut().find(|w| w.sector == sector) {
            wedge.enabled = enabled;
        }
    }

    /// Read-only view of all wedges.
    #[must_use]
    pub fn wedges(&self) -> &[RadialWedge] {
        &self.wedges
    }

    /// Computes a deterministic FNV-1a 64-bit digest over all 8 wedges.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        hash_str(&mut hash, "gamepad_radial_v1");
        hash_u64(&mut hash, self.wedges.len() as u64);
        for wedge in &self.wedges {
            hash_u8(&mut hash, u8::try_from(wedge.sector.index()).unwrap_or(0));
            hash_str(&mut hash, &wedge.label);
            hash_str(&mut hash, &wedge.action.tag());
            hash_u8(&mut hash, u8::from(wedge.enabled));
        }
        hash
    }
}

impl Default for GamepadRadialMenu {
    fn default() -> Self {
        Self::default_arena()
    }
}

/// 8-bit sRGB color triple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// Creates an `Rgb` color from 8-bit channels.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parses `#RRGGBB` (case-insensitive) into `Rgb`.
    pub fn from_hex(hex: &str) -> Result<Self, ShortcutsA11yError> {
        let Some(digits) = hex.strip_prefix('#') else {
            return Err(ShortcutsA11yError::InvalidHexColor {
                hex: hex.to_owned(),
            });
        };
        if digits.len() != 6 || !digits.is_ascii() {
            return Err(ShortcutsA11yError::InvalidHexColor {
                hex: hex.to_owned(),
            });
        }
        let parse_byte = |slice: &str| {
            u8::from_str_radix(slice, 16)
                .ok()
                .ok_or_else(|| ShortcutsA11yError::InvalidHexColor {
                    hex: hex.to_owned(),
                })
        };
        let r = parse_byte(&digits[0..2])?;
        let g = parse_byte(&digits[2..4])?;
        let b = parse_byte(&digits[4..6])?;
        Ok(Self { r, g, b })
    }

    /// Formats the color as uppercase `#RRGGBB`.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

/// Computes relative luminance scaled to `0..=1_000_000` using pure integer math.
#[must_use]
pub fn relative_luminance_micro(color: Rgb) -> u64 {
    let r = u64::from(SRGB_LINEAR_LUT[usize::from(color.r)]);
    let g = u64::from(SRGB_LINEAR_LUT[usize::from(color.g)]);
    let b = u64::from(SRGB_LINEAR_LUT[usize::from(color.b)]);
    (2126 * r + 7152 * g + 722 * b + 5000) / 10_000
}

/// Computes the WCAG 2.1 contrast ratio scaled by 100 (`ratio_x100`) using pure integer math.
///
/// Examples:
/// - `#000000` vs `#FFFFFF` -> `2100` (`21.00:1`)
/// - identical colors -> `100` (`1.00:1`)
#[must_use]
pub fn wcag_contrast_ratio_x100(fg: Rgb, bg: Rgb) -> u32 {
    let l1 = relative_luminance_micro(fg);
    let l2 = relative_luminance_micro(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    let num = (hi + 50_000) * 100;
    let den = lo + 50_000;
    let ratio = (num + den / 2) / den;
    u32::try_from(ratio).unwrap_or(2100)
}

/// WCAG 2.1 conformance classification for normal text contrast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WcagLevel {
    Fail,
    AA,
    AAA,
}

/// Classifies contrast ratio against WCAG `AA` (`450`) and `AAA` (`700`) gates.
#[must_use]
pub fn wcag_level(fg: Rgb, bg: Rgb) -> WcagLevel {
    let ratio = wcag_contrast_ratio_x100(fg, bg);
    if ratio >= WCAG_AAA_MIN_X100 {
        WcagLevel::AAA
    } else if ratio >= WCAG_AA_MIN_X100 {
        WcagLevel::AA
    } else {
        WcagLevel::Fail
    }
}

/// Returns `true` when contrast meets or exceeds the WCAG `AA` threshold (`450`).
#[must_use]
pub fn meets_wcag_aa(fg: Rgb, bg: Rgb) -> bool {
    wcag_contrast_ratio_x100(fg, bg) >= WCAG_AA_MIN_X100
}

/// Returns `true` when contrast meets or exceeds the WCAG `AAA` threshold (`700`).
#[must_use]
pub fn meets_wcag_aaa(fg: Rgb, bg: Rgb) -> bool {
    wcag_contrast_ratio_x100(fg, bg) >= WCAG_AAA_MIN_X100
}

/// The five canonical mana colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl ManaColor {
    /// All five mana colors in canonical WUBRG order.
    pub const ALL: [Self; 5] = [Self::White, Self::Blue, Self::Black, Self::Red, Self::Green];

    /// Short canonical tag.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::White => "W",
            Self::Blue => "U",
            Self::Black => "B",
            Self::Red => "R",
            Self::Green => "G",
        }
    }
}

/// Color-vision deficiency and contrast palette presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ColorblindMode {
    Default,
    Deuteranopia,
    Protanopia,
    Tritanopia,
    HighContrast,
}

/// One mana color swatch pairing a hex color with a unique shape glyph tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaSwatch {
    pub mana: ManaColor,
    pub hex: String,
    pub glyph_tag: String,
    pub label: String,
}

/// Five-color mana palette with unique shape glyphs and WCAG contrast reporting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorblindPalette {
    pub mode: ColorblindMode,
    pub background_hex: String,
    pub swatches: Vec<ManaSwatch>,
}

impl ColorblindPalette {
    /// Constructs one of the 5 built-in mana palette presets.
    #[must_use]
    pub fn preset(mode: ColorblindMode) -> Self {
        let (bg, hexes): (&str, [&str; 5]) = match mode {
            ColorblindMode::Default => (
                "#111318",
                ["#F7F3D7", "#67B7FF", "#C4B5FD", "#FF7B6B", "#7EE081"],
            ),
            ColorblindMode::Deuteranopia => (
                "#0F1218",
                ["#FFF2B2", "#56B4E9", "#D6C5F0", "#E69F00", "#36D6A5"],
            ),
            ColorblindMode::Protanopia => (
                "#0F1218",
                ["#F0E442", "#56B4E9", "#D9D2E9", "#FFB000", "#36D6A5"],
            ),
            ColorblindMode::Tritanopia => (
                "#0F1218",
                ["#FFF5E4", "#66C2D9", "#CFC4DA", "#FF8570", "#8DD3A0"],
            ),
            ColorblindMode::HighContrast => (
                "#000000",
                ["#FFFFFF", "#66D9FF", "#E5B8FF", "#FFAA44", "#80FF80"],
            ),
        };
        let glyphs = [
            "sun-circle",
            "drop-teardrop",
            "skull-hex",
            "flame-triangle",
            "tree-diamond",
        ];
        let labels = ["White", "Blue", "Black", "Red", "Green"];
        let swatches = ManaColor::ALL
            .into_iter()
            .enumerate()
            .map(|(i, mana)| ManaSwatch {
                mana,
                hex: hexes[i].to_owned(),
                glyph_tag: glyphs[i].to_owned(),
                label: labels[i].to_owned(),
            })
            .collect();
        Self {
            mode,
            background_hex: bg.to_owned(),
            swatches,
        }
    }

    /// Validates that all 5 mana colors are present with valid, distinct hex
    /// colors and unique shape glyph tags.
    pub fn validate(&self) -> Result<(), ShortcutsA11yError> {
        let _ = Rgb::from_hex(&self.background_hex)?;
        if self.swatches.len() != 5 {
            return Err(ShortcutsA11yError::InvalidPalette {
                mode: self.mode,
                reason: format!("expected 5 mana swatches, found {}", self.swatches.len()),
            });
        }
        let mut seen_mana = Vec::with_capacity(5);
        let mut seen_hex = Vec::with_capacity(5);
        let mut seen_glyph = Vec::with_capacity(5);
        for swatch in &self.swatches {
            let _ = Rgb::from_hex(&swatch.hex)?;
            if swatch.glyph_tag.trim().is_empty() {
                return Err(ShortcutsA11yError::InvalidPalette {
                    mode: self.mode,
                    reason: format!("empty glyph_tag for {:?}", swatch.mana),
                });
            }
            let normalized_hex = swatch.hex.to_ascii_uppercase();
            if seen_mana.contains(&swatch.mana) {
                return Err(ShortcutsA11yError::InvalidPalette {
                    mode: self.mode,
                    reason: format!("duplicate mana color {:?}", swatch.mana),
                });
            }
            if seen_hex.contains(&normalized_hex) {
                return Err(ShortcutsA11yError::InvalidPalette {
                    mode: self.mode,
                    reason: format!("duplicate hex color {normalized_hex}"),
                });
            }
            if seen_glyph.contains(&swatch.glyph_tag) {
                return Err(ShortcutsA11yError::InvalidPalette {
                    mode: self.mode,
                    reason: format!("duplicate glyph_tag '{}'", swatch.glyph_tag),
                });
            }
            seen_mana.push(swatch.mana);
            seen_hex.push(normalized_hex);
            seen_glyph.push(swatch.glyph_tag.clone());
        }
        Ok(())
    }

    /// Computes WCAG contrast ratio and level for every mana swatch against `background_hex`.
    pub fn contrast_report(&self) -> Result<Vec<(ManaColor, u32, WcagLevel)>, ShortcutsA11yError> {
        let bg = Rgb::from_hex(&self.background_hex)?;
        let mut report = Vec::with_capacity(self.swatches.len());
        for swatch in &self.swatches {
            let fg = Rgb::from_hex(&swatch.hex)?;
            let ratio = wcag_contrast_ratio_x100(fg, bg);
            let level = wcag_level(fg, bg);
            report.push((swatch.mana, ratio, level));
        }
        Ok(report)
    }

    /// Computes a deterministic FNV-1a 64-bit digest over the palette.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        hash_str(&mut hash, "colorblind_palette_v1");
        hash_str(&mut hash, &format!("{:?}", self.mode));
        hash_str(&mut hash, &self.background_hex);
        for swatch in &self.swatches {
            hash_str(&mut hash, swatch.mana.tag());
            hash_str(&mut hash, &swatch.hex.to_ascii_uppercase());
            hash_str(&mut hash, &swatch.glyph_tag);
            hash_str(&mut hash, &swatch.label);
        }
        hash
    }
}

/// Priority level matching ARIA live-region politeness semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AnnouncementPriority {
    Polite,
    Assertive,
}

/// A queued screen-reader announcement entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Announcement {
    pub id: u64,
    pub priority: AnnouncementPriority,
    pub category: String,
    pub message: String,
    pub timestamp_ms: u64,
    pub skip_delay_ms: u64,
}

/// Outcome returned when attempting to enqueue an announcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnqueueOutcome {
    Enqueued { id: u64 },
    Deduplicated,
    EvictedOldest { id: u64, evicted_id: u64 },
    DroppedLowPriority,
}

/// Bounded, deduplicating, priority-ordered ARIA live-region queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenReaderQueue {
    max_capacity: usize,
    dedup_window_ms: u64,
    next_id: u64,
    evicted_count: u64,
    deduplicated_count: u64,
    assertive: VecDeque<Announcement>,
    polite: VecDeque<Announcement>,
    recent_fingerprints: VecDeque<(String, String, u64)>,
}

impl ScreenReaderQueue {
    /// Creates a new bounded queue with the given capacity and deduplication window in ms.
    pub fn new(max_capacity: usize, dedup_window_ms: u64) -> Result<Self, ShortcutsA11yError> {
        if max_capacity == 0 {
            return Err(ShortcutsA11yError::InvalidQueueCapacity);
        }
        Ok(Self {
            max_capacity,
            dedup_window_ms,
            next_id: 1,
            evicted_count: 0,
            deduplicated_count: 0,
            assertive: VecDeque::new(),
            polite: VecDeque::new(),
            recent_fingerprints: VecDeque::new(),
        })
    }

    /// Current total number of queued announcements.
    #[must_use]
    pub fn len(&self) -> usize {
        self.assertive.len().saturating_add(self.polite.len())
    }

    /// Returns `true` if no announcements are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.assertive.is_empty() && self.polite.is_empty()
    }

    /// Maximum total announcements held simultaneously.
    #[must_use]
    pub const fn max_capacity(&self) -> usize {
        self.max_capacity
    }

    /// Total count of announcements evicted due to bounding.
    #[must_use]
    pub const fn evicted_count(&self) -> u64 {
        self.evicted_count
    }

    /// Total count of duplicate announcements suppressed within the dedup window.
    #[must_use]
    pub const fn deduplicated_count(&self) -> u64 {
        self.deduplicated_count
    }

    fn prune_recent(&mut self, now_ms: u64) {
        while let Some((_, _, ts)) = self.recent_fingerprints.front() {
            if now_ms.saturating_sub(*ts) > self.dedup_window_ms {
                let _ = self.recent_fingerprints.pop_front();
            } else {
                break;
            }
        }
        // Keep dedup history bounded to prevent unbounded memory growth.
        let max_recent = self.max_capacity.saturating_mul(4).max(16);
        while self.recent_fingerprints.len() > max_recent {
            let _ = self.recent_fingerprints.pop_front();
        }
    }

    /// Enqueues an announcement while enforcing deduplication and bounded capacity.
    ///
    /// Assertive announcements preempt polite announcements and evict the oldest
    /// polite entry first when full.
    pub fn enqueue(
        &mut self,
        priority: AnnouncementPriority,
        category: impl Into<String>,
        message: impl Into<String>,
        timestamp_ms: u64,
    ) -> EnqueueOutcome {
        if self.max_capacity == 0 {
            self.evicted_count = self.evicted_count.saturating_add(1);
            return EnqueueOutcome::DroppedLowPriority;
        }
        let category = category.into();
        let message = message.into();
        self.prune_recent(timestamp_ms);

        let is_dup = self.recent_fingerprints.iter().any(|(cat, msg, ts)| {
            cat == &category
                && msg == &message
                && timestamp_ms.saturating_sub(*ts) <= self.dedup_window_ms
        });
        if is_dup {
            self.deduplicated_count = self.deduplicated_count.saturating_add(1);
            return EnqueueOutcome::Deduplicated;
        }

        let mut evicted_id = None;
        while self.len() >= self.max_capacity {
            match priority {
                AnnouncementPriority::Assertive => {
                    if let Some(evicted) = self.polite.pop_front() {
                        evicted_id = Some(evicted.id);
                    } else if let Some(evicted) = self.assertive.pop_front() {
                        evicted_id = Some(evicted.id);
                    } else {
                        return EnqueueOutcome::DroppedLowPriority;
                    }
                    self.evicted_count = self.evicted_count.saturating_add(1);
                }
                AnnouncementPriority::Polite => {
                    if let Some(evicted) = self.polite.pop_front() {
                        evicted_id = Some(evicted.id);
                        self.evicted_count = self.evicted_count.saturating_add(1);
                    } else {
                        self.evicted_count = self.evicted_count.saturating_add(1);
                        return EnqueueOutcome::DroppedLowPriority;
                    }
                }
            }
        }

        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let skip_delay_ms = 0;
        let item = Announcement {
            id,
            priority,
            category: category.clone(),
            message: message.clone(),
            timestamp_ms,
            skip_delay_ms,
        };
        match priority {
            AnnouncementPriority::Assertive => self.assertive.push_back(item),
            AnnouncementPriority::Polite => self.polite.push_back(item),
        }
        self.recent_fingerprints
            .push_back((category, message, timestamp_ms));

        match evicted_id {
            Some(evicted) => EnqueueOutcome::EvictedOldest {
                id,
                evicted_id: evicted,
            },
            None => EnqueueOutcome::Enqueued { id },
        }
    }

    /// Pops the highest-priority pending announcement (`Assertive` before `Polite`).
    pub fn pop_next(&mut self) -> Option<Announcement> {
        self.assertive
            .pop_front()
            .or_else(|| self.polite.pop_front())
    }

    /// Immediately drains all queued announcements (`0 ms` skip/flush) in priority order.
    pub fn flush_immediate(&mut self) -> Vec<Announcement> {
        let mut out = Vec::with_capacity(self.len());
        while let Some(mut item) = self.assertive.pop_front() {
            item.skip_delay_ms = 0;
            out.push(item);
        }
        while let Some(mut item) = self.polite.pop_front() {
            item.skip_delay_ms = 0;
            out.push(item);
        }
        out
    }

    /// Computes a deterministic FNV-1a 64-bit digest over queue configuration and contents.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        hash_str(&mut hash, "screen_reader_queue_v1");
        hash_u64(&mut hash, self.max_capacity as u64);
        hash_u64(&mut hash, self.dedup_window_ms);
        hash_u64(&mut hash, self.next_id);
        hash_u64(&mut hash, self.evicted_count);
        hash_u64(&mut hash, self.deduplicated_count);
        for item in self.assertive.iter().chain(self.polite.iter()) {
            hash_u64(&mut hash, item.id);
            hash_u8(
                &mut hash,
                u8::from(item.priority == AnnouncementPriority::Assertive),
            );
            hash_str(&mut hash, &item.category);
            hash_str(&mut hash, &item.message);
            hash_u64(&mut hash, item.timestamp_ms);
            hash_u64(&mut hash, item.skip_delay_ms);
        }
        hash
    }
}

/// Complete serializable accessibility and input configuration bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabletopShortcutsA11yBundle {
    pub bindings: BindingMap,
    pub radial_menu: GamepadRadialMenu,
    pub palette: ColorblindPalette,
    pub announcements: ScreenReaderQueue,
}

impl TabletopShortcutsA11yBundle {
    /// Computes a deterministic FNV-1a 64-bit digest over the entire bundle.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        hash_str(&mut hash, "tabletop_shortcuts_a11y_bundle_v1");
        hash_u64(&mut hash, self.bindings.digest_u64());
        hash_u64(&mut hash, self.radial_menu.digest_u64());
        hash_u64(&mut hash, self.palette.digest_u64());
        hash_u64(&mut hash, self.announcements.digest_u64());
        hash
    }

    /// Serializes the bundle to deterministic JSON.
    pub fn to_json(&self) -> Result<String, ShortcutsA11yError> {
        serde_json::to_string(self).map_err(|e| ShortcutsA11yError::Json(e.to_string()))
    }

    /// Deserializes and validates a bundle from JSON, enforcing payload size and queue invariants.
    pub fn from_json(json: &str) -> Result<Self, ShortcutsA11yError> {
        if json.len() > MAX_A11Y_BUNDLE_JSON_BYTES {
            return Err(ShortcutsA11yError::Json(format!(
                "bundle JSON payload ({} bytes) exceeds maximum {MAX_A11Y_BUNDLE_JSON_BYTES} bytes",
                json.len()
            )));
        }
        let bundle: Self =
            serde_json::from_str(json).map_err(|e| ShortcutsA11yError::Json(e.to_string()))?;
        if bundle.announcements.max_capacity == 0 {
            return Err(ShortcutsA11yError::InvalidQueueCapacity);
        }
        bundle.radial_menu.validate()?;
        bundle.palette.validate()?;
        Ok(bundle)
    }
}

/// Constructs a showcase bundle demonstrating default shortcuts, radial menu,
/// high-contrast palette, and sample screen-reader announcements.
#[must_use]
pub fn showcase_tabletop_shortcuts_a11y() -> TabletopShortcutsA11yBundle {
    let bindings = BindingMap::default_arena();
    let radial_menu = GamepadRadialMenu::default_arena();
    let palette = ColorblindPalette::preset(ColorblindMode::HighContrast);
    let mut announcements = ScreenReaderQueue::new(16, 1500)
        .unwrap_or_else(|_| unreachable!("constant capacity 16 is always valid"));
    let _ = announcements.enqueue(
        AnnouncementPriority::Polite,
        "phase",
        "Main phase 1 began.",
        100,
    );
    let _ = announcements.enqueue(
        AnnouncementPriority::Assertive,
        "priority",
        "Your priority to respond.",
        250,
    );
    TabletopShortcutsA11yBundle {
        bindings,
        radial_menu,
        palette,
        announcements,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_arena_bindings_contain_all_core_and_hand_slots() {
        let map = BindingMap::default_arena();
        assert_eq!(map.len(), 22);
        assert_eq!(
            map.chord_for(ShortcutAction::PassPriority),
            Some(KeyChord::plain(KeyCode::Space))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::PassTurn),
            Some(KeyChord::with_modifiers(KeyCode::Enter, MOD_SHIFT))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::ToggleFullControl),
            Some(KeyChord::with_modifiers(KeyCode::KeyF, MOD_CTRL))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::Undo),
            Some(KeyChord::plain(KeyCode::KeyZ))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::TapAllMana),
            Some(KeyChord::plain(KeyCode::KeyM))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::ToggleAutoPass),
            Some(KeyChord::plain(KeyCode::KeyA))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::AttackAll),
            Some(KeyChord::with_modifiers(KeyCode::KeyA, MOD_SHIFT))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::ConfirmTargets),
            Some(KeyChord::plain(KeyCode::Enter))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::Cancel),
            Some(KeyChord::plain(KeyCode::Escape))
        );
        for slot in 1..=9u8 {
            assert!(map.chord_for(ShortcutAction::PlayHandSlot(slot)).is_some());
        }
    }

    #[test]
    fn default_arena_bindings_have_zero_conflicts() {
        let map = BindingMap::default_arena();
        assert!(map.detect_conflicts().is_empty());
    }

    #[test]
    fn autopass_and_attack_all_bindings_match_hud_contract_without_conflict() {
        let map = BindingMap::default_arena();
        assert_eq!(
            map.chord_for(ShortcutAction::ToggleAutoPass),
            Some(KeyChord::plain(KeyCode::KeyA))
        );
        assert_eq!(
            map.chord_for(ShortcutAction::AttackAll),
            Some(KeyChord::with_modifiers(KeyCode::KeyA, MOD_SHIFT))
        );
        assert_eq!(
            map.action_for_chord(KeyChord::plain(KeyCode::KeyA)),
            Some(ShortcutAction::ToggleAutoPass)
        );
        assert_eq!(
            map.action_for_chord(KeyChord::with_modifiers(KeyCode::KeyA, MOD_SHIFT)),
            Some(ShortcutAction::AttackAll)
        );
        assert!(map.detect_conflicts().is_empty());
    }

    #[test]
    fn action_for_chord_round_trips_every_default_binding() {
        let map = BindingMap::default_arena();
        for (action, chord) in map.bindings() {
            assert_eq!(map.action_for_chord(*chord), Some(*action));
        }
    }

    #[test]
    fn live_rebind_succeeds_for_unused_chord() {
        let mut map = BindingMap::default_arena();
        let new_chord = KeyChord::with_modifiers(KeyCode::KeyU, MOD_CTRL);
        let prev = map.rebind(ShortcutAction::Undo, new_chord).unwrap();
        assert_eq!(prev, Some(KeyChord::plain(KeyCode::KeyZ)));
        assert_eq!(map.chord_for(ShortcutAction::Undo), Some(new_chord));
        assert_eq!(map.action_for_chord(KeyChord::plain(KeyCode::KeyZ)), None);
        assert_eq!(map.action_for_chord(new_chord), Some(ShortcutAction::Undo));
    }

    #[test]
    fn live_rebind_rejects_duplicate_chord_conflict() {
        let mut map = BindingMap::default_arena();
        let err = map
            .rebind(ShortcutAction::Undo, KeyChord::plain(KeyCode::Space))
            .unwrap_err();
        assert!(matches!(
            err,
            ShortcutsA11yError::BindingConflict {
                existing_action: ShortcutAction::PassPriority,
                requested_action: ShortcutAction::Undo,
                ..
            }
        ));
        assert_eq!(
            map.chord_for(ShortcutAction::Undo),
            Some(KeyChord::plain(KeyCode::KeyZ))
        );
    }

    #[test]
    fn live_rebind_same_action_same_chord_is_idempotent() {
        let mut map = BindingMap::default_arena();
        let space = KeyChord::plain(KeyCode::Space);
        let prev = map.rebind(ShortcutAction::PassPriority, space).unwrap();
        assert_eq!(prev, Some(space));
        assert!(map.detect_conflicts().is_empty());
    }

    #[test]
    fn rebind_rejects_invalid_hand_slot() {
        let mut map = BindingMap::default_arena();
        assert!(matches!(
            map.rebind(
                ShortcutAction::PlayHandSlot(0),
                KeyChord::plain(KeyCode::Digit0)
            ),
            Err(ShortcutsA11yError::InvalidHandSlot { slot: 0 })
        ));
        assert!(matches!(
            map.rebind(
                ShortcutAction::PlayHandSlot(10),
                KeyChord::plain(KeyCode::F10)
            ),
            Err(ShortcutsA11yError::InvalidHandSlot { slot: 10 })
        ));
    }

    #[test]
    fn rebind_rejects_unknown_modifier_bits() {
        let mut map = BindingMap::default_arena();
        let bad = KeyChord::with_modifiers(KeyCode::KeyQ, 0x80);
        assert!(matches!(
            map.rebind(ShortcutAction::Undo, bad),
            Err(ShortcutsA11yError::InvalidModifiers { modifiers: 0x80 })
        ));
    }

    #[test]
    fn key_chord_display_orders_modifiers_consistently() {
        let chord =
            KeyChord::with_modifiers(KeyCode::KeyF, MOD_META | MOD_SHIFT | MOD_ALT | MOD_CTRL);
        assert_eq!(chord.display_string(), "Ctrl+Alt+Shift+Meta+F");
        assert_eq!(KeyChord::plain(KeyCode::Escape).display_string(), "Escape");
    }

    #[test]
    fn detect_conflicts_catches_deserialized_duplicates() {
        let mut map = BindingMap::default_arena();
        let mut raw = map.bindings().clone();
        let _ = raw.insert(ShortcutAction::Undo, KeyChord::plain(KeyCode::Space));
        map.bindings = raw;
        let conflicts = map.detect_conflicts();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].chord, KeyChord::plain(KeyCode::Space));
    }

    #[test]
    fn reset_to_default_restores_arena_bindings() {
        let mut map = BindingMap::default_arena();
        let expected_digest = map.digest_u64();
        let _ = map
            .rebind(ShortcutAction::Undo, KeyChord::plain(KeyCode::F5))
            .unwrap();
        assert_ne!(map.digest_u64(), expected_digest);
        map.reset_to_default();
        assert_eq!(map.digest_u64(), expected_digest);
    }

    #[test]
    fn gamepad_radial_default_is_valid_with_eight_unique_sectors() {
        let menu = GamepadRadialMenu::default_arena();
        assert!(menu.validate().is_ok());
        assert_eq!(menu.wedges().len(), 8);
        for sector in RadialSector::ALL {
            assert!(menu.wedge(sector).is_some());
        }
    }

    #[test]
    fn gamepad_radial_stick_deadzone_returns_none() {
        assert_eq!(GamepadRadialMenu::sector_from_stick(0, 0, 200), None);
        assert_eq!(GamepadRadialMenu::sector_from_stick(120, 120, 200), None);
    }

    #[test]
    fn gamepad_radial_stick_classifies_all_eight_sectors() {
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(0, 900, 200),
            Some(RadialSector::North)
        );
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(700, 700, 200),
            Some(RadialSector::NorthEast)
        );
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(900, 0, 200),
            Some(RadialSector::East)
        );
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(700, -700, 200),
            Some(RadialSector::SouthEast)
        );
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(0, -900, 200),
            Some(RadialSector::South)
        );
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(-700, -700, 200),
            Some(RadialSector::SouthWest)
        );
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(-900, 0, 200),
            Some(RadialSector::West)
        );
        assert_eq!(
            GamepadRadialMenu::sector_from_stick(-700, 700, 200),
            Some(RadialSector::NorthWest)
        );
    }

    #[test]
    fn gamepad_radial_rebind_and_disable_sector() {
        let mut menu = GamepadRadialMenu::default_arena();
        assert_eq!(
            menu.action_for_stick(0, 900, 200),
            Some(ShortcutAction::PassPriority)
        );
        menu.rebind_sector(RadialSector::North, ShortcutAction::OpenZones, "Zones")
            .unwrap();
        assert_eq!(
            menu.action_for_stick(0, 900, 200),
            Some(ShortcutAction::OpenZones)
        );
        menu.set_sector_enabled(RadialSector::North, false);
        assert_eq!(menu.action_for_stick(0, 900, 200), None);
    }

    #[test]
    fn wcag_black_vs_white_is_exact_2100() {
        let black = Rgb::from_hex("#000000").unwrap();
        let white = Rgb::from_hex("#FFFFFF").unwrap();
        assert_eq!(relative_luminance_micro(black), 0);
        assert_eq!(relative_luminance_micro(white), 1_000_000);
        assert_eq!(wcag_contrast_ratio_x100(black, white), 2100);
        assert_eq!(wcag_contrast_ratio_x100(white, black), 2100);
        assert_eq!(wcag_level(black, white), WcagLevel::AAA);
        assert!(meets_wcag_aa(black, white));
        assert!(meets_wcag_aaa(black, white));
    }

    #[test]
    fn wcag_identical_colors_are_100_and_fail() {
        let gray = Rgb::new(128, 128, 128);
        assert_eq!(wcag_contrast_ratio_x100(gray, gray), 100);
        assert_eq!(wcag_level(gray, gray), WcagLevel::Fail);
        assert!(!meets_wcag_aa(gray, gray));
        assert!(!meets_wcag_aaa(gray, gray));
    }

    #[test]
    fn wcag_aa_and_aaa_gate_boundaries() {
        // #767676 on white is the canonical WCAG AA ~4.54:1 borderline color.
        let aa_fg = Rgb::from_hex("#767676").unwrap();
        let white = Rgb::from_hex("#FFFFFF").unwrap();
        let ratio = wcag_contrast_ratio_x100(aa_fg, white);
        assert!((WCAG_AA_MIN_X100..WCAG_AAA_MIN_X100).contains(&ratio));
        assert_eq!(wcag_level(aa_fg, white), WcagLevel::AA);
        assert!(meets_wcag_aa(aa_fg, white));
        assert!(!meets_wcag_aaa(aa_fg, white));
    }

    #[test]
    fn rgb_hex_validation_and_round_trip() {
        let c = Rgb::from_hex("#3a7bc8").unwrap();
        assert_eq!(c.to_hex(), "#3A7BC8");
        assert!(Rgb::from_hex("3a7bc8").is_err());
        assert!(Rgb::from_hex("#12345").is_err());
        assert!(Rgb::from_hex("#ZZZZZZ").is_err());
    }

    #[test]
    fn all_five_colorblind_palettes_valid_and_distinct() {
        let modes = [
            ColorblindMode::Default,
            ColorblindMode::Deuteranopia,
            ColorblindMode::Protanopia,
            ColorblindMode::Tritanopia,
            ColorblindMode::HighContrast,
        ];
        for mode in modes {
            let palette = ColorblindPalette::preset(mode);
            assert!(
                palette.validate().is_ok(),
                "palette {mode:?} failed validation"
            );
            let report = palette.contrast_report().unwrap();
            assert_eq!(report.len(), 5);
            for (mana, ratio, level) in report {
                assert!(
                    ratio >= WCAG_AAA_MIN_X100,
                    "palette {mode:?} mana {mana:?} contrast {ratio} below AAA (700)"
                );
                assert_eq!(level, WcagLevel::AAA);
            }
        }
    }

    #[test]
    fn colorblind_palette_rejects_duplicate_hex_or_glyph() {
        let mut dup_hex = ColorblindPalette::preset(ColorblindMode::Default);
        dup_hex.swatches[1].hex = dup_hex.swatches[0].hex.clone();
        assert!(matches!(
            dup_hex.validate(),
            Err(ShortcutsA11yError::InvalidPalette { .. })
        ));

        let mut dup_glyph = ColorblindPalette::preset(ColorblindMode::Default);
        dup_glyph.swatches[2].glyph_tag = dup_glyph.swatches[0].glyph_tag.clone();
        assert!(matches!(
            dup_glyph.validate(),
            Err(ShortcutsA11yError::InvalidPalette { .. })
        ));
    }

    #[test]
    fn screen_reader_queue_rejects_zero_capacity() {
        assert!(matches!(
            ScreenReaderQueue::new(0, 1000),
            Err(ShortcutsA11yError::InvalidQueueCapacity)
        ));
    }

    #[test]
    fn screen_reader_queue_orders_assertive_before_polite() {
        let mut q = ScreenReaderQueue::new(8, 1000).unwrap();
        let _ = q.enqueue(AnnouncementPriority::Polite, "log", "First polite", 10);
        let _ = q.enqueue(AnnouncementPriority::Assertive, "alert", "Urgent!", 20);
        let _ = q.enqueue(AnnouncementPriority::Polite, "log", "Second polite", 30);

        let a1 = q.pop_next().unwrap();
        let a2 = q.pop_next().unwrap();
        let a3 = q.pop_next().unwrap();
        assert_eq!(a1.message, "Urgent!");
        assert_eq!(a2.message, "First polite");
        assert_eq!(a3.message, "Second polite");
        assert!(q.is_empty());
    }

    #[test]
    fn screen_reader_queue_deduplicates_within_window() {
        let mut q = ScreenReaderQueue::new(8, 500).unwrap();
        assert!(matches!(
            q.enqueue(AnnouncementPriority::Polite, "phase", "Combat step", 100),
            EnqueueOutcome::Enqueued { .. }
        ));
        assert_eq!(
            q.enqueue(AnnouncementPriority::Polite, "phase", "Combat step", 400),
            EnqueueOutcome::Deduplicated
        );
        assert_eq!(q.deduplicated_count(), 1);
        assert_eq!(q.len(), 1);
        // Outside window: accepted again.
        assert!(matches!(
            q.enqueue(AnnouncementPriority::Polite, "phase", "Combat step", 700),
            EnqueueOutcome::Enqueued { .. }
        ));
        assert_eq!(q.len(), 2);
    }

    #[test]
    fn screen_reader_queue_bounds_capacity_and_evicts_oldest_polite_first() {
        let mut q = ScreenReaderQueue::new(2, 100).unwrap();
        let _ = q.enqueue(AnnouncementPriority::Polite, "a", "p1", 10);
        let _ = q.enqueue(AnnouncementPriority::Polite, "b", "p2", 20);
        let outcome = q.enqueue(AnnouncementPriority::Assertive, "c", "a1", 30);
        assert!(matches!(
            outcome,
            EnqueueOutcome::EvictedOldest { evicted_id: 1, .. }
        ));
        assert_eq!(q.len(), 2);
        assert_eq!(q.evicted_count(), 1);
        let flushed = q.flush_immediate();
        assert_eq!(flushed.len(), 2);
        assert_eq!(flushed[0].message, "a1");
        assert_eq!(flushed[1].message, "p2");
        assert!(flushed.iter().all(|a| a.skip_delay_ms == 0));
        assert!(q.is_empty());
    }

    #[test]
    fn screen_reader_queue_drops_polite_when_full_of_assertive() {
        let mut q = ScreenReaderQueue::new(2, 100).unwrap();
        let _ = q.enqueue(AnnouncementPriority::Assertive, "a", "a1", 10);
        let _ = q.enqueue(AnnouncementPriority::Assertive, "b", "a2", 20);
        assert_eq!(
            q.enqueue(AnnouncementPriority::Polite, "c", "p1", 30),
            EnqueueOutcome::DroppedLowPriority
        );
        assert_eq!(q.len(), 2);
        assert_eq!(q.evicted_count(), 1);
    }

    #[test]
    fn bundle_json_round_trip_and_fnv1a_determinism() {
        let b1 = showcase_tabletop_shortcuts_a11y();
        let b2 = showcase_tabletop_shortcuts_a11y();
        assert_eq!(b1.digest_u64(), b2.digest_u64());
        let hex = fnv1a_hex(b1.digest_u64());
        assert_eq!(hex.len(), 16);

        let json = b1.to_json().unwrap();
        let decoded = TabletopShortcutsA11yBundle::from_json(&json).unwrap();
        assert_eq!(b1, decoded);
        assert_eq!(b1.digest_u64(), decoded.digest_u64());
    }

    #[test]
    fn snapshot_all_ui_strings_and_errors_are_ascii_safe() {
        let bundle = showcase_tabletop_shortcuts_a11y();
        for (action, chord) in bundle.bindings.bindings() {
            assert!(action.tag().is_ascii(), "non-ASCII action tag: {action:?}");
            let label = chord.display_string();
            assert!(label.is_ascii(), "non-ASCII chord label: {label}");
        }
        for wedge in bundle.radial_menu.wedges() {
            assert!(
                wedge.label.is_ascii(),
                "non-ASCII wedge label: {}",
                wedge.label
            );
            assert!(wedge.action.tag().is_ascii());
        }
        for mode in [
            ColorblindMode::Default,
            ColorblindMode::Deuteranopia,
            ColorblindMode::Protanopia,
            ColorblindMode::Tritanopia,
            ColorblindMode::HighContrast,
        ] {
            let palette = ColorblindPalette::preset(mode);
            assert!(palette.background_hex.is_ascii());
            for swatch in &palette.swatches {
                assert!(swatch.hex.is_ascii());
                assert!(swatch.glyph_tag.is_ascii());
                assert!(swatch.label.is_ascii());
                assert!(swatch.mana.tag().is_ascii());
            }
        }
        let json = bundle.to_json().unwrap();
        assert!(json.is_ascii(), "showcase JSON must be pure ASCII");

        let sample_errors = [
            ShortcutsA11yError::InvalidHandSlot { slot: 0 },
            ShortcutsA11yError::InvalidModifiers { modifiers: 0x80 },
            ShortcutsA11yError::BindingConflict {
                chord: KeyChord::plain(KeyCode::Space).display_string(),
                existing_action: ShortcutAction::PassPriority,
                requested_action: ShortcutAction::Undo,
            },
            ShortcutsA11yError::InvalidRadialMenu { count: 7 },
            ShortcutsA11yError::InvalidHexColor {
                hex: "bad".to_owned(),
            },
            ShortcutsA11yError::InvalidPalette {
                mode: ColorblindMode::Default,
                reason: "duplicate glyph_tag".to_owned(),
            },
            ShortcutsA11yError::InvalidQueueCapacity,
            ShortcutsA11yError::Json("parse error".to_owned()),
        ];
        for err in sample_errors {
            let text = err.to_string();
            assert!(text.is_ascii(), "non-ASCII error message: {text}");
        }
    }

    #[test]
    fn radial_sector_cycles_and_wraps_deterministically() {
        let mut current = RadialSector::North;
        let mut forward = Vec::new();
        for _ in 0..8 {
            forward.push(current);
            current = current.next();
        }
        assert_eq!(forward.as_slice(), &RadialSector::ALL);
        assert_eq!(current, RadialSector::North);

        assert_eq!(RadialSector::North.prev(), RadialSector::NorthWest);
        assert_eq!(RadialSector::NorthWest.next(), RadialSector::North);

        let mut back = RadialSector::North;
        for expected in RadialSector::ALL.iter().rev() {
            back = back.prev();
            assert_eq!(back, *expected);
        }
    }

    #[test]
    fn screen_reader_queue_enforces_zero_ms_skip_delay_invariant() {
        let mut q = ScreenReaderQueue::new(4, 500).unwrap();
        let _ = q.enqueue(AnnouncementPriority::Polite, "turn", "Your turn.", 10);
        let _ = q.enqueue(AnnouncementPriority::Assertive, "stack", "Spell cast.", 20);
        let _ = q.enqueue(AnnouncementPriority::Polite, "phase", "Combat.", 30);
        let flushed = q.flush_immediate();
        assert_eq!(flushed.len(), 3);
        assert_eq!(flushed[0].priority, AnnouncementPriority::Assertive);
        assert!(flushed.iter().all(|a| a.skip_delay_ms == 0));
        assert!(flushed.iter().all(|a| a.message.is_ascii()));
    }
}
