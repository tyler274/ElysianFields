//! Exact overflow-safe hypergeometric distribution engine and public-information
//! opponent deck/interaction tracker.
//!
//! All probabilities are returned as deterministic integer basis points (`0..=10_000`,
//! where `10_000 == 100.0%`) computed using exact arbitrary-precision unsigned integer
//! combinatorics with zero floating-point math, zero `NaN`/`Inf`, zero `unsafe`, and
//! full `wasm32-unknown-unknown` portability.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use ef_mtg_rules::{ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

/// Basis-point scale (`10_000 == 100.0%`).
pub const BPS_SCALE: u32 = 10_000;

/// Default estimated library size for a Commander opponent before opening-hand tracking.
pub const DEFAULT_COMMANDER_DECK_SIZE: u32 = 99;

/// Default prior interaction spell count in an unknown Commander opponent's deck.
pub const DEFAULT_COMMANDER_INTERACTION_PRIOR: u32 = 12;

/// High-level functional category for deck-odds tracking and overlay grouping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardCategory {
    /// Mana-producing land card.
    Land,
    /// Targeted removal or board wipe answering threats.
    Removal,
    /// Non-land mana acceleration (mana rocks, dorks, land ramp).
    Ramp,
    /// Proactive win condition or combat threat.
    Threat,
    /// Card draw, selection, or filtering engine.
    Draw,
    /// Stack/instant-speed interaction (counters, flash answers, protection).
    Interaction,
    /// Card designated as a situational out for the current board state.
    Out,
}

impl CardCategory {
    /// All seven canonical categories in deterministic display order.
    pub const ALL: [Self; 7] = [
        Self::Land,
        Self::Removal,
        Self::Ramp,
        Self::Threat,
        Self::Draw,
        Self::Interaction,
        Self::Out,
    ];

    /// Pure-ASCII display label for UI overlays and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Land => "Lands",
            Self::Removal => "Removal",
            Self::Ramp => "Ramp",
            Self::Threat => "Threats",
            Self::Draw => "Draw",
            Self::Interaction => "Interaction",
            Self::Out => "Outs",
        }
    }
}

/// Strictly public zone from which an opponent's card was legally observed.
///
/// Intentionally omits `Hand` and `Library` variants so hidden opponent information
/// cannot be injected into [`OpponentSeenTracker`] at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicZoneSource {
    /// Public battlefield permanent.
    Battlefield,
    /// Public graveyard card.
    Graveyard,
    /// Public face-up exile card.
    Exile,
    /// Public command zone card (commander, emblem, companion).
    CommandZone,
    /// Public spell currently on the stack.
    Stack,
    /// Explicitly revealed card (tutor reveal, miracle, clash, etc.).
    Revealed,
}

/// Mirror of `ef_format_ruleset_engine::DecklistVisibility` for bot/odds tracking.
///
/// Maps 1:1 (`Closed` default vs `Open`) without introducing a cross-crate dependency
/// from `ef-mtg-bot-ai` to the ruleset engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecklistVisibilityMode {
    /// Default closed-decklist mode: bots may observe only public zones.
    #[default]
    Closed,
    /// Explicit open-decklist mode: total registered copies are known, while draw order
    /// and hidden hand contents remain strictly excluded.
    Open,
}

/// Known card entry supplied to [`OpponentSeenTracker::from_open_decklist`] in `Open` mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenDecklistCard {
    /// Pure-ASCII card display name.
    pub card_name: String,
    /// Total registered copies in the opponent's deck.
    pub total_copies: u32,
    /// Primary functional category.
    pub category: CardCategory,
}

/// Aggregated hypergeometric draw odds for a single [`CardCategory`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryOdds {
    /// Functional card category.
    pub category: CardCategory,
    /// Remaining copies in library matching this category.
    pub remaining_count: u32,
    /// Exact probability (bps) of drawing at least 1 in the next card.
    pub draw_one_bps: u32,
    /// Exact probability (bps) of drawing at least 1 in the next 3 cards.
    pub next_three_bps: u32,
    /// Exact probability (bps) of drawing at least 1 in the next 5 cards.
    pub next_five_bps: u32,
}

/// Per-card remaining-deck odds row suitable for companion overlays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardOddsEntry {
    /// Pure-ASCII card name.
    pub card_name: String,
    /// Remaining copies in the player's library.
    pub copies_remaining: u32,
    /// Assigned functional categories.
    pub categories: Vec<CardCategory>,
    /// Exact probability (bps) of drawing at least 1 copy on the next draw.
    pub draw_one_bps: u32,
    /// Exact probability (bps) of drawing at least 1 copy in the next 3 draws.
    pub next_three_bps: u32,
}

/// Complete snapshot of remaining-deck hypergeometric draw odds for one player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckOddsSnapshot {
    /// Total cards remaining in the player's library.
    pub remaining_library: u32,
    /// Remaining card rows sorted deterministically by descending `copies_remaining`, then name.
    pub cards: Vec<CardOddsEntry>,
    /// Category-level odds in [`CardCategory::ALL`] order.
    pub categories: Vec<CategoryOdds>,
}

