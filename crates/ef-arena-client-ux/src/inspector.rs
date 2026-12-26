//! Card zoom & oracle hover inspector with color-identity pip parsing, keywords,
//! commander damage dealt/taken, rulings tips, and double-faced card (DFC) flip preview.

use std::collections::BTreeMap;

use ef_arena_gui_state::GuiCardView;
use serde::{Deserialize, Serialize};

/// Canonical mana or color-identity pip rendered in the inspector header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaPip {
    /// White pip (`{W}`).
    White,
    /// Blue pip (`{U}`).
    Blue,
    /// Black pip (`{B}`).
    Black,
    /// Red pip (`{R}`).
    Red,
    /// Green pip (`{G}`).
    Green,
    /// Colorless pip (`{C}`).
    Colorless,
    /// Generic mana pip (`{2}`).
    Generic(u8),
    /// Hybrid mana pip (`{W/U}`).
    Hybrid(char, char),
    /// Phyrexian mana pip (`{W/P}`).
    Phyrexian(char),
    /// Variable mana pip (`{X}`).
    VariableX,
}

/// Parses a brace-delimited mana cost string (e.g. `"{2}{W/U}{B/P}{X}"`) into ordered pips.
#[must_use]
pub fn parse_mana_pips(mana_cost: &str) -> Vec<ManaPip> {
    let mut pips = Vec::new();
    let mut chars = mana_cost.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '{' {
            continue;
        }
        let mut token = String::new();
        for inner in chars.by_ref() {
            if inner == '}' {
                break;
            }
            token.push(inner.to_ascii_uppercase());
        }
        match token.as_str() {
            "W" => pips.push(ManaPip::White),
            "U" => pips.push(ManaPip::Blue),
            "B" => pips.push(ManaPip::Black),
            "R" => pips.push(ManaPip::Red),
            "G" => pips.push(ManaPip::Green),
            "C" => pips.push(ManaPip::Colorless),
            "X" => pips.push(ManaPip::VariableX),
            other => {
                if let Some((a, b)) = other.split_once('/') {
                    let first = a.chars().next().unwrap_or('C');
                    if b == "P" {
                        pips.push(ManaPip::Phyrexian(first));
                    } else if let Some(second) = b.chars().next() {
                        pips.push(ManaPip::Hybrid(first, second));
                    }
                } else if let Ok(num) = other.parse::<u8>() {
                    pips.push(ManaPip::Generic(num));
                }
            }
        }
    }
    pips
}

/// Parses compact color identity letters (e.g. `"URW"`) into ordered [`ManaPip`] values.
#[must_use]
pub fn parse_color_identity_pips(code: &str) -> Vec<ManaPip> {
    let mut pips = Vec::new();
    for ch in code.chars().map(|c| c.to_ascii_uppercase()) {
        let pip = match ch {
            'W' => Some(ManaPip::White),
            'U' => Some(ManaPip::Blue),
            'B' => Some(ManaPip::Black),
            'R' => Some(ManaPip::Red),
            'G' => Some(ManaPip::Green),
            'C' => Some(ManaPip::Colorless),
            _ => None,
        };
        if let Some(p) = pip
            && !pips.contains(&p)
        {
            pips.push(p);
        }
    }
    pips
}

/// One readable face of a single- or double-faced card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFaceView {
    /// Face title.
    pub face_name: String,
    /// Mana cost string.
    pub mana_cost: String,
    /// Numeric mana value.
    pub mana_value: u8,
    /// Parsed mana cost pips.
    pub mana_pips: Vec<ManaPip>,
    /// Full type line.
    pub type_line: String,
    /// Full oracle rules text.
    pub oracle_text: String,
    /// Parsed keyword tags shown as chips.
    pub keywords: Vec<String>,
    /// Color identity pips.
    pub color_identity_pips: Vec<ManaPip>,
    /// Optional power for creatures/vehicles.
    pub power: Option<i32>,
    /// Optional toughness for creatures/vehicles.
    pub toughness: Option<i32>,
    /// Optional starting/current loyalty for planeswalkers.
    pub loyalty: Option<i32>,
    /// Optional flavor text rendered below oracle rules.
    pub flavor_text: String,
    /// Relative asset lookup key for art frames.
    pub art_key: String,
}

