use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors produced while validating targeting queries or building SVG overlays.
#[derive(Debug, Error, Clone, Eq, PartialEq)]
pub enum TargetingArrowError {
    #[error("overlay_id must not be empty")]
    EmptyOverlayId,

    #[error("overlay_id contains invalid DOM identifier character: {0:?}")]
    InvalidOverlayIdChar(char),

    #[error("hovered arrow index {index} is out of bounds for {count} arrow(s)")]
    InvalidHoverIndex { index: usize, count: usize },

    #[error("opacity percent must be in 0..=100, got {0}")]
    InvalidOpacityPercent(u8),

    #[error("canvas dimensions must be positive, got {width}x{height}")]
    InvalidCanvasDimensions { width: i32, height: i32 },

    #[error("serialization error: {0}")]
    Serialization(String),
}

/// Visual and semantic category of a targeting arrow.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ArrowKind {
    SpellTarget,
    ActivatedAbility,
    TriggeredAbility,
    Attack,
    Block,
    AuraAttach,
    EquipmentAttach,
    CommanderTarget,
}

impl ArrowKind {
    /// Human-readable label suitable for tooltips and accessibility attributes.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SpellTarget => "Spell Target",
            Self::ActivatedAbility => "Activated Ability",
            Self::TriggeredAbility => "Triggered Ability",
            Self::Attack => "Attack",
            Self::Block => "Block",
            Self::AuraAttach => "Aura Attach",
            Self::EquipmentAttach => "Equipment Attach",
            Self::CommanderTarget => "Commander Target",
        }
    }

    /// Default stroke hex color for this arrow kind.
    #[must_use]
    pub const fn stroke_hex(self) -> &'static str {
        match self {
            Self::SpellTarget => "#38bdf8",
            Self::ActivatedAbility => "#a78bfa",
            Self::TriggeredAbility => "#f472b6",
            Self::Attack => "#f97316",
            Self::Block => "#2dd4bf",
            Self::AuraAttach => "#34d399",
            Self::EquipmentAttach => "#cbd5e1",
            Self::CommanderTarget => "#fbbf24",
        }
    }

    /// Returns true if this arrow represents a combat declaration.
    #[must_use]
    pub const fn is_combat(self) -> bool {
        matches!(self, Self::Attack | Self::Block)
    }

    /// Returns true if this arrow attaches an Aura or Equipment.
    #[must_use]
    pub const fn is_attachment(self) -> bool {
        matches!(self, Self::AuraAttach | Self::EquipmentAttach)
    }

    /// All defined arrow kinds in canonical order.
    pub const ALL: [Self; 8] = [
        Self::SpellTarget,
        Self::ActivatedAbility,
        Self::TriggeredAbility,
        Self::Attack,
        Self::Block,
        Self::AuraAttach,
        Self::EquipmentAttach,
        Self::CommanderTarget,
    ];
}

/// 2D integer screen coordinate in pixels (or milli-pixels).
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Point2i {
    pub x: i32,
    pub y: i32,
}

impl Point2i {
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub const fn dx(self, other: Self) -> i64 {
        (other.x as i64) - (self.x as i64)
    }

    #[must_use]
    pub const fn dy(self, other: Self) -> i64 {
        (other.y as i64) - (self.y as i64)
    }

    #[must_use]
    pub fn distance_squared(self, other: Self) -> u64 {
        let dx = self.dx(other).unsigned_abs();
        let dy = self.dy(other).unsigned_abs();
        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
    }

    #[must_use]
    pub fn manhattan_distance(self, other: Self) -> u64 {
        self.dx(other)
            .unsigned_abs()
            .saturating_add(self.dy(other).unsigned_abs())
    }
}

/// Game zone occupied by a target candidate.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ZoneKind {
    Battlefield,
    Stack,
    Hand,
    Graveyard,
    Exile,
    Command,
    Library,
    Player,
}

impl ZoneKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Battlefield => "Battlefield",
            Self::Stack => "Stack",
            Self::Hand => "Hand",
            Self::Graveyard => "Graveyard",
            Self::Exile => "Exile",
            Self::Command => "Command Zone",
            Self::Library => "Library",
            Self::Player => "Player",
        }
    }
}

/// Mana color used for protection checks.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaColor {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Blue => "Blue",
            Self::Black => "Black",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Colorless => "Colorless",
        }
    }

    #[must_use]
    pub const fn short_code(self) -> &'static str {
        match self {
            Self::White => "W",
            Self::Blue => "U",
            Self::Black => "B",
            Self::Red => "R",
            Self::Green => "G",
            Self::Colorless => "C",
        }
    }
}

/// Ward cost warning attached to a legal target.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct WardCost {
    pub mana_generic: u32,
    pub custom_cost: Option<String>,
}

impl WardCost {
    /// Standard generic-mana Ward cost (e.g. Ward 2).
    #[must_use]
    pub const fn mana(mana_generic: u32) -> Self {
        Self {
            mana_generic,
            custom_cost: None,
        }
    }

    /// Non-mana Ward cost (e.g. "Discard a card", "Pay 3 life").
    #[must_use]
    pub fn custom(description: impl Into<String>) -> Self {
        Self {
            mana_generic: 0,
            custom_cost: Some(description.into()),
        }
    }

