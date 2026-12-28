//! 8-player Booster Draft state machine with L-R-L passing, pick timer, wheeled-card
//! tracking, signal-reading / hate-drafting bots, full pick log, and Limited deck export.

use std::collections::{BTreeMap, BTreeSet};

use ef_hsr_sets::CardRarity;
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckFormat, validate_deck_legality};
use serde::{Deserialize, Serialize};

use crate::error::DraftEngineError;
use crate::pack::{
    BoosterPack, CardPool, CollationPolicy, ColorMask, DraftCardInstance, DraftCardTemplate,
    DraftColor, PackGenerator, STANDARD_PACK_SIZE,
};
use crate::sealed::{SEALED_MIN_DECK_SIZE, SealedDeckBuild, build_deck_from_pool_cards};

/// Default number of seats in a standard Booster Draft pod.
pub const DEFAULT_DRAFT_SEATS: usize = 8;

/// Default number of booster packs opened per seat.
pub const DEFAULT_PACKS_PER_SEAT: usize = 3;

/// Default number of cards per booster pack.
pub const DEFAULT_PACK_SIZE: usize = STANDARD_PACK_SIZE;

/// Total cards drafted per seat in a standard 8p x 3 x 15 draft.
pub const DEFAULT_PICKS_PER_SEAT: usize = DEFAULT_PACKS_PER_SEAT * DEFAULT_PACK_SIZE;

/// Total cards circulating in a standard 8-player Booster Draft pod (`360`).
pub const DEFAULT_POD_TOTAL_CARDS: usize = DEFAULT_DRAFT_SEATS * DEFAULT_PICKS_PER_SEAT;

/// Default pick timer limit in seconds per pick.
pub const DEFAULT_PICK_TIMER_SECONDS: u32 = 45;

/// Direction packs move after each pick in a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassDirection {
    /// Pass clockwise (seat `s` passes to `(s + 1) % seat_count`).
    Left,
    /// Pass counter-clockwise (seat `s` passes to `(s + seat_count - 1) % seat_count`).
    Right,
}

impl PassDirection {
    /// Canonical alternating Booster Draft pass direction: Pack 1 Left, Pack 2 Right, Pack 3 Left.
    #[must_use]
    pub const fn for_round(round: usize) -> Self {
        if round.is_multiple_of(2) {
            Self::Left
        } else {
            Self::Right
        }
    }
}

/// Evaluation profile controlling how an AI seat selects cards from a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotStrategy {
    /// Balances raw card power, curve fit, and drafted color identity.
    #[default]
    Balanced,
    /// Actively weights passed-over high-power cards to detect open lanes.
    SignalReader,
    /// Opportunistically hate-drafts off-color bombs in Pack 2/3 when the pack has no on-color upgrade.
    HateDrafter,
    /// Prioritizes cards sharing HSR Path tags already drafted by the seat.
    PathSynergy,
}

/// Configuration for an N-player Booster Draft pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftConfig {
    /// Number of drafters seated around the table (default `8`).
    pub seat_count: usize,
    /// Number of booster packs opened per seat (default `3`).
    pub packs_per_seat: usize,
    /// Number of cards per pack (fixed to `15` for standard collation).
    pub pack_size: usize,
    /// Pick clock limit in seconds for each pick decision.
    pub pick_timer_seconds: u32,
    /// Deterministic PRNG seed for pack collation.
    pub seed: u64,
    /// Collation policy for pools lacking distinct cards for a slot.
    pub policy: CollationPolicy,
    /// Bot strategy per seat (cycles if shorter than `seat_count`).
    pub bot_strategies: Vec<BotStrategy>,
}

