//! Deterministic 4-player Commander Draft pod simulator for the full Penacony (`PEN`) set.
//!
//! Uses a SplitMix64 PRNG to shuffle the 241 non-designated-commander cards into
//! `3` packs of `20` cards per seat (`240` drafted cards, `1` leftover), executes
//! `2` picks per turn passing left/right/left, assigns each seat its best-matching
//! allied-pair designated commander, and builds a validated `60`-card Commander deck.

use std::collections::BTreeSet;

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_mtg_rules::{CardDef, CardDefId, Color, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::mechanics::CardRarity;
use crate::penacony_full::{PenaconyCardRecord, penacony_designated_commanders, penacony_full_set};

/// Default number of seats in a Penacony Commander Draft pod.
pub const PENACONY_DRAFT_SEAT_COUNT: usize = 4;

/// Default number of booster packs drafted per seat.
pub const PENACONY_DRAFT_PACK_COUNT: usize = 3;

/// Default number of cards dealt in each pack.
pub const PENACONY_DRAFT_PACK_SIZE: usize = 20;

/// Default number of cards picked by a seat before passing a pack.
pub const PENACONY_DRAFT_PICKS_PER_TURN: usize = 2;

/// Expected number of leftover non-commander pool cards (`241 - 240 = 1`).
pub const PENACONY_DRAFT_LEFTOVER_CARDS: usize = 1;

/// Default target deck size (including the commander) for drafted Commander decks.
pub const PENACONY_DRAFT_DECK_SIZE: usize = 60;

/// Hard upper bound on `target_deck_size` to prevent oversized filler allocations.
const MAX_DRAFT_DECK_SIZE: usize = 250;

/// Configuration parameters for a deterministic Commander Draft pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftConfig {
    /// Number of drafters in the pod.
    pub seat_count: usize,
    /// Number of packs opened by each seat.
    pub packs_per_seat: usize,
    /// Number of cards per pack.
    pub pack_size: usize,
    /// Number of picks each seat takes before passing.
    pub picks_per_turn: usize,
    /// Target total deck size including the designated commander.
    pub target_deck_size: usize,
}

impl Default for DraftConfig {
    fn default() -> Self {
        Self {
            seat_count: PENACONY_DRAFT_SEAT_COUNT,
            packs_per_seat: PENACONY_DRAFT_PACK_COUNT,
            pack_size: PENACONY_DRAFT_PACK_SIZE,
            picks_per_turn: PENACONY_DRAFT_PICKS_PER_TURN,
            target_deck_size: PENACONY_DRAFT_DECK_SIZE,
        }
    }
}

/// Typed errors emitted by the Penacony Commander Draft simulator.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DraftError {
    /// Provided draft configuration is invalid.
    #[error("invalid draft config: {reason}")]
    InvalidConfig {
        /// Reason the configuration failed validation.
        reason: String,
    },
    /// Non-commander draft pool does not contain enough cards for all packs.
    #[error("insufficient draft pool: need {required} cards, found {available}")]
    InsufficientPool {
        /// Required number of cards (`seats * packs * pack_size`).
        required: usize,
        /// Available cards in the non-commander pool.
        available: usize,
    },
    /// Designated commander pool does not cover all seats.
    #[error("need at least {required} designated commanders, found {available}")]
    InsufficientCommanders {
        /// Required number of commanders.
        required: usize,
        /// Available designated commanders.
        available: usize,
    },
    /// Built deck violated Commander draft legality rules.
    #[error("seat {seat} deck legality violation: {reason}")]
    DeckLegalityViolation {
        /// Zero-based seat index.
        seat: usize,
        /// Human-readable violation explanation.
        reason: String,
    },
}

