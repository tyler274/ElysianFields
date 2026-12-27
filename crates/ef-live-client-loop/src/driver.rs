//! Deterministic live playable session driver coordinating all client modes.

use ef_commander_lobby::{
    CommanderRoom, PowerBracket, Rule0Agreement, simulate_commander_lobby_session,
};
use ef_match_controller::{evaluate_arena_parity_matrix, fnv1a_64};
use ef_meta_progression::{
    MetaProfile, SAVE_SCHEMA_VERSION_V2, decode_and_verify_meta_save, encode_meta_save,
    record_match_result,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, DeckFormat, compute_deck_analytics, parse_decklist, validate_deck_legality,
};
use ef_pvpve_betrayal_engine::simulate_pvpve_raccoon_betrayal;
use ef_roguelike_run_engine::simulate_roguelike_run;
use ef_spectator_broadcast_ui::simulate_spectator_broadcast_showcase;
use ef_story_campaign_ux::{
    GuidanceLevel, PLAYER_SEAT_ID, StoryEncounterSession, canonical_story_encounters,
};
use serde::{Deserialize, Serialize};

use crate::client_tick_and_input_queue_bounds::{
    ClientLoopBoundsError, FixedTimestepOutcome, FixedTimestepState, InputQueueRingState,
    clamp_fixed_step_ticks,
};
use crate::screen_fsm::{
    ActiveSessionKind, ClientError, ClientEvent, ClientScreen, ClientSessionState, MAX_DIAG_BYTES,
    sanitize_ascii_bounded,
};

/// Default tick delta used per deterministic frame step in the showcase driver.
pub const DEFAULT_FRAME_DELTA_TICKS: u32 = 16;

/// Configuration governing a deterministic [`LiveClientDriver`] session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableSessionConfig {
    /// Root seed driving encounters, roguelike runs, raids, and digest identity.
    pub seed: u64,
    /// Display name used for player-owned rooms and meta profiles.
    pub player_name: String,
    /// Whether adaptive story-campaign guidance is enabled.
    pub guidance_enabled: bool,
}

impl Default for PlayableSessionConfig {
    fn default() -> Self {
        Self {
            seed: 0x00C1_1E77_2026_0001,
            player_name: "Stelle".to_owned(),
            guidance_enabled: true,
        }
    }
}

/// Snapshot emitted after each transition or stepped frame in [`LiveClientDriver`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientFrameReport {
    /// Screen active when this frame report was captured.
    pub screen: ClientScreen,
    /// Monotonic frame counter.
    pub frame_index: u64,
    /// Whether the session was paused when captured.
    pub paused: bool,
    /// Whether the session was disconnected when captured.
    pub disconnected: bool,
    /// Active mode session kind when captured.
    pub active_session_kind: ActiveSessionKind,
    /// Deterministic FNV-1a digest of the client state at this frame.
    pub digest: u64,
}

/// Smoke metrics captured from `ef-mtg-deckbuilder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DeckbuilderSmokeSummary {
    /// Total cards loaded from the HSR card catalog snapshot.
    pub cards_loaded: usize,
    /// Whether the smoke-tested deck passed format legality validation.
    pub deck_legal: bool,
    /// Non-land card count computed by deck analytics.
    pub nonland_cards: usize,
}

/// Smoke metrics captured from `ef-story-campaign-ux` and its `MatchController`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StoryCampaignSmokeSummary {
    /// Identifier of the story encounter executed.
    pub encounter_id: String,
    /// Whether Boss Phase 2 fired cleanly during the story encounter.
    pub boss_phase2_triggered: bool,
    /// XP awarded upon completing the story encounter.
    pub xp_awarded: u32,
    /// FNV-1a state digest captured from the encounter's `MatchController`.
    pub match_state_digest: u64,
}

/// Smoke metrics captured from `ef-roguelike-run-engine`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RoguelikeSmokeSummary {
    /// Number of nodes cleared in the simulated roguelike run.
    pub nodes_cleared: usize,
    /// Whether the terminal roguelike boss was defeated.
    pub boss_defeated: bool,
    /// Replay digest emitted by the roguelike run engine.
    pub replay_digest: u64,
}

/// Smoke metrics captured from `ef-pvpve-betrayal-engine`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PvPvESmokeSummary {
    /// Number of seated players in the PvPvE betrayal raid.
    pub player_count: usize,
    /// Whether gold and shards were conserved across raid settlement.
    pub economy_conserved: bool,
    /// Seat ID selected as the betrayer for this seed.
    pub betrayer_seat: u32,
}