impl DraftConfig {
    /// Standard 8-player, 3-pack, 15-card Booster Draft configuration with diverse AI seats.
    #[must_use]
    pub fn standard_8p(seed: u64) -> Self {
        Self {
            seat_count: DEFAULT_DRAFT_SEATS,
            packs_per_seat: DEFAULT_PACKS_PER_SEAT,
            pack_size: DEFAULT_PACK_SIZE,
            pick_timer_seconds: DEFAULT_PICK_TIMER_SECONDS,
            seed,
            policy: CollationPolicy::FallbackFromPool,
            bot_strategies: vec![
                BotStrategy::SignalReader,
                BotStrategy::Balanced,
                BotStrategy::HateDrafter,
                BotStrategy::PathSynergy,
                BotStrategy::SignalReader,
                BotStrategy::Balanced,
                BotStrategy::HateDrafter,
                BotStrategy::PathSynergy,
            ],
        }
    }

    /// Strategy assigned to `seat`.
    #[must_use]
    pub fn strategy_for(&self, seat: usize) -> BotStrategy {
        if self.bot_strategies.is_empty() {
            BotStrategy::Balanced
        } else {
            self.bot_strategies[seat % self.bot_strategies.len()]
        }
    }
}

/// Countdown pick timer for the current synchronized pick step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickTimerState {
    /// Configured duration per pick in seconds.
    pub limit_seconds: u32,
    /// Remaining seconds before auto-pick triggers.
    pub seconds_remaining: u32,
    /// Whether the clock reached zero for the current pick.
    pub timed_out: bool,
}

impl PickTimerState {
    /// Creates a fresh timer set to `limit_seconds`.
    #[must_use]
    pub const fn new(limit_seconds: u32) -> Self {
        Self {
            limit_seconds,
            seconds_remaining: limit_seconds,
            timed_out: false,
        }
    }

    /// Resets the clock for the next pick step.
    pub fn reset(&mut self) {
        self.seconds_remaining = self.limit_seconds;
        self.timed_out = false;
    }

    /// Advances the clock by `elapsed_seconds`, returning `true` if timed out.
    pub fn tick(&mut self, elapsed_seconds: u32) -> bool {
        self.seconds_remaining = self.seconds_remaining.saturating_sub(elapsed_seconds);
        if self.seconds_remaining == 0 {
            self.timed_out = true;
        }
        self.timed_out
    }
}

/// Tracks draft signals observed by a seat across passed packs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatSignalTracker {
    /// Accumulated color openness scores inferred from cards passed to this seat.
    pub color_openness: BTreeMap<DraftColor, i32>,
    /// Number of packs examined after pick 0 in each round.
    pub packs_observed: usize,
    /// Count of times a Rare or Mythic card was passed to this seat (pick >= 1).
    pub passed_rare_signals: usize,
}

impl SeatSignalTracker {
    /// Observes a pack received by this seat and updates color openness signals.
    pub fn observe_pack(&mut self, pack: &BoosterPack, pick_in_round: usize) {
        if pick_in_round == 0 {
            return;
        }
        self.packs_observed = self.packs_observed.saturating_add(1);
        let weight_mult = if pick_in_round <= 4 { 2 } else { 1 };
        for card in &pack.cards {
            let rarity_bonus = match card.template.rarity {
                CardRarity::Mythic => {
                    self.passed_rare_signals = self.passed_rare_signals.saturating_add(1);
                    6
                }
                CardRarity::Rare => {
                    self.passed_rare_signals = self.passed_rare_signals.saturating_add(1);
                    5
                }
                CardRarity::Uncommon => 3,
                CardRarity::Common => 1,
            };
            let power_bonus = i32::from(card.template.power_rating / 20);
            for color in card.template.color_mask.colors() {
                let entry = self.color_openness.entry(color).or_insert(0);
                *entry =
                    entry.saturating_add((rarity_bonus + power_bonus).saturating_mul(weight_mult));
            }
        }
    }

    /// Returns the top two most-open colors currently signaled to this seat.
    #[must_use]
    pub fn top_open_colors(&self) -> Vec<DraftColor> {
        let mut ranked: Vec<(DraftColor, i32)> = DraftColor::ALL
            .into_iter()
            .map(|c| (c, self.color_openness.get(&c).copied().unwrap_or(0)))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked
            .into_iter()
            .filter(|(_, score)| *score > 0)
            .take(2)
            .map(|(color, _)| color)
            .collect()
    }