/// Drafted pool, selected commander, and validated deck produced for one seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSeatResult {
    /// Zero-based seat index (`0..seat_count`).
    pub seat_index: usize,
    /// Chosen designated commander card ID.
    pub commander_id: CardDefId,
    /// Chosen designated commander display name.
    pub commander_name: String,
    /// Color identity of the chosen commander.
    pub commander_color_identity: ColorIdentity,
    /// Card IDs drafted by this seat in pick order.
    pub drafted_pool_ids: Vec<CardDefId>,
    /// Total cards drafted by this seat (`60`).
    pub drafted_pool_size: usize,
    /// Count of drafted cards matching the commander's color identity.
    pub on_color_drafted_count: usize,
    /// Count of drafted cards outside the commander's color identity.
    pub off_color_drafted_count: usize,
    /// Core `CardDef` for the seat's commander.
    pub deck_commander: CardDef,
    /// Core `CardDef` list for the main deck (`target_deck_size - 1` cards).
    pub deck_main_cards: Vec<CardDef>,
    /// Number of basic lands added to reach `target_deck_size`.
    pub basic_filler_count: usize,
    /// Total cards in the final deck including the commander (`60`).
    pub deck_total_size: usize,
    /// Whether the final deck passed all Commander draft legality checks.
    pub is_legal_commander_deck: bool,
}

/// Complete deterministic report emitted by a Penacony Commander Draft pod run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftPodReport {
    /// Seed used for SplitMix64 shuffling.
    pub seed: u64,
    /// Draft configuration used for this simulation.
    pub config: DraftConfig,
    /// Total non-designated-commander cards available (`241`).
    pub total_pool_size: usize,
    /// Total cards drafted across all seats (`240`).
    pub total_drafted_cards: usize,
    /// Non-commander pool cards not dealt into any pack (`1`).
    pub leftover_card_ids: Vec<CardDefId>,
    /// Per-seat draft and deck-building outcomes.
    pub seats: Vec<DraftSeatResult>,
    /// Deterministic FNV-1a fingerprint covering config, leftovers, pools, and decks.
    pub draft_hash: u64,
}

use ef_core::prng::SplitMix64;

trait SplitMixShuffleExt {
    fn shuffle<T>(&mut self, items: &mut [T]);
}

impl SplitMixShuffleExt for SplitMix64 {
    fn shuffle<T>(&mut self, items: &mut [T]) {
        if items.len() <= 1 {
            return;
        }
        for i in (1..items.len()).rev() {
            let bound = (i + 1) as u64;
            let swap_idx = usize::try_from(self.next_u64() % bound).unwrap_or(0);
            items.swap(i, swap_idx);
        }
    }
}

struct Fnv1a {
    hash: u64,
}

impl Fnv1a {
    const fn new() -> Self {
        Self {
            hash: FNV1A_OFFSET_BASIS_64,
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        self.hash = fnv1a_64_update(self.hash, bytes);
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_str(&mut self, value: &str) {
        self.write_usize(value.len());
        self.write_bytes(value.as_bytes());
    }

    const fn finish(self) -> u64 {
        self.hash
    }
}

const fn rarity_rank(rarity: CardRarity) -> u8 {
    match rarity {
        CardRarity::Common => 1,
        CardRarity::Uncommon => 2,
        CardRarity::Rare => 3,
        CardRarity::Mythic => 4,
    }
}

fn preferred_pair_for_pool(pool: &[&PenaconyCardRecord]) -> Option<ColorIdentity> {
    if pool.is_empty() {
        return None;
    }
    let pairs = [
        ColorIdentity::from_color(Color::White).union(ColorIdentity::from_color(Color::Blue)),
        ColorIdentity::from_color(Color::Blue).union(ColorIdentity::from_color(Color::Black)),
        ColorIdentity::from_color(Color::Black).union(ColorIdentity::from_color(Color::Red)),
        ColorIdentity::from_color(Color::Red).union(ColorIdentity::from_color(Color::Green)),
        ColorIdentity::from_color(Color::Green).union(ColorIdentity::from_color(Color::White)),
    ];
    pairs
        .into_iter()
        .max_by_key(|pair| {
            pool.iter()
                .filter(|card| {
                    !card.spec.color_identity.is_empty()
                        && card.spec.color_identity.is_subset_of(*pair)
                })
                .count()
        })
        .filter(|pair| {
            pool.iter()
                .any(|card| card.spec.color_identity.is_subset_of(*pair))
        })
}

fn pick_best_card_index(
    pack: &[&PenaconyCardRecord],
    drafted: &[&PenaconyCardRecord],
) -> Option<usize> {
    let preferred = preferred_pair_for_pool(drafted);
    pack.iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            let score = |card: &PenaconyCardRecord| -> u8 {
                let color_bonus: u8 = match preferred {
                    Some(_) if card.spec.color_identity.is_empty() => 2,
                    Some(pair) if card.spec.color_identity.is_subset_of(pair) => 4,
                    Some(_) => 0,
                    None if card.spec.color_identity.is_empty() => 2,
                    None => 1,
                };
                color_bonus.saturating_add(rarity_rank(card.spec.rarity))
            };
            score(a)
                .cmp(&score(b))
                .then_with(|| b.spec.id.cmp(&a.spec.id))
        })
        .map(|(index, _)| index)
}