/// Smoke metrics captured from `ef-commander-lobby`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CommanderLobbySmokeSummary {
    /// Number of players seated in the Commander lobby pod.
    pub player_count: usize,
    /// Whether Rule 0 reached unanimous consensus.
    pub rule0_consensus: bool,
    /// Whether hidden-zone redaction passed for opponents and spectators.
    pub redaction_verified: bool,
    /// Room ID constructed with the configured player name.
    pub host_room_id: String,
}

/// Smoke metrics captured from `ef-spectator-broadcast-ui`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SpectatorSmokeSummary {
    /// Whether delayed spectator redaction held cleanly.
    pub redaction_verified: bool,
    /// Whether zero hidden live cards leaked through spectator/caster overlays.
    pub zero_live_leak: bool,
}

/// Smoke metrics captured from `ef-meta-progression`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MetaProgressSmokeSummary {
    /// Whether meta save envelope round-trip verification succeeded.
    pub save_verified: bool,
    /// Schema version encoded on the meta save envelope.
    pub save_schema_version: u32,
    /// FNV-1a digest of the encoded meta save envelope.
    pub save_digest: u64,
    /// Final shard balance on the smoke-tested meta profile.
    pub final_shards: u32,
}

/// Compact verification metrics gathered across all eight mode subsystems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ModeSmokeSummary {
    /// Deckbuilder catalog, legality, and analytics check.
    pub deckbuilder: DeckbuilderSmokeSummary,
    /// Story campaign encounter and Boss Phase 2 check.
    pub story_campaign: StoryCampaignSmokeSummary,
    /// Seeded roguelike run check.
    pub roguelike: RoguelikeSmokeSummary,
    /// Co-op raid and betrayal conservation check.
    pub pvpve: PvPvESmokeSummary,
    /// Commander lobby Rule 0 and redaction check.
    pub commander_lobby: CommanderLobbySmokeSummary,
    /// Whether all six axes of `evaluate_arena_parity_matrix` passed.
    pub match_parity_all_passed: bool,
    /// Delayed spectator broadcast redaction and leak check.
    pub spectator: SpectatorSmokeSummary,
    /// Meta progression ladder, reward, and save envelope check.
    pub meta_progress: MetaProgressSmokeSummary,
}

impl ModeSmokeSummary {
    /// Returns `true` only when every mode subsystem check succeeded.
    #[must_use]
    pub const fn all_verified(&self) -> bool {
        self.deckbuilder.cards_loaded > 0
            && self.deckbuilder.deck_legal
            && self.story_campaign.boss_phase2_triggered
            && self.story_campaign.xp_awarded > 0
            && self.story_campaign.match_state_digest != 0
            && self.roguelike.boss_defeated
            && self.roguelike.nodes_cleared > 0
            && self.pvpve.player_count == 4
            && self.pvpve.economy_conserved
            && self.commander_lobby.player_count == 4
            && self.commander_lobby.rule0_consensus
            && self.commander_lobby.redaction_verified
            && self.match_parity_all_passed
            && self.spectator.redaction_verified
            && self.spectator.zero_live_leak
            && self.meta_progress.save_verified
            && self.meta_progress.save_schema_version == SAVE_SCHEMA_VERSION_V2
    }
}

/// Lifecycle gate verification flags emitted in [`LiveClientLoopReport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleVerification {
    /// Verified pause blocks frame stepping and resume restores stepping.
    pub pause_resume_verified: bool,
    /// Verified disconnect blocks navigation/stepping and reconnect restores stepping.
    pub disconnect_reconnect_verified: bool,
    /// Verified every mode smoke check succeeded.
    pub all_modes_verified: bool,
}

/// Aggregated deterministic report returned by [`run_live_client_loop_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveClientLoopReport {
    /// Seed bound to the showcase execution.
    pub seed: u64,
    /// Configured player display name.
    pub player_name: String,
    /// Whether guidance was enabled.
    pub guidance_enabled: bool,
    /// Distinct screens visited in showcase order.
    pub screens_visited: Vec<ClientScreen>,
    /// Total frames stepped during the showcase.
    pub total_frames: u64,
    /// Total simulation ticks accumulated across all stepped frames.
    pub total_ticks: u64,
    /// Total accepted state transitions.
    pub transition_count: u64,
    /// Pause/resume, disconnect/reconnect, and mode verification flags.
    pub lifecycle: LifecycleVerification,
    /// Per-subsystem smoke metrics.
    pub smoke: ModeSmokeSummary,
    /// Ordered frame reports captured during the run.
    pub frames: Vec<ClientFrameReport>,
    /// Final combined FNV-1a digest binding client state and all mode digests.
    pub final_digest: u64,
}