impl DeckOddsSnapshot {
    /// Builds a [`DeckOddsSnapshot`] from remaining library count and `(name, copies, categories)` tuples.
    #[must_use]
    pub fn from_remaining(
        remaining_library: u32,
        entries: Vec<(String, u32, Vec<CardCategory>)>,
    ) -> Self {
        let mut category_counts: BTreeMap<CardCategory, u32> = BTreeMap::new();
        for cat in CardCategory::ALL {
            category_counts.insert(cat, 0);
        }

        let mut cards = Vec::with_capacity(entries.len());
        for (card_name, copies_remaining, mut cats) in entries {
            cats.sort();
            cats.dedup();
            for &cat in &cats {
                if let Some(count) = category_counts.get_mut(&cat) {
                    *count = count.saturating_add(copies_remaining);
                }
            }
            cards.push(CardOddsEntry {
                card_name,
                copies_remaining,
                categories: cats,
                draw_one_bps: next_n_draws_odds_bps(remaining_library, copies_remaining, 1),
                next_three_bps: next_n_draws_odds_bps(remaining_library, copies_remaining, 3),
            });
        }

        cards.sort_by(|left, right| {
            right
                .copies_remaining
                .cmp(&left.copies_remaining)
                .then_with(|| left.card_name.cmp(&right.card_name))
        });

        let categories = CardCategory::ALL
            .iter()
            .map(|&category| {
                let remaining_count = category_counts
                    .get(&category)
                    .copied()
                    .unwrap_or(0)
                    .min(remaining_library);
                CategoryOdds {
                    category,
                    remaining_count,
                    draw_one_bps: next_n_draws_odds_bps(remaining_library, remaining_count, 1),
                    next_three_bps: next_n_draws_odds_bps(remaining_library, remaining_count, 3),
                    next_five_bps: next_n_draws_odds_bps(remaining_library, remaining_count, 5),
                }
            })
            .collect();

        Self {
            remaining_library,
            cards,
            categories,
        }
    }

    /// Returns precomputed odds for `category`, if present.
    #[must_use]
    pub fn category_odds(&self, category: CardCategory) -> Option<&CategoryOdds> {
        self.categories.iter().find(|c| c.category == category)
    }

    /// Computes exact probability (bps) of drawing at least one [`CardCategory::Out`] card
    /// within the next `draws` cards.
    #[must_use]
    pub fn outs_odds_bps(&self, draws: u32) -> u32 {
        let outs = self
            .category_odds(CardCategory::Out)
            .map_or(0, |c| c.remaining_count);
        next_n_draws_odds_bps(self.remaining_library, outs, draws)
    }
}

/// Publicly observed card record for one opponent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenCardRecord {
    /// Card display name.
    pub card_name: String,
    /// Last public zone in which the card was observed.
    pub zone: PublicZoneSource,
    /// Primary functional category.
    pub category: CardCategory,
    /// Distinct public object count observed.
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct OpponentDeckPrior {
    estimated_deck_size: u32,
    prior_interaction_count: u32,
}