    /// Returns the openness bonus for a card's color mask.
    #[must_use]
    pub fn card_signal_score(&self, mask: ColorMask) -> i32 {
        mask.colors()
            .into_iter()
            .map(|c| self.color_openness.get(&c).copied().unwrap_or(0))
            .sum()
    }
}

/// Lifecycle phase of [`BoosterDraftEngine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftPhase {
    /// Draft is active and awaiting picks for the current step.
    WaitingForPicks,
    /// All packs have been fully drafted across every round.
    Complete,
}

/// Event recorded when a card from a pack returns to the seat that originally saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WheelEvent {
    /// Zero-based round index.
    pub round: usize,
    /// Identifier of the pack that wheeled back.
    pub pack_id: usize,
    /// Seat that originally opened the pack and picked the wheeled card.
    pub seat: usize,
    /// Unique card instance identifier.
    pub card_uid: u64,
    /// Display card name.
    pub card_name: String,
    /// Pick index within the round when the card was drafted on the wheel.
    pub returned_at_pick: usize,
}

/// Complete audit log entry for a single draft pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickRecord {
    /// One-based global pick sequence number across the pod.
    pub pick_number_global: usize,
    /// Zero-based round index (`0..packs_per_seat`).
    pub round: usize,
    /// Zero-based pick index within the round (`0..pack_size`).
    pub pick_in_round: usize,
    /// Zero-based seat index that took this card.
    pub seat: usize,
    /// Direction packs passed at the end of this pick step.
    pub pass_direction: PassDirection,
    /// Unique physical card instance UID.
    pub card_uid: u64,
    /// Card definition identifier.
    pub card_id: String,
    /// Card display name.
    pub card_name: String,
    /// Card color mask.
    pub color_mask: ColorMask,
    /// Card rarity.
    pub rarity: CardRarity,
    /// Source pack identifier.
    pub pack_id: usize,
    /// Number of cards remaining in the pack immediately before this pick.
    pub pack_size_before_pick: usize,
    /// Whether this card wheeled back from a pack this seat saw on pick 0.
    pub was_wheeled: bool,
    /// Whether the bot intentionally hate-drafted an off-color bomb.
    pub was_hate_draft: bool,
    /// Whether this pick was chosen automatically (bot or timeout).
    pub was_auto_pick: bool,
    /// Signal score contributed by this seat's observed lane openness.
    pub signal_score: i32,
    /// Top open colors signaled to this seat at the time of the pick.
    pub open_colors: Vec<DraftColor>,
}

/// State held for a single seat inside the draft pod.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftSeatState {
    /// Zero-based seat index.
    pub seat: usize,
    /// Bot evaluation strategy used when auto-picking for this seat.
    pub strategy: BotStrategy,
    /// Cards drafted by this seat in pick order.
    pub pool: Vec<DraftCardInstance>,
    /// Signal tracker updated as packs are passed to this seat.
    pub signal_tracker: SeatSignalTracker,
    /// Map of `pack_id -> initial UIDs` seen by this seat when it opened the pack.
    pub first_seen_packs: BTreeMap<usize, Vec<u64>>,
    /// UIDs of cards drafted after wheeling back to this seat.
    pub wheeled_card_uids: Vec<u64>,
    /// Counts of drafted cards containing each color.
    pub drafted_color_counts: BTreeMap<DraftColor, usize>,
    /// Counts of drafted cards per HSR Path tag.
    pub drafted_path_counts: BTreeMap<String, usize>,
}

impl DraftSeatState {
    fn new(seat: usize, strategy: BotStrategy) -> Self {
        Self {
            seat,
            strategy,
            pool: Vec::new(),
            signal_tracker: SeatSignalTracker::default(),
            first_seen_packs: BTreeMap::new(),
            wheeled_card_uids: Vec::new(),
            drafted_color_counts: BTreeMap::new(),
            drafted_path_counts: BTreeMap::new(),
        }
    }

