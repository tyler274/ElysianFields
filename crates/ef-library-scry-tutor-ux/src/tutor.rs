//! Interactive searchable Tutor modal with CR 701.19b FailToFind and auto-shuffle tracking.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::LibraryModalError;
use crate::types::{
    CardColor, CardType, LibraryCard, PublicLogEvent, SeatId, ensure_unique_card_ids,
};

/// Legal-target characteristic predicate for a library search effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TutorPredicate {
    /// Unconstrained search (e.g. Demonic Tutor). Does NOT permit fail-to-find on non-empty library.
    AnyCard,
    /// Basic land card (e.g. Evolving Wilds, Cultivate).
    BasicLand,
    /// Card matching a specific card type.
    CardTypeIs { card_type: CardType },
    /// Card with mana value less than or equal to `max_mv`.
    MaxManaValue { max_mv: u8 },
    /// Card matching both a card type and a maximum mana value (e.g. Neoform/Green Sun's Zenith).
    TypeAndMaxManaValue { card_type: CardType, max_mv: u8 },
    /// Card of a specific color.
    ColorIs { color: CardColor },
    /// Card containing a specific subtype (case-insensitive).
    SubtypeIs { subtype: String },
    /// Exact card name match (case-insensitive).
    NamedCard { name: String },
}

impl TutorPredicate {
    /// Returns true if the search specifies a stated quality (CR 701.19b allows FailToFind).
    #[must_use]
    pub const fn is_constrained(&self) -> bool {
        !matches!(self, Self::AnyCard)
    }

    /// Evaluates whether `card` is a legal target for this search predicate.
    #[must_use]
    pub fn matches(&self, card: &LibraryCard) -> bool {
        match self {
            Self::AnyCard => true,
            Self::BasicLand => card.is_basic_land(),
            Self::CardTypeIs { card_type } => card.has_type(*card_type),
            Self::MaxManaValue { max_mv } => card.mana_value <= *max_mv,
            Self::TypeAndMaxManaValue { card_type, max_mv } => {
                card.has_type(*card_type) && card.mana_value <= *max_mv
            }
            Self::ColorIs { color } => card.has_color(*color),
            Self::SubtypeIs { subtype } => {
                let needle = subtype.to_ascii_lowercase();
                card.subtypes
                    .iter()
                    .any(|s| s.to_ascii_lowercase() == needle)
            }
            Self::NamedCard { name } => card.name.eq_ignore_ascii_case(name),
        }
    }

    /// Human-readable label shown in UI headers and opponent logs.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::AnyCard => "Any card".to_owned(),
            Self::BasicLand => "Basic land".to_owned(),
            Self::CardTypeIs { card_type } => card_type.label().to_owned(),
            Self::MaxManaValue { max_mv } => format!("Mana value <= {max_mv}"),
            Self::TypeAndMaxManaValue { card_type, max_mv } => {
                format!("{} with MV <= {max_mv}", card_type.label())
            }
            Self::ColorIs { color } => format!("{color:?} card"),
            Self::SubtypeIs { subtype } => format!("{subtype} card"),
            Self::NamedCard { name } => format!("Card named \"{name}\""),
        }
    }
}

/// Sort mode for tutor candidate rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TutorSortOrder {
    #[default]
    ManaValueAsc,
    ManaValueDesc,
    NameAsc,
    LibraryOrder,
}

/// Destination zone where tutored card(s) go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TutorDestination {
    Hand,
    BattlefieldTapped,
    BattlefieldUntapped,
    TopOfLibrary,
    Graveyard,
}

impl TutorDestination {
    #[must_use]
    const fn phrase(self) -> &'static str {
        match self {
            Self::Hand => "into hand",
            Self::BattlefieldTapped => "onto the battlefield tapped",
            Self::BattlefieldUntapped => "onto the battlefield",
            Self::TopOfLibrary => "on top of library",
            Self::Graveyard => "into graveyard",
        }
    }
}

/// Active search/filter/sort settings inside [`TutorSearchModal`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TutorFilterState {
    pub search_text: String,
    pub type_tab: Option<CardType>,
    pub color_filter: Option<CardColor>,
    pub only_legal_targets: bool,
    pub sort_order: TutorSortOrder,
}

/// Single candidate row rendered to the searching player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorCandidateView {
    pub card: LibraryCard,
    pub library_index: usize,
    pub is_legal_target: bool,
    pub is_selected: bool,
}