fn basic_land_for(color: Color, copy_index: usize) -> CardDef {
    let (slug, name) = match color {
        Color::White => ("plains", "Plains"),
        Color::Blue => ("island", "Island"),
        Color::Black => ("swamp", "Swamp"),
        Color::Red => ("mountain", "Mountain"),
        Color::Green => ("forest", "Forest"),
    };
    let _ = copy_index;
    CardDef {
        id: CardDefId::new(format!("basic-{slug}")),
        name: name.to_owned(),
        color_identity: ColorIdentity::from_color(color),
        is_legendary: false,
        is_basic_land: true,
        can_be_commander: false,
        commander_legality: CommanderLegality::NotEligible,
        power_toughness: None,
    }
}

fn validate_draft_deck(
    seat_index: usize,
    commander: &CardDef,
    main_cards: &[CardDef],
    target_deck_size: usize,
) -> Result<(), DraftError> {
    if !(commander.is_legendary || commander.can_be_commander)
        || commander.commander_legality == CommanderLegality::NotEligible
    {
        return Err(DraftError::DeckLegalityViolation {
            seat: seat_index,
            reason: format!("commander `{}` is not eligible", commander.name),
        });
    }

    let total_size = 1usize.saturating_add(main_cards.len());
    if total_size != target_deck_size {
        return Err(DraftError::DeckLegalityViolation {
            seat: seat_index,
            reason: format!("expected {target_deck_size} total cards, got {total_size}"),
        });
    }

    let mut seen_non_basics = BTreeSet::new();
    let _ = seen_non_basics.insert(commander.id.clone());

    for card in main_cards {
        if !card.color_identity.is_subset_of(commander.color_identity) {
            return Err(DraftError::DeckLegalityViolation {
                seat: seat_index,
                reason: format!(
                    "card `{}` ({}) outside commander identity {}",
                    card.name, card.color_identity, commander.color_identity
                ),
            });
        }
        if !card.is_basic_land && !seen_non_basics.insert(card.id.clone()) {
            return Err(DraftError::DeckLegalityViolation {
                seat: seat_index,
                reason: format!("duplicate non-basic card `{}` ({})", card.name, card.id),
            });
        }
    }

    Ok(())
}

fn validate_config(config: DraftConfig) -> Result<usize, DraftError> {
    if config.seat_count == 0 {
        return Err(DraftError::InvalidConfig {
            reason: "seat_count must be at least 1".to_owned(),
        });
    }
    if config.packs_per_seat == 0 || config.pack_size == 0 || config.picks_per_turn == 0 {
        return Err(DraftError::InvalidConfig {
            reason: "packs_per_seat, pack_size, and picks_per_turn must be at least 1".to_owned(),
        });
    }
    if config.target_deck_size < 2 || config.target_deck_size > MAX_DRAFT_DECK_SIZE {
        return Err(DraftError::InvalidConfig {
            reason: format!("target_deck_size must be in 2..={MAX_DRAFT_DECK_SIZE}"),
        });
    }
    config
        .seat_count
        .checked_mul(config.packs_per_seat)
        .and_then(|v| v.checked_mul(config.pack_size))
        .ok_or_else(|| DraftError::InvalidConfig {
            reason: "pack total overflows usize".to_owned(),
        })
}

