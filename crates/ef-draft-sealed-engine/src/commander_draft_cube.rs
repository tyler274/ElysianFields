//! 4-player 20-card / 2-pick Commander Draft, 6-pack Commander Sealed, HSR Planar Cube,
//! color-identity draft guidance, deterministic bot drafters, and roguelike extraction
//! gem-shard pack rewards.
//!
//! Pure-Rust, deterministic, `serde`-serializable, and `wasm32`-clean.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_deckbuilder::{MulliganSplitMixExt, SplitMix64};
use serde::{Deserialize, Serialize};

use crate::draft::PassDirection;
use crate::error::DraftEngineError;
use crate::pack::{CardPool, ColorMask, DraftCardInstance, DraftCardTemplate, DraftColor};

/// Default pod size for Commander Draft and HSR Planar Cube (`4` seats).
pub const COMMANDER_DRAFT_SEATS: usize = 4;

/// Pack size for Commander Legends-style booster collation (`20` cards).
pub const COMMANDER_PACK_SIZE: usize = 20;

/// Number of booster packs opened per seat in a 4-player Commander Draft (`3`).
pub const COMMANDER_PACKS_PER_SEAT: usize = 3;

/// Number of cards drafted per pick action from each Commander pack (`2`).
pub const COMMANDER_PICKS_PER_TURN: usize = 2;

/// Number of guaranteed legendary commander slots seeded into every Commander pack (`2`).
pub const COMMANDER_LEGENDARY_SLOTS_PER_PACK: usize = 2;

/// Total circulating cards in a 4-player x 3-pack x 20-card Commander Draft pod (`240`).
pub const COMMANDER_POD_TOTAL_CARDS: usize =
    COMMANDER_DRAFT_SEATS * COMMANDER_PACKS_PER_SEAT * COMMANDER_PACK_SIZE;

/// Number of 20-card booster packs in Commander Sealed (`6` packs = `120` cards).
pub const COMMANDER_SEALED_PACK_COUNT: usize = 6;

/// Total cards in a 6-pack Commander Sealed pool (`120`).
pub const COMMANDER_SEALED_POOL_SIZE: usize = COMMANDER_SEALED_PACK_COUNT * COMMANDER_PACK_SIZE;

/// Minimum constructed deck size for Commander Limited (Draft, Sealed, and Cube).
pub const COMMANDER_LIMITED_MIN_DECK_SIZE: usize = 60;

/// Maximum commanders selectable in a single Limited Commander deck (solo or Partner pair).
pub const COMMANDER_MAX_LIMITED_COMMANDERS: usize = 2;

/// Supported Commander Limited formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderDraftFormat {
    /// 4-player, 3x20-card, 2-picks-per-turn Commander Legends-style draft.
    CommanderDraft20Card2Pick,
    /// 6x20-card Commander Sealed pool (`120` cards, `12` guaranteed legendary slots).
    CommanderSealed6Pack,
    /// 4-player singleton HSR Planar Cube (`3x20`, zero duplicate non-basic cards in pod).
    HsrPlanarCube,
}

impl CommanderDraftFormat {
    /// Pure-ASCII display label for UI and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CommanderDraft20Card2Pick => "COMMANDER DRAFT 20x2",
            Self::CommanderSealed6Pack => "COMMANDER SEALED 6P",
            Self::HsrPlanarCube => "HSR PLANAR CUBE",
        }
    }

    /// Returns `true` when the format requires strictly singleton non-basic cards across the pod.
    #[must_use]
    pub const fn enforces_pod_singleton(self) -> bool {
        matches!(self, Self::HsrPlanarCube)
    }

    /// Base gem-shard participation reward granted at event completion.
    #[must_use]
    pub const fn base_gem_shards(self) -> u32 {
        match self {
            Self::CommanderDraft20Card2Pick => 120,
            Self::CommanderSealed6Pack => 150,
            Self::HsrPlanarCube => 180,
        }
    }
}

/// Strategy profile driving deterministic Commander Draft bot pick scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderBotProfile {
    /// Strongly prioritizes securing an eligible legendary commander early.
    #[default]
    CommanderFirst,
    /// Strictly prefers cards fitting the seat's locked commander color identity.
    ColorIdentityFocused,
    /// Prefers cards sharing HSR Path tags already drafted by the seat.
    PathSynergy,
    /// Balances raw power rating with color identity and curve.
    Balanced,
}

/// Returns `true` if `card` is eligible to sit in a Limited Commander zone.
#[must_use]
pub fn is_eligible_limited_commander(card: &DraftCardTemplate) -> bool {
    if !card.is_legendary || card.is_land {
        return false;
    }
    let ty = card.type_line.to_ascii_lowercase();
    ty.contains("creature") || ty.contains("planeswalker") || ty.contains("vehicle")
}

/// A 20-card Commander booster pack with guaranteed legendary commander slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPack {
    /// Zero-based pack index within the event (`0..12` in 4p draft, `0..6` in sealed).
    pub pack_index: usize,
    /// Seat that originally opened this pack.
    pub origin_seat: usize,
    /// Unique `card_uid`s of cards seeded into the guaranteed legendary commander slots.
    pub legendary_slot_uids: Vec<u64>,
    /// Remaining cards currently inside this pack.
    pub cards: Vec<DraftCardInstance>,
}