    fn record_card(&mut self, card: DraftCardInstance, was_wheeled: bool) {
        if was_wheeled {
            self.wheeled_card_uids.push(card.uid);
        }
        for color in card.template.color_mask.colors() {
            *self.drafted_color_counts.entry(color).or_insert(0) += 1;
        }
        if let Some(path) = &card.template.path_tag {
            *self.drafted_path_counts.entry(path.clone()).or_insert(0) += 1;
        }
        self.pool.push(card);
    }

    /// Returns the seat's top two drafted colors so far.
    #[must_use]
    pub fn primary_colors(&self) -> Vec<DraftColor> {
        let mut ranked: Vec<(DraftColor, usize)> = self
            .drafted_color_counts
            .iter()
            .map(|(&c, &n)| (c, n))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.into_iter().take(2).map(|(c, _)| c).collect()
    }
}

/// Summary emitted after completing a full Booster Draft simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSummary {
    /// PRNG seed used to generate packs.
    pub seed: u64,
    /// Number of seats in the pod.
    pub seat_count: usize,
    /// Number of packs opened per seat.
    pub packs_per_seat: usize,
    /// Cards per pack.
    pub pack_size: usize,
    /// Pass direction used in each round (e.g., `[Left, Right, Left]`).
    pub pass_directions: Vec<PassDirection>,
    /// Total cards dealt and drafted (`360` for standard 8p).
    pub total_cards_drafted: usize,
    /// Total entries in the pick log.
    pub pick_log_len: usize,
    /// Total wheeled picks observed across the pod.
    pub wheeled_card_count: usize,
    /// Total hate-draft picks made by bots across the pod.
    pub hate_draft_count: usize,
    /// Unique card UIDs drafted across all seats.
    pub unique_uid_count: usize,
    /// Per-seat drafted card counts.
    pub seat_pool_sizes: Vec<usize>,
    /// Per-seat inferred primary colors.
    pub seat_primary_colors: Vec<Vec<DraftColor>>,
}

/// Stateful deterministic N-player Booster Draft engine.
#[derive(Debug, Clone)]
pub struct BoosterDraftEngine {
    config: DraftConfig,
    pool: CardPool,
    catalog: CardCatalogSnapshot,
    phase: DraftPhase,
    round: usize,
    pick_in_round: usize,
    all_round_packs: Vec<Vec<BoosterPack>>,
    active_packs: Vec<BoosterPack>,
    seats: Vec<DraftSeatState>,
    pending_picks: Vec<Option<PickRecord>>,
    pick_log: Vec<PickRecord>,
    wheel_events: Vec<WheelEvent>,
    pick_timer: PickTimerState,
    total_cards_dealt: usize,
}

impl BoosterDraftEngine {
    /// Initializes a new Booster Draft pod and collates all booster packs deterministically.
    pub fn new(pool: CardPool, config: DraftConfig) -> Result<Self, DraftEngineError> {
        if config.seat_count == 0 {
            return Err(DraftEngineError::InvalidConfig {
                reason: "seat_count must be at least 1".to_owned(),
            });
        }
        if config.packs_per_seat == 0 {
            return Err(DraftEngineError::InvalidConfig {
                reason: "packs_per_seat must be at least 1".to_owned(),
            });
        }
        if config.pack_size != STANDARD_PACK_SIZE {
            return Err(DraftEngineError::InvalidConfig {
                reason: format!(
                    "pack_size must be {STANDARD_PACK_SIZE} for standard collation, got {}",
                    config.pack_size
                ),
            });
        }

        let catalog = pool.to_catalog_snapshot()?;
        let mut generator = PackGenerator::new(config.seed, pool.clone(), config.policy);
        let generated = generator.generate_pod_packs(config.seat_count, config.packs_per_seat)?;
        let total_cards_dealt = generated.iter().map(BoosterPack::len).sum();

        let mut all_round_packs = Vec::with_capacity(config.packs_per_seat);
        let mut iter = generated.into_iter();
        for _ in 0..config.packs_per_seat {
            let round_packs: Vec<BoosterPack> = iter.by_ref().take(config.seat_count).collect();
            all_round_packs.push(round_packs);
        }

        let mut seats: Vec<DraftSeatState> = (0..config.seat_count)
            .map(|seat| DraftSeatState::new(seat, config.strategy_for(seat)))
            .collect();

        let active_packs = if all_round_packs.is_empty() {
            Vec::new()
        } else {
            all_round_packs.remove(0)
        };
        record_first_seen(&mut seats, &active_packs);

        let pending_picks = vec![None; config.seat_count];
        let pick_timer = PickTimerState::new(config.pick_timer_seconds);

        Ok(Self {
            config,
            pool,
            catalog,
            phase: DraftPhase::WaitingForPicks,
            round: 0,
            pick_in_round: 0,
            all_round_packs,
            active_packs,
            seats,
            pending_picks,
            pick_log: Vec::with_capacity(total_cards_dealt),
            wheel_events: Vec::new(),
            pick_timer,
            total_cards_dealt,
        })
    }

