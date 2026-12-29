//! Seat-redacted Zone Browser covering Graveyard, Exile (face-up vs. face-down),
//! and Command Zone with filtering, search, and deterministic sorting.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Zones supported by the interactive zone browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowsableZone {
    Graveyard,
    Exile,
    CommandZone,
}

impl BrowsableZone {
    /// All browsable zones in canonical order.
    pub const ALL: [Self; 3] = [Self::Graveyard, Self::Exile, Self::CommandZone];
}

/// Face orientation governing hidden-information redaction in Exile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisibilityState {
    FaceUp,
    FaceDown,
}

/// Sub-filter for the Exile zone separating face-up and face-down cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExileSubFilter {
    All,
    FaceUpOnly,
    FaceDownOnly,
}

/// Card color identity tags used for filtering and token grouping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

/// Deterministic sorting options for the zone browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneSortOrder {
    OrderEnteredDesc,
    OrderEnteredAsc,
    NameAsc,
    NameDesc,
    ManaValueAsc,
    ManaValueDesc,
    CardTypeAsc,
}

/// Authoritative card entry stored in [`ZoneBrowserState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneCardEntry {
    pub card_id: String,
    pub name: String,
    pub owner_seat: u8,
    pub zone: BrowsableZone,
    pub visibility: VisibilityState,
    pub mana_value: u32,
    pub card_type: String,
    pub subtypes: Vec<String>,
    pub colors: Vec<CardColor>,
    pub rules_tags: Vec<String>,
    pub entered_seq: u64,
    pub command_tax_casts: u32,
}

impl ZoneCardEntry {
    /// Creates a standard face-up entry.
    #[must_use]
    pub fn face_up(
        card_id: impl Into<String>,
        name: impl Into<String>,
        owner_seat: u8,
        zone: BrowsableZone,
        mana_value: u32,
        card_type: impl Into<String>,
    ) -> Self {
        Self {
            card_id: card_id.into(),
            name: name.into(),
            owner_seat,
            zone,
            visibility: VisibilityState::FaceUp,
            mana_value,
            card_type: card_type.into(),
            subtypes: Vec::new(),
            colors: Vec::new(),
            rules_tags: Vec::new(),
            entered_seq: 0,
            command_tax_casts: 0,
        }
    }

    /// Creates a face-down Exile entry (visible only to its owner).
    #[must_use]
    pub fn exile_face_down(
        card_id: impl Into<String>,
        name: impl Into<String>,
        owner_seat: u8,
        mana_value: u32,
        card_type: impl Into<String>,
    ) -> Self {
        Self {
            visibility: VisibilityState::FaceDown,
            ..Self::face_up(
                card_id,
                name,
                owner_seat,
                BrowsableZone::Exile,
                mana_value,
                card_type,
            )
        }
    }

    /// Returns `true` when this entry must be redacted for `viewer_seat`.
    #[must_use]
    pub const fn is_hidden_from(&self, viewer_seat: u8) -> bool {
        matches!(self.zone, BrowsableZone::Exile)
            && matches!(self.visibility, VisibilityState::FaceDown)
            && self.owner_seat != viewer_seat
    }
}

/// Active filter and sort parameters for [`ZoneBrowserState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneFilter {
    pub zone: BrowsableZone,
    pub seat_filter: Option<u8>,
    pub search_query: String,
    pub card_type_filter: Option<String>,
    pub color_filter: Option<CardColor>,
    pub exile_sub_filter: ExileSubFilter,
    pub sort: ZoneSortOrder,
}

impl Default for ZoneFilter {
    fn default() -> Self {
        Self {
            zone: BrowsableZone::Graveyard,
            seat_filter: None,
            search_query: String::new(),
            card_type_filter: None,
            color_filter: None,
            exile_sub_filter: ExileSubFilter::All,
            sort: ZoneSortOrder::OrderEnteredDesc,
        }
    }
}