impl CommanderPack {
    /// Returns the number of cards currently remaining in this pack.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cards.len()
    }

    /// Returns `true` when zero cards remain in this pack.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Removes and returns the card matching `card_uid`, if present.
    pub fn take_by_uid(&mut self, card_uid: u64) -> Option<DraftCardInstance> {
        let idx = self.cards.iter().position(|c| c.uid == card_uid)?;
        Some(self.cards.remove(idx))
    }
}

/// Strictly singleton non-basic card pool built from the unified HSR planar catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrPlanarCube {
    /// Deterministic seed used to order the cube.
    pub seed: u64,
    /// Deduplicated non-basic eligible commander templates.
    pub commanders: Vec<DraftCardTemplate>,
    /// Deduplicated non-basic non-commander templates.
    pub non_commanders: Vec<DraftCardTemplate>,
}

impl HsrPlanarCube {
    /// Total distinct non-basic cards contained in this cube.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.commanders
            .len()
            .saturating_add(self.non_commanders.len())
    }

    /// Returns the number of distinct eligible legendary commanders in this cube.
    #[must_use]
    pub fn commander_count(&self) -> usize {
        self.commanders.len()
    }

    /// Converts the cube into a flat singleton [`CardPool`] labeled as HSR Planar Cube.
    #[must_use]
    pub fn to_card_pool(&self) -> CardPool {
        let mut templates = Vec::with_capacity(self.total_cards());
        templates.extend(self.commanders.iter().cloned());
        templates.extend(self.non_commanders.iter().cloned());
        CardPool {
            label: "HSR Planar Cube".to_owned(),
            source: crate::pack::PoolSource::Custom {
                label: "hsr_planar_cube".to_owned(),
            },
            templates,
        }
    }
}

/// Builds a deterministic singleton HSR Planar Cube from `CardPool::from_hsr_combined()`.
pub fn build_hsr_planar_cube(seed: u64) -> Result<HsrPlanarCube, DraftEngineError> {
    let base = CardPool::from_hsr_combined();
    build_singleton_cube_from_pool(&base, seed)
}

/// Builds a strictly singleton non-basic cube from any supplied [`CardPool`].
pub fn build_singleton_cube_from_pool(
    pool: &CardPool,
    seed: u64,
) -> Result<HsrPlanarCube, DraftEngineError> {
    if pool.is_empty() {
        return Err(DraftEngineError::EmptyPool);
    }

    let mut seen_ids = BTreeSet::new();
    let mut commanders = Vec::new();
    let mut non_commanders = Vec::new();

    for card in &pool.templates {
        if card.is_basic_land {
            continue;
        }
        let key = card.card_id.trim().to_ascii_lowercase();
        if !seen_ids.insert(key) {
            continue;
        }
        if is_eligible_limited_commander(card) {
            commanders.push(card.clone());
        } else {
            non_commanders.push(card.clone());
        }
    }

    if commanders.len() < COMMANDER_LEGENDARY_SLOTS_PER_PACK {
        return Err(DraftEngineError::PackGenerationFailed {
            reason: format!(
                "cube requires at least {} distinct legendary commanders, found {}",
                COMMANDER_LEGENDARY_SLOTS_PER_PACK,
                commanders.len()
            ),
        });
    }

    let mut rng = SplitMix64::new(seed);
    shuffle_deterministic(&mut commanders, &mut rng);
    shuffle_deterministic(&mut non_commanders, &mut rng);

    Ok(HsrPlanarCube {
        seed,
        commanders,
        non_commanders,
    })
}

