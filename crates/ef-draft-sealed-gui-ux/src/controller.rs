//! Unified desktop + WASM controller for 8-player Booster Draft pods and 6-pack Sealed events.

use std::collections::{BTreeMap, BTreeSet};

use ef_draft_sealed_engine::{
    BoosterDraftEngine, BotStrategy, CardPool, DEFAULT_DRAFT_SEATS, DraftCardInstance, DraftConfig,
    DraftPhase, DraftSummary, PickRecord,
};
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckList};
use serde::{Deserialize, Serialize};

use crate::deckbuilder_ui::{LimitedDeckbuilderState, LimitedMode};
use crate::digest::json_digest;
use crate::draft_ui::{
    BoosterDraftUiState, CardDraftPreview, ColorSignalHint, PodSeatNode, PodSeatingRingView,
    SeatRole, format_pass_code, pass_target_seat, passing_from_seat,
};
use crate::error::LimitedUiError;

/// Serializable replay snapshot enabling lossless JSON round-trips for [`LimitedArenaController`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitedArenaSnapshot {
    /// Active event mode (`BoosterDraft` or `SealedPool`).
    pub mode: LimitedMode,
    /// Card pool used to seed packs (populated for Booster Draft events).
    pub draft_pool: Option<CardPool>,
    /// Draft configuration (populated for Booster Draft events).
    pub draft_config: Option<DraftConfig>,
    /// Zero-based human seat index.
    pub human_seat: usize,
    /// Chronological `(seat, card_uid)` picks replayed to reconstruct exact draft state.
    pub draft_picks: Vec<(usize, u64)>,
    /// Seconds already elapsed on the current pick clock.
    pub elapsed_timer_secs: u32,
    /// Per-seat hovered card UIDs.
    pub hovered_by_seat: BTreeMap<usize, u64>,
    /// Per-seat reserved card UIDs.
    pub reserved_by_seat: BTreeMap<usize, u64>,
    /// Per-seat most recent auto-picked card UIDs.
    pub last_auto_pick_by_seat: BTreeMap<usize, u64>,
    /// Active deckbuilder state (Sealed pool or post-draft pool).
    pub deckbuilder: Option<LimitedDeckbuilderState>,
    /// Most recent human-readable UI event message.
    pub last_event_summary: String,
}

/// Top-level Arena-grade controller driving both 8-Player Booster Draft Pods
/// and 6-Pack Sealed Pool 40-card Limited Deckbuilding.
#[derive(Debug, Clone)]
pub struct LimitedArenaController {
    mode: LimitedMode,
    draft_engine: Option<BoosterDraftEngine>,
    draft_pool: Option<CardPool>,
    draft_config: Option<DraftConfig>,
    draft_seat_roles: Vec<SeatRole>,
    seat_names: Vec<String>,
    human_seat: usize,
    pending_human_picks: BTreeSet<usize>,
    hovered_by_seat: BTreeMap<usize, u64>,
    reserved_by_seat: BTreeMap<usize, u64>,
    last_auto_pick_by_seat: BTreeMap<usize, u64>,
    elapsed_timer_secs: u32,
    deckbuilder: Option<LimitedDeckbuilderState>,
    catalog: CardCatalogSnapshot,
    last_event_summary: String,
}

impl LimitedArenaController {
    /// Starts a standard 8-player Booster Draft (seat 0 human + 7 tactical color-reading bots).
    pub fn new_standard_8p_draft(pool: CardPool, seed: u64) -> Result<Self, LimitedUiError> {
        let mut config = DraftConfig::standard_8p(seed);
        config.bot_strategies = vec![
            BotStrategy::Balanced,
            BotStrategy::SignalReader,
            BotStrategy::SignalReader,
            BotStrategy::PathSynergy,
            BotStrategy::HateDrafter,
            BotStrategy::SignalReader,
            BotStrategy::PathSynergy,
            BotStrategy::Balanced,
        ];
        Self::new_booster_draft(pool, config, 0)
    }