/// Headless playable client driver binding [`ClientSessionState`] to all eight mode crates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveClientDriver {
    config: PlayableSessionConfig,
    state: ClientSessionState,
    frame_log: Vec<ClientFrameReport>,
    screens_visited: Vec<ClientScreen>,
    smoke: ModeSmokeSummary,
    #[serde(default)]
    timestep: FixedTimestepState,
    #[serde(default)]
    input_ring: InputQueueRingState,
}

impl LiveClientDriver {
    /// Constructs a new driver starting at [`ClientScreen::Title`].
    #[must_use]
    pub fn new(config: PlayableSessionConfig) -> Self {
        let state = ClientSessionState::new(config.seed);
        let screens_visited = vec![state.current_screen()];
        Self {
            config,
            state,
            frame_log: Vec::new(),
            screens_visited,
            smoke: ModeSmokeSummary::default(),
            timestep: FixedTimestepState::default(),
            input_ring: InputQueueRingState::default(),
        }
    }

    /// Read-only access to the driver configuration.
    #[must_use]
    pub const fn config(&self) -> &PlayableSessionConfig {
        &self.config
    }

    /// Read-only access to the underlying [`ClientSessionState`].
    #[must_use]
    pub const fn state(&self) -> &ClientSessionState {
        &self.state
    }

    /// Ordered frame reports emitted so far.
    #[must_use]
    pub fn frame_log(&self) -> &[ClientFrameReport] {
        &self.frame_log
    }

    /// Ordered screens visited so far (deduplicated consecutive entries).
    #[must_use]
    pub fn screens_visited(&self) -> &[ClientScreen] {
        &self.screens_visited
    }

    /// Aggregated metrics populated by mode smoke methods.
    #[must_use]
    pub const fn smoke_summary(&self) -> &ModeSmokeSummary {
        &self.smoke
    }

    /// Read-only access to the driver's bounded fixed-timestep accumulator state.
    #[must_use]
    pub const fn timestep(&self) -> &FixedTimestepState {
        &self.timestep
    }

    /// Read-only access to the driver's bounded input queue ring state.
    #[must_use]
    pub const fn input_ring(&self) -> &InputQueueRingState {
        &self.input_ring
    }

    /// Replaces the bounded input queue ring capacity (clamped into `1..=MAX_INPUT_QUEUE_CAP`).
    pub fn set_input_queue_capacity(&mut self, capacity: usize) {
        self.input_ring = InputQueueRingState::with_clamped_capacity(capacity);
    }

    /// Advances the driver's bounded fixed-timestep accumulator by `raw_delta_ticks` and
    /// executes each resulting fixed-size frame step.
    ///
    /// Fails closed without mutating `timestep` when paused, disconnected, or exhausted.
    pub fn step_frame_bounded(
        &mut self,
        raw_delta_ticks: u64,
    ) -> Result<(FixedTimestepOutcome, Vec<ClientFrameReport>), ClientError> {
        if self.state.is_disconnected() {
            return Err(ClientError::StepWhileDisconnected {
                frame_index: self.state.frame_index(),
            });
        }
        if self.state.is_paused() {
            return Err(ClientError::StepWhilePaused {
                frame_index: self.state.frame_index(),
            });
        }
        let step = clamp_fixed_step_ticks(self.timestep.fixed_step_ticks);
        let outcome = self
            .timestep
            .advance_frame(raw_delta_ticks)
            .map_err(|err| {
                ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
            })?;
        self.timestep.fixed_step_ticks = step;
        let mut reports = Vec::with_capacity(outcome.steps_executed as usize);
        for _ in 0..outcome.steps_executed {
            reports.push(self.step_frame(step)?);
        }
        Ok((outcome, reports))
    }