/// Per-seat commander combat damage tracker surfaced inside the inspector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageSummary {
    /// Damage dealt by this commander to each opponent seat (`target_seat -> damage`).
    pub dealt_by_seat: BTreeMap<u8, u16>,
    /// Damage taken by the owning/inspected player from each opposing seat (`source_seat -> dmg`).
    pub taken_by_seat: BTreeMap<u8, u16>,
    /// Lethal Commander combat damage threshold (CR 903.10a = 21).
    pub lethal_threshold: u16,
}

impl Default for CommanderDamageSummary {
    fn default() -> Self {
        Self {
            dealt_by_seat: BTreeMap::new(),
            taken_by_seat: BTreeMap::new(),
            lethal_threshold: 21,
        }
    }
}

impl CommanderDamageSummary {
    /// Returns true if any tracked seat has reached or exceeded the lethal threshold.
    #[must_use]
    pub fn has_lethal_threat(&self) -> bool {
        self.dealt_by_seat
            .values()
            .chain(self.taken_by_seat.values())
            .any(|dmg| *dmg >= self.lethal_threshold)
    }

    /// Returns remaining damage needed to eliminate `seat` with this commander.
    #[must_use]
    pub fn remaining_to_lethal(&self, target_seat: u8) -> u16 {
        let dealt = self.dealt_by_seat.get(&target_seat).copied().unwrap_or(0);
        self.lethal_threshold.saturating_sub(dealt)
    }
}

/// Concise Comprehensive Rules tip or interaction ruling shown in the inspector drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulingTip {
    /// Short Comprehensive Rules section reference (e.g. `"CR 903.8"`).
    pub cr_ref: String,
    /// Plain-language ruling explanation.
    pub text: String,
}

/// Full inspectable card payload supporting single-faced and double-faced cards (DFCs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectableCardView {
    /// Stable object ID.
    pub object_id: u64,
    /// Owner seat index.
    pub owner_seat: u8,
    /// Controller seat index.
    pub controller_seat: u8,
    /// Current commander tax surcharge (`0` for non-commanders).
    pub commander_tax: u32,
    /// Front face details.
    pub front_face: CardFaceView,
    /// Optional back face for transforming/modal DFCs.
    pub back_face: Option<CardFaceView>,
    /// Optional commander combat damage summary.
    pub commander_damage: Option<CommanderDamageSummary>,
    /// Counter buckets displayed alongside the inspector header.
    pub counters: BTreeMap<String, i32>,
    /// Rulings tips and CR notes.
    pub rulings_tips: Vec<RulingTip>,
}

impl InspectableCardView {
    /// Builds an inspectable view from an existing [`GuiCardView`].
    #[must_use]
    pub fn from_gui_card(card: &GuiCardView) -> Self {
        let keywords = card
            .badges
            .iter()
            .filter_map(|badge| match badge {
                ef_arena_gui_state::CardBadgeKind::Flying => Some("Flying".to_string()),
                ef_arena_gui_state::CardBadgeKind::FirstStrike => Some("First Strike".to_string()),
                ef_arena_gui_state::CardBadgeKind::Deathtouch => Some("Deathtouch".to_string()),
                ef_arena_gui_state::CardBadgeKind::Lifelink => Some("Lifelink".to_string()),
                ef_arena_gui_state::CardBadgeKind::Vigilance => Some("Vigilance".to_string()),
                ef_arena_gui_state::CardBadgeKind::Trample => Some("Trample".to_string()),
                ef_arena_gui_state::CardBadgeKind::Haste => Some("Haste".to_string()),
                ef_arena_gui_state::CardBadgeKind::Hexproof => Some("Hexproof".to_string()),
                ef_arena_gui_state::CardBadgeKind::Indestructible => {
                    Some("Indestructible".to_string())
                }
                _ => None,
            })
            .collect();

        Self {
            object_id: card.object_id,
            owner_seat: card.owner_seat,
            controller_seat: card.controller_seat,
            commander_tax: card.commander_tax,
            front_face: CardFaceView {
                face_name: card.name.clone(),
                mana_cost: card.mana_cost.clone(),
                mana_value: card.mana_value,
                mana_pips: parse_mana_pips(&card.mana_cost),
                type_line: card.type_line.clone(),
                oracle_text: card.oracle_text.clone(),
                keywords,
                color_identity_pips: parse_color_identity_pips(&card.color_identity),
                power: card.power,
                toughness: card.toughness,
                loyalty: None,
                flavor_text: String::new(),
                art_key: card.art_key.clone(),
            },
            back_face: None,
            commander_damage: None,
            counters: card.counters.clone(),
            rulings_tips: Vec::new(),
        }
    }