    /// Returns the draft configuration.
    #[must_use]
    pub fn config(&self) -> &DraftConfig {
        &self.config
    }

    /// Returns the underlying card pool.
    #[must_use]
    pub fn card_pool(&self) -> &CardPool {
        &self.pool
    }

    /// Returns the current lifecycle phase.
    #[must_use]
    pub const fn phase(&self) -> DraftPhase {
        self.phase
    }

    /// Returns the current zero-based round index (`0..packs_per_seat`).
    #[must_use]
    pub const fn current_round(&self) -> usize {
        self.round
    }

    /// Returns the current zero-based pick index within the active round (`0..pack_size`).
    #[must_use]
    pub const fn pick_in_round(&self) -> usize {
        self.pick_in_round
    }

    /// Returns the active passing direction for the current round.
    #[must_use]
    pub const fn pass_direction(&self) -> PassDirection {
        PassDirection::for_round(self.round)
    }

    /// Returns the total number of cards dealt into the pod (`360` for standard 8p).
    #[must_use]
    pub const fn total_cards_dealt(&self) -> usize {
        self.total_cards_dealt
    }

    /// Returns the number of cards still inside active or unopened packs.
    #[must_use]
    pub fn remaining_pack_cards(&self) -> usize {
        let active: usize = self.active_packs.iter().map(BoosterPack::len).sum();
        let future: usize = self
            .all_round_packs
            .iter()
            .flat_map(|r| r.iter())
            .map(BoosterPack::len)
            .sum();
        active + future
    }

    /// Returns the total number of cards already drafted across all seats.
    #[must_use]
    pub fn drafted_card_count(&self) -> usize {
        self.seats.iter().map(|s| s.pool.len()).sum()
    }

    /// Returns the pick timer state.
    #[must_use]
    pub const fn pick_timer(&self) -> PickTimerState {
        self.pick_timer
    }

    /// Advances the pick timer by `elapsed_seconds`.
    pub fn tick_timer(&mut self, elapsed_seconds: u32) -> bool {
        self.pick_timer.tick(elapsed_seconds)
    }

    /// Returns the active pack currently in front of `seat`, if the draft is in progress.
    #[must_use]
    pub fn current_pack_for(&self, seat: usize) -> Option<&BoosterPack> {
        if self.phase == DraftPhase::Complete {
            return None;
        }
        self.active_packs.get(seat)
    }

    /// Returns the drafted cards for `seat`.
    pub fn seat_pool(&self, seat: usize) -> Result<&[DraftCardInstance], DraftEngineError> {
        self.seats
            .get(seat)
            .map(|s| s.pool.as_slice())
            .ok_or(DraftEngineError::InvalidSeat {
                seat,
                seat_count: self.config.seat_count,
            })
    }

    /// Returns the seat state (signals, color counts, wheeled UIDs) for `seat`.
    pub fn seat_state(&self, seat: usize) -> Result<&DraftSeatState, DraftEngineError> {
        self.seats.get(seat).ok_or(DraftEngineError::InvalidSeat {
            seat,
            seat_count: self.config.seat_count,
        })
    }

    /// Returns the full chronological pick log.
    #[must_use]
    pub fn pick_log(&self) -> &[PickRecord] {
        &self.pick_log
    }