impl Default for OpponentDeckPrior {
    fn default() -> Self {
        Self {
            estimated_deck_size: DEFAULT_COMMANDER_DECK_SIZE,
            prior_interaction_count: DEFAULT_COMMANDER_INTERACTION_PRIOR,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct TrackedPublicObject {
    card_name: String,
    zone: PublicZoneSource,
    category: CardCategory,
}

/// Strictly public-information tracker of opponent seen cards and remaining interaction.
///
/// In default [`DecklistVisibilityMode::Closed`] mode, tracks only cards observed in
/// [`PublicZoneSource`] zones (battlefield, graveyard, exile, command zone, stack, or
/// explicitly revealed). Cards tracked with an [`ObjectId`] are deduplicated across zone
/// transitions so moving `Stack -> Battlefield -> Graveyard` never double-counts.
///
/// In explicit [`DecklistVisibilityMode::Open`] mode via [`Self::from_open_decklist`],
/// registered total copy counts are also retained to compute exact remaining unplayed copies
/// (`known_total - publicly_seen`), while draw order and hand contents remain strictly hidden.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentSeenTracker {
    #[serde(default)]
    visibility: DecklistVisibilityMode,
    priors: BTreeMap<PlayerId, OpponentDeckPrior>,
    objects_by_seat: BTreeMap<PlayerId, BTreeMap<ObjectId, TrackedPublicObject>>,
    anonymous_by_seat: BTreeMap<PlayerId, Vec<SeenCardRecord>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    open_decklists: BTreeMap<PlayerId, Vec<OpenDecklistCard>>,
}

impl OpponentSeenTracker {
    /// Creates an empty tracker in [`DecklistVisibilityMode::Closed`] mode with default
    /// Commander deck priors. Hidden opponent decklists cannot be supplied here.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a tracker governed by `visibility`.
    ///
    /// Fails closed: when `visibility` is [`DecklistVisibilityMode::Closed`], `open_cards` is
    /// discarded completely so hidden opponent decklists never leak into tracking or odds.
    /// When `visibility` is [`DecklistVisibilityMode::Open`], exact registered copy totals
    /// are stored to compute remaining unplayed copies (`known_total - publicly_seen`), with
    /// zero draw-order or hand-content information.
    #[must_use]
    pub fn from_open_decklist(
        visibility: DecklistVisibilityMode,
        opponent: PlayerId,
        open_cards: &[OpenDecklistCard],
    ) -> Self {
        let mut tracker = Self::new();
        tracker.visibility = visibility;
        if visibility != DecklistVisibilityMode::Open {
            return tracker;
        }

        let mut aggregated: BTreeMap<(String, CardCategory), u32> = BTreeMap::new();
        for entry in open_cards {
            if entry.total_copies == 0 {
                continue;
            }
            let key = (entry.card_name.trim().to_owned(), entry.category);
            if key.0.is_empty() {
                continue;
            }
            aggregated
                .entry(key)
                .and_modify(|count| *count = count.saturating_add(entry.total_copies))
                .or_insert(entry.total_copies);
        }

        let normalized: Vec<OpenDecklistCard> = aggregated
            .into_iter()
            .map(|((card_name, category), total_copies)| OpenDecklistCard {
                card_name,
                total_copies,
                category,
            })
            .collect();

        let total_cards = normalized
            .iter()
            .map(|c| c.total_copies)
            .fold(0u32, u32::saturating_add);
        let total_interaction = normalized
            .iter()
            .filter(|c| {
                matches!(
                    c.category,
                    CardCategory::Interaction | CardCategory::Removal
                )
            })
            .map(|c| c.total_copies)
            .fold(0u32, u32::saturating_add);

        if total_cards > 0 {
            tracker.set_deck_prior(opponent, total_cards, total_interaction);
        }
        if !normalized.is_empty() {
            tracker.open_decklists.insert(opponent, normalized);
        }
        tracker
    }

    /// Returns the visibility mode governing this tracker.
    #[must_use]
    pub const fn visibility(&self) -> DecklistVisibilityMode {
        self.visibility
    }

    /// Returns the exact remaining unplayed copies (`known_total - publicly_seen`) for
    /// `card_name` in `opponent`'s deck, or `None` when in `Closed` mode or when no open
    /// decklist containing `card_name` is registered for `opponent`.
    #[must_use]
    pub fn remaining_unplayed_copies(&self, opponent: PlayerId, card_name: &str) -> Option<u32> {
        if self.visibility != DecklistVisibilityMode::Open {
            return None;
        }
        let open = self.open_decklists.get(&opponent)?;
        let needle = card_name.trim().to_ascii_lowercase();
        let mut known_total = 0u32;
        let mut found = false;
        for entry in open {
            if entry.card_name.trim().to_ascii_lowercase() == needle {
                found = true;
                known_total = known_total.saturating_add(entry.total_copies);
            }
        }
        if !found {
            return None;
        }
        let seen = self.seen_copies_of(opponent, &needle);
        Some(known_total.saturating_sub(seen))
    }

    /// Returns the remaining unplayed open-decklist snapshot for `opponent`, or `None` when
    /// in `Closed` mode or when no open decklist is registered for `opponent`.
    #[must_use]
    pub fn open_remaining_decklist(&self, opponent: PlayerId) -> Option<Vec<OpenDecklistCard>> {
        if self.visibility != DecklistVisibilityMode::Open {
            return None;
        }
        let open = self.open_decklists.get(&opponent)?;
        let mut remaining = Vec::with_capacity(open.len());
        let mut seen_budget_by_name: BTreeMap<String, u32> = BTreeMap::new();
        for entry in open {
            let key = entry.card_name.trim().to_ascii_lowercase();
            let remaining_seen = seen_budget_by_name
                .entry(key.clone())
                .or_insert_with(|| self.seen_copies_of(opponent, &key));
            let deducted = (*remaining_seen).min(entry.total_copies);
            *remaining_seen = remaining_seen.saturating_sub(deducted);
            remaining.push(OpenDecklistCard {
                card_name: entry.card_name.clone(),
                total_copies: entry.total_copies.saturating_sub(deducted),
                category: entry.category,
            });
        }
        Some(remaining)
    }

    fn seen_copies_of(&self, opponent: PlayerId, normalized_name: &str) -> u32 {
        let obj_count = self.objects_by_seat.get(&opponent).map_or(0u32, |m| {
            u32::try_from(
                m.values()
                    .filter(|o| o.card_name.trim().to_ascii_lowercase() == normalized_name)
                    .count(),
            )
            .unwrap_or(u32::MAX)
        });
        let anon_count = self.anonymous_by_seat.get(&opponent).map_or(0u32, |v| {
            v.iter()
                .filter(|r| r.card_name.trim().to_ascii_lowercase() == normalized_name)
                .map(|r| r.quantity)
                .fold(0u32, u32::saturating_add)
        });
        obj_count.saturating_add(anon_count)
    }

    /// Configures estimated deck size and prior interaction count for `opponent`.
    pub fn set_deck_prior(
        &mut self,
        opponent: PlayerId,
        estimated_deck_size: u32,
        prior_interaction_count: u32,
    ) {
        self.priors.insert(
            opponent,
            OpponentDeckPrior {
                estimated_deck_size,
                prior_interaction_count: prior_interaction_count.min(estimated_deck_size),
            },
        );
    }

    /// Records a publicly observed card keyed by `object_id`, updating its zone without
    /// double-counting across public zone transitions.
    pub fn record_public_object(
        &mut self,
        opponent: PlayerId,
        object_id: ObjectId,
        card_name: impl Into<String>,
        zone: PublicZoneSource,
        category: CardCategory,
    ) {
        let entry = self.objects_by_seat.entry(opponent).or_default();
        entry.insert(
            object_id,
            TrackedPublicObject {
                card_name: card_name.into(),
                zone,
                category,
            },
        );
    }

    /// Records a publicly observed card without an `ObjectId` (aggregated by name/category).
    pub fn record_public_card(
        &mut self,
        opponent: PlayerId,
        card_name: impl Into<String>,
        zone: PublicZoneSource,
        category: CardCategory,
    ) {
        let name = card_name.into();
        let list = self.anonymous_by_seat.entry(opponent).or_default();
        if let Some(existing) = list
            .iter_mut()
            .find(|r| r.card_name == name && r.category == category)
        {
            existing.zone = zone;
            existing.quantity = existing.quantity.saturating_add(1);
        } else {
            list.push(SeenCardRecord {
                card_name: name,
                zone,
                category,
                quantity: 1,
            });
        }
    }

    /// Returns aggregated seen public card records for `opponent`, sorted deterministically.
    #[must_use]
    pub fn seen_cards(&self, opponent: PlayerId) -> Vec<SeenCardRecord> {
        let mut grouped: BTreeMap<(String, CardCategory), SeenCardRecord> = BTreeMap::new();

        if let Some(objects) = self.objects_by_seat.get(&opponent) {
            for obj in objects.values() {
                let key = (obj.card_name.clone(), obj.category);
                grouped
                    .entry(key)
                    .and_modify(|rec| {
                        rec.zone = obj.zone;
                        rec.quantity = rec.quantity.saturating_add(1);
                    })
                    .or_insert_with(|| SeenCardRecord {
                        card_name: obj.card_name.clone(),
                        zone: obj.zone,
                        category: obj.category,
                        quantity: 1,
                    });
            }
        }

        if let Some(anon) = self.anonymous_by_seat.get(&opponent) {
            for rec in anon {
                let key = (rec.card_name.clone(), rec.category);
                grouped
                    .entry(key)
                    .and_modify(|existing| {
                        existing.zone = rec.zone;
                        existing.quantity = existing.quantity.saturating_add(rec.quantity);
                    })
                    .or_insert_with(|| rec.clone());
            }
        }

        grouped.into_values().collect()
    }

    /// Returns the total distinct public cards observed for `opponent`.
    #[must_use]
    pub fn seen_count(&self, opponent: PlayerId) -> u32 {
        let obj_count = self
            .objects_by_seat
            .get(&opponent)
            .map_or(0, |m| u32::try_from(m.len()).unwrap_or(u32::MAX));
        let anon_count = self.anonymous_by_seat.get(&opponent).map_or(0, |v| {
            v.iter().map(|r| r.quantity).fold(0u32, u32::saturating_add)
        });
        obj_count.saturating_add(anon_count)
    }

    /// Returns how many seen public cards for `opponent` are classified as interaction or removal.
    #[must_use]
    pub fn seen_interaction_count(&self, opponent: PlayerId) -> u32 {
        let is_interaction =
            |cat: CardCategory| matches!(cat, CardCategory::Interaction | CardCategory::Removal);

        let obj_count = self.objects_by_seat.get(&opponent).map_or(0, |m| {
            u32::try_from(m.values().filter(|o| is_interaction(o.category)).count())
                .unwrap_or(u32::MAX)
        });
        let anon_count = self.anonymous_by_seat.get(&opponent).map_or(0, |v| {
            v.iter()
                .filter(|r| is_interaction(r.category))
                .map(|r| r.quantity)
                .fold(0u32, u32::saturating_add)
        });
        obj_count.saturating_add(anon_count)
    }

    /// Returns the estimated count of unseen interaction spells remaining in `opponent`'s deck + hand.
    #[must_use]
    pub fn estimated_remaining_interaction(&self, opponent: PlayerId) -> u32 {
        if self.visibility == DecklistVisibilityMode::Open
            && let Some(remaining) = self.open_remaining_decklist(opponent)
        {
            return remaining
                .into_iter()
                .filter(|c| {
                    matches!(
                        c.category,
                        CardCategory::Interaction | CardCategory::Removal
                    )
                })
                .map(|c| c.total_copies)
                .fold(0u32, u32::saturating_add);
        }
        let prior = self.priors.get(&opponent).cloned().unwrap_or_default();
        prior
            .prior_interaction_count
            .saturating_sub(self.seen_interaction_count(opponent))
    }

    /// Returns the estimated unseen card pool (hand + library) for `opponent`.
    #[must_use]
    pub fn estimated_unseen_pool(&self, opponent: PlayerId, opponent_hand_count: u32) -> u32 {
        let prior = self.priors.get(&opponent).cloned().unwrap_or_default();
        prior
            .estimated_deck_size
            .saturating_sub(self.seen_count(opponent))
            .max(opponent_hand_count)
    }

    /// Exact hypergeometric probability (bps) that `opponent`'s hidden hand contains
    /// at least one remaining interaction/removal spell, computed strictly from public counts.
    #[must_use]
    pub fn interaction_in_hand_bps(&self, opponent: PlayerId, opponent_hand_count: u32) -> u32 {
        if opponent_hand_count == 0 {
            return 0;
        }
        let unseen = self.estimated_unseen_pool(opponent, opponent_hand_count);
        let remaining_int = self.estimated_remaining_interaction(opponent).min(unseen);
        hypergeom_at_least_k_bps(unseen, remaining_int, opponent_hand_count, 1)
    }

    /// Estimates the probability (bps) that `opponent` holds *playable* instant interaction
    /// given their public `hand_count` and visible `open_mana`.
    #[must_use]
    pub fn probability_holds_playable_interaction_bps(
        &self,
        opponent: PlayerId,
        opponent_hand_count: u32,
        opponent_open_mana: u32,
    ) -> u32 {
        if opponent_hand_count == 0 || opponent_open_mana == 0 {
            return 0;
        }
        let raw_bps = self.interaction_in_hand_bps(opponent, opponent_hand_count);
        let mana_factor_bps: u32 = match opponent_open_mana {
            0 => 0,
            1 => 5_500, // 1-mana answers (Path, Swords, Swan Song, etc.)
            2 => 8_500, // 2-mana countermagic and removal
            _ => 10_000,
        };
        ((u64::from(raw_bps) * u64::from(mana_factor_bps) + 5_000) / 10_000) as u32
    }
}

/// Computes the exact hypergeometric probability mass function `P(X = hits_x)` in basis points
/// (`0..=10_000`), rounded half-up.
///
/// Domain rules:
/// - If `successes_k > pop_n` or `draws_n > pop_n`, returns `0`.
/// - If `hits_x > draws_n` or `hits_x > successes_k`, returns `0`.
/// - If `draws_n - hits_x > pop_n - successes_k`, returns `0`.
/// - If `draws_n == 0 && hits_x == 0`, returns `10_000`.
#[must_use]
pub fn hypergeom_pmf_bps(pop_n: u32, successes_k: u32, draws_n: u32, hits_x: u32) -> u32 {
    if successes_k > pop_n || draws_n > pop_n {
        return 0;
    }
    if hits_x > draws_n || hits_x > successes_k {
        return 0;
    }
    let failures_needed = draws_n - hits_x;
    let failures_avail = pop_n - successes_k;
    if failures_needed > failures_avail {
        return 0;
    }
    if draws_n == 0 {
        return BPS_SCALE;
    }

    let num = binom_big(successes_k, hits_x).mul(&binom_big(failures_avail, failures_needed));
    let den = binom_big(pop_n, draws_n);
    scale_and_round_bps(&num, &den)
}

/// Computes the exact hypergeometric upper-tail probability `P(X >= min_hits)` in basis points
/// (`0..=10_000`), rounded half-up after summing exact integer numerators.
///
/// Domain rules:
/// - If `successes_k > pop_n` or `draws_n > pop_n`, returns `0`.
/// - If `min_hits == 0`, returns `10_000`.
/// - If `min_hits > draws_n` or `min_hits > successes_k`, returns `0`.
/// - If guaranteed by pigeonhole principle (`draws_n - (pop_n - successes_k) >= min_hits`), returns `10_000`.
#[must_use]
pub fn hypergeom_at_least_k_bps(pop_n: u32, successes_k: u32, draws_n: u32, min_hits: u32) -> u32 {
    if successes_k > pop_n || draws_n > pop_n {
        return 0;
    }
    if min_hits == 0 {
        return BPS_SCALE;
    }
    if min_hits > draws_n || min_hits > successes_k {
        return 0;
    }
    let failures_avail = pop_n - successes_k;
    let min_possible = draws_n.saturating_sub(failures_avail);
    if min_hits <= min_possible {
        return BPS_SCALE;
    }

    let max_possible = draws_n.min(successes_k);
    let den = binom_big(pop_n, draws_n);

    // Fast path for the most common query P(X >= 1) = 1 - P(X = 0).
    if min_hits == 1 {
        let miss_num = binom_big(failures_avail, draws_n);
        let hit_num = den.sub(&miss_num);
        return scale_and_round_bps(&hit_num, &den);
    }

    let tail_terms = max_possible - min_hits + 1;
    let comp_terms = min_hits - min_possible;
    let num = if tail_terms <= comp_terms {
        sum_pmf_numerators(successes_k, failures_avail, draws_n, min_hits, max_possible)
    } else {
        let comp = sum_pmf_numerators(
            successes_k,
            failures_avail,
            draws_n,
            min_possible,
            min_hits - 1,
        );
        den.sub(&comp)
    };

    scale_and_round_bps(&num, &den)
}

/// Computes the exact probability (bps) of drawing at least one hit within the next `draws` cards
/// from a remaining library of size `remaining_lib` containing `remaining_hits` desired cards.
///
/// Ergonomically clamps `draws` and `remaining_hits` to `remaining_lib` for end-of-library queries.
#[must_use]
pub fn next_n_draws_odds_bps(remaining_lib: u32, remaining_hits: u32, draws: u32) -> u32 {
    if remaining_lib == 0 || remaining_hits == 0 || draws == 0 {
        return 0;
    }
    let effective_hits = remaining_hits.min(remaining_lib);
    let effective_draws = draws.min(remaining_lib);
    hypergeom_at_least_k_bps(remaining_lib, effective_hits, effective_draws, 1)
}

/// Formats an integer basis-point probability (`0..=10_000`) as a pure-ASCII percentage
/// string with one decimal place (e.g., `4234 -> "42.3%"`, `9995 -> "100.0%"`).
#[must_use]
pub fn format_bps_percent(bps: u32) -> String {
    let clamped = bps.min(BPS_SCALE);
    let rounded_tenths = (clamped + 5) / 10;
    format!("{}.{}%", rounded_tenths / 10, rounded_tenths % 10)
}

/// Combines independent event probabilities (bps) into `P(at least one occurs)` in bps:
/// `1 - prod(1 - p_i)`, computed in exact rounded integer arithmetic.
#[must_use]
pub fn combine_independent_any_bps(probs_bps: &[u32]) -> u32 {
    let mut miss_bps: u64 = u64::from(BPS_SCALE);
    for &p in probs_bps {
        let clamped = u64::from(p.min(BPS_SCALE));
        let single_miss = u64::from(BPS_SCALE) - clamped;
        miss_bps = (miss_bps * single_miss + 5_000) / 10_000;
    }
    BPS_SCALE.saturating_sub(miss_bps as u32)
}

fn sum_pmf_numerators(
    successes_k: u32,
    failures_avail: u32,
    draws_n: u32,
    lo: u32,
    hi: u32,
) -> BigUint {
    let mut acc = BigUint::zero();
    for x in lo..=hi {
        let term = binom_big(successes_k, x).mul(&binom_big(failures_avail, draws_n - x));
        acc.add_assign(&term);
    }
    acc
}

fn binom_big(n: u32, k: u32) -> BigUint {
    if k > n {
        return BigUint::zero();
    }
    let r = k.min(n - k);
    let mut acc = BigUint::from_u64(1);
    for i in 0..r {
        acc.mul_u64_assign(u64::from(n - i));
        acc.div_u64_exact_assign(u64::from(i + 1));
    }
    acc
}

/// Returns `floor((2 * num * 10_000 + den) / (2 * den))` clamped to `0..=10_000`.
fn scale_and_round_bps(num: &BigUint, den: &BigUint) -> u32 {
    if num.is_zero() || den.is_zero() {
        return 0;
    }
    if num.cmp_mag(den) != Ordering::Less {
        return BPS_SCALE;
    }

    let mut target = num.clone();
    target.mul_u64_assign(u64::from(BPS_SCALE) * 2);
    target.add_assign(den);

    let mut two_den = den.clone();
    two_den.mul_u64_assign(2);

    // Exact binary search for largest q in 0..=10_000 with two_den * q <= target.
    let mut lo = 0u32;
    let mut hi = BPS_SCALE;
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        let mut prod = two_den.clone();
        prod.mul_u64_assign(u64::from(mid));
        if prod.cmp_mag(&target) != Ordering::Greater {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// Minimal exact arbitrary-precision unsigned integer (base `2^64`, little-endian).
/// Invariant: no trailing zero limbs (`0` is represented as an empty `Vec`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct BigUint {
    limbs: Vec<u64>,
}

impl BigUint {
    const fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    fn from_u64(value: u64) -> Self {
        if value == 0 {
            Self::zero()
        } else {
            Self { limbs: vec![value] }
        }
    }

    fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            let _ = self.limbs.pop();
        }
    }

    fn cmp_mag(&self, other: &Self) -> Ordering {
        if self.limbs.len() != other.limbs.len() {
            return self.limbs.len().cmp(&other.limbs.len());
        }
        for i in (0..self.limbs.len()).rev() {
            match self.limbs[i].cmp(&other.limbs[i]) {
                Ordering::Equal => {}
                ord => return ord,
            }
        }
        Ordering::Equal
    }

    fn mul_u64_assign(&mut self, rhs: u64) {
        if rhs == 0 || self.is_zero() {
            self.limbs.clear();
            return;
        }
        if rhs == 1 {
            return;
        }
        let mut carry = 0u128;
        let rhs_w = u128::from(rhs);
        for limb in &mut self.limbs {
            let prod = u128::from(*limb) * rhs_w + carry;
            *limb = prod as u64;
            carry = prod >> 64;
        }
        if carry > 0 {
            self.limbs.push(carry as u64);
        }
    }

    fn div_u64_exact_assign(&mut self, rhs: u64) {
        debug_assert!(rhs > 0);
        let mut rem = 0u128;
        let rhs_w = u128::from(rhs);
        for limb in self.limbs.iter_mut().rev() {
            let cur = (rem << 64) | u128::from(*limb);
            *limb = (cur / rhs_w) as u64;
            rem = cur % rhs_w;
        }
        debug_assert_eq!(rem, 0);
        self.trim();
    }

    fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut out = vec![0u64; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u128;
            let aw = u128::from(a);
            for (j, &b) in other.limbs.iter().enumerate() {
                let idx = i + j;
                let prod = aw * u128::from(b) + u128::from(out[idx]) + carry;
                out[idx] = prod as u64;
                carry = prod >> 64;
            }
            let mut k = i + other.limbs.len();
            while carry > 0 {
                let sum = u128::from(out[k]) + carry;
                out[k] = sum as u64;
                carry = sum >> 64;
                k += 1;
            }
        }
        let mut res = Self { limbs: out };
        res.trim();
        res
    }