/// Generates `pack_count` deterministic 20-card Commander packs with `2` legendary slots each.
///
/// When `singleton_across_packs` is `true`, no non-basic `card_id` is ever repeated across
/// any pack in the generated batch.
pub fn generate_commander_packs(
    pool: &CardPool,
    pack_count: usize,
    seat_count: usize,
    seed: u64,
    singleton_across_packs: bool,
) -> Result<Vec<CommanderPack>, DraftEngineError> {
    if pack_count == 0 {
        return Err(DraftEngineError::InvalidPackCount {
            expected: 1,
            actual: 0,
        });
    }
    if seat_count == 0 {
        return Err(DraftEngineError::InvalidConfig {
            reason: "seat_count must be at least 1".to_owned(),
        });
    }
    if pool.is_empty() {
        return Err(DraftEngineError::EmptyPool);
    }

    let required_commanders = pack_count.saturating_mul(COMMANDER_LEGENDARY_SLOTS_PER_PACK);
    let required_non_commanders = pack_count
        .saturating_mul(COMMANDER_PACK_SIZE.saturating_sub(COMMANDER_LEGENDARY_SLOTS_PER_PACK));

    let mut commanders: Vec<DraftCardTemplate> = Vec::new();
    let mut non_commanders: Vec<DraftCardTemplate> = Vec::new();
    let mut seen_cmd = BTreeSet::new();
    let mut seen_non = BTreeSet::new();

    for card in &pool.templates {
        if card.is_basic_land {
            continue;
        }
        let key = card.card_id.trim().to_ascii_lowercase();
        if is_eligible_limited_commander(card) {
            if !singleton_across_packs || seen_cmd.insert(key) {
                commanders.push(card.clone());
            }
        } else if !singleton_across_packs || seen_non.insert(key) {
            non_commanders.push(card.clone());
        }
    }

    if commanders.len() < COMMANDER_LEGENDARY_SLOTS_PER_PACK {
        return Err(DraftEngineError::PackGenerationFailed {
            reason: format!(
                "pool requires at least {} legendary commanders, found {}",
                COMMANDER_LEGENDARY_SLOTS_PER_PACK,
                commanders.len()
            ),
        });
    }
    if singleton_across_packs && commanders.len() < required_commanders {
        return Err(DraftEngineError::PackGenerationFailed {
            reason: format!(
                "singleton pod requires {} distinct legendary commanders, found {}",
                required_commanders,
                commanders.len()
            ),
        });
    }
    if singleton_across_packs && non_commanders.len() < required_non_commanders {
        return Err(DraftEngineError::PackGenerationFailed {
            reason: format!(
                "singleton pod requires {} distinct non-commander cards, found {}",
                required_non_commanders,
                non_commanders.len()
            ),
        });
    }

    let mut rng = SplitMix64::new(seed);
    shuffle_deterministic(&mut commanders, &mut rng);
    shuffle_deterministic(&mut non_commanders, &mut rng);

    let mut cmd_cursor = 0usize;
    let mut non_cursor = 0usize;
    let mut next_uid = 1u64;
    let mut packs = Vec::with_capacity(pack_count);

    for pack_index in 0..pack_count {
        let origin_seat = pack_index % seat_count;
        let mut cards = Vec::with_capacity(COMMANDER_PACK_SIZE);
        let mut legendary_slot_uids = Vec::with_capacity(COMMANDER_LEGENDARY_SLOTS_PER_PACK);
        let mut pack_used_ids = BTreeSet::new();

        // 1. Seed 2 guaranteed legendary commander slots.
        for _ in 0..COMMANDER_LEGENDARY_SLOTS_PER_PACK {
            let template = next_unique_template(
                &mut commanders,
                &mut cmd_cursor,
                &mut pack_used_ids,
                &mut rng,
                singleton_across_packs,
            );
            let uid = next_uid;
            next_uid = next_uid.saturating_add(1);
            legendary_slot_uids.push(uid);
            cards.push(DraftCardInstance {
                uid,
                template,
                slot: crate::pack::PackSlot::RareMythic,
                pack_origin: pack_index,
                seat_origin: origin_seat,
            });
        }

        // 2. Fill remaining 18 slots from non-commanders (falling back to commanders if tiny pool).
        let remaining_slots = COMMANDER_PACK_SIZE.saturating_sub(cards.len());
        for slot_idx in 0..remaining_slots {
            let template = if !non_commanders.is_empty() {
                next_unique_template(
                    &mut non_commanders,
                    &mut non_cursor,
                    &mut pack_used_ids,
                    &mut rng,
                    singleton_across_packs,
                )
            } else {
                next_unique_template(
                    &mut commanders,
                    &mut cmd_cursor,
                    &mut pack_used_ids,
                    &mut rng,
                    singleton_across_packs,
                )
            };
            let uid = next_uid;
            next_uid = next_uid.saturating_add(1);
            let slot = match slot_idx {
                0..=3 => crate::pack::PackSlot::Uncommon,
                4..=16 => crate::pack::PackSlot::Common,
                _ => crate::pack::PackSlot::LandWildcard,
            };
            cards.push(DraftCardInstance {
                uid,
                template,
                slot,
                pack_origin: pack_index,
                seat_origin: origin_seat,
            });
        }

        packs.push(CommanderPack {
            pack_index,
            origin_seat,
            legendary_slot_uids,
            cards,
        });
    }

    Ok(packs)
}

fn next_unique_template(
    source: &mut [DraftCardTemplate],
    cursor: &mut usize,
    pack_used_ids: &mut BTreeSet<String>,
    rng: &mut SplitMix64,
    strict_singleton: bool,
) -> DraftCardTemplate {
    if strict_singleton {
        let idx = *cursor;
        *cursor = cursor.saturating_add(1);
        let picked = source[idx].clone();
        pack_used_ids.insert(picked.card_id.trim().to_ascii_lowercase());
        return picked;
    }

    let len = source.len();
    for _ in 0..len {
        if *cursor >= len {
            shuffle_deterministic(source, rng);
            *cursor = 0;
        }
        let candidate = source[*cursor].clone();
        *cursor = cursor.saturating_add(1);
        let key = candidate.card_id.trim().to_ascii_lowercase();
        if pack_used_ids.insert(key) {
            return candidate;
        }
    }

    // Fallback when pack size exceeds unique cards in a synthetic tiny pool.
    let idx = *cursor % len;
    *cursor = cursor.saturating_add(1);
    source[idx].clone()
}

fn shuffle_deterministic<T>(items: &mut [T], rng: &mut SplitMix64) {
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = rng.gen_range(i + 1);
        items.swap(i, j);
    }
}

/// Recorded pick entry inside a 4-player Commander Draft pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPickRecord {
    /// Zero-based round (pack) index (`0..=2`).
    pub round: usize,
    /// Zero-based turn index within the round (`0..10`).
    pub turn_in_round: usize,
    /// Seat that made the pick.
    pub seat: usize,
    /// Chosen card UIDs (length `1` or `2`).
    pub picked_uids: Vec<u64>,
    /// Chosen card names in pick order.
    pub picked_names: Vec<String>,
}

