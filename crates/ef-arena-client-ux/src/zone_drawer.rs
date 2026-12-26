//! Zone drawer viewer for inspecting any player's Graveyard, Exile, or Command Zone
//! (plus own Library during an active tutor search) with strict redaction, search,
//! card-type tabs, and click-to-target integration.

use std::collections::BTreeMap;

use ef_arena_gui_state::CardZone;
use serde::{Deserialize, Serialize};

use crate::error::ArenaClientUxError;
use crate::targeting::TargetAnchor;

/// Inspectable zone kinds exposed in the Zone Drawer Viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawerZoneKind {
    /// Public graveyard of any player.
    Graveyard,
    /// Public/shared exile zone of any player.
    Exile,
    /// Command Zone of any player.
    CommandZone,
    /// Own library view permitted strictly during an active tutor search.
    LibraryTutor,
}

impl DrawerZoneKind {
    /// Converts to the matching [`CardZone`] used in `ef-arena-gui-state`.
    #[must_use]
    pub const fn to_card_zone(self) -> CardZone {
        match self {
            Self::Graveyard => CardZone::Graveyard,
            Self::Exile => CardZone::Exile,
            Self::CommandZone => CardZone::CommandZone,
            Self::LibraryTutor => CardZone::Library,
        }
    }

    /// Human-readable drawer header label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Graveyard => "Graveyard",
            Self::Exile => "Exile",
            Self::CommandZone => "Command Zone",
            Self::LibraryTutor => "Library (Tutor Search)",
        }
    }
}

/// Card-type filter tabs displayed across the top of the Zone Drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CardTypeTab {
    /// Show all cards in the zone.
    #[default]
    All,
    /// Show creatures only.
    Creature,
    /// Show instants only.
    Instant,
    /// Show sorceries only.
    Sorcery,
    /// Show artifacts only.
    Artifact,
    /// Show enchantments only.
    Enchantment,
    /// Show planeswalkers only.
    Planeswalker,
    /// Show lands only.
    Land,
}

impl CardTypeTab {
    /// Ordered list of drawer filter tabs.
    pub const ALL: [Self; 8] = [
        Self::All,
        Self::Creature,
        Self::Instant,
        Self::Sorcery,
        Self::Artifact,
        Self::Enchantment,
        Self::Planeswalker,
        Self::Land,
    ];

    /// Short display title for the tab button.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Creature => "Creatures",
            Self::Instant => "Instants",
            Self::Sorcery => "Sorceries",
            Self::Artifact => "Artifacts",
            Self::Enchantment => "Enchantments",
            Self::Planeswalker => "Planeswalkers",
            Self::Land => "Lands",
        }
    }

    /// Returns true if a card's type line matches this tab filter.
    #[must_use]
    pub fn matches_type_line(self, type_line: &str) -> bool {
        let lower = type_line.to_ascii_lowercase();
        match self {
            Self::All => true,
            Self::Creature => lower.contains("creature"),
            Self::Instant => lower.contains("instant"),
            Self::Sorcery => lower.contains("sorcery"),
            Self::Artifact => lower.contains("artifact"),
            Self::Enchantment => lower.contains("enchantment"),
            Self::Planeswalker => lower.contains("planeswalker"),
            Self::Land => lower.contains("land"),
        }
    }
}

/// Sort order inside the zone drawer list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ZoneSortOrder {
    /// Preserve zone order (e.g. graveyard top-to-bottom).
    #[default]
    ZoneOrder,
    /// Sort ascending by mana value, then name.
    ManaValueAsc,
    /// Sort alphabetically by card name.
    NameAsc,
}

/// One card row rendered inside the Zone Drawer Viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneCardEntry {
    /// Stable object ID.
    pub object_id: u64,
    /// Card face name.
    pub name: String,
    /// Mana cost string.
    pub mana_cost: String,
    /// Numeric mana value.
    pub mana_value: u8,
    /// Full type line.
    pub type_line: String,
    /// Oracle rules text.
    pub oracle_text: String,
    /// Color identity tint key.
    pub color_identity: String,
    /// Owner seat index.
    pub owner_seat: u8,
    /// Zone containing this entry.
    pub zone: DrawerZoneKind,
    /// Current commander tax surcharge (`0` for non-commanders).
    pub commander_tax: u32,
}

impl ZoneCardEntry {
    /// Builds the matching [`TargetAnchor`] for click-to-target overlay integration.
    #[must_use]
    pub const fn target_anchor(&self) -> TargetAnchor {
        TargetAnchor::ZoneCard {
            seat: self.owner_seat,
            zone: self.zone.to_card_zone(),
            object_id: self.object_id,
        }
    }
}

/// Outcome of clicking a card inside the Zone Drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneCardClickOutcome {
    /// Forward the anchor to the active targeting overlay.
    SelectTarget(TargetAnchor),
    /// Select the card for tutor resolution.
    SelectTutorCard { object_id: u64, name: String },
    /// Inspect/pin the card in the Card Inspector panel.
    InspectCard { object_id: u64 },
}

/// State for the Zone Drawer Viewer with strict hidden-information redaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneDrawerState {
    /// Whether the drawer is currently open.
    pub open: bool,
    /// Local player seat index (enforces tutor-search privacy).
    pub local_seat: u8,
    /// Seat whose zone is being inspected.
    pub target_seat: u8,
    /// Currently open zone kind.
    pub active_zone: DrawerZoneKind,
    /// True strictly while a server-authorized tutor search is active for `local_seat`.
    pub tutor_search_active: bool,
    /// Case-insensitive text search across card name, type line, and oracle text.
    pub search_query: String,
    /// Active card-type tab filter.
    pub active_tab: CardTypeTab,
    /// Sorting mode.
    pub sort_order: ZoneSortOrder,
    /// Cached redacted zone contents keyed by `(seat, zone)`.
    pub contents: BTreeMap<(u8, DrawerZoneKind), Vec<ZoneCardEntry>>,
}

