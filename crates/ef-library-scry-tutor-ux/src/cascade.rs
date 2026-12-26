//! Cascade / top-deck reveal strip modal (CR 702.85a).

use serde::{Deserialize, Serialize};

use crate::error::LibraryModalError;
use crate::types::{LibraryCard, PublicLogEvent, SeatId, ensure_unique_card_ids};

/// Player decision once Cascade hits an eligible nonland card with `MV < cascade_mv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CascadeHitChoice {
    CastWithoutPayingManaCost,
    Decline,
}

/// Current lifecycle phase of a [`CascadeRevealModal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CascadePhase {
    Revealing,
    AwaitingChoice,
    Resolved,
}

/// Outcome produced when resolving a [`CascadeRevealModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CascadeOutcome {
    pub owner_seat: SeatId,
    pub source_spell_name: String,
    pub cascade_mv: u8,
    pub choice: CascadeHitChoice,
    pub revealed_count: usize,
    pub cast_card: Option<LibraryCard>,
    /// All other exiled cards put on the bottom of the library in deterministic random order.
    pub bottom_cards: Vec<LibraryCard>,
    /// Remaining unrevealed library (top-down).
    pub remaining_library: Vec<LibraryCard>,
    pub public_log: PublicLogEvent,
}

/// Seat-redacted view of a [`CascadeRevealModal`].
///
/// Cascade exiles cards face-up (public information), while unrevealed cards
/// remaining in the library are never exposed in either owner or opponent views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CascadeRevealSeatView {
    pub owner_seat: SeatId,
    pub viewer_seat: SeatId,
    pub is_owner: bool,
    pub source_spell_name: String,
    pub cascade_mv: u8,
    pub phase: CascadePhase,
    pub revealed_strip: Vec<LibraryCard>,
    pub hit_card: Option<LibraryCard>,
    pub remaining_deck_count: usize,
    pub can_cast_hit: bool,
}

/// Interactive Cascade / top-deck reveal strip modal.
///
/// Flips cards sequentially from the top of the library until hitting a nonland
/// card with `mana_value < cascade_mv` (or exhausting the library). The player
/// may choose `CastWithoutPayingManaCost` or `Decline`; all other exiled cards
/// are placed on the bottom in deterministic Fisher-Yates random order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CascadeRevealModal {
    pub owner_seat: SeatId,
    pub source_spell_name: String,
    pub cascade_mv: u8,
    remaining_deck: Vec<LibraryCard>,
    revealed_strip: Vec<LibraryCard>,
    hit_card_id: Option<String>,
    pub phase: CascadePhase,
    shuffle_seed: u64,
}

impl CascadeRevealModal {
    /// Creates a new Cascade modal over `library_top_down` (index 0 = top card).
    pub fn new(
        owner_seat: SeatId,
        source_spell_name: impl Into<String>,
        cascade_mv: u8,
        library_top_down: Vec<LibraryCard>,
        shuffle_seed: u64,
    ) -> Result<Self, LibraryModalError> {
        ensure_unique_card_ids(&library_top_down)?;
        Ok(Self {
            owner_seat,
            source_spell_name: source_spell_name.into(),
            cascade_mv,
            remaining_deck: library_top_down,
            revealed_strip: Vec::new(),
            hit_card_id: None,
            phase: CascadePhase::Revealing,
            shuffle_seed,
        })
    }

    /// Cards exiled face-up so far, in reveal order.
    #[must_use]
    pub fn revealed_strip(&self) -> &[LibraryCard] {
        &self.revealed_strip
    }

    /// Number of unrevealed cards remaining in the library.
    #[must_use]
    pub fn remaining_deck_count(&self) -> usize {
        self.remaining_deck.len()
    }

    /// Eligible hit card, if one has been revealed.
    #[must_use]
    pub fn hit_card(&self) -> Option<&LibraryCard> {
        let hit_id = self.hit_card_id.as_deref()?;
        self.revealed_strip.iter().find(|c| c.card_id == hit_id)
    }

    /// Returns true if an eligible nonland card with `MV < cascade_mv` is awaiting choice.
    #[must_use]
    pub fn can_cast_hit(&self) -> bool {
        self.phase == CascadePhase::AwaitingChoice && self.hit_card_id.is_some()
    }

    /// Reveals the next card from the top of the library.
    ///
    /// Returns `Ok(Some(card))` if a card was flipped, or `Ok(None)` if the deck was empty.
    pub fn reveal_next(&mut self) -> Result<Option<LibraryCard>, LibraryModalError> {
        match self.phase {
            CascadePhase::Resolved => return Err(LibraryModalError::CascadeAlreadyResolved),
            CascadePhase::AwaitingChoice => return Ok(None),
            CascadePhase::Revealing => {}
        }

        if self.remaining_deck.is_empty() {
            self.phase = CascadePhase::AwaitingChoice;
            return Ok(None);
        }

        let card = self.remaining_deck.remove(0);
        let is_hit = card.is_nonland() && card.mana_value < self.cascade_mv;
        if is_hit {
            self.hit_card_id = Some(card.card_id.clone());
            self.phase = CascadePhase::AwaitingChoice;
        }
        self.revealed_strip.push(card.clone());
        if !is_hit && self.remaining_deck.is_empty() {
            self.phase = CascadePhase::AwaitingChoice;
        }
        Ok(Some(card))
    }