fn assign_commanders<'a>(
    seat_pools: &[Vec<&PenaconyCardRecord>],
    commanders: &'a [PenaconyCardRecord],
) -> Vec<&'a PenaconyCardRecord> {
    let seat_count = seat_pools.len();
    let mut assigned: Vec<Option<&'a PenaconyCardRecord>> = vec![None; seat_count];
    let mut used = vec![false; commanders.len()];

    for _ in 0..seat_count {
        let mut best: Option<(usize, usize, usize)> = None;
        for (seat_idx, pool) in seat_pools.iter().enumerate() {
            if assigned[seat_idx].is_some() {
                continue;
            }
            for (cmd_idx, cmd) in commanders.iter().enumerate() {
                if used[cmd_idx] {
                    continue;
                }
                let on_color = pool
                    .iter()
                    .filter(|card| {
                        card.spec
                            .color_identity
                            .is_subset_of(cmd.spec.color_identity)
                    })
                    .count();
                let replace = match best {
                    None => true,
                    Some((best_score, best_seat, best_cmd)) => {
                        on_color > best_score
                            || (on_color == best_score
                                && (seat_idx < best_seat
                                    || (seat_idx == best_seat && cmd_idx < best_cmd)))
                    }
                };
                if replace {
                    best = Some((on_color, seat_idx, cmd_idx));
                }
            }
        }
        if let Some((_, seat_idx, cmd_idx)) = best {
            assigned[seat_idx] = Some(&commanders[cmd_idx]);
            used[cmd_idx] = true;
        }
    }

    assigned
        .into_iter()
        .enumerate()
        .map(|(seat_idx, opt)| opt.unwrap_or(&commanders[seat_idx % commanders.len()]))
        .collect()
}

fn compute_draft_hash(
    seed: u64,
    config: DraftConfig,
    leftover_card_ids: &[CardDefId],
    seats: &[DraftSeatResult],
) -> u64 {
    let mut hasher = Fnv1a::new();
    hasher.write_u64(seed);
    hasher.write_usize(config.seat_count);
    hasher.write_usize(config.packs_per_seat);
    hasher.write_usize(config.pack_size);
    hasher.write_usize(config.picks_per_turn);
    hasher.write_usize(config.target_deck_size);
    hasher.write_usize(leftover_card_ids.len());
    for id in leftover_card_ids {
        hasher.write_str(id.as_str());
    }
    hasher.write_usize(seats.len());
    for seat in seats {
        hasher.write_usize(seat.seat_index);
        hasher.write_str(seat.commander_id.as_str());
        hasher.write_usize(seat.drafted_pool_ids.len());
        for id in &seat.drafted_pool_ids {
            hasher.write_str(id.as_str());
        }
        hasher.write_usize(seat.deck_main_cards.len());
        for card in &seat.deck_main_cards {
            hasher.write_str(card.id.as_str());
        }
    }
    hasher.finish()
}

/// Runs a deterministic 4-player Penacony Commander Draft using [`DraftConfig::default`].
pub fn simulate_penacony_draft(seed: u64) -> Result<DraftPodReport, DraftError> {
    simulate_penacony_draft_with_config(seed, DraftConfig::default())
}