/// Seat-redacted projection of a single zone card entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedZoneCardView {
    /// Opaque display ID. For face-down cards viewed by a non-owner, this is a
    /// synthetic placeholder (`hidden-seat{owner}-{seq}`) so IDs cannot leak card identity.
    pub display_id: String,
    pub owner_seat: u8,
    pub zone: BrowsableZone,
    pub visibility: VisibilityState,
    pub is_redacted: bool,
    pub name: Option<String>,
    pub mana_value: Option<u32>,
    pub card_type: Option<String>,
    pub subtypes: Vec<String>,
    pub colors: Vec<CardColor>,
    pub rules_tags: Vec<String>,
    pub entered_seq: u64,
    pub command_tax_casts: u32,
    pub command_tax_mana: u32,
}

impl RedactedZoneCardView {
    /// Builds a seat-safe view from an authoritative [`ZoneCardEntry`].
    #[must_use]
    pub fn from_entry(entry: &ZoneCardEntry, viewer_seat: u8) -> Self {
        let is_redacted = entry.is_hidden_from(viewer_seat);
        if is_redacted {
            Self {
                display_id: format!("hidden-seat{}-{}", entry.owner_seat, entry.entered_seq),
                owner_seat: entry.owner_seat,
                zone: entry.zone,
                visibility: entry.visibility,
                is_redacted: true,
                name: None,
                mana_value: None,
                card_type: None,
                subtypes: Vec::new(),
                colors: Vec::new(),
                rules_tags: Vec::new(),
                entered_seq: entry.entered_seq,
                command_tax_casts: 0,
                command_tax_mana: 0,
            }
        } else {
            Self {
                display_id: entry.card_id.clone(),
                owner_seat: entry.owner_seat,
                zone: entry.zone,
                visibility: entry.visibility,
                is_redacted: false,
                name: Some(entry.name.clone()),
                mana_value: Some(entry.mana_value),
                card_type: Some(entry.card_type.clone()),
                subtypes: entry.subtypes.clone(),
                colors: entry.colors.clone(),
                rules_tags: entry.rules_tags.clone(),
                entered_seq: entry.entered_seq,
                command_tax_casts: entry.command_tax_casts,
                command_tax_mana: entry.command_tax_casts.saturating_mul(2),
            }
        }
    }
}

/// Per-seat badge counts across all browsable zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatZoneSummary {
    pub seat: u8,
    pub graveyard_count: usize,
    pub exile_face_up_count: usize,
    pub exile_face_down_count: usize,
    pub command_zone_count: usize,
}

/// Materialized, seat-redacted view produced by [`ZoneBrowserState::view_for_seat`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneBrowserView {
    pub viewer_seat: u8,
    pub zone: BrowsableZone,
    pub is_open: bool,
    /// Face-up matching entries (sorted according to [`ZoneFilter::sort`]).
    pub face_up_items: Vec<RedactedZoneCardView>,
    /// Face-down matching entries (populated only for Exile; redacted for non-owners).
    pub face_down_items: Vec<RedactedZoneCardView>,
    pub total_in_zone_for_seat_filter: usize,
    pub total_matching: usize,
    pub redacted_count: usize,
    pub summary_by_seat: Vec<SeatZoneSummary>,
}

/// Stateful zone browser holding Graveyard, Exile, and Command Zone cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneBrowserState {
    pub is_open: bool,
    pub active_filter: ZoneFilter,
    pub cards: Vec<ZoneCardEntry>,
    next_seq: u64,
}

impl Default for ZoneBrowserState {
    fn default() -> Self {
        Self::new()
    }
}

impl ZoneBrowserState {
    /// Creates an empty, closed zone browser.
    #[must_use]
    pub fn new() -> Self {
        Self {
            is_open: false,
            active_filter: ZoneFilter::default(),
            cards: Vec::new(),
            next_seq: 1,
        }
    }

    /// Opens the browser on the specified zone.
    pub fn open(&mut self, zone: BrowsableZone) {
        self.is_open = true;
        self.active_filter.zone = zone;
    }

    /// Closes the browser without discarding stored cards or filters.
    pub fn close(&mut self) {
        self.is_open = false;
    }