    /// Player-friendly Ward warning string.
    #[must_use]
    pub fn warning_tooltip(&self) -> String {
        if let Some(custom) = &self.custom_cost {
            format!("Ward \u{2014} {custom}; spell will be countered unless paid.")
        } else {
            format!(
                "Ward \u{2014} Pay {} mana; spell will be countered unless paid.",
                self.mana_generic
            )
        }
    }
}

/// Candidate permanent, card, spell, or player evaluated for targeting.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct TargetCandidate {
    pub object_id: u64,
    pub label: String,
    pub zone: ZoneKind,
    pub controller_seat: u8,
    pub has_hexproof: bool,
    pub has_shroud: bool,
    pub has_ward_cost: Option<WardCost>,
    pub protection_colors: Vec<ManaColor>,
    pub is_matching_type: bool,
    pub is_valid_controller_filter: bool,
    pub phase_out: bool,
    pub indestructible_note: Option<String>,
    pub anchor: Point2i,
}

impl TargetCandidate {
    /// Builds a valid, unprotected target candidate in the given zone.
    #[must_use]
    pub fn new(
        object_id: u64,
        label: impl Into<String>,
        zone: ZoneKind,
        controller_seat: u8,
        anchor: Point2i,
    ) -> Self {
        Self {
            object_id,
            label: label.into(),
            zone,
            controller_seat,
            has_hexproof: false,
            has_shroud: false,
            has_ward_cost: None,
            protection_colors: Vec::new(),
            is_matching_type: true,
            is_valid_controller_filter: true,
            phase_out: false,
            indestructible_note: None,
            anchor,
        }
    }
}

/// Source context used when evaluating target legality.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct TargetQuery {
    pub source_id: u64,
    pub source_controller_seat: u8,
    pub source_colors: Vec<ManaColor>,
    pub allowed_zones: Vec<ZoneKind>,
    pub already_targeted_ids: Vec<u64>,
    pub allow_duplicate_targets: bool,
    pub ignore_hexproof: bool,
    pub ignore_ward: bool,
}

impl TargetQuery {
    #[must_use]
    pub fn new(source_id: u64, source_controller_seat: u8) -> Self {
        Self {
            source_id,
            source_controller_seat,
            source_colors: Vec::new(),
            allowed_zones: vec![ZoneKind::Battlefield],
            already_targeted_ids: Vec::new(),
            allow_duplicate_targets: false,
            ignore_hexproof: false,
            ignore_ward: false,
        }
    }
}

/// Visual highlight state for a candidate target.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum TargetHighlightState {
    Legal,
    LegalWithWard,
    Illegal,
}

impl TargetHighlightState {
    #[must_use]
    pub const fn glow_hex(self) -> &'static str {
        match self {
            Self::Legal => "#22c55e",
            Self::LegalWithWard => "#f59e0b",
            Self::Illegal => "#ef4444",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Legal => "Legal",
            Self::LegalWithWard => "Legal (Ward)",
            Self::Illegal => "Illegal",
        }
    }
}

/// Specific reason why a target cannot be chosen.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum BlockReason {
    Hexproof,
    Shroud,
    Protection { color: ManaColor },
    WrongType,
    WrongController,
    PhasedOut,
    AlreadyTargeted,
    OutOfZone { zone: ZoneKind },
}

impl BlockReason {
    /// Short machine-friendly code for telemetry and CSS/SVG data attributes.
    #[must_use]
    pub const fn short_code(self) -> &'static str {
        match self {
            Self::Hexproof => "hexproof",
            Self::Shroud => "shroud",
            Self::Protection { .. } => "protection",
            Self::WrongType => "wrong_type",
            Self::WrongController => "wrong_controller",
            Self::PhasedOut => "phased_out",
            Self::AlreadyTargeted => "already_targeted",
            Self::OutOfZone { .. } => "out_of_zone",
        }
    }

    /// Player-friendly explanation tooltip for why this target is illegal.
    #[must_use]
    pub fn tooltip(self) -> String {
        match self {
            Self::Hexproof => {
                "Hexproof \u{2014} Cannot be the target of spells or abilities your opponents control."
                    .to_string()
            }
            Self::Shroud => {
                "Shroud \u{2014} Cannot be the target of spells or abilities.".to_string()
            }
            Self::Protection { color } => format!(
                "Protection from {} \u{2014} Cannot be targeted by {} sources.",
                color.label(),
                color.label()
            ),
            Self::WrongType => {
                "Wrong type \u{2014} This object does not match the required target type."
                    .to_string()
            }
            Self::WrongController => {
                "Wrong controller \u{2014} This object is not controlled by a valid player."
                    .to_string()
            }
            Self::PhasedOut => {
                "Phased out \u{2014} Treated as though it does not exist and cannot be targeted."
                    .to_string()
            }
            Self::AlreadyTargeted => {
                "Already targeted \u{2014} This object is already chosen for this spell or ability."
                    .to_string()
            }
            Self::OutOfZone { zone } => format!(
                "Out of zone \u{2014} Cannot target an object in the {}.",
                zone.label()
            ),
        }
    }
}

/// Complete legality evaluation for a single candidate target.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct TargetEvaluation {
    pub object_id: u64,
    pub label: String,
    pub state: TargetHighlightState,
    pub block_reasons: Vec<BlockReason>,
    pub primary_tooltip: String,
    pub ward_warning: Option<String>,
    pub indestructible_note: Option<String>,
    pub glow_hex: String,
}