/// Runs a deterministic Penacony Commander Draft with explicit [`DraftConfig`] parameters.
pub fn simulate_penacony_draft_with_config(
    seed: u64,
    config: DraftConfig,
) -> Result<DraftPodReport, DraftError> {
    let required_cards = validate_config(config)?;
    let full_set = penacony_full_set();
    let commanders = penacony_designated_commanders();

    if commanders.len() < config.seat_count {
        return Err(DraftError::InsufficientCommanders {
            required: config.seat_count,
            available: commanders.len(),
        });
    }

    let mut pool: Vec<&PenaconyCardRecord> = full_set
        .iter()
        .filter(|card| !card.assets.is_designated_commander)
        .collect();
    let total_pool_size = pool.len();

    if total_pool_size < required_cards {
        return Err(DraftError::InsufficientPool {
            required: required_cards,
            available: total_pool_size,
        });
    }

    let mut rng = SplitMix64::new(seed);
    rng.shuffle(&mut pool);

    let (dealt, leftover) = pool.split_at(required_cards);
    let leftover_card_ids: Vec<CardDefId> = leftover.iter().map(|c| c.spec.id.clone()).collect();

    let mut seat_pools: Vec<Vec<&PenaconyCardRecord>> =
        (0..config.seat_count).map(|_| Vec::new()).collect();

    for pack_round in 0..config.packs_per_seat {
        let round_offset = pack_round * config.seat_count * config.pack_size;
        let mut packs: Vec<Vec<&PenaconyCardRecord>> = (0..config.seat_count)
            .map(|seat| {
                let start = round_offset + seat * config.pack_size;
                let end = start + config.pack_size;
                dealt[start..end].to_vec()
            })
            .collect();
        let pass_left = pack_round % 2 == 0;

        while packs.iter().any(|pack| !pack.is_empty()) {
            for (seat_idx, pack) in packs.iter_mut().enumerate() {
                for _ in 0..config.picks_per_turn {
                    if let Some(pick_idx) = pick_best_card_index(pack, &seat_pools[seat_idx]) {
                        let picked = pack.remove(pick_idx);
                        seat_pools[seat_idx].push(picked);
                    }
                }
            }
            if config.seat_count > 1 {
                if pass_left {
                    packs.rotate_right(1);
                } else {
                    packs.rotate_left(1);
                }
            }
        }
    }

    let chosen_commanders = assign_commanders(&seat_pools, &commanders);
    let main_target = config.target_deck_size - 1;
    let mut seats = Vec::with_capacity(config.seat_count);

    for (seat_idx, pool_cards) in seat_pools.iter().enumerate() {
        let commander_rec = chosen_commanders[seat_idx];
        let commander_def = commander_rec.to_card_def();
        let cmd_id = commander_def.color_identity;

        let drafted_pool_ids: Vec<CardDefId> =
            pool_cards.iter().map(|c| c.spec.id.clone()).collect();
        let mut on_color_candidates: Vec<&PenaconyCardRecord> = pool_cards
            .iter()
            .copied()
            .filter(|c| c.spec.color_identity.is_subset_of(cmd_id))
            .collect();
        let on_color_drafted_count = on_color_candidates.len();
        let off_color_drafted_count = pool_cards.len().saturating_sub(on_color_drafted_count);

        on_color_candidates.sort_by(|a, b| {
            rarity_rank(b.spec.rarity)
                .cmp(&rarity_rank(a.spec.rarity))
                .then_with(|| a.spec.id.cmp(&b.spec.id))
        });

        let mut deck_main_cards = Vec::with_capacity(main_target);
        let mut seen_ids = BTreeSet::new();
        let _ = seen_ids.insert(commander_def.id.clone());

        for card in on_color_candidates {
            if deck_main_cards.len() >= main_target {
                break;
            }
            if seen_ids.insert(card.spec.id.clone()) {
                deck_main_cards.push(card.to_card_def());
            }
        }

        let cmd_colors: Vec<Color> = cmd_id.colors().collect();
        let mut basic_filler_count = 0usize;
        if deck_main_cards.len() < main_target && cmd_colors.is_empty() {
            return Err(DraftError::DeckLegalityViolation {
                seat: seat_idx,
                reason: "cannot fill basic lands for colorless commander".to_owned(),
            });
        }
        while deck_main_cards.len() < main_target {
            let color = cmd_colors[basic_filler_count % cmd_colors.len()];
            deck_main_cards.push(basic_land_for(color, basic_filler_count));
            basic_filler_count += 1;
        }

        validate_draft_deck(
            seat_idx,
            &commander_def,
            &deck_main_cards,
            config.target_deck_size,
        )?;

        let deck_total_size = 1usize.saturating_add(deck_main_cards.len());
        seats.push(DraftSeatResult {
            seat_index: seat_idx,
            commander_id: commander_def.id.clone(),
            commander_name: commander_def.name.clone(),
            commander_color_identity: cmd_id,
            drafted_pool_size: drafted_pool_ids.len(),
            drafted_pool_ids,
            on_color_drafted_count,
            off_color_drafted_count,
            deck_commander: commander_def,
            deck_main_cards,
            basic_filler_count,
            deck_total_size,
            is_legal_commander_deck: true,
        });
    }

    let total_drafted_cards = seats.iter().map(|s| s.drafted_pool_size).sum();
    let draft_hash = compute_draft_hash(seed, config, &leftover_card_ids, &seats);

    Ok(DraftPodReport {
        seed,
        config,
        total_pool_size,
        total_drafted_cards,
        leftover_card_ids,
        seats,
        draft_hash,
    })
}