    /// Returns true if this card has a second face that can be preview-flipped.
    #[must_use]
    pub const fn is_double_faced(&self) -> bool {
        self.back_face.is_some()
    }
}

/// Active face displayed in the Card Inspector for a DFC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InspectedFace {
    /// Front face (default).
    #[default]
    Front,
    /// Back face of a transforming or modal DFC.
    Back,
}

/// State for the floating Card Zoom & Oracle Hover Inspector panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardInspectorPanel {
    /// Currently hovered card (lower priority than `pinned_card`).
    pub hovered_card: Option<InspectableCardView>,
    /// Currently pinned card (persists across pointer movement).
    pub pinned_card: Option<InspectableCardView>,
    /// Which face of the active card is displayed.
    pub active_face: InspectedFace,
    /// Inspector zoom percentage clamped to `100..=250`.
    pub zoom_percent: u16,
    /// Whether the rulings tips drawer is expanded.
    pub rulings_expanded: bool,
}

impl Default for CardInspectorPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl CardInspectorPanel {
    /// Minimum supported inspector zoom percentage.
    pub const MIN_ZOOM_PERCENT: u16 = 100;
    /// Maximum supported inspector zoom percentage.
    pub const MAX_ZOOM_PERCENT: u16 = 250;

    /// Creates a fresh collapsed card inspector panel at 100% zoom.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            hovered_card: None,
            pinned_card: None,
            active_face: InspectedFace::Front,
            zoom_percent: 100,
            rulings_expanded: false,
        }
    }

    /// Updates the hovered card and resets DFC face to front when hovering a new object.
    pub fn hover(&mut self, card: InspectableCardView) {
        let changed = self
            .hovered_card
            .as_ref()
            .is_none_or(|c| c.object_id != card.object_id);
        self.hovered_card = Some(card);
        if changed && self.pinned_card.is_none() {
            self.active_face = InspectedFace::Front;
        }
    }

    /// Clears the hovered card.
    pub fn clear_hover(&mut self) {
        self.hovered_card = None;
        if self.pinned_card.is_none() {
            self.active_face = InspectedFace::Front;
        }
    }

    /// Pins a card open in the inspector.
    pub fn pin(&mut self, card: InspectableCardView) {
        self.pinned_card = Some(card);
        self.active_face = InspectedFace::Front;
    }

    /// Unpins any locked card.
    pub fn unpin(&mut self) {
        self.pinned_card = None;
        self.active_face = InspectedFace::Front;
    }

    /// Returns the currently displayed card (`pinned` takes precedence over `hovered`).
    #[must_use]
    pub fn active_card(&self) -> Option<&InspectableCardView> {
        self.pinned_card.as_ref().or(self.hovered_card.as_ref())
    }

    /// Returns the currently visible face of the active card.
    #[must_use]
    pub fn displayed_face(&self) -> Option<&CardFaceView> {
        let card = self.active_card()?;
        match self.active_face {
            InspectedFace::Front => Some(&card.front_face),
            InspectedFace::Back => card.back_face.as_ref().or(Some(&card.front_face)),
        }
    }

    /// Toggles between front and back face if the active card is double-faced.
    ///
    /// Returns `true` if the face actually toggled.
    pub fn toggle_flip_face(&mut self) -> bool {
        let can_flip = self
            .active_card()
            .is_some_and(InspectableCardView::is_double_faced);
        if !can_flip {
            return false;
        }
        self.active_face = match self.active_face {
            InspectedFace::Front => InspectedFace::Back,
            InspectedFace::Back => InspectedFace::Front,
        };
        true
    }

    /// Updates zoom percentage clamped to [`Self::MIN_ZOOM_PERCENT`]..=[`Self::MAX_ZOOM_PERCENT`].
    pub fn set_zoom_percent(&mut self, percent: u16) {
        self.zoom_percent = percent.clamp(Self::MIN_ZOOM_PERCENT, Self::MAX_ZOOM_PERCENT);
    }

    /// Toggles visibility of the rulings tips section.
    pub fn toggle_rulings(&mut self) {
        self.rulings_expanded = !self.rulings_expanded;
    }
}