    /// Starts a configurable Booster Draft pod with one designated human seat.
    pub fn new_booster_draft(
        pool: CardPool,
        config: DraftConfig,
        human_seat: usize,
    ) -> Result<Self, LimitedUiError> {
        if human_seat >= config.seat_count {
            return Err(LimitedUiError::InvalidSeat {
                seat: human_seat,
                seat_count: config.seat_count,
            });
        }
        let catalog = pool.to_catalog_snapshot()?;
        let engine = BoosterDraftEngine::new(pool.clone(), config.clone())?;
        let draft_seat_roles: Vec<SeatRole> = (0..config.seat_count)
            .map(|seat| {
                if seat == human_seat {
                    SeatRole::Human
                } else {
                    SeatRole::Bot(config.strategy_for(seat))
                }
            })
            .collect();
        let seat_names: Vec<String> = (0..config.seat_count)
            .map(|seat| {
                if seat == human_seat {
                    format!("Seat {} (You)", seat + 1)
                } else {
                    format!(
                        "Seat {} ({})",
                        seat + 1,
                        draft_seat_roles[seat].badge_label()
                    )
                }
            })
            .collect();

        Ok(Self {
            mode: LimitedMode::BoosterDraft,
            draft_engine: Some(engine),
            draft_pool: Some(pool),
            draft_config: Some(config),
            draft_seat_roles,
            seat_names,
            human_seat,
            pending_human_picks: BTreeSet::new(),
            hovered_by_seat: BTreeMap::new(),
            reserved_by_seat: BTreeMap::new(),
            last_auto_pick_by_seat: BTreeMap::new(),
            elapsed_timer_secs: 0,
            deckbuilder: None,
            catalog,
            last_event_summary: "Booster Draft pod seated - open Pack 1 (P1L).".to_owned(),
        })
    }

    /// Starts a 6-pack, 90-card Sealed Pool event from the provided `pool`.
    pub fn new_sealed_event(pool: CardPool, seed: u64) -> Result<Self, LimitedUiError> {
        let catalog = pool.to_catalog_snapshot()?;
        let deckbuilder = LimitedDeckbuilderState::open_standard_sealed(pool, seed)?;
        let pool_size = deckbuilder.pool_size();
        Ok(Self {
            mode: LimitedMode::SealedPool,
            draft_engine: None,
            draft_pool: None,
            draft_config: None,
            draft_seat_roles: Vec::new(),
            seat_names: Vec::new(),
            human_seat: 0,
            pending_human_picks: BTreeSet::new(),
            hovered_by_seat: BTreeMap::new(),
            reserved_by_seat: BTreeMap::new(),
            last_auto_pick_by_seat: BTreeMap::new(),
            elapsed_timer_secs: 0,
            deckbuilder: Some(deckbuilder),
            catalog,
            last_event_summary: format!("Opened 6-pack Sealed Pool ({pool_size} cards)."),
        })
    }

    /// Starts a standard 6-pack Sealed event over the combined HSR catalog.
    pub fn new_standard_sealed(seed: u64) -> Result<Self, LimitedUiError> {
        Self::new_sealed_event(CardPool::from_hsr_combined(), seed)
    }

    /// Active event mode (`BoosterDraft` or `SealedPool`).
    #[must_use]
    pub const fn mode(&self) -> LimitedMode {
        self.mode
    }

    /// Human seat index in Booster Draft mode.
    #[must_use]
    pub const fn human_seat(&self) -> usize {
        self.human_seat
    }

    /// Last status banner message emitted by the controller.
    #[must_use]
    pub fn last_event_summary(&self) -> &str {
        &self.last_event_summary
    }

    /// Returns the active [`BoosterDraftEngine`] if in Booster Draft mode.
    #[must_use]
    pub fn draft_engine(&self) -> Option<&BoosterDraftEngine> {
        self.draft_engine.as_ref()
    }