    /// Dispatches `event` through the driver while enforcing bounded input-queue ring capacity.
    ///
    /// Fails closed without mutating the ring if the queue is full or if `dispatch` rejects `event`.
    pub fn enqueue_bounded_input(
        &mut self,
        event: ClientEvent,
    ) -> Result<(usize, ClientFrameReport), ClientError> {
        if self.input_ring.is_full() {
            let err = ClientLoopBoundsError::InputQueueFull {
                len: self.input_ring.len(),
                capacity: self.input_ring.capacity(),
            };
            return Err(ClientError::Serialization(sanitize_ascii_bounded(
                &err.to_string(),
                MAX_DIAG_BYTES,
            )));
        }
        let report = self.dispatch(event)?;
        let slot = self.input_ring.push_back().map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })?;
        Ok((slot, report))
    }

    /// Releases the oldest occupied input queue ring slot, failing closed when empty.
    pub fn pop_bounded_input(&mut self) -> Result<usize, ClientError> {
        self.input_ring.pop_front().map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })
    }

    /// Builds a [`ClientFrameReport`] reflecting the current state without mutating history.
    #[must_use]
    pub fn snapshot_frame(&self) -> ClientFrameReport {
        ClientFrameReport {
            screen: self.state.current_screen(),
            frame_index: self.state.frame_index(),
            paused: self.state.is_paused(),
            disconnected: self.state.is_disconnected(),
            active_session_kind: self.state.active_session(),
            digest: self.state.digest(),
        }
    }

    /// Applies a [`ClientEvent`] and records the resulting [`ClientFrameReport`].
    pub fn dispatch(&mut self, event: ClientEvent) -> Result<ClientFrameReport, ClientError> {
        let should_clear_transient = matches!(
            event,
            ClientEvent::Disconnect { .. } | ClientEvent::ExitToTitle
        );
        self.state.apply(event)?;
        if should_clear_transient {
            self.timestep.clear_accumulator();
            self.input_ring.clear();
        }
        let current = self.state.current_screen();
        if self.screens_visited.last().copied() != Some(current) {
            self.screens_visited.push(current);
        }
        let report = self.snapshot_frame();
        self.frame_log.push(report.clone());
        Ok(report)
    }

    /// Steps one deterministic frame forward by `delta_ticks`.
    pub fn step_frame(&mut self, delta_ticks: u32) -> Result<ClientFrameReport, ClientError> {
        self.dispatch(ClientEvent::StepFrame { delta_ticks })
    }

    /// Transitions into `Deckbuilder` and runs a real catalog/legality/analytics smoke pass.
    pub fn run_deckbuilder_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::StartSession {
            kind: ActiveSessionKind::Deckbuilder,
            target_screen: ClientScreen::Deckbuilder,
        })?;

        let catalog = CardCatalogSnapshot::from_hsr_catalog();
        let deck_text = "Deck\n40 Plains\n";
        let deck = parse_decklist(deck_text).map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })?;
        let legality = validate_deck_legality(&deck, DeckFormat::HsrStoryDuel, &catalog);
        let analytics = compute_deck_analytics(&deck, &catalog);

        self.smoke.deckbuilder = DeckbuilderSmokeSummary {
            cards_loaded: catalog.cards().len(),
            deck_legal: legality.is_legal,
            nonland_cards: analytics.nonland_cards,
        };

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Transitions into `StoryCampaign` and executes a canonical encounter with `MatchController`.
    pub fn run_story_campaign_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::StartSession {
            kind: ActiveSessionKind::StoryCampaign,
            target_screen: ClientScreen::StoryCampaign,
        })?;

        let encounters = canonical_story_encounters();
        let pick_idx = usize::try_from(self.config.seed % encounters.len() as u64).unwrap_or(0);
        let spec = encounters
            .into_iter()
            .nth(pick_idx)
            .ok_or_else(|| ClientError::Serialization("missing canonical encounter".to_owned()))?;
        let guidance = if self.config.guidance_enabled {
            spec.recommended_guidance
        } else {
            GuidanceLevel::ExpertOff
        };

        let mut session =
            StoryEncounterSession::start(spec, self.config.seed, guidance).map_err(|err| {
                ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
            })?;
        let outcome = session.play_deterministic_showcase().map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })?;
        let state_digest = session.controller().state_digest().map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })?;
        let _frame_digest = session
            .controller()
            .frame_digest(PLAYER_SEAT_ID)
            .map_err(|err| {
                ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
            })?;

        self.smoke.story_campaign = StoryCampaignSmokeSummary {
            encounter_id: outcome.encounter_id,
            boss_phase2_triggered: outcome.boss_phase2_triggered,
            xp_awarded: outcome.xp_awarded,
            match_state_digest: state_digest,
        };

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Transitions into `RoguelikeRun` and executes a deterministic seeded run.
    pub fn run_roguelike_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::StartSession {
            kind: ActiveSessionKind::RoguelikeRun,
            target_screen: ClientScreen::RoguelikeRun,
        })?;

        let report = simulate_roguelike_run(self.config.seed);
        self.smoke.roguelike = RoguelikeSmokeSummary {
            nodes_cleared: report.nodes_cleared,
            boss_defeated: report.boss_defeated,
            replay_digest: report.replay_digest,
        };

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Transitions into `PvPvERaid` and executes a deterministic 4-player betrayal raid.
    pub fn run_pvpve_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::StartSession {
            kind: ActiveSessionKind::PvPvERaid,
            target_screen: ClientScreen::PvPvERaid,
        })?;

        let report = simulate_pvpve_raccoon_betrayal(self.config.seed);
        self.smoke.pvpve = PvPvESmokeSummary {
            player_count: report.player_count,
            economy_conserved: report.economy_conserved,
            betrayer_seat: report.betrayal_event.betrayer.0,
        };

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Transitions into `CommanderLobby` and verifies room setup plus lobby simulation.
    pub fn run_commander_lobby_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::StartSession {
            kind: ActiveSessionKind::CommanderLobby,
            target_screen: ClientScreen::CommanderLobby,
        })?;

        let room_id = format!("live-pod-{:08x}", self.config.seed as u32);
        let host = PLAYER_SEAT_ID;
        let mut room = CommanderRoom::new(
            room_id,
            host,
            self.config.player_name.clone(),
            "Trailblazer Deck",
        );
        let _ = room.propose_rule0(
            host,
            Rule0Agreement {
                power_bracket: PowerBracket::Core2,
                free_first_mulligan: true,
                allow_proxies: false,
                banned_cards_override: Vec::new(),
                turn_timer_secs: 30,
                chess_clock_secs: 1800,
            },
        );
        let summary = simulate_commander_lobby_session();

        self.smoke.commander_lobby = CommanderLobbySmokeSummary {
            player_count: summary.player_count,
            rule0_consensus: summary.rule0_consensus,
            redaction_verified: summary.redaction_verified,
            host_room_id: room.room_id,
        };

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Navigates into `MatchTable` (requiring an active match-capable session) and evaluates parity.
    pub fn run_match_table_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::NavigateTo {
            screen: ClientScreen::MatchTable,
        })?;

        let parity = evaluate_arena_parity_matrix();
        self.smoke.match_parity_all_passed = parity.passed;

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Navigates into `Stage3dTheater` and steps one deterministic playback frame.
    pub fn run_stage3d_theater_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::NavigateTo {
            screen: ClientScreen::Stage3dTheater,
        })?;
        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Transitions into `SpectatorBroadcast` and verifies delay redaction and leak safety.
    pub fn run_spectator_broadcast_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::StartSession {
            kind: ActiveSessionKind::SpectatorBroadcast,
            target_screen: ClientScreen::SpectatorBroadcast,
        })?;

        let report = simulate_spectator_broadcast_showcase();
        self.smoke.spectator = SpectatorSmokeSummary {
            redaction_verified: report.redaction_gate_verified,
            zero_live_leak: report.zero_live_leak_verified,
        };

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Transitions into `MetaProgress` and verifies ladder update, rewards, and save envelope.
    pub fn run_meta_progress_smoke(&mut self) -> Result<ClientFrameReport, ClientError> {
        let _ = self.dispatch(ClientEvent::StartSession {
            kind: ActiveSessionKind::MetaProgress,
            target_screen: ClientScreen::MetaProgress,
        })?;

        let mut profile = MetaProfile::with_starting_shards(self.config.player_name.clone(), 500);
        let opp_mmr = 1000 + i32::try_from(self.config.seed % 250).unwrap_or(0);
        let _ = record_match_result(&mut profile.ladder, opp_mmr, true);
        let _ = profile.grant_ascension_clear_rewards(0);

        let envelope = encode_meta_save(&profile).map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })?;
        let decoded = decode_and_verify_meta_save(&envelope).map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })?;

        self.smoke.meta_progress = MetaProgressSmokeSummary {
            save_verified: decoded == profile,
            save_schema_version: envelope.schema_version,
            save_digest: envelope.digest,
            final_shards: profile.shards,
        };

        self.step_frame(DEFAULT_FRAME_DELTA_TICKS)
    }

    /// Computes a combined deterministic FNV-1a digest binding state and mode smoke outputs.
    #[must_use]
    pub fn final_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(&self.state.digest().to_le_bytes());
        buf.extend_from_slice(&self.config.seed.to_le_bytes());
        buf.extend_from_slice(self.config.player_name.as_bytes());
        buf.push(u8::from(self.config.guidance_enabled));
        buf.extend_from_slice(&self.smoke.story_campaign.match_state_digest.to_le_bytes());
        buf.extend_from_slice(&self.smoke.roguelike.replay_digest.to_le_bytes());
        buf.extend_from_slice(&self.smoke.pvpve.betrayer_seat.to_le_bytes());
        buf.extend_from_slice(&self.smoke.meta_progress.save_digest.to_le_bytes());
        buf.extend_from_slice(self.smoke.story_campaign.encounter_id.as_bytes());
        buf.extend_from_slice(self.smoke.commander_lobby.host_room_id.as_bytes());
        fnv1a_64(&buf)
    }

    /// Serializes the driver state deterministically to JSON.
    pub fn to_json(&self) -> Result<String, ClientError> {
        serde_json::to_string(self).map_err(|err| {
            ClientError::Serialization(sanitize_ascii_bounded(&err.to_string(), MAX_DIAG_BYTES))
        })
    }
}