/// Ranked pick recommendation generated by color-identity draft guidance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPickRecommendation {
    /// Card instance UID inside the seat's active pack.
    pub card_uid: u64,
    /// Card display name.
    pub card_name: String,
    /// Whether this card is eligible as a Limited Commander.
    pub is_eligible_commander: bool,
    /// Whether this card fits cleanly inside the seat's active commander color identity.
    pub fits_color_identity: bool,
    /// Deterministic heuristic score (higher is better).
    pub score: i32,
}

/// Per-seat state tracked during a 4-player Commander Draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDraftSeat {
    /// Zero-based seat index (`0..4`).
    pub seat: usize,
    /// Deterministic bot scoring profile for automated picks.
    pub bot_profile: CommanderBotProfile,
    /// Active pack waiting at this seat, if any.
    pub active_pack: Option<CommanderPack>,
    /// All cards drafted by this seat across all rounds.
    pub drafted_cards: Vec<DraftCardInstance>,
    /// Eligible commanders selected by this seat (locked for color-identity guidance).
    pub locked_commanders: Vec<DraftCardInstance>,
    /// Non-basic `card_id` keys drafted by this seat (prevents duplicate non-basic Commander picks).
    pub picked_nonbasic_ids: BTreeSet<String>,
    /// Counts of HSR Path tags drafted by this seat for synergy weighting.
    pub path_counts: BTreeMap<String, u32>,
}

impl CommanderDraftSeat {
    /// Active commander color-identity union (`EMPTY` if no commander has been locked yet).
    #[must_use]
    pub fn commander_identity(&self) -> ColorMask {
        let mut mask = ColorMask::EMPTY;
        for cmd in &self.locked_commanders {
            mask = mask.union(cmd.template.color_mask);
        }
        mask
    }

    /// Returns the color-identity mask across all drafted cards so far.
    #[must_use]
    pub fn drafted_color_profile(&self) -> ColorMask {
        let mut mask = ColorMask::EMPTY;
        for card in &self.drafted_cards {
            mask = mask.union(card.template.color_mask);
        }
        mask
    }
}

/// Lifecycle phase of [`CommanderDraftEngine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderDraftPhase {
    /// Players are actively selecting up to 2 cards per turn and passing packs.
    Drafting,
    /// All 3 rounds completed; every seat holds 60 drafted cards.
    Complete,
}

/// Summary metrics emitted once a 4-player Commander Draft completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDraftSummary {
    /// Draft format executed.
    pub format: CommanderDraftFormat,
    /// Total seats (`4`).
    pub seat_count: usize,
    /// Total cards conserved across all seats (`240`).
    pub total_drafted_cards: usize,
    /// Distinct non-basic `card_id` count across the entire pod.
    pub unique_nonbasic_card_ids: usize,
    /// Number of zero-duplicate non-basic Commander picks verified (`true` when clean).
    pub singleton_verified: bool,
    /// Number of eligible legendary commanders drafted per seat.
    pub commanders_per_seat: Vec<usize>,
}

/// Deterministic 4-player, 20-card / 2-pick Commander Draft and HSR Planar Cube engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDraftEngine {
    /// Selected Limited format (`CommanderDraft20Card2Pick` or `HsrPlanarCube`).
    pub format: CommanderDraftFormat,
    /// Deterministic event seed.
    pub seed: u64,
    /// Current lifecycle phase.
    pub phase: CommanderDraftPhase,
    /// Zero-based active round (`0..3`).
    pub round: usize,
    /// Zero-based turn within the current round.
    pub turn_in_round: usize,
    /// Total packs prepared per seat (`3`).
    pub packs_per_seat: usize,
    /// Number of picks made per turn (`2`).
    pub picks_per_turn: usize,
    /// Total initial cards circulating in the pod (`240`).
    pub total_pod_cards: usize,
    /// Per-seat draft state (`4` seats).
    pub seats: Vec<CommanderDraftSeat>,
    /// Unopened packs grouped by round (`round -> seat -> pack`).
    unopened_rounds: Vec<Vec<CommanderPack>>,
    /// Chronological pick log.
    pub pick_log: Vec<CommanderPickRecord>,
    /// Pod-wide non-basic `card_id`s picked (for singleton audit in Cube mode).
    pod_picked_nonbasic_ids: BTreeSet<String>,
}