    fn add_assign(&mut self, other: &Self) {
        if other.is_zero() {
            return;
        }
        let max_len = self.limbs.len().max(other.limbs.len());
        self.limbs.resize(max_len, 0);
        let mut carry = 0u128;
        for (i, dst) in self.limbs.iter_mut().enumerate() {
            let rhs = u128::from(other.limbs.get(i).copied().unwrap_or(0));
            let sum = u128::from(*dst) + rhs + carry;
            *dst = sum as u64;
            carry = sum >> 64;
        }
        if carry > 0 {
            self.limbs.push(carry as u64);
        }
    }

    fn sub(&self, other: &Self) -> Self {
        debug_assert!(self.cmp_mag(other) != Ordering::Less);
        let mut out = Vec::with_capacity(self.limbs.len());
        let mut borrow = 0i128;
        for i in 0..self.limbs.len() {
            let a = i128::from(self.limbs[i]);
            let b = i128::from(other.limbs.get(i).copied().unwrap_or(0));
            let mut diff = a - b - borrow;
            if diff < 0 {
                diff += 1i128 << 64;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(diff as u64);
        }
        debug_assert_eq!(borrow, 0);
        let mut res = Self { limbs: out };
        res.trim();
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_closed_form_identities_and_vandermonde_sum() {
        // C(52, 5): drawing 4 aces check on small exact deck: N=10, K=4, n=3
        // P(0) = C(6,3)/C(10,3) = 20/120 = 1667 bps
        // P(1) = 4*15/120 = 60/120 = 5000 bps
        // P(2) = 6*6/120 = 36/120 = 3000 bps
        // P(3) = 4*1/120 = 4/120 = 333 bps
        assert_eq!(hypergeom_pmf_bps(10, 4, 3, 0), 1_667);
        assert_eq!(hypergeom_pmf_bps(10, 4, 3, 1), 5_000);
        assert_eq!(hypergeom_pmf_bps(10, 4, 3, 2), 3_000);
        assert_eq!(hypergeom_pmf_bps(10, 4, 3, 3), 333);
        assert_eq!(
            hypergeom_pmf_bps(10, 4, 3, 0)
                + hypergeom_pmf_bps(10, 4, 3, 1)
                + hypergeom_pmf_bps(10, 4, 3, 2)
                + hypergeom_pmf_bps(10, 4, 3, 3),
            BPS_SCALE
        );

        assert_eq!(hypergeom_at_least_k_bps(10, 4, 3, 0), BPS_SCALE);
        assert_eq!(hypergeom_at_least_k_bps(10, 4, 3, 1), 8_333);
        assert_eq!(hypergeom_at_least_k_bps(10, 4, 3, 2), 3_333);
        assert_eq!(hypergeom_at_least_k_bps(10, 4, 3, 3), 333);
        assert_eq!(hypergeom_at_least_k_bps(10, 4, 3, 4), 0);

        // Pigeonhole guarantee: 99 cards, 60 hits, draw 45 => at least 6 hits guaranteed.
        assert_eq!(hypergeom_at_least_k_bps(99, 60, 45, 6), BPS_SCALE);

        // Classic 99-card Commander opening hand (36 lands, draw 7, exactly 3 lands):
        // C(36,3)*C(63,4)/C(99,7) = 4253048100 / 14887031544 = 0.285688... -> 2857 bps.
        assert_eq!(hypergeom_pmf_bps(99, 36, 7, 3), 2_857);
        // Odds of seeing >= 1 of 10 ramp cards in opening 7 of 99:
        // 1 - C(89,7)/C(99,7) = 1 - 0.46283697 = 0.53716303... -> 5372 bps.
        assert_eq!(next_n_draws_odds_bps(99, 10, 7), 5_372);
    }

    #[test]
    fn large_commander_deck_zero_overflow_and_exact_tail() {
        // C(100, 50) exceeds u64 and challenges u128 naive products.
        let pmf_mid = hypergeom_pmf_bps(100, 50, 50, 25);
        assert!(pmf_mid > 1_500 && pmf_mid < 1_700);
        // Symmetry: P(X >= 25) + P(X >= 26) == 100%, P(X >= 25) - P(X >= 26) == P(X == 25).
        let ge_25 = hypergeom_at_least_k_bps(100, 50, 50, 25);
        let ge_26 = hypergeom_at_least_k_bps(100, 50, 50, 26);
        assert_eq!(ge_25 + ge_26, BPS_SCALE);
        assert_eq!(ge_25 - ge_26, pmf_mid);
        assert_eq!(ge_26, (BPS_SCALE - pmf_mid) / 2);
    }

    #[test]
    fn format_bps_percent_is_pure_ascii_and_handles_rounding() {
        assert_eq!(format_bps_percent(0), "0.0%");
        assert_eq!(format_bps_percent(4_234), "42.3%");
        assert_eq!(format_bps_percent(4_235), "42.4%");
        assert_eq!(format_bps_percent(9_995), "100.0%");
        assert_eq!(format_bps_percent(10_000), "100.0%");
        assert_eq!(format_bps_percent(12_345), "100.0%");
        assert!(format_bps_percent(4_234).is_ascii());
    }

    #[test]
    fn deck_odds_snapshot_and_opponent_seen_tracker_dedup() {
        let snap = DeckOddsSnapshot::from_remaining(
            80,
            vec![
                ("Island".to_owned(), 20, vec![CardCategory::Land]),
                (
                    "Counterspell".to_owned(),
                    1,
                    vec![CardCategory::Interaction, CardCategory::Out],
                ),
                (
                    "Swords to Plowshares".to_owned(),
                    1,
                    vec![CardCategory::Removal, CardCategory::Out],
                ),
            ],
        );
        assert_eq!(
            snap.category_odds(CardCategory::Land).unwrap().draw_one_bps,
            2_500
        );
        assert_eq!(snap.outs_odds_bps(1), 250);
        assert_eq!(snap.outs_odds_bps(8), next_n_draws_odds_bps(80, 2, 8));

        let mut tracker = OpponentSeenTracker::new();
        let opp = PlayerId(2);
        tracker.set_deck_prior(opp, 99, 10);
        // Same ObjectId transitions Stack -> Graveyard: counted once!
        tracker.record_public_object(
            opp,
            ObjectId(77),
            "Negate",
            PublicZoneSource::Stack,
            CardCategory::Interaction,
        );
        tracker.record_public_object(
            opp,
            ObjectId(77),
            "Negate",
            PublicZoneSource::Graveyard,
            CardCategory::Interaction,
        );
        assert_eq!(tracker.seen_count(opp), 1);
        assert_eq!(tracker.seen_interaction_count(opp), 1);
        assert_eq!(tracker.estimated_remaining_interaction(opp), 9);
        assert_eq!(
            tracker.probability_holds_playable_interaction_bps(opp, 5, 0),
            0
        );
        let held_2_mana = tracker.probability_holds_playable_interaction_bps(opp, 5, 2);
        let held_4_mana = tracker.probability_holds_playable_interaction_bps(opp, 5, 4);
        assert!(held_2_mana > 0 && held_4_mana >= held_2_mana);
    }

    #[test]
    fn edge_cases_never_panic_or_overflow() {
        assert_eq!(hypergeom_pmf_bps(0, 0, 0, 0), BPS_SCALE);
        assert_eq!(hypergeom_pmf_bps(0, 0, 1, 0), 0);
        assert_eq!(hypergeom_pmf_bps(10, 11, 2, 1), 0);
        assert_eq!(hypergeom_pmf_bps(10, 5, 11, 1), 0);
        assert_eq!(hypergeom_at_least_k_bps(0, 0, 0, 0), BPS_SCALE);
        assert_eq!(hypergeom_at_least_k_bps(0, 0, 0, 1), 0);
        assert_eq!(next_n_draws_odds_bps(5, 2, 99), BPS_SCALE);
        assert_eq!(next_n_draws_odds_bps(5, 0, 3), 0);
        assert_eq!(next_n_draws_odds_bps(5, 2, 0), 0);
        assert_eq!(combine_independent_any_bps(&[]), 0);
        assert_eq!(combine_independent_any_bps(&[5_000, 5_000]), 7_500);
        assert_eq!(combine_independent_any_bps(&[10_000, 0]), BPS_SCALE);
    }

    #[test]
    fn closed_mode_fails_closed_with_zero_hidden_decklist_leakage() {
        let opp = PlayerId(2);
        let secret_cards = vec![
            OpenDecklistCard {
                card_name: "Force of Will".to_owned(),
                total_copies: 4,
                category: CardCategory::Interaction,
            },
            OpenDecklistCard {
                card_name: "Swords to Plowshares".to_owned(),
                total_copies: 4,
                category: CardCategory::Removal,
            },
        ];

        // Default constructor is strictly Closed.
        let default_tracker = OpponentSeenTracker::new();
        assert_eq!(default_tracker.visibility(), DecklistVisibilityMode::Closed);
        assert_eq!(
            default_tracker.remaining_unplayed_copies(opp, "Force of Will"),
            None
        );
        assert!(default_tracker.open_remaining_decklist(opp).is_none());

        // Passing secret cards under Closed discards them completely.
        let closed_tracker = OpponentSeenTracker::from_open_decklist(
            DecklistVisibilityMode::Closed,
            opp,
            &secret_cards,
        );
        assert_eq!(closed_tracker.visibility(), DecklistVisibilityMode::Closed);
        assert_eq!(
            closed_tracker.remaining_unplayed_copies(opp, "Force of Will"),
            None
        );
        assert!(closed_tracker.open_remaining_decklist(opp).is_none());
        assert_eq!(
            closed_tracker.estimated_remaining_interaction(opp),
            DEFAULT_COMMANDER_INTERACTION_PRIOR
        );
        let json = serde_json::to_string(&closed_tracker).expect("serialize closed");
        assert!(!json.contains("Force of Will"));
        assert!(!json.contains("Swords to Plowshares"));
        assert!(!json.contains("open_decklists"));

        // Forged JSON attempting to stuff open_decklists under Closed still fails closed.
        let forged_json = r#"{
            "visibility": "closed",
            "priors": {},
            "objects_by_seat": {},
            "anonymous_by_seat": {},
            "open_decklists": {
                "2": [{"card_name": "Force of Will", "total_copies": 4, "category": "interaction"}]
            }
        }"#;
        let forged: OpponentSeenTracker =
            serde_json::from_str(forged_json).expect("deserialize forged");
        assert_eq!(forged.remaining_unplayed_copies(opp, "Force of Will"), None);
        assert!(forged.open_remaining_decklist(opp).is_none());
        assert_eq!(
            forged.estimated_remaining_interaction(opp),
            DEFAULT_COMMANDER_INTERACTION_PRIOR
        );
    }

    #[test]
    fn open_mode_tracks_exact_remaining_unplayed_copies_without_order_or_hand() {
        let opp = PlayerId(3);
        let open_cards = vec![
            OpenDecklistCard {
                card_name: "Lightning Bolt".to_owned(),
                total_copies: 4,
                category: CardCategory::Removal,
            },
            OpenDecklistCard {
                card_name: "Counterspell".to_owned(),
                total_copies: 1,
                category: CardCategory::Interaction,
            },
            OpenDecklistCard {
                card_name: "Island".to_owned(),
                total_copies: 2,
                category: CardCategory::Land,
            },
        ];

        let mut tracker =
            OpponentSeenTracker::from_open_decklist(DecklistVisibilityMode::Open, opp, &open_cards);
        assert_eq!(tracker.visibility(), DecklistVisibilityMode::Open);
        assert_eq!(
            tracker.remaining_unplayed_copies(opp, "Lightning Bolt"),
            Some(4)
        );
        assert_eq!(
            tracker.remaining_unplayed_copies(opp, "counterspell"),
            Some(1)
        );
        assert_eq!(tracker.remaining_unplayed_copies(opp, "Unknown Card"), None);
        assert_eq!(tracker.estimated_remaining_interaction(opp), 5);
        assert_eq!(tracker.estimated_unseen_pool(opp, 0), 7);

        // Same ObjectId moving Stack -> Graveyard deducts exactly 1 copy of Counterspell.
        tracker.record_public_object(
            opp,
            ObjectId(10),
            "Counterspell",
            PublicZoneSource::Stack,
            CardCategory::Interaction,
        );
        tracker.record_public_object(
            opp,
            ObjectId(10),
            "Counterspell",
            PublicZoneSource::Graveyard,
            CardCategory::Interaction,
        );
        assert_eq!(
            tracker.remaining_unplayed_copies(opp, "Counterspell"),
            Some(0)
        );

        // Two distinct Lightning Bolts observed deduct 2 copies, leaving 2 remaining.
        tracker.record_public_card(
            opp,
            "Lightning Bolt",
            PublicZoneSource::Graveyard,
            CardCategory::Removal,
        );
        tracker.record_public_object(
            opp,
            ObjectId(21),
            "Lightning Bolt",
            PublicZoneSource::Exile,
            CardCategory::Removal,
        );
        assert_eq!(
            tracker.remaining_unplayed_copies(opp, "Lightning Bolt"),
            Some(2)
        );
        assert_eq!(tracker.estimated_remaining_interaction(opp), 2);
        assert_eq!(tracker.estimated_unseen_pool(opp, 0), 4);

        let remaining = tracker
            .open_remaining_decklist(opp)
            .expect("open remaining list");
        let bolt = remaining
            .iter()
            .find(|c| c.card_name == "Lightning Bolt")
            .expect("bolt row");
        assert_eq!(bolt.total_copies, 2);
        let counter = remaining
            .iter()
            .find(|c| c.card_name == "Counterspell")
            .expect("counter row");
        assert_eq!(counter.total_copies, 0);
        let island = remaining
            .iter()
            .find(|c| c.card_name == "Island")
            .expect("island row");
        assert_eq!(island.total_copies, 2);

        // Observing more copies than registered saturates cleanly at 0.
        for _ in 0..3 {
            tracker.record_public_card(
                opp,
                "Lightning Bolt",
                PublicZoneSource::Graveyard,
                CardCategory::Removal,
            );
        }
        assert_eq!(
            tracker.remaining_unplayed_copies(opp, "Lightning Bolt"),
            Some(0)
        );
        assert_eq!(tracker.estimated_remaining_interaction(opp), 0);
    }
}