/// Outcome returned when committing a [`TutorSearchModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorOutcome {
    pub owner_seat: SeatId,
    pub destination: TutorDestination,
    pub selected_cards: Vec<LibraryCard>,
    pub revealed_cards: Vec<LibraryCard>,
    pub remaining_library: Vec<LibraryCard>,
    pub failed_to_find: bool,
    pub requires_shuffle: bool,
    pub public_log: PublicLogEvent,
}

/// Whether tutored cards must be revealed to opponents upon commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TutorRevealPolicy {
    KeepHidden,
    RevealToOpponents,
}

/// Seat-redacted view of a [`TutorSearchModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorSearchSeatView {
    pub owner_seat: SeatId,
    pub viewer_seat: SeatId,
    pub is_owner: bool,
    pub source_effect: String,
    pub predicate_label: String,
    pub destination: TutorDestination,
    pub library_size: usize,
    pub reveal_policy: TutorRevealPolicy,
    pub requires_shuffle: bool,
    pub can_fail_to_find: bool,
    pub max_picks: usize,
    pub filter: Option<TutorFilterState>,
    /// Populated only for `owner_seat`; always empty for opponents.
    pub candidates: Vec<TutorCandidateView>,
    /// Populated only for `owner_seat`; always empty for opponents.
    pub selected_card_ids: Vec<String>,
}

/// Interactive searchable Tutor modal.
///
/// Supports text search, card-type tabs, color filter, CMC/name sorting, legal-target
/// enforcement, CR 701.19b `FailToFind` for constrained searches, reveal-to-opponents
/// tracking, and automatic `requires_shuffle: true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorSearchModal {
    pub owner_seat: SeatId,
    pub source_effect: String,
    library_cards: Vec<LibraryCard>,
    pub predicate: TutorPredicate,
    pub destination: TutorDestination,
    pub reveal_to_opponents: bool,
    pub requires_shuffle: bool,
    pub max_picks: usize,
    pub filter: TutorFilterState,
    selected_card_ids: Vec<String>,
}

impl TutorSearchModal {
    /// Creates a new single-pick Tutor modal with `requires_shuffle = true`.
    pub fn new(
        owner_seat: SeatId,
        source_effect: impl Into<String>,
        library_cards: Vec<LibraryCard>,
        predicate: TutorPredicate,
        destination: TutorDestination,
        reveal_to_opponents: bool,
    ) -> Result<Self, LibraryModalError> {
        ensure_unique_card_ids(&library_cards)?;
        Ok(Self {
            owner_seat,
            source_effect: source_effect.into(),
            library_cards,
            predicate,
            destination,
            reveal_to_opponents,
            requires_shuffle: true,
            max_picks: 1,
            filter: TutorFilterState::default(),
            selected_card_ids: Vec::new(),
        })
    }

    /// Overrides maximum pick count (e.g. Cultivate/Kodama's Reach searching for 2 basic lands).
    #[must_use]
    pub fn with_max_picks(mut self, max_picks: usize) -> Self {
        self.max_picks = max_picks.max(1);
        self
    }

    /// Returns the total number of cards in the searched library.
    #[must_use]
    pub fn library_size(&self) -> usize {
        self.library_cards.len()
    }

    /// Currently selected card IDs.
    #[must_use]
    pub fn selected_card_ids(&self) -> &[String] {
        &self.selected_card_ids
    }

    /// CR 701.19b: players may fail to find when searching a hidden zone for a stated quality,
    /// or trivially when the library is empty.
    #[must_use]
    pub fn can_fail_to_find(&self) -> bool {
        self.predicate.is_constrained() || self.library_cards.is_empty()
    }

    /// Sets the free-text search query.
    pub fn set_search_text(&mut self, text: impl Into<String>) {
        self.filter.search_text = text.into();
    }

    /// Selects or clears a card-type filter tab.
    pub fn set_type_tab(&mut self, tab: Option<CardType>) {
        self.filter.type_tab = tab;
    }

    /// Selects or clears a color filter.
    pub fn set_color_filter(&mut self, color: Option<CardColor>) {
        self.filter.color_filter = color;
    }

    /// Changes candidate sorting order.
    pub fn set_sort_order(&mut self, sort_order: TutorSortOrder) {
        self.filter.sort_order = sort_order;
    }