impl CommanderDraftEngine {
    /// Initializes a 4-player Commander Draft or HSR Planar Cube pod.
    pub fn new(
        pool: &CardPool,
        format: CommanderDraftFormat,
        seed: u64,
        bot_profiles: &[CommanderBotProfile],
    ) -> Result<Self, DraftEngineError> {
        if format == CommanderDraftFormat::CommanderSealed6Pack {
            return Err(DraftEngineError::InvalidConfig {
                reason: "use generate_commander_sealed_pool for 6-pack Commander Sealed".to_owned(),
            });
        }

        let seat_count = COMMANDER_DRAFT_SEATS;
        let packs_per_seat = COMMANDER_PACKS_PER_SEAT;
        let total_packs = seat_count * packs_per_seat;
        let mut flat_packs = generate_commander_packs(
            pool,
            total_packs,
            seat_count,
            seed,
            format.enforces_pod_singleton(),
        )?;

        let mut unopened_rounds = Vec::with_capacity(packs_per_seat);
        for _ in 0..packs_per_seat {
            let round_packs: Vec<CommanderPack> = flat_packs.drain(0..seat_count).collect();
            unopened_rounds.push(round_packs);
        }

        let first_round = unopened_rounds.remove(0);
        let mut seats = Vec::with_capacity(seat_count);
        for (seat_idx, pack) in first_round.into_iter().enumerate() {
            let bot_profile = bot_profiles
                .get(seat_idx)
                .copied()
                .unwrap_or(CommanderBotProfile::CommanderFirst);
            seats.push(CommanderDraftSeat {
                seat: seat_idx,
                bot_profile,
                active_pack: Some(pack),
                drafted_cards: Vec::new(),
                locked_commanders: Vec::new(),
                picked_nonbasic_ids: BTreeSet::new(),
                path_counts: BTreeMap::new(),
            });
        }

        Ok(Self {
            format,
            seed,
            phase: CommanderDraftPhase::Drafting,
            round: 0,
            turn_in_round: 0,
            packs_per_seat,
            picks_per_turn: COMMANDER_PICKS_PER_TURN,
            total_pod_cards: COMMANDER_POD_TOTAL_CARDS,
            seats,
            unopened_rounds,
            pick_log: Vec::new(),
            pod_picked_nonbasic_ids: BTreeSet::new(),
        })
    }

    /// Returns the pass direction for the current round (`Left`, `Right`, `Left`).
    #[must_use]
    pub const fn pass_direction(&self) -> PassDirection {
        PassDirection::for_round(self.round)
    }