    /// Returns all wheeled-card events observed so far.
    #[must_use]
    pub fn wheel_events(&self) -> &[WheelEvent] {
        &self.wheel_events
    }

    /// Submits a pick for `seat` choosing the card instance `card_uid` from its current pack.
    ///
    /// Once every seat has submitted for the current step, packs rotate according to
    /// [`Self::pass_direction`] (`Left`, `Right`, `Left`) and the round advances automatically.
    pub fn submit_pick(
        &mut self,
        seat: usize,
        card_uid: u64,
    ) -> Result<PickRecord, DraftEngineError> {
        self.submit_pick_internal(seat, card_uid, false, false)
    }

    /// Selects and submits the best bot pick for `seat` using its configured [`BotStrategy`].
    pub fn auto_pick_seat(&mut self, seat: usize) -> Result<PickRecord, DraftEngineError> {
        if self.phase == DraftPhase::Complete {
            return Err(DraftEngineError::DraftAlreadyComplete);
        }
        if seat >= self.config.seat_count {
            return Err(DraftEngineError::InvalidSeat {
                seat,
                seat_count: self.config.seat_count,
            });
        }
        if self.pending_picks[seat].is_some() {
            return Err(DraftEngineError::SeatAlreadyPicked { seat });
        }
        let pack = self
            .active_packs
            .get(seat)
            .ok_or(DraftEngineError::EmptyPackForSeat { seat })?;
        if pack.is_empty() {
            return Err(DraftEngineError::EmptyPackForSeat { seat });
        }

        let (chosen_uid, was_hate_draft) =
            evaluate_bot_pick(&self.seats[seat], pack, self.round, self.pick_in_round);
        self.submit_pick_internal(seat, chosen_uid, was_hate_draft, true)
    }

    /// Automatically submits picks for all seats that have not yet picked in the current turn.
    pub fn auto_pick_remaining_seats(&mut self) -> Result<Vec<PickRecord>, DraftEngineError> {
        if self.phase == DraftPhase::Complete {
            return Err(DraftEngineError::DraftAlreadyComplete);
        }
        let mut records = Vec::new();
        for seat in 0..self.config.seat_count {
            if self.pending_picks[seat].is_none() {
                records.push(self.auto_pick_seat(seat)?);
            }
        }
        Ok(records)
    }

    /// Executes one full synchronized pick step across every seat in the pod.
    pub fn step_all_bots(&mut self) -> Result<Vec<PickRecord>, DraftEngineError> {
        self.auto_pick_remaining_seats()
    }

    /// Drives the draft to completion using bot picks for all remaining turns.
    pub fn run_full_draft(&mut self) -> Result<DraftSummary, DraftEngineError> {
        while self.phase == DraftPhase::WaitingForPicks {
            let _ = self.step_all_bots()?;
        }
        self.summary()
    }

    /// Produces a summary report of a completed draft pod.
    pub fn summary(&self) -> Result<DraftSummary, DraftEngineError> {
        if self.phase != DraftPhase::Complete {
            return Err(DraftEngineError::DraftNotComplete);
        }
        let pass_directions: Vec<PassDirection> = (0..self.config.packs_per_seat)
            .map(PassDirection::for_round)
            .collect();
        let mut unique_uids = BTreeSet::new();
        for seat in &self.seats {
            for card in &seat.pool {
                let _ = unique_uids.insert(card.uid);
            }
        }
        let hate_draft_count = self.pick_log.iter().filter(|p| p.was_hate_draft).count();
        Ok(DraftSummary {
            seed: self.config.seed,
            seat_count: self.config.seat_count,
            packs_per_seat: self.config.packs_per_seat,
            pack_size: self.config.pack_size,
            pass_directions,
            total_cards_drafted: self.drafted_card_count(),
            pick_log_len: self.pick_log.len(),
            wheeled_card_count: self.wheel_events.len(),
            hate_draft_count,
            unique_uid_count: unique_uids.len(),
            seat_pool_sizes: self.seats.iter().map(|s| s.pool.len()).collect(),
            seat_primary_colors: self
                .seats
                .iter()
                .map(DraftSeatState::primary_colors)
                .collect(),
        })
    }