    /// Replaces the active filter configuration.
    pub fn set_filter(&mut self, filter: ZoneFilter) {
        self.active_filter = filter;
    }

    /// Inserts a card entry, assigning a monotonic `entered_seq` when `0`.
    pub fn add_card(&mut self, mut entry: ZoneCardEntry) {
        if entry.entered_seq == 0 {
            entry.entered_seq = self.next_seq;
            self.next_seq = self.next_seq.saturating_add(1);
        } else if entry.entered_seq >= self.next_seq {
            self.next_seq = entry.entered_seq.saturating_add(1);
        }
        // Graveyard and Command Zone are always public face-up.
        if !matches!(entry.zone, BrowsableZone::Exile) {
            entry.visibility = VisibilityState::FaceUp;
        }
        self.cards.push(entry);
    }

    /// Removes a card by `card_id`, returning `true` when found.
    pub fn remove_card(&mut self, card_id: &str) -> bool {
        let before = self.cards.len();
        self.cards.retain(|c| c.card_id != card_id);
        self.cards.len() != before
    }

    /// Computes per-seat card counts across Graveyard, Exile (split), and Command Zone.
    #[must_use]
    pub fn seat_summaries(&self, seat_count: u8) -> Vec<SeatZoneSummary> {
        let mut counts: BTreeMap<u8, SeatZoneSummary> = BTreeMap::new();
        for s in 0..seat_count {
            counts.insert(
                s,
                SeatZoneSummary {
                    seat: s,
                    graveyard_count: 0,
                    exile_face_up_count: 0,
                    exile_face_down_count: 0,
                    command_zone_count: 0,
                },
            );
        }
        for card in &self.cards {
            let entry = counts.entry(card.owner_seat).or_insert(SeatZoneSummary {
                seat: card.owner_seat,
                graveyard_count: 0,
                exile_face_up_count: 0,
                exile_face_down_count: 0,
                command_zone_count: 0,
            });
            match (card.zone, card.visibility) {
                (BrowsableZone::Graveyard, _) => {
                    entry.graveyard_count = entry.graveyard_count.saturating_add(1);
                }
                (BrowsableZone::Exile, VisibilityState::FaceUp) => {
                    entry.exile_face_up_count = entry.exile_face_up_count.saturating_add(1);
                }
                (BrowsableZone::Exile, VisibilityState::FaceDown) => {
                    entry.exile_face_down_count = entry.exile_face_down_count.saturating_add(1);
                }
                (BrowsableZone::CommandZone, _) => {
                    entry.command_zone_count = entry.command_zone_count.saturating_add(1);
                }
            }
        }
        counts.into_values().collect()
    }

    /// Produces a strictly redacted, filtered, and sorted view for `viewer_seat`.
    #[must_use]
    pub fn view_for_seat(&self, viewer_seat: u8, seat_count: u8) -> ZoneBrowserView {
        let filter = &self.active_filter;
        let query_lower = filter.search_query.trim().to_ascii_lowercase();
        let type_lower = filter
            .card_type_filter
            .as_deref()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty());

        let mut total_in_zone_for_seat_filter = 0usize;
        let mut face_up_items = Vec::new();
        let mut face_down_items = Vec::new();
        let mut redacted_count = 0usize;