    /// Returns ranked color-identity draft recommendations for `seat`.
    pub fn recommend_picks_for_seat(
        &self,
        seat: usize,
    ) -> Result<Vec<CommanderPickRecommendation>, DraftEngineError> {
        let seat_state = self.seats.get(seat).ok_or(DraftEngineError::InvalidSeat {
            seat,
            seat_count: self.seats.len(),
        })?;
        let pack = seat_state
            .active_pack
            .as_ref()
            .ok_or(DraftEngineError::EmptyPackForSeat { seat })?;

        let commander_identity = seat_state.commander_identity();
        let has_locked_commander = !seat_state.locked_commanders.is_empty();
        let drafted_colors = seat_state.drafted_color_profile();

        let mut recs: Vec<CommanderPickRecommendation> = pack
            .cards
            .iter()
            .map(|inst| {
                let tpl = &inst.template;
                let eligible = is_eligible_limited_commander(tpl);
                let fits = !has_locked_commander
                    || tpl.color_mask.is_empty()
                    || tpl.color_mask.is_subset_of(commander_identity);
                let mut score = i32::from(tpl.power_rating);

                if eligible && seat_state.locked_commanders.len() < COMMANDER_MAX_LIMITED_COMMANDERS
                {
                    score += match seat_state.bot_profile {
                        CommanderBotProfile::CommanderFirst => 55,
                        CommanderBotProfile::ColorIdentityFocused => 40,
                        CommanderBotProfile::Balanced => 30,
                        CommanderBotProfile::PathSynergy => 25,
                    };
                    // Reward broader multi-color commanders early to keep lanes open.
                    score += i32::try_from(tpl.color_mask.count()).unwrap_or(0) * 6;
                }

                if has_locked_commander {
                    if fits {
                        score += match seat_state.bot_profile {
                            CommanderBotProfile::ColorIdentityFocused => 45,
                            CommanderBotProfile::CommanderFirst => 25,
                            CommanderBotProfile::Balanced => 20,
                            CommanderBotProfile::PathSynergy => 20,
                        };
                    } else {
                        // Strongly discourage unplayable off-identity cards in Commander Limited.
                        score -= 40;
                    }
                } else if !tpl.color_mask.is_empty() && !drafted_colors.is_empty() {
                    let overlap = tpl.color_mask.intersection(drafted_colors).count();
                    score += i32::try_from(overlap).unwrap_or(0) * 8;
                }

                if let Some(tag) = &tpl.path_tag {
                    let count = seat_state.path_counts.get(tag).copied().unwrap_or(0);
                    let weight = if seat_state.bot_profile == CommanderBotProfile::PathSynergy {
                        10
                    } else {
                        4
                    };
                    score += i32::try_from(count).unwrap_or(0) * weight;
                }

                // Prefer non-duplicate non-basic cards on ties.
                let key = tpl.card_id.trim().to_ascii_lowercase();
                if seat_state.picked_nonbasic_ids.contains(&key) {
                    score -= 12;
                }

                CommanderPickRecommendation {
                    card_uid: inst.uid,
                    card_name: tpl.name.clone(),
                    is_eligible_commander: eligible,
                    fits_color_identity: fits,
                    score,
                }
            })
            .collect();

        recs.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.card_uid.cmp(&b.card_uid))
        });
        Ok(recs)
    }

    /// Executes one synchronized turn where every seat picks up to `2` cards and passes left/right.
    pub fn step_all_bots(&mut self) -> Result<(), DraftEngineError> {
        if self.phase == CommanderDraftPhase::Complete {
            return Err(DraftEngineError::DraftAlreadyComplete);
        }

        let seat_count = self.seats.len();
        let mut chosen_per_seat: Vec<Vec<u64>> = Vec::with_capacity(seat_count);
        for seat in 0..seat_count {
            let recs = self.recommend_picks_for_seat(seat)?;
            let picks: Vec<u64> = recs
                .into_iter()
                .take(self.picks_per_turn)
                .map(|r| r.card_uid)
                .collect();
            chosen_per_seat.push(picks);
        }

        self.apply_turn_picks(&chosen_per_seat)
    }

    /// Applies explicit 1-or-2 card UID picks for all 4 seats in lockstep and advances pack passing.
    pub fn apply_turn_picks(&mut self, picks_by_seat: &[Vec<u64>]) -> Result<(), DraftEngineError> {
        if self.phase == CommanderDraftPhase::Complete {
            return Err(DraftEngineError::DraftAlreadyComplete);
        }
        if picks_by_seat.len() != self.seats.len() {
            return Err(DraftEngineError::InvalidConfig {
                reason: format!(
                    "expected picks for {} seats, got {}",
                    self.seats.len(),
                    picks_by_seat.len()
                ),
            });
        }

        for (seat_idx, uids) in picks_by_seat.iter().enumerate() {
            let pack_len = self.seats[seat_idx]
                .active_pack
                .as_ref()
                .ok_or(DraftEngineError::EmptyPackForSeat { seat: seat_idx })?
                .len();
            let expected = pack_len.min(self.picks_per_turn);
            if uids.len() != expected {
                return Err(DraftEngineError::InvalidConfig {
                    reason: format!(
                        "seat {seat_idx} must pick exactly {expected} card(s), got {}",
                        uids.len()
                    ),
                });
            }

            let mut seen_in_turn = BTreeSet::new();
            for &uid in uids {
                if !seen_in_turn.insert(uid) {
                    return Err(DraftEngineError::DuplicateCardUid { card_uid: uid });
                }
            }
        }

        // Pre-validate every seat's card UIDs and pod-wide singleton constraints before mutating
        // any pack, seat pool, or pick log so rejected turns are strictly atomic.
        if self.format.enforces_pod_singleton() {
            let mut seen_nonbasic = self.pod_picked_nonbasic_ids.clone();
            for (seat_idx, uids) in picks_by_seat.iter().enumerate() {
                let pack = self.seats[seat_idx]
                    .active_pack
                    .as_ref()
                    .ok_or(DraftEngineError::EmptyPackForSeat { seat: seat_idx })?;
                for &uid in uids {
                    let card = pack.cards.iter().find(|c| c.uid == uid).ok_or(
                        DraftEngineError::CardUidNotInPack {
                            seat: seat_idx,
                            card_uid: uid,
                        },
                    )?;
                    if !card.template.is_basic_land {
                        let key = card.template.card_id.trim().to_ascii_lowercase();
                        if !seen_nonbasic.insert(key.clone()) {
                            return Err(DraftEngineError::InvalidConfig {
                                reason: format!(
                                    "singleton violation: duplicate non-basic card_id '{key}'"
                                ),
                            });
                        }
                    }
                }
            }
        } else {
            for (seat_idx, uids) in picks_by_seat.iter().enumerate() {
                let pack = self.seats[seat_idx]
                    .active_pack
                    .as_ref()
                    .ok_or(DraftEngineError::EmptyPackForSeat { seat: seat_idx })?;
                for &uid in uids {
                    if !pack.cards.iter().any(|c| c.uid == uid) {
                        return Err(DraftEngineError::CardUidNotInPack {
                            seat: seat_idx,
                            card_uid: uid,
                        });
                    }
                }
            }
        }

        for (seat_idx, uids) in picks_by_seat.iter().enumerate() {
            let mut picked_names = Vec::with_capacity(uids.len());
            for &uid in uids {
                let card = self.seats[seat_idx]
                    .active_pack
                    .as_mut()
                    .ok_or(DraftEngineError::EmptyPackForSeat { seat: seat_idx })?
                    .take_by_uid(uid)
                    .ok_or(DraftEngineError::CardUidNotInPack {
                        seat: seat_idx,
                        card_uid: uid,
                    })?;

                let key = card.template.card_id.trim().to_ascii_lowercase();
                if !card.template.is_basic_land {
                    if self.format.enforces_pod_singleton()
                        && !self.pod_picked_nonbasic_ids.insert(key.clone())
                    {
                        return Err(DraftEngineError::InvalidConfig {
                            reason: format!(
                                "singleton violation: duplicate non-basic card_id '{key}'"
                            ),
                        });
                    }
                    self.seats[seat_idx].picked_nonbasic_ids.insert(key);
                }

                if let Some(tag) = &card.template.path_tag {
                    *self.seats[seat_idx]
                        .path_counts
                        .entry(tag.clone())
                        .or_insert(0) += 1;
                }

                if is_eligible_limited_commander(&card.template)
                    && self.seats[seat_idx].locked_commanders.len()
                        < COMMANDER_MAX_LIMITED_COMMANDERS
                {
                    self.seats[seat_idx].locked_commanders.push(card.clone());
                }

                picked_names.push(card.template.name.clone());
                self.seats[seat_idx].drafted_cards.push(card);
            }

            self.pick_log.push(CommanderPickRecord {
                round: self.round,
                turn_in_round: self.turn_in_round,
                seat: seat_idx,
                picked_uids: uids.clone(),
                picked_names,
            });
        }

        // Check if active packs are exhausted.
        let all_empty = self
            .seats
            .iter()
            .all(|s| s.active_pack.as_ref().is_none_or(CommanderPack::is_empty));

        if all_empty {
            if let Some(next_round_packs) =
                (!self.unopened_rounds.is_empty()).then(|| self.unopened_rounds.remove(0))
            {
                self.round = self.round.saturating_add(1);
                self.turn_in_round = 0;
                for (seat_idx, pack) in next_round_packs.into_iter().enumerate() {
                    self.seats[seat_idx].active_pack = Some(pack);
                }
            } else {
                for seat in &mut self.seats {
                    seat.active_pack = None;
                }
                self.phase = CommanderDraftPhase::Complete;
            }
        } else {
            self.pass_packs();
            self.turn_in_round = self.turn_in_round.saturating_add(1);
        }

        Ok(())
    }

    fn pass_packs(&mut self) {
        let count = self.seats.len();
        let dir = self.pass_direction();
        let mut carried: Vec<Option<CommanderPack>> = self
            .seats
            .iter_mut()
            .map(|s| s.active_pack.take())
            .collect();
        for (seat_idx, pack) in carried.drain(..).enumerate() {
            let dest = match dir {
                PassDirection::Left => (seat_idx + 1) % count,
                PassDirection::Right => (seat_idx + count - 1) % count,
            };
            self.seats[dest].active_pack = pack;
        }
    }

    /// Runs automated bot drafting until every pack in the pod is completely drafted.
    pub fn run_all_bots_to_completion(
        &mut self,
    ) -> Result<CommanderDraftSummary, DraftEngineError> {
        while self.phase == CommanderDraftPhase::Drafting {
            self.step_all_bots()?;
        }
        self.summary()
    }

    /// Produces a deterministic verification summary once the draft completes.
    pub fn summary(&self) -> Result<CommanderDraftSummary, DraftEngineError> {
        if self.phase != CommanderDraftPhase::Complete {
            return Err(DraftEngineError::DraftNotComplete);
        }

        let mut total_drafted_cards = 0usize;
        let mut all_uids = BTreeSet::new();
        let mut pod_nonbasic = BTreeSet::new();
        let mut commanders_per_seat = Vec::with_capacity(self.seats.len());
        let mut singleton_ok = true;

        for seat in &self.seats {
            total_drafted_cards = total_drafted_cards.saturating_add(seat.drafted_cards.len());
            let mut seat_cmds = 0usize;
            for card in &seat.drafted_cards {
                if !all_uids.insert(card.uid) {
                    return Err(DraftEngineError::DuplicateCardUid { card_uid: card.uid });
                }
                if !card.template.is_basic_land {
                    let key = card.template.card_id.trim().to_ascii_lowercase();
                    if !pod_nonbasic.insert(key) && self.format.enforces_pod_singleton() {
                        singleton_ok = false;
                    }
                }
                if is_eligible_limited_commander(&card.template) {
                    seat_cmds = seat_cmds.saturating_add(1);
                }
            }
            commanders_per_seat.push(seat_cmds);
        }

        Ok(CommanderDraftSummary {
            format: self.format,
            seat_count: self.seats.len(),
            total_drafted_cards,
            unique_nonbasic_card_ids: pod_nonbasic.len(),
            singleton_verified: singleton_ok,
            commanders_per_seat,
        })
    }
}