    /// Reveals sequentially until hitting an eligible card or exhausting the library.
    pub fn reveal_until_hit(&mut self) -> Result<Option<LibraryCard>, LibraryModalError> {
        while self.phase == CascadePhase::Revealing {
            let _ = self.reveal_next()?;
        }
        Ok(self.hit_card().cloned())
    }

    /// Resolves the Cascade trigger by casting the hit card or declining.
    ///
    /// All other exiled cards are shuffled deterministically via SplitMix64
    /// Fisher-Yates for placement on the bottom of the library.
    pub fn resolve(
        &mut self,
        choice: CascadeHitChoice,
    ) -> Result<CascadeOutcome, LibraryModalError> {
        match self.phase {
            CascadePhase::Revealing => return Err(LibraryModalError::CascadeStillRevealing),
            CascadePhase::Resolved => return Err(LibraryModalError::CascadeAlreadyResolved),
            CascadePhase::AwaitingChoice => {}
        }

        if choice == CascadeHitChoice::CastWithoutPayingManaCost && self.hit_card_id.is_none() {
            return Err(LibraryModalError::NoCascadeHit {
                cascade_mv: self.cascade_mv,
            });
        }

        let (cast_card, mut bottom_cards) = match (choice, self.hit_card_id.as_deref()) {
            (CascadeHitChoice::CastWithoutPayingManaCost, Some(hit_id)) => {
                let mut cast = None;
                let mut rest = Vec::with_capacity(self.revealed_strip.len().saturating_sub(1));
                for card in &self.revealed_strip {
                    if card.card_id == hit_id {
                        cast = Some(card.clone());
                    } else {
                        rest.push(card.clone());
                    }
                }
                (cast, rest)
            }
            _ => (None, self.revealed_strip.clone()),
        };

        let expected_revealed = self.revealed_strip.len();
        let actual_accounted = bottom_cards.len() + usize::from(cast_card.is_some());
        if actual_accounted != expected_revealed {
            return Err(LibraryModalError::ConservationViolation {
                reason: "cascade cast + bottom cards did not match revealed strip".to_owned(),
            });
        }

        deterministic_shuffle(&mut bottom_cards, self.shuffle_seed);
        self.phase = CascadePhase::Resolved;

        let message = match &cast_card {
            Some(card) => format!(
                "Seat {} cascaded from {} (MV {}): revealed {} card(s), cast {} without paying its mana cost, put {} on bottom in random order",
                self.owner_seat,
                self.source_spell_name,
                self.cascade_mv,
                expected_revealed,
                card.name,
                bottom_cards.len(),
            ),
            None => match self.hit_card() {
                Some(hit) => format!(
                    "Seat {} cascaded from {} (MV {}): revealed {} card(s), declined {}, put {} on bottom in random order",
                    self.owner_seat,
                    self.source_spell_name,
                    self.cascade_mv,
                    expected_revealed,
                    hit.name,
                    bottom_cards.len(),
                ),
                None => format!(
                    "Seat {} cascaded from {} (MV {}): revealed {} card(s) with no hit, put {} on bottom in random order",
                    self.owner_seat,
                    self.source_spell_name,
                    self.cascade_mv,
                    expected_revealed,
                    bottom_cards.len(),
                ),
            },
        };

        Ok(CascadeOutcome {
            owner_seat: self.owner_seat,
            source_spell_name: self.source_spell_name.clone(),
            cascade_mv: self.cascade_mv,
            choice,
            revealed_count: expected_revealed,
            cast_card,
            bottom_cards,
            remaining_library: self.remaining_deck.clone(),
            public_log: PublicLogEvent {
                seat: self.owner_seat,
                action_kind: "cascade_resolve".to_owned(),
                message,
            },
        })
    }

    /// Projects this modal for `viewer_seat`.
    ///
    /// Unrevealed cards in `remaining_deck` are strictly omitted for every seat.
    #[must_use]
    pub fn view_for_seat(&self, viewer_seat: SeatId) -> CascadeRevealSeatView {
        CascadeRevealSeatView {
            owner_seat: self.owner_seat,
            viewer_seat,
            is_owner: viewer_seat == self.owner_seat,
            source_spell_name: self.source_spell_name.clone(),
            cascade_mv: self.cascade_mv,
            phase: self.phase,
            revealed_strip: self.revealed_strip.clone(),
            hit_card: self.hit_card().cloned(),
            remaining_deck_count: self.remaining_deck.len(),
            can_cast_hit: self.can_cast_hit(),
        }
    }
}

/// Pure deterministic SplitMix64 Fisher-Yates shuffle (wasm32-clean, zero external crates).
fn deterministic_shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed;
    for i in (1..items.len()).rev() {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let rand = z ^ (z >> 31);
        let j = usize::try_from(rand % (i as u64 + 1)).unwrap_or(0);
        items.swap(i, j);
    }
}