    /// Builds a legal 40+ card Limited deck from `seat`'s drafted pool with auto basic lands.
    pub fn build_seat_deck(&self, seat: usize) -> Result<SealedDeckBuild, DraftEngineError> {
        let seat_cards = self.seat_pool(seat)?;
        if seat_cards.is_empty() {
            return Err(DraftEngineError::SealedDeckTooSmall {
                min: SEALED_MIN_DECK_SIZE,
                actual: 0,
            });
        }
        let build = build_deck_from_pool_cards(seat_cards, &self.catalog)?;
        let _ = validate_deck_legality(&build.deck, DeckFormat::Limited40, &self.catalog);
        Ok(build)
    }

    fn submit_pick_internal(
        &mut self,
        seat: usize,
        card_uid: u64,
        was_hate_draft: bool,
        was_auto_pick: bool,
    ) -> Result<PickRecord, DraftEngineError> {
        if self.phase == DraftPhase::Complete {
            return Err(DraftEngineError::DraftAlreadyComplete);
        }
        if seat >= self.config.seat_count {
            return Err(DraftEngineError::InvalidSeat {
                seat,
                seat_count: self.config.seat_count,
            });
        }
        if self.pending_picks[seat].is_some() {
            return Err(DraftEngineError::SeatAlreadyPicked { seat });
        }

        let pack_size_before_pick = self.active_packs[seat].len();
        let pack_id = self.active_packs[seat].pack_id;
        let card_pos = self.active_packs[seat]
            .cards
            .iter()
            .position(|c| c.uid == card_uid)
            .ok_or(DraftEngineError::CardUidNotInPack { seat, card_uid })?;

        let card = self.active_packs[seat].cards.remove(card_pos);
        let was_wheeled = self.pick_in_round >= self.config.seat_count
            && self.seats[seat]
                .first_seen_packs
                .get(&pack_id)
                .is_some_and(|uids| uids.contains(&card.uid));

        let open_colors = self.seats[seat].signal_tracker.top_open_colors();
        let signal_score = self.seats[seat]
            .signal_tracker
            .card_signal_score(card.template.color_mask);

        if was_wheeled {
            self.wheel_events.push(WheelEvent {
                round: self.round,
                pack_id,
                seat,
                card_uid: card.uid,
                card_name: card.template.name.clone(),
                returned_at_pick: self.pick_in_round,
            });
        }

        let record = PickRecord {
            pick_number_global: self.pick_log.len() + 1,
            round: self.round,
            pick_in_round: self.pick_in_round,
            seat,
            pass_direction: self.pass_direction(),
            card_uid: card.uid,
            card_id: card.template.card_id.clone(),
            card_name: card.template.name.clone(),
            color_mask: card.template.color_mask,
            rarity: card.template.rarity,
            pack_id,
            pack_size_before_pick,
            was_wheeled,
            was_hate_draft,
            was_auto_pick,
            signal_score,
            open_colors,
        };

        self.seats[seat].record_card(card, was_wheeled);
        self.pending_picks[seat] = Some(record.clone());
        self.pick_log.push(record.clone());

        if self.pending_picks.iter().all(Option::is_some) {
            self.advance_after_synchronized_pick();
        }

        Ok(record)
    }

    fn advance_after_synchronized_pick(&mut self) {
        self.pending_picks.fill(None);
        self.pick_timer.reset();

        if self.active_packs.iter().any(|p| !p.is_empty()) {
            match self.pass_direction() {
                PassDirection::Left => self.active_packs.rotate_right(1),
                PassDirection::Right => self.active_packs.rotate_left(1),
            }
            self.pick_in_round += 1;
            for (seat_idx, pack) in self.active_packs.iter().enumerate() {
                self.seats[seat_idx]
                    .signal_tracker
                    .observe_pack(pack, self.pick_in_round);
            }
            return;
        }

        // End of round: open next pack round or finish draft.
        self.round += 1;
        self.pick_in_round = 0;
        if let Some(next_round) = self.all_round_packs.first().cloned() {
            let _ = self.all_round_packs.remove(0);
            self.active_packs = next_round;
            record_first_seen(&mut self.seats, &self.active_packs);
        } else {
            self.active_packs.clear();
            self.phase = DraftPhase::Complete;
        }
    }
}