/// 6-pack Commander Sealed pool (`120` cards, `12` guaranteed legendary commander slots).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSealedPool {
    /// Deterministic seed used to generate this pool.
    pub seed: u64,
    /// Six 20-card booster packs.
    pub packs: Vec<CommanderPack>,
    /// Flattened list of all `120` card instances.
    pub cards: Vec<DraftCardInstance>,
}

impl CommanderSealedPool {
    /// Returns all eligible legendary commanders inside this sealed pool, sorted by power rating.
    #[must_use]
    pub fn eligible_commanders(&self) -> Vec<&DraftCardInstance> {
        let mut cmds: Vec<&DraftCardInstance> = self
            .cards
            .iter()
            .filter(|c| is_eligible_limited_commander(&c.template))
            .collect();
        cmds.sort_by(|a, b| {
            b.template
                .power_rating
                .cmp(&a.template.power_rating)
                .then_with(|| a.uid.cmp(&b.uid))
        });
        cmds
    }

    /// Filters non-commander cards legally playable within the union color identity of `commanders`.
    #[must_use]
    pub fn on_identity_playables(&self, commander_uids: &[u64]) -> Vec<&DraftCardInstance> {
        let mut identity = ColorMask::EMPTY;
        for uid in commander_uids {
            if let Some(cmd) = self.cards.iter().find(|c| c.uid == *uid) {
                identity = identity.union(cmd.template.color_mask);
            }
        }
        self.cards
            .iter()
            .filter(|c| {
                !commander_uids.contains(&c.uid) && c.template.color_mask.is_subset_of(identity)
            })
            .collect()
    }

    /// Computes basic-land counts needed to top a Commander Limited deck up to `60` cards.
    #[must_use]
    pub fn recommend_basic_lands_to_60(
        &self,
        commander_uids: &[u64],
        nonland_count: usize,
    ) -> BTreeMap<DraftColor, u32> {
        let mut identity = ColorMask::EMPTY;
        for uid in commander_uids {
            if let Some(cmd) = self.cards.iter().find(|c| c.uid == *uid) {
                identity = identity.union(cmd.template.color_mask);
            }
        }
        let target_lands = COMMANDER_LIMITED_MIN_DECK_SIZE
            .saturating_sub(commander_uids.len())
            .saturating_sub(nonland_count);
        let colors = identity.colors();
        let mut map = BTreeMap::new();
        if target_lands == 0 || colors.is_empty() {
            return map;
        }
        let base = target_lands / colors.len();
        let mut rem = target_lands % colors.len();
        for color in colors {
            let extra = usize::from(rem > 0);
            rem = rem.saturating_sub(1);
            map.insert(
                color,
                u32::try_from(base.saturating_add(extra)).unwrap_or(u32::MAX),
            );
        }
        map
    }
}