        for card in &self.cards {
            if card.zone != filter.zone {
                continue;
            }
            if let Some(seat) = filter.seat_filter
                && card.owner_seat != seat
            {
                continue;
            }
            total_in_zone_for_seat_filter = total_in_zone_for_seat_filter.saturating_add(1);

            if matches!(filter.zone, BrowsableZone::Exile) {
                match (filter.exile_sub_filter, card.visibility) {
                    (ExileSubFilter::FaceUpOnly, VisibilityState::FaceDown)
                    | (ExileSubFilter::FaceDownOnly, VisibilityState::FaceUp) => continue,
                    _ => {}
                }
            }

            let is_redacted = card.is_hidden_from(viewer_seat);
            let has_content_predicate =
                !query_lower.is_empty() || type_lower.is_some() || filter.color_filter.is_some();

            // Never leak face-down card identity via search, type, or color filter predicates.
            if is_redacted && has_content_predicate {
                continue;
            }

            if !is_redacted {
                if !query_lower.is_empty() && !matches_query(card, &query_lower) {
                    continue;
                }
                if let Some(ref wanted_type) = type_lower
                    && !card.card_type.to_ascii_lowercase().contains(wanted_type)
                {
                    continue;
                }
                if let Some(wanted_color) = filter.color_filter
                    && !card.colors.contains(&wanted_color)
                {
                    continue;
                }
            }

            let view = RedactedZoneCardView::from_entry(card, viewer_seat);
            if view.is_redacted {
                redacted_count = redacted_count.saturating_add(1);
            }
            match view.visibility {
                VisibilityState::FaceUp => face_up_items.push(view),
                VisibilityState::FaceDown => face_down_items.push(view),
            }
        }

        let sort = filter.sort;
        face_up_items.sort_by(|a, b| compare_views(a, b, sort));
        face_down_items.sort_by(|a, b| compare_views(a, b, sort));

        let total_matching = face_up_items.len() + face_down_items.len();

        ZoneBrowserView {
            viewer_seat,
            zone: filter.zone,
            is_open: self.is_open,
            face_up_items,
            face_down_items,
            total_in_zone_for_seat_filter,
            total_matching,
            redacted_count,
            summary_by_seat: self.seat_summaries(seat_count),
        }
    }
}

fn matches_query(card: &ZoneCardEntry, query_lower: &str) -> bool {
    if card.name.to_ascii_lowercase().contains(query_lower) {
        return true;
    }
    if card.card_type.to_ascii_lowercase().contains(query_lower) {
        return true;
    }
    if card
        .subtypes
        .iter()
        .any(|s| s.to_ascii_lowercase().contains(query_lower))
    {
        return true;
    }
    card.rules_tags
        .iter()
        .any(|t| t.to_ascii_lowercase().contains(query_lower))
}

fn compare_views(
    a: &RedactedZoneCardView,
    b: &RedactedZoneCardView,
    sort: ZoneSortOrder,
) -> Ordering {
    // Redacted entries always sort deterministically after visible entries by entered_seq
    // so sort ordering can never leak hidden names, types, or mana values.
    let base = match sort {
        ZoneSortOrder::OrderEnteredDesc => b.entered_seq.cmp(&a.entered_seq),
        ZoneSortOrder::OrderEnteredAsc => a.entered_seq.cmp(&b.entered_seq),
        ZoneSortOrder::NameAsc => match (&a.name, &b.name) {
            (Some(na), Some(nb)) => na.to_ascii_lowercase().cmp(&nb.to_ascii_lowercase()),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => a.entered_seq.cmp(&b.entered_seq),
        },
        ZoneSortOrder::NameDesc => match (&a.name, &b.name) {
            (Some(na), Some(nb)) => nb.to_ascii_lowercase().cmp(&na.to_ascii_lowercase()),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => a.entered_seq.cmp(&b.entered_seq),
        },
        ZoneSortOrder::ManaValueAsc => match (a.mana_value, b.mana_value) {
            (Some(ma), Some(mb)) => ma.cmp(&mb),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => a.entered_seq.cmp(&b.entered_seq),
        },
        ZoneSortOrder::ManaValueDesc => match (a.mana_value, b.mana_value) {
            (Some(ma), Some(mb)) => mb.cmp(&ma),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => a.entered_seq.cmp(&b.entered_seq),
        },
        ZoneSortOrder::CardTypeAsc => match (&a.card_type, &b.card_type) {
            (Some(ta), Some(tb)) => ta.to_ascii_lowercase().cmp(&tb.to_ascii_lowercase()),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => a.entered_seq.cmp(&b.entered_seq),
        },
    };
    base.then_with(|| a.entered_seq.cmp(&b.entered_seq))
        .then_with(|| a.display_id.cmp(&b.display_id))
}