impl Default for ZoneDrawerState {
    fn default() -> Self {
        Self::new(0)
    }
}

impl ZoneDrawerState {
    /// Creates a closed zone drawer for `local_seat`.
    #[must_use]
    pub const fn new(local_seat: u8) -> Self {
        Self {
            open: false,
            local_seat,
            target_seat: local_seat,
            active_zone: DrawerZoneKind::Graveyard,
            tutor_search_active: false,
            search_query: String::new(),
            active_tab: CardTypeTab::All,
            sort_order: ZoneSortOrder::ZoneOrder,
            contents: BTreeMap::new(),
        }
    }

    /// Replaces the cached card list for a seat's zone while refusing unauthorized opponent
    /// library snapshots.
    pub fn set_zone_cards(
        &mut self,
        seat: u8,
        zone: DrawerZoneKind,
        cards: Vec<ZoneCardEntry>,
    ) -> Result<(), ArenaClientUxError> {
        if matches!(zone, DrawerZoneKind::LibraryTutor) && seat != self.local_seat {
            return Err(ArenaClientUxError::ZoneAccessDenied {
                reason: "Opponent library contents are strictly redacted.".to_string(),
            });
        }
        self.contents.insert((seat, zone), cards);
        Ok(())
    }

    /// Opens the drawer on `(target_seat, zone)` after checking hidden-information redaction rules.
    pub fn open_zone(
        &mut self,
        target_seat: u8,
        zone: DrawerZoneKind,
    ) -> Result<(), ArenaClientUxError> {
        if matches!(zone, DrawerZoneKind::LibraryTutor) {
            if target_seat != self.local_seat {
                return Err(ArenaClientUxError::ZoneAccessDenied {
                    reason: "Cannot inspect another player's library.".to_string(),
                });
            }
            if !self.tutor_search_active {
                return Err(ArenaClientUxError::ZoneAccessDenied {
                    reason: "Own library drawer is only available during an active tutor search."
                        .to_string(),
                });
            }
        }
        self.target_seat = target_seat;
        self.active_zone = zone;
        self.open = true;
        Ok(())
    }

    /// Begins a server-authorized tutor search and opens the local player's library drawer.
    pub fn begin_tutor_search(&mut self, library_cards: Vec<ZoneCardEntry>) {
        self.tutor_search_active = true;
        self.contents.insert(
            (self.local_seat, DrawerZoneKind::LibraryTutor),
            library_cards,
        );
        self.target_seat = self.local_seat;
        self.active_zone = DrawerZoneKind::LibraryTutor;
        self.active_tab = CardTypeTab::All;
        self.search_query.clear();
        self.open = true;
    }

    /// Ends any active tutor search and purges the cached private library view.
    pub fn end_tutor_search(&mut self) {
        self.tutor_search_active = false;
        self.contents
            .remove(&(self.local_seat, DrawerZoneKind::LibraryTutor));
        if matches!(self.active_zone, DrawerZoneKind::LibraryTutor) {
            self.open = false;
        }
    }

    /// Closes the drawer without altering public zone caches.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Returns filtered and sorted cards currently visible inside the open drawer.
    #[must_use]
    pub fn visible_cards(&self) -> Vec<&ZoneCardEntry> {
        if !self.open {
            return Vec::new();
        }
        if matches!(self.active_zone, DrawerZoneKind::LibraryTutor)
            && (self.target_seat != self.local_seat || !self.tutor_search_active)
        {
            return Vec::new();
        }
        let Some(entries) = self.contents.get(&(self.target_seat, self.active_zone)) else {
            return Vec::new();
        };
        let query = self.search_query.trim().to_ascii_lowercase();
        let mut filtered: Vec<&ZoneCardEntry> = entries
            .iter()
            .filter(|card| self.active_tab.matches_type_line(&card.type_line))
            .filter(|card| {
                if query.is_empty() {
                    return true;
                }
                card.name.to_ascii_lowercase().contains(&query)
                    || card.type_line.to_ascii_lowercase().contains(&query)
                    || card.oracle_text.to_ascii_lowercase().contains(&query)
            })
            .collect();

        match self.sort_order {
            ZoneSortOrder::ZoneOrder => {}
            ZoneSortOrder::ManaValueAsc => {
                filtered.sort_by(|a, b| {
                    a.mana_value
                        .cmp(&b.mana_value)
                        .then_with(|| a.name.cmp(&b.name))
                        .then_with(|| a.object_id.cmp(&b.object_id))
                });
            }
            ZoneSortOrder::NameAsc => {
                filtered.sort_by(|a, b| {
                    a.name
                        .cmp(&b.name)
                        .then_with(|| a.object_id.cmp(&b.object_id))
                });
            }
        }
        filtered
    }

    /// Resolves clicking a card inside the open drawer based on targeting/tutor state.
    #[must_use]
    pub fn click_card(
        &self,
        object_id: u64,
        targeting_active: bool,
    ) -> Option<ZoneCardClickOutcome> {
        let entry = self
            .visible_cards()
            .into_iter()
            .find(|c| c.object_id == object_id)?;
        if targeting_active {
            Some(ZoneCardClickOutcome::SelectTarget(entry.target_anchor()))
        } else if matches!(self.active_zone, DrawerZoneKind::LibraryTutor)
            && self.tutor_search_active
        {
            Some(ZoneCardClickOutcome::SelectTutorCard {
                object_id: entry.object_id,
                name: entry.name.clone(),
            })
        } else {
            Some(ZoneCardClickOutcome::InspectCard {
                object_id: entry.object_id,
            })
        }
    }
}