    /// Returns the active [`LimitedDeckbuilderState`], if opened.
    #[must_use]
    pub fn deckbuilder(&self) -> Option<&LimitedDeckbuilderState> {
        self.deckbuilder.as_ref()
    }

    /// Returns a mutable reference to the active [`LimitedDeckbuilderState`], if opened.
    pub fn deckbuilder_mut(&mut self) -> Option<&mut LimitedDeckbuilderState> {
        self.deckbuilder.as_mut()
    }

    /// Updates the hovered card preview for `seat` without committing a pick.
    pub fn hover_card(&mut self, seat: usize, card_uid: Option<u64>) -> Result<(), LimitedUiError> {
        self.ensure_valid_seat_and_pack_card(seat, card_uid)?;
        match card_uid {
            Some(uid) => {
                let _ = self.hovered_by_seat.insert(seat, uid);
            }
            None => {
                let _ = self.hovered_by_seat.remove(&seat);
            }
        }
        Ok(())
    }

    /// Reserves (soft-selects) a card in `seat`'s active pack before locking in the pick.
    pub fn reserve_card(
        &mut self,
        seat: usize,
        card_uid: Option<u64>,
    ) -> Result<(), LimitedUiError> {
        self.ensure_valid_seat_and_pack_card(seat, card_uid)?;
        match card_uid {
            Some(uid) => {
                let _ = self.reserved_by_seat.insert(seat, uid);
            }
            None => {
                let _ = self.reserved_by_seat.remove(&seat);
            }
        }
        Ok(())
    }

    /// Locks in a pick for `seat`, then runs bot picks for remaining seats to pass packs.
    pub fn lock_pick(&mut self, seat: usize, card_uid: u64) -> Result<PickRecord, LimitedUiError> {
        let engine = self
            .draft_engine
            .as_mut()
            .ok_or(LimitedUiError::DraftNotActive)?;
        let before_round = engine.current_round();
        let before_pick = engine.pick_in_round();
        let record = engine.submit_pick(seat, card_uid)?;
        self.after_human_pick(seat, &record, before_round, before_pick)?;
        Ok(record)
    }

    /// Locks in the card previously soft-selected via [`Self::reserve_card`].
    pub fn lock_reserved_pick(&mut self, seat: usize) -> Result<PickRecord, LimitedUiError> {
        let uid = self
            .reserved_by_seat
            .get(&seat)
            .copied()
            .ok_or(LimitedUiError::NoReservedCard { seat })?;
        self.lock_pick(seat, uid)
    }

    /// Advances the pick countdown timer by `elapsed_secs`.
    ///
    /// When the clock hits zero, automatically drafts the highest-rated card in the human
    /// seat's active pack and steps the remaining bots so the pod advances cleanly.
    pub fn tick_timer(&mut self, elapsed_secs: u32) -> Result<Option<PickRecord>, LimitedUiError> {
        let engine = self
            .draft_engine
            .as_mut()
            .ok_or(LimitedUiError::DraftNotActive)?;
        if engine.phase() == DraftPhase::Complete {
            return Ok(None);
        }
        let timed_out = engine.tick_timer(elapsed_secs);
        self.elapsed_timer_secs = self.elapsed_timer_secs.saturating_add(elapsed_secs);
        if !timed_out {
            return Ok(None);
        }

        let human = self.human_seat;
        let before_round = engine.current_round();
        let before_pick = engine.pick_in_round();
        let record = if self.pending_human_picks.contains(&human) {
            // Human already picked; still clear bots so the step completes.
            let records = engine.auto_pick_remaining_seats()?;
            self.clear_step_state();
            if let Some(first) = records.first() {
                self.last_event_summary = format!(
                    "Timer expired - bots completed step ({} pick(s)).",
                    records.len()
                );
                return Ok(Some(first.clone()));
            }
            return Ok(None);
        } else {
            let best_uid = highest_rated_uid(
                engine
                    .current_pack_for(human)
                    .ok_or(LimitedUiError::DraftNotActive)?,
            )
            .ok_or(LimitedUiError::DraftNotActive)?;
            let pick = engine.submit_pick(human, best_uid)?;
            let _ = self.last_auto_pick_by_seat.insert(human, pick.card_uid);
            pick
        };

        self.after_human_pick(human, &record, before_round, before_pick)?;
        self.last_event_summary = format!(
            "Timer expired - auto-picked {} (highest rated).",
            record.card_name
        );
        Ok(Some(record))
    }