    /// Toggles whether illegal targets are hidden from the candidate list.
    pub fn set_only_legal_targets(&mut self, only_legal: bool) {
        self.filter.only_legal_targets = only_legal;
    }

    /// Resets all search/filter controls while preserving sort order.
    pub fn clear_filters(&mut self) {
        self.filter.search_text.clear();
        self.filter.type_tab = None;
        self.filter.color_filter = None;
        self.filter.only_legal_targets = false;
    }

    /// Returns filtered and sorted candidate rows for the searching player.
    #[must_use]
    pub fn filtered_entries(&self) -> Vec<TutorCandidateView> {
        let mut rows: Vec<TutorCandidateView> = self
            .library_cards
            .iter()
            .enumerate()
            .filter_map(|(library_index, card)| {
                let is_legal_target = self.predicate.matches(card);
                if self.filter.only_legal_targets && !is_legal_target {
                    return None;
                }
                if let Some(tab) = self.filter.type_tab
                    && !card.has_type(tab)
                {
                    return None;
                }
                if let Some(color) = self.filter.color_filter
                    && !card.has_color(color)
                {
                    return None;
                }
                if !card.matches_text(&self.filter.search_text) {
                    return None;
                }
                let is_selected = self.selected_card_ids.iter().any(|id| id == &card.card_id);
                Some(TutorCandidateView {
                    card: card.clone(),
                    library_index,
                    is_legal_target,
                    is_selected,
                })
            })
            .collect();

        match self.filter.sort_order {
            TutorSortOrder::ManaValueAsc => {
                rows.sort_by(|a, b| {
                    a.card
                        .mana_value
                        .cmp(&b.card.mana_value)
                        .then_with(|| a.card.name.cmp(&b.card.name))
                        .then_with(|| a.card.card_id.cmp(&b.card.card_id))
                });
            }
            TutorSortOrder::ManaValueDesc => {
                rows.sort_by(|a, b| {
                    b.card
                        .mana_value
                        .cmp(&a.card.mana_value)
                        .then_with(|| a.card.name.cmp(&b.card.name))
                        .then_with(|| a.card.card_id.cmp(&b.card.card_id))
                });
            }
            TutorSortOrder::NameAsc => {
                rows.sort_by(|a, b| {
                    a.card
                        .name
                        .cmp(&b.card.name)
                        .then_with(|| a.card.card_id.cmp(&b.card.card_id))
                });
            }
            TutorSortOrder::LibraryOrder => {
                rows.sort_by_key(|row| row.library_index);
            }
        }

        rows
    }

    /// Selects a card from the library after verifying it exists and satisfies the predicate.
    pub fn select_card(&mut self, card_id: &str) -> Result<(), LibraryModalError> {
        let card = self
            .library_cards
            .iter()
            .find(|c| c.card_id == card_id)
            .ok_or_else(|| LibraryModalError::CardNotFound {
                card_id: card_id.to_owned(),
            })?;

        if !self.predicate.matches(card) {
            return Err(LibraryModalError::IllegalTutorTarget {
                card_id: card_id.to_owned(),
                predicate_label: self.predicate.label(),
            });
        }

        if self.selected_card_ids.iter().any(|id| id == card_id) {
            return Ok(());
        }

        if self.max_picks == 1 {
            self.selected_card_ids.clear();
            self.selected_card_ids.push(card_id.to_owned());
            return Ok(());
        }

        if self.selected_card_ids.len() >= self.max_picks {
            return Err(LibraryModalError::TutorPickLimitExceeded {
                max_picks: self.max_picks,
            });
        }
        self.selected_card_ids.push(card_id.to_owned());
        Ok(())
    }

    /// Clears current selection.
    pub fn clear_selection(&mut self) {
        self.selected_card_ids.clear();
    }