fn record_first_seen(seats: &mut [DraftSeatState], packs: &[BoosterPack]) {
    for (seat_idx, pack) in packs.iter().enumerate() {
        let uids: Vec<u64> = pack.cards.iter().map(|c| c.uid).collect();
        seats[seat_idx].first_seen_packs.insert(pack.pack_id, uids);
    }
}

fn evaluate_bot_pick(
    seat: &DraftSeatState,
    pack: &BoosterPack,
    round: usize,
    pick_in_round: usize,
) -> (u64, bool) {
    let primary = seat.primary_colors();
    let primary_mask = ColorMask::from_colors(&primary);
    let committed = seat.pool.len() >= 6;
    let open_mask = ColorMask::from_colors(&seat.signal_tracker.top_open_colors());

    let mut best: Option<(i32, u64, bool)> = None;
    for card in &pack.cards {
        let (score, is_hate) = score_card_for_seat(
            seat,
            &card.template,
            primary_mask,
            open_mask,
            committed,
            round,
            pick_in_round,
        );
        let replace = match best {
            None => true,
            Some((best_score, best_uid, _)) => {
                score > best_score || (score == best_score && card.uid < best_uid)
            }
        };
        if replace {
            best = Some((score, card.uid, is_hate));
        }
    }

    match best {
        Some((_, uid, is_hate)) => (uid, is_hate),
        None => (0, false),
    }
}

fn score_card_for_seat(
    seat: &DraftSeatState,
    tpl: &DraftCardTemplate,
    primary_mask: ColorMask,
    open_mask: ColorMask,
    committed: bool,
    round: usize,
    pick_in_round: usize,
) -> (i32, bool) {
    let mut score = i32::from(tpl.power_rating);

    // Slight penalty against drafting basic lands when non-basics are available.
    if tpl.is_basic_land {
        score -= 40;
    }

    let is_colorless = tpl.color_mask.is_empty();
    let on_color =
        is_colorless || (!primary_mask.is_empty() && tpl.color_mask.is_subset_of(primary_mask));
    let shares_color =
        !primary_mask.is_empty() && !tpl.color_mask.intersection(primary_mask).is_empty();

    if committed {
        if on_color {
            score += 24;
        } else if shares_color {
            score += 10;
        } else {
            score -= 12;
        }
    } else if shares_color {
        score += 10;
    }

    // Strategy-specific adjustments.
    let mut is_hate_draft = false;
    match seat.strategy {
        BotStrategy::Balanced => {}
        BotStrategy::SignalReader => {
            let sig = seat.signal_tracker.card_signal_score(tpl.color_mask);
            score += sig.clamp(0, 30);
            if !open_mask.is_empty() && tpl.color_mask.is_subset_of(open_mask) {
                score += 12;
            }
        }
        BotStrategy::HateDrafter => {
            let is_bomb = matches!(tpl.rarity, CardRarity::Rare | CardRarity::Mythic)
                && tpl.power_rating >= 74;
            if round >= 1 && pick_in_round <= 3 && !on_color && !is_colorless && is_bomb {
                score += 38;
                is_hate_draft = true;
            }
        }
        BotStrategy::PathSynergy => {
            if let Some(path) = &tpl.path_tag {
                let count = seat.drafted_path_counts.get(path).copied().unwrap_or(0);
                score += i32::try_from(count)
                    .unwrap_or(i32::MAX)
                    .saturating_mul(8)
                    .clamp(0, 28);
            }
        }
    }

    // Favor smooth mana curve around 2-4 mana.
    let curve_bonus = match tpl.mana_value {
        2..=3 => 6,
        4 => 3,
        1 => 2,
        _ => 0,
    };
    score += curve_bonus;

    (score, is_hate_draft)
}