    /// Drives any remaining draft picks with tactical bot evaluations until completion.
    pub fn auto_draft_remaining(&mut self) -> Result<DraftSummary, LimitedUiError> {
        let engine = self
            .draft_engine
            .as_mut()
            .ok_or(LimitedUiError::DraftNotActive)?;
        let summary = engine.run_full_draft()?;
        self.clear_step_state();
        self.last_event_summary = format!(
            "Draft complete - {} cards drafted across {} seats.",
            summary.total_cards_drafted, summary.seat_count
        );
        Ok(summary)
    }

    /// Produces a **strictly redacted** [`BoosterDraftUiState`] for `seat`.
    ///
    /// Other seats' active packs and private drafted pools are never exposed while the draft
    /// is still running; `revealed_all_pools` remains `None` until `DraftPhase::Complete`.
    pub fn view_for_seat(&self, seat: usize) -> Result<BoosterDraftUiState, LimitedUiError> {
        let engine = self
            .draft_engine
            .as_ref()
            .ok_or(LimitedUiError::DraftNotActive)?;
        let seat_count = engine.config().seat_count;
        if seat >= seat_count {
            return Err(LimitedUiError::InvalidSeat { seat, seat_count });
        }

        let phase = engine.phase();
        let round = engine.current_round();
        let pick_in_round = engine.pick_in_round();
        let pass_direction = engine.pass_direction();
        let pass_code = if phase == DraftPhase::Complete {
            "DONE".to_owned()
        } else {
            format_pass_code(round, pass_direction)
        };
        let timer = engine.pick_timer();
        let viewer_state = engine.seat_state(seat)?;
        let viewer_has_picked =
            phase == DraftPhase::WaitingForPicks && self.pending_human_picks.contains(&seat);

        let active_pack: Option<Vec<DraftCardInstance>> =
            if phase == DraftPhase::WaitingForPicks && !viewer_has_picked {
                engine.current_pack_for(seat).map(|p| p.cards.clone())
            } else {
                None
            };

        let open_colors = viewer_state.signal_tracker.top_open_colors();
        let color_signal_hint = ColorSignalHint::from_signals(
            open_colors.clone(),
            viewer_state.signal_tracker.passed_rare_signals,
            viewer_state.signal_tracker.packs_observed,
        );

        let hovered_card_uid = self.hovered_by_seat.get(&seat).copied();
        let reserved_card_uid = self.reserved_by_seat.get(&seat).copied();
        let preview_uid = hovered_card_uid.or(reserved_card_uid);
        let hovered_preview = preview_uid.and_then(|uid| {
            active_pack
                .as_ref()?
                .iter()
                .find(|c| c.uid == uid)
                .map(|c| {
                    let on_signal = open_colors
                        .iter()
                        .any(|col| c.template.color_mask.contains(*col));
                    CardDraftPreview {
                        uid: c.uid,
                        name: c.template.name.clone(),
                        color_mask: c.template.color_mask,
                        mana_value: c.template.mana_value,
                        rarity: c.template.rarity,
                        type_line: c.template.type_line.clone(),
                        oracle_text: c.template.oracle_text.clone(),
                        power_rating: c.template.power_rating,
                        on_signal,
                        is_reserved: reserved_card_uid == Some(c.uid),
                    }
                })
        });

        let mut ring_seats = Vec::with_capacity(seat_count);
        for idx in 0..seat_count {
            let st = engine.seat_state(idx)?;
            let is_viewer = idx == seat;
            let has_picked = if is_viewer {
                viewer_has_picked
            } else {
                phase == DraftPhase::WaitingForPicks && self.pending_human_picks.contains(&idx)
            };
            let active_pack_size = if phase == DraftPhase::Complete {
                None
            } else {
                engine
                    .current_pack_for(idx)
                    .map(ef_draft_sealed_engine::BoosterPack::len)
            };
            let queued_packs_count = if phase == DraftPhase::Complete {
                0
            } else if active_pack_size.is_some_and(|n| n > 0) && !has_picked {
                1
            } else {
                0
            };
            let angle_deg = (180.0 + (idx as f32 * (360.0 / seat_count as f32))) % 360.0;
            let primary_colors = if is_viewer || phase == DraftPhase::Complete {
                Some(st.primary_colors())
            } else {
                None
            };
            ring_seats.push(PodSeatNode {
                seat_index: idx,
                display_name: self
                    .seat_names
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| format!("Seat {}", idx + 1)),
                role: self
                    .draft_seat_roles
                    .get(idx)
                    .copied()
                    .unwrap_or(SeatRole::Bot(BotStrategy::Balanced)),
                angle_deg,
                has_picked_this_step: has_picked,
                queued_packs_count,
                active_pack_size,
                drafted_count: st.pool.len(),
                primary_colors,
                pass_target_seat: pass_target_seat(idx, seat_count, pass_direction),
                passing_from_seat: passing_from_seat(idx, seat_count, pass_direction),
                is_viewer,
            });
        }