    /// Commits the selected card(s) and produces a deterministic outcome + shuffle flag.
    pub fn commit_pick(&self) -> Result<TutorOutcome, LibraryModalError> {
        if self.selected_card_ids.is_empty() {
            return Err(LibraryModalError::NoTutorSelection);
        }
        if self.selected_card_ids.len() > self.max_picks {
            return Err(LibraryModalError::TutorPickLimitExceeded {
                max_picks: self.max_picks,
            });
        }

        let selected_set: BTreeSet<&str> =
            self.selected_card_ids.iter().map(String::as_str).collect();

        let mut selected_cards = Vec::with_capacity(self.selected_card_ids.len());
        for id in &self.selected_card_ids {
            let card = self
                .library_cards
                .iter()
                .find(|c| c.card_id == *id)
                .ok_or_else(|| LibraryModalError::CardNotFound {
                    card_id: id.clone(),
                })?;
            if !self.predicate.matches(card) {
                return Err(LibraryModalError::IllegalTutorTarget {
                    card_id: id.clone(),
                    predicate_label: self.predicate.label(),
                });
            }
            selected_cards.push(card.clone());
        }

        let remaining_library: Vec<LibraryCard> = self
            .library_cards
            .iter()
            .filter(|c| !selected_set.contains(c.card_id.as_str()))
            .cloned()
            .collect();

        if selected_cards.len() + remaining_library.len() != self.library_cards.len() {
            return Err(LibraryModalError::ConservationViolation {
                reason: "tutor pick + remaining library did not match original library size"
                    .to_owned(),
            });
        }

        let revealed_cards = if self.reveal_to_opponents {
            selected_cards.clone()
        } else {
            Vec::new()
        };

        let message = if self.reveal_to_opponents {
            let names: Vec<&str> = revealed_cards.iter().map(|c| c.name.as_str()).collect();
            format!(
                "Seat {} searched their library, revealed {}, put {} {}, and shuffled",
                self.owner_seat,
                names.join(", "),
                if names.len() == 1 { "it" } else { "them" },
                self.destination.phrase(),
            )
        } else {
            format!(
                "Seat {} searched their library, put {} card(s) {}, and shuffled",
                self.owner_seat,
                selected_cards.len(),
                self.destination.phrase(),
            )
        };

        Ok(TutorOutcome {
            owner_seat: self.owner_seat,
            destination: self.destination,
            selected_cards,
            revealed_cards,
            remaining_library,
            failed_to_find: false,
            requires_shuffle: true,
            public_log: PublicLogEvent {
                seat: self.owner_seat,
                action_kind: "tutor_commit".to_owned(),
                message,
            },
        })
    }

    /// Commits a CR 701.19b FailToFind result.
    ///
    /// Rejected when the search predicate is unconstrained (`AnyCard`) and the library is non-empty.
    pub fn commit_fail_to_find(&self) -> Result<TutorOutcome, LibraryModalError> {
        if !self.can_fail_to_find() {
            return Err(LibraryModalError::FailToFindNotAllowed);
        }

        let message = format!(
            "Seat {} searched their library for {}, failed to find a card, and shuffled",
            self.owner_seat,
            self.predicate.label(),
        );

        Ok(TutorOutcome {
            owner_seat: self.owner_seat,
            destination: self.destination,
            selected_cards: Vec::new(),
            revealed_cards: Vec::new(),
            remaining_library: self.library_cards.clone(),
            failed_to_find: true,
            requires_shuffle: true,
            public_log: PublicLogEvent {
                seat: self.owner_seat,
                action_kind: "tutor_fail_to_find".to_owned(),
                message,
            },
        })
    }

    /// Projects this modal for `viewer_seat`.
    ///
    /// Opponents NEVER see library contents, candidate names, or selected card IDs.
    #[must_use]
    pub fn view_for_seat(&self, viewer_seat: SeatId) -> TutorSearchSeatView {
        let is_owner = viewer_seat == self.owner_seat;
        TutorSearchSeatView {
            owner_seat: self.owner_seat,
            viewer_seat,
            is_owner,
            source_effect: self.source_effect.clone(),
            predicate_label: self.predicate.label(),
            destination: self.destination,
            library_size: self.library_cards.len(),
            reveal_policy: if self.reveal_to_opponents {
                TutorRevealPolicy::RevealToOpponents
            } else {
                TutorRevealPolicy::KeepHidden
            },
            requires_shuffle: self.requires_shuffle,
            can_fail_to_find: self.can_fail_to_find(),
            max_picks: self.max_picks,
            filter: if is_owner {
                Some(self.filter.clone())
            } else {
                None
            },
            candidates: if is_owner {
                self.filtered_entries()
            } else {
                Vec::new()
            },
            selected_card_ids: if is_owner {
                self.selected_card_ids.clone()
            } else {
                Vec::new()
            },
        }
    }
}