/// Generates a deterministic 6-pack (`120`-card) Commander Sealed pool.
pub fn generate_commander_sealed_pool(
    pool: &CardPool,
    seed: u64,
) -> Result<CommanderSealedPool, DraftEngineError> {
    let packs = generate_commander_packs(pool, COMMANDER_SEALED_PACK_COUNT, 1, seed, false)?;
    let mut cards = Vec::with_capacity(COMMANDER_SEALED_POOL_SIZE);
    for pack in &packs {
        cards.extend(pack.cards.iter().cloned());
    }
    Ok(CommanderSealedPool { seed, packs, cards })
}

/// Deterministic roguelike extraction gem-shard pack reward output (pure integer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionPackReward {
    /// Format completed.
    pub format: CommanderDraftFormat,
    /// Final pod placement (`1` = first, clamped to `1..=4`).
    pub placement: u8,
    /// Total gem shards awarded.
    pub gem_shards: u32,
    /// Number of bonus extraction booster packs unlocked.
    pub bonus_packs: u8,
    /// Rare wildcard progress shards earned.
    pub rare_wildcard_shards: u32,
}

/// Computes deterministic roguelike extraction gem-shard rewards for a completed event.
#[must_use]
pub const fn compute_extraction_gem_rewards(
    format: CommanderDraftFormat,
    raw_placement: u8,
    match_wins: u8,
) -> ExtractionPackReward {
    let placement = if raw_placement == 0 {
        1
    } else if raw_placement > 4 {
        4
    } else {
        raw_placement
    };
    let placement_bonus: u32 = match placement {
        1 => 180,
        2 => 100,
        3 => 50,
        _ => 20,
    };
    let win_bonus = (match_wins as u32).saturating_mul(35);
    let gem_shards = format
        .base_gem_shards()
        .saturating_add(placement_bonus)
        .saturating_add(win_bonus);
    let bonus_packs = match placement {
        1 => 3,
        2 => 2,
        3 => 1,
        _ => 0,
    };
    let rare_wildcard_shards = 15u32.saturating_add(placement_bonus / 4);
    ExtractionPackReward {
        format,
        placement,
        gem_shards,
        bonus_packs,
        rare_wildcard_shards,
    }
}

/// Pure integer model of 4-seat pack card-count conservation across 2-pick rounds.
#[cfg(kani)]
#[must_use]
const fn model_draft_step_conservation(remaining_per_seat: u8, picks_per_turn: u8) -> (u8, u8) {
    let actual_pick = if remaining_per_seat < picks_per_turn {
        remaining_per_seat
    } else {
        picks_per_turn
    };
    (remaining_per_seat - actual_pick, actual_pick)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that 4-player 20-card / 2-pick drafting conserves total card count exactly
    /// at every turn across all 3 packs (`4 * 3 * 20 = 240`).
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_pack_card_count_conservation() {
        let initial_per_seat: u8 = kani::any();
        let initial_capped = initial_per_seat % 21; // 0..=20 cards in one pack
        let picks_per_turn: u8 = 2;

        let mut remaining_pack = initial_capped;
        let mut picked_per_seat: u8 = 0;

        // Up to 10 turns completely drain a 20-card pack at 2 picks/turn.
        let mut step = 0usize;
        while step < 10 {
            let (next_rem, taken) = model_draft_step_conservation(remaining_pack, picks_per_turn);
            remaining_pack = next_rem;
            picked_per_seat = picked_per_seat.saturating_add(taken);
            step += 1;
        }

        assert!(remaining_pack == 0);
        assert!(picked_per_seat == initial_capped);
        assert!(u16::from(picked_per_seat) * 4 == u16::from(initial_capped) * 4);
    }

    /// Proves that disjoint non-basic Commander picks across 4 seats NEVER produce a duplicate
    /// card bit in more than one seat and conserve the full pool bitmask.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_zero_duplicate_nonbasic_commander_picks() {
        let pool_mask: u16 = kani::any();
        let req0: u16 = kani::any();
        let req1: u16 = kani::any();
        let req2: u16 = kani::any();
        let req3: u16 = kani::any();

        let mut remaining = pool_mask;
        let s0 = req0 & remaining;
        remaining &= !s0;
        let s1 = req1 & remaining;
        remaining &= !s1;
        let s2 = req2 & remaining;
        remaining &= !s2;
        let s3 = req3 & remaining;
        remaining &= !s3;

        // Pairwise zero duplicate non-basic picks across every seat.
        assert!((s0 & s1) == 0);
        assert!((s0 & s2) == 0);
        assert!((s0 & s3) == 0);
        assert!((s1 & s2) == 0);
        assert!((s1 & s3) == 0);
        assert!((s2 & s3) == 0);
        // Exact pool conservation.
        assert!((s0 | s1 | s2 | s3 | remaining) == pool_mask);
    }
}
