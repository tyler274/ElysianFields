//! Caster decklist sidebar with strict redaction for public live vs. authorized delayed/replay feeds.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::odds::{DeckCardCategory, DecklistEntry, SeatZoneState};

/// Redaction policy applied to the caster decklist sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecklistRedactionMode {
    /// Public view: private hand counts and identities are strictly suppressed (`in_hand == None`)
    /// so viewers cannot infer hidden cards by subtracting `remaining` from `registered`.
    RedactedPublic,
    /// Authorized caster or replay view: exposes exact `in_hand` counts and library `remaining`.
    UnredactedCaster,
}

/// Per-card line item displayed inside a seat's decklist sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarCardRow {
    /// Card name.
    pub card_name: String,
    /// Functional broadcast category.
    pub category: DeckCardCategory,
    /// Total copies registered in the decklist.
    pub total_count: u32,
    /// Total copies known to have left the library (`public_revealed + in_hand` when unredacted;
    /// strictly `public_revealed` when redacted).
    pub drawn_count: u32,
    /// Copies currently in hand; `None` in [`DecklistRedactionMode::RedactedPublic`].
    pub in_hand_count: Option<u32>,
    /// Copies remaining in the unseen pool (`total_count - drawn_count`).
    pub remaining_count: u32,
}

/// Grouped aggregate totals for a [`DeckCardCategory`] inside the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarCategoryGroup {
    /// Category represented by this group.
    pub category: DeckCardCategory,
    /// Total registered copies in this category.
    pub total_count: u32,
    /// Drawn/revealed copies in this category (respecting redaction mode).
    pub drawn_count: u32,
    /// Copies currently in hand; `None` when redacted.
    pub in_hand_count: Option<u32>,
    /// Copies remaining in the unseen pool.
    pub remaining_count: u32,
    /// Sorted card rows belonging to this category.
    pub cards: Vec<SidebarCardRow>,
}

/// Complete decklist sidebar breakdown for one seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatDecklistSidebar {
    /// Seat identifier.
    pub seat_id: u8,
    /// Redaction policy applied when constructing this sidebar.
    pub redaction_mode: DecklistRedactionMode,
    /// Total registered decklist size.
    pub total_registered: u32,
    /// Total copies accounted for in public zones (plus hand when unredacted).
    pub total_drawn: u32,
    /// Total cards currently in hand (always visible as a scalar count on the HUD).
    pub public_hand_count: u32,
    /// Total copies remaining in the unseen pool.
    pub total_remaining: u32,
    /// Category-grouped card rows sorted deterministically.
    pub groups: Vec<SidebarCategoryGroup>,
}

impl SeatDecklistSidebar {
    /// Looks up a single card row by exact name.
    #[must_use]
    pub fn find_card(&self, card_name: &str) -> Option<&SidebarCardRow> {
        self.groups
            .iter()
            .flat_map(|g| g.cards.iter())
            .find(|c| c.card_name == card_name)
    }

    /// Returns `true` if any card row reveals an `in_hand_count`.
    #[must_use]
    pub fn exposes_hand_identities(&self) -> bool {
        self.groups
            .iter()
            .flat_map(|g| g.cards.iter())
            .any(|c| c.in_hand_count.is_some())
    }
}

/// Builds a deterministic [`SeatDecklistSidebar`] respecting the configured [`DecklistRedactionMode`].
#[must_use]
pub fn build_decklist_sidebar(
    seat_id: u8,
    decklist: &[DecklistEntry],
    zones: &SeatZoneState,
    mode: DecklistRedactionMode,
) -> SeatDecklistSidebar {
    let reveal_hand = matches!(mode, DecklistRedactionMode::UnredactedCaster);

    let mut grouped: BTreeMap<DeckCardCategory, Vec<SidebarCardRow>> = BTreeMap::new();
    let mut total_registered: u32 = 0;
    let mut total_drawn: u32 = 0;
    let mut total_remaining: u32 = 0;

    let mut sorted_entries: Vec<&DecklistEntry> = decklist.iter().collect();
    sorted_entries.sort_by(|a, b| a.card_name.cmp(&b.card_name));

    for entry in sorted_entries {
        let public = zones
            .public_revealed
            .get(&entry.card_name)
            .copied()
            .unwrap_or(0);
        let hand_opt = if reveal_hand {
            Some(
                zones
                    .private_hand
                    .get(&entry.card_name)
                    .copied()
                    .unwrap_or(0),
            )
        } else {
            None
        };
        let drawn = public
            .saturating_add(hand_opt.unwrap_or(0))
            .min(entry.registered_count);
        let remaining = entry.registered_count.saturating_sub(drawn);

        total_registered = total_registered.saturating_add(entry.registered_count);
        total_drawn = total_drawn.saturating_add(drawn);
        total_remaining = total_remaining.saturating_add(remaining);

        grouped
            .entry(entry.category.clone())
            .or_default()
            .push(SidebarCardRow {
                card_name: entry.card_name.clone(),
                category: entry.category.clone(),
                total_count: entry.registered_count,
                drawn_count: drawn,
                in_hand_count: hand_opt,
                remaining_count: remaining,
            });
    }

    let groups = grouped
        .into_iter()
        .map(|(category, cards)| {
            let cat_total: u32 = cards
                .iter()
                .map(|c| c.total_count)
                .fold(0u32, u32::saturating_add);
            let cat_drawn: u32 = cards
                .iter()
                .map(|c| c.drawn_count)
                .fold(0u32, u32::saturating_add);
            let cat_remaining: u32 = cards
                .iter()
                .map(|c| c.remaining_count)
                .fold(0u32, u32::saturating_add);
            let cat_hand = if reveal_hand {
                Some(
                    cards
                        .iter()
                        .filter_map(|c| c.in_hand_count)
                        .fold(0u32, u32::saturating_add),
                )
            } else {
                None
            };
            SidebarCategoryGroup {
                category,
                total_count: cat_total,
                drawn_count: cat_drawn,
                in_hand_count: cat_hand,
                remaining_count: cat_remaining,
                cards,
            }
        })
        .collect();

    SeatDecklistSidebar {
        seat_id,
        redaction_mode: mode,
        total_registered,
        total_drawn,
        public_hand_count: zones.hand_count,
        total_remaining,
        groups,
    }
}