        let revealed_all_pools = if phase == DraftPhase::Complete {
            let mut pools = Vec::with_capacity(seat_count);
            for idx in 0..seat_count {
                pools.push(engine.seat_pool(idx)?.to_vec());
            }
            Some(pools)
        } else {
            None
        };

        let mut view = BoosterDraftUiState {
            phase,
            viewer_seat: seat,
            round,
            round_display: if phase == DraftPhase::Complete {
                engine.config().packs_per_seat
            } else {
                round + 1
            },
            pick_in_round,
            pick_display: if phase == DraftPhase::Complete {
                engine.config().pack_size
            } else {
                pick_in_round + 1
            },
            pass_direction,
            pass_code: pass_code.clone(),
            pick_timer_secs: timer.seconds_remaining,
            pick_timer_limit_secs: timer.limit_seconds,
            pick_timer_timed_out: timer.timed_out,
            viewer_has_picked,
            active_pack,
            hovered_card_uid,
            reserved_card_uid,
            hovered_preview,
            viewer_picks: viewer_state.pool.clone(),
            viewer_color_counts: viewer_state.drafted_color_counts.clone(),
            color_signal_hint,
            pod_ring: PodSeatingRingView {
                seat_count,
                round_number: if phase == DraftPhase::Complete {
                    engine.config().packs_per_seat
                } else {
                    round + 1
                },
                pick_number: if phase == DraftPhase::Complete {
                    engine.config().pack_size
                } else {
                    pick_in_round + 1
                },
                pass_direction,
                pass_code,
                seats: ring_seats,
            },
            revealed_all_pools,
            last_auto_picked_card_uid: self.last_auto_pick_by_seat.get(&seat).copied(),
            wheeled_card_uids: viewer_state.wheeled_card_uids.clone(),
            digest: 0,
        };
        view.digest = json_digest(&view)?;
        Ok(view)
    }

    /// Transitions a completed Booster Draft seat into the 40-card Limited deckbuilder.
    pub fn open_draft_deckbuilder(
        &mut self,
        seat: usize,
    ) -> Result<&mut LimitedDeckbuilderState, LimitedUiError> {
        let engine = self
            .draft_engine
            .as_ref()
            .ok_or(LimitedUiError::DraftNotActive)?;
        if engine.phase() != DraftPhase::Complete {
            return Err(LimitedUiError::DraftNotComplete);
        }
        let cards = engine.seat_pool(seat)?.to_vec();
        let builder = LimitedDeckbuilderState::from_draft_pool(
            cards,
            format!(
                "{} - Seat {} Draft Pool",
                engine.card_pool().label,
                seat + 1
            ),
            engine.config().seed,
            engine.config().packs_per_seat,
            self.catalog.clone(),
        );
        self.deckbuilder = Some(builder);
        self.last_event_summary = format!("Opened Seat {} drafted pool in deckbuilder.", seat + 1);
        self.deckbuilder
            .as_mut()
            .ok_or(LimitedUiError::DeckbuilderNotActive)
    }

    /// Exports the current Limited deck as a structured [`DeckList`].
    pub fn export_decklist(&self) -> Result<DeckList, LimitedUiError> {
        let builder = self
            .deckbuilder
            .as_ref()
            .ok_or(LimitedUiError::DeckbuilderNotActive)?;
        builder.export_decklist()
    }

    /// Captures a lossless serializable snapshot of the controller state.
    #[must_use]
    pub fn to_snapshot(&self) -> LimitedArenaSnapshot {
        let draft_picks = self
            .draft_engine
            .as_ref()
            .map(|e| e.pick_log().iter().map(|p| (p.seat, p.card_uid)).collect())
            .unwrap_or_default();
        LimitedArenaSnapshot {
            mode: self.mode,
            draft_pool: self.draft_pool.clone(),
            draft_config: self.draft_config.clone(),
            human_seat: self.human_seat,
            draft_picks,
            elapsed_timer_secs: self.elapsed_timer_secs,
            hovered_by_seat: self.hovered_by_seat.clone(),
            reserved_by_seat: self.reserved_by_seat.clone(),
            last_auto_pick_by_seat: self.last_auto_pick_by_seat.clone(),
            deckbuilder: self.deckbuilder.clone(),
            last_event_summary: self.last_event_summary.clone(),
        }
    }

    /// Reconstructs an identical controller from a [`LimitedArenaSnapshot`].
    pub fn from_snapshot(snapshot: LimitedArenaSnapshot) -> Result<Self, LimitedUiError> {
        let mut controller = match snapshot.mode {
            LimitedMode::BoosterDraft => {
                let pool = snapshot.draft_pool.ok_or(LimitedUiError::DraftNotActive)?;
                let config = snapshot
                    .draft_config
                    .ok_or(LimitedUiError::DraftNotActive)?;
                let mut ctrl = Self::new_booster_draft(pool, config, snapshot.human_seat)?;
                if let Some(engine) = ctrl.draft_engine.as_mut() {
                    for (seat, card_uid) in snapshot.draft_picks {
                        let _ = engine.submit_pick(seat, card_uid)?;
                    }
                    if snapshot.elapsed_timer_secs > 0
                        && engine.phase() == DraftPhase::WaitingForPicks
                    {
                        let _ = engine.tick_timer(snapshot.elapsed_timer_secs);
                    }
                }
                ctrl
            }
            LimitedMode::SealedPool => {
                let builder = snapshot
                    .deckbuilder
                    .clone()
                    .ok_or(LimitedUiError::DeckbuilderNotActive)?;
                let catalog = builder.catalog.clone();
                Self {
                    mode: LimitedMode::SealedPool,
                    draft_engine: None,
                    draft_pool: None,
                    draft_config: None,
                    draft_seat_roles: Vec::new(),
                    seat_names: Vec::new(),
                    human_seat: 0,
                    pending_human_picks: BTreeSet::new(),
                    hovered_by_seat: BTreeMap::new(),
                    reserved_by_seat: BTreeMap::new(),
                    last_auto_pick_by_seat: BTreeMap::new(),
                    elapsed_timer_secs: 0,
                    deckbuilder: Some(builder),
                    catalog,
                    last_event_summary: String::new(),
                }
            }
        };
        controller.elapsed_timer_secs = snapshot.elapsed_timer_secs;
        controller.hovered_by_seat = snapshot.hovered_by_seat;
        controller.reserved_by_seat = snapshot.reserved_by_seat;
        controller.last_auto_pick_by_seat = snapshot.last_auto_pick_by_seat;
        controller.deckbuilder = snapshot.deckbuilder;
        controller.last_event_summary = snapshot.last_event_summary;
        Ok(controller)
    }

    /// Serializes the controller state to JSON via [`LimitedArenaSnapshot`].
    pub fn to_json(&self) -> Result<String, LimitedUiError> {
        Ok(serde_json::to_string_pretty(&self.to_snapshot())?)
    }

    /// Reconstructs a controller from JSON emitted by [`Self::to_json`].
    pub fn from_json(raw: &str) -> Result<Self, LimitedUiError> {
        let snapshot: LimitedArenaSnapshot = serde_json::from_str(raw)?;
        Self::from_snapshot(snapshot)
    }

    /// Computes a deterministic FNV-1a digest over the current controller snapshot.
    pub fn digest(&self) -> Result<u64, LimitedUiError> {
        json_digest(&self.to_snapshot())
    }

    fn after_human_pick(
        &mut self,
        seat: usize,
        record: &PickRecord,
        before_round: usize,
        before_pick: usize,
    ) -> Result<(), LimitedUiError> {
        let _ = self.hovered_by_seat.remove(&seat);
        let _ = self.reserved_by_seat.remove(&seat);
        let _ = self.pending_human_picks.insert(seat);

        let engine = self
            .draft_engine
            .as_mut()
            .ok_or(LimitedUiError::DraftNotActive)?;
        if engine.phase() == DraftPhase::WaitingForPicks
            && engine.current_round() == before_round
            && engine.pick_in_round() == before_pick
        {
            // Advance all bots so packs pass immediately for solo + 7-bot play.
            let _ = engine.auto_pick_remaining_seats()?;
        }
        let summary = match engine.phase() {
            DraftPhase::WaitingForPicks => format!(
                "Drafted {} - passing {} (P{}P{}).",
                record.card_name,
                format_pass_code(engine.current_round(), engine.pass_direction()),
                engine.current_round() + 1,
                engine.pick_in_round() + 1
            ),
            DraftPhase::Complete => format!("Drafted {} - pod draft complete!", record.card_name),
        };
        self.clear_step_state();
        self.last_event_summary = summary;
        Ok(())
    }

    fn clear_step_state(&mut self) {
        self.pending_human_picks.clear();
        self.hovered_by_seat.clear();
        self.reserved_by_seat.clear();
        self.elapsed_timer_secs = 0;
    }

    fn ensure_valid_seat_and_pack_card(
        &self,
        seat: usize,
        card_uid: Option<u64>,
    ) -> Result<(), LimitedUiError> {
        let engine = self
            .draft_engine
            .as_ref()
            .ok_or(LimitedUiError::DraftNotActive)?;
        let seat_count = engine.config().seat_count;
        if seat >= seat_count {
            return Err(LimitedUiError::InvalidSeat { seat, seat_count });
        }
        if let Some(uid) = card_uid {
            let pack = engine
                .current_pack_for(seat)
                .ok_or(LimitedUiError::CardNotFound {
                    card_uid: uid,
                    zone: "active_pack",
                })?;
            if !pack.cards.iter().any(|c| c.uid == uid) {
                return Err(LimitedUiError::CardNotFound {
                    card_uid: uid,
                    zone: "active_pack",
                });
            }
        }
        Ok(())
    }
}

fn highest_rated_uid(pack: &ef_draft_sealed_engine::BoosterPack) -> Option<u64> {
    pack.cards
        .iter()
        .max_by(|a, b| {
            a.template
                .power_rating
                .cmp(&b.template.power_rating)
                .then_with(|| b.uid.cmp(&a.uid))
        })
        .map(|c| c.uid)
}

/// Default seat count exported for pod ring UI clients (`8`).
#[must_use]
pub const fn standard_pod_seat_count() -> usize {
    DEFAULT_DRAFT_SEATS
}