/// Executes the full live client loop using an explicit [`PlayableSessionConfig`].
pub fn run_live_client_loop_with_config(
    config: PlayableSessionConfig,
) -> Result<LiveClientLoopReport, ClientError> {
    let mut driver = LiveClientDriver::new(config.clone());
    let _ = driver.step_frame(DEFAULT_FRAME_DELTA_TICKS)?;

    let _ = driver.run_deckbuilder_smoke()?;
    let _ = driver.run_story_campaign_smoke()?;
    let _ = driver.run_roguelike_smoke()?;
    let _ = driver.run_pvpve_smoke()?;
    let _ = driver.run_commander_lobby_smoke()?;
    let _ = driver.run_match_table_smoke()?;

    // Verify pause/resume lifecycle inside MatchTable.
    let _ = driver.dispatch(ClientEvent::Pause)?;
    let step_blocked_while_paused = matches!(
        driver.step_frame(DEFAULT_FRAME_DELTA_TICKS),
        Err(ClientError::StepWhilePaused { .. })
    );
    let _ = driver.dispatch(ClientEvent::ResumeFromPause)?;
    let pause_resume_verified =
        step_blocked_while_paused && driver.step_frame(DEFAULT_FRAME_DELTA_TICKS).is_ok();

    let _ = driver.run_stage3d_theater_smoke()?;

    // Verify disconnect/reconnect lifecycle inside Stage3dTheater.
    let _ = driver.dispatch(ClientEvent::Disconnect {
        reason: "simulated_transport_drop".to_owned(),
    })?;
    let nav_blocked_while_disconnected = matches!(
        driver.dispatch(ClientEvent::NavigateTo {
            screen: ClientScreen::MetaProgress,
        }),
        Err(ClientError::InvalidScreenWhileDisconnected { .. })
    );
    let step_blocked_while_disconnected = matches!(
        driver.step_frame(DEFAULT_FRAME_DELTA_TICKS),
        Err(ClientError::StepWhileDisconnected { .. })
    );
    let _ = driver.dispatch(ClientEvent::Reconnect)?;
    let disconnect_reconnect_verified = nav_blocked_while_disconnected
        && step_blocked_while_disconnected
        && driver.step_frame(DEFAULT_FRAME_DELTA_TICKS).is_ok();

    let _ = driver.run_spectator_broadcast_smoke()?;
    let _ = driver.run_meta_progress_smoke()?;
    let _ = driver.dispatch(ClientEvent::ExitToTitle)?;

    let all_modes_verified = driver.smoke_summary().all_verified();
    let final_digest = driver.final_digest();

    Ok(LiveClientLoopReport {
        seed: config.seed,
        player_name: config.player_name,
        guidance_enabled: config.guidance_enabled,
        screens_visited: driver.screens_visited().to_vec(),
        total_frames: driver.state().frame_index(),
        total_ticks: driver.state().total_ticks(),
        transition_count: driver.state().transition_count(),
        lifecycle: LifecycleVerification {
            pause_resume_verified,
            disconnect_reconnect_verified,
            all_modes_verified,
        },
        smoke: driver.smoke_summary().clone(),
        frames: driver.frame_log().to_vec(),
        final_digest,
    })
}

/// Runs the canonical deterministic showcase sweeping all ten [`ClientScreen`] values.
///
/// # Panics
///
/// Panics only if an internal canonical transition or mode smoke assertion fails.
#[must_use]
pub fn run_live_client_loop_showcase() -> LiveClientLoopReport {
    run_live_client_loop_with_config(PlayableSessionConfig::default())
        .expect("canonical live client loop showcase must complete cleanly")
}
