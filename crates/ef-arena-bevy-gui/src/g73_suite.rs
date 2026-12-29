//! First-class Desktop Bevy `0.20.1` mounting layer for Smart Auto-Pass (`ef-stack-trigger-ux`)
//! and the full `G67`-`G72` Arena suite:
//!
//! - `ef-stack-trigger-ux`: Smart Auto-Pass When No Legal Moves (default **ON**, strictly
//!   per-seat via `should_auto_pass_priority`), `Full Control`, LIFO Stack Tower & CR 603.3b
//!   trigger-order queue.
//! - `ef-cosmetics-playmats`: 12 SVG sleeves, 7 planetary playmats, interactive board-pet fidget,
//!   6 card style treatments & commercial compliance toggle.
//! - `ef-commander-matchmaker`: Bracket 1-5 pod matchmaker queue, Swiss/Pod tournament bracket &
//!   Season/Elo leaderboard.
//! - `ef-card-search-filter`: Scryfall-syntax instant query filter + live facet counts.
//! - `ef-deck-collection-manager`: Deck Vault CRUD, Bracket 1-5 estimator, seeded London
//!   Mulligan Goldfish simulator & ownership gap check.
//! - `ef-voice-emote-director`: Live tabletop HSR character & `aha_narrator` voice quip trigger
//!   panel + commercial fallback toggle.
//! - `ef-quests-mastery-pass`: Daily/Weekly Quests, 50-level Trailblaze Mastery track & 18
//!   Achievements.
//! - `ef-sideboard-bo3-ux`: Bo3 sideboard swap/undo/reset, Companion re-check, 120s timer &
//!   Play/Draw chooser.
//! - `ef-arena-board-presets`: 5 layout presets, seat-redacted Zone Browser & 500-token grouping
//!   readout.
//! - `ef-live-match-spectator-hud`: Broadcast win-probability bar (`sum == 10_000` bps), top-deck
//!   odds ticker, anti-snipe delay slider & highlight bookmarks.

use std::collections::BTreeMap;

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::resource::Resource;
use bevy::text::{TextColor, TextFont};
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, Node, Overflow, UiRect, Val,
};
use bevy_kinetic_ui::KineticThemeStyle;
use ef_arena_board_presets::{
    BoardPresetsEngine, BrowsableZone, CameraPreset, CardColor as PresetCardColor, CounterEntry,
    CounterKind as PresetCounterKind, TapState, TokenCard, ZoneCardEntry,
};
use ef_arena_gui_state::GuiTableView;
use ef_card_search_filter::{SearchCard, SearchResult, SortOrder, sample_catalog, search_cards};
use ef_commander_matchmaker::{
    CommanderPodResult, EloConfig, MatchFormat, MatchmakerConfig, MatchmakerQueue, QueueEntry,
    SeasonLeaderboard, TournamentBracketEngine, TournamentFormat,
};
use ef_cosmetics_playmats::{
    CosmeticsCatalog, DEFAULT_BOARD_PET_ID, DistributionProfile as CosmeticsDistributionProfile,
    PlayerLoadoutStore,
};
use ef_deck_collection_manager::{
    BracketEstimate, CardRole as VaultCardRole, Collection, Color as VaultColor, DeckCard,
    DeckCollectionManager, DeckDraft, DeckFilter, GoldfishStats, MulliganPolicy,
    OwnershipGapReport, check_ownership_gap, estimate_bracket, simulate_mulligans,
};
use ef_live_match_spectator_hud::{
    BroadcastAccessMode, BroadcastSpectatorHud, DeckCardCategory, DecklistEntry, HighlightKind,
    HudFrameView, SeatWinProbInput, SeatZoneState, TOTAL_WIN_PROB_BPS,
};
use ef_quests_mastery_pass::{
    MasteryLane, ProgressionEvent, ProgressionStore, default_achievement_catalog,
};
use ef_sideboard_bo3_ux::{
    Bo3SideboardController, CardMeta, CardType as SbCardType, CompanionKind, DeckPool,
    GameOutcomeKind, PlayDrawChoice, SIDEBOARD_TIMER_SECS, SeatId as SbSeatId,
};
use ef_stack_trigger_ux::{
    LegalMovesSummary, PendingTrigger, PhaseId as StackPhaseId, PriorityHoldMode,
    PriorityPreferences, SeatId as StackSeatId, SeatPriorityCheck, StackItemInput, StackItemKind,
    StackPriorityController, TriggerHeuristicRole, TriggerOrderQueue, next_seat_needing_priority,
    should_auto_pass_priority,
};
use ef_voice_emote_director::{
    DispatchDecision, DistributionProfile as VoiceDistributionProfile, VoiceDirectorConfig,
    VoiceEmoteDirector, VoiceEventKind,
};

use crate::ui::{
    ArenaButtonAction, COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD, COLOR_CRIMSON, COLOR_EMERALD,
    COLOR_GOLD, COLOR_PANEL_ALT, COLOR_SAPPHIRE, COLOR_TEAL, COLOR_TEXT, COLOR_TEXT_MUTED,
    spawn_button, spawn_label,
};

/// Bevy `Resource` uniting Smart Auto-Pass (`ef-stack-trigger-ux`) and all 10 `G67`-`G72`
/// Arena feature crates inside the First-Class Desktop client.
#[derive(Resource)]
pub struct ArenaFullSuiteResource {
    // 1. ef-stack-trigger-ux (Smart Auto-Pass ON by default, strictly per-seat)
    pub stack_priority: StackPriorityController,
    pub seat_prefs: [PriorityPreferences; 4],
    pub active_stack_phase: StackPhaseId,

    // 2. ef-cosmetics-playmats
    pub cosmetics_catalog: CosmeticsCatalog,
    pub loadout_store: PlayerLoadoutStore,
    pub cosmetics_profile: CosmeticsDistributionProfile,
    pub cosmetics_clock_ms: u64,
    pub last_fidget_summary: Option<String>,

    // 3. ef-commander-matchmaker
    pub matchmaker: MatchmakerQueue,
    pub tournament: TournamentBracketEngine,
    pub leaderboard: SeasonLeaderboard,
    pub selected_queue_bracket: u8,
    pub matched_pod_count: usize,
    pub tournament_round: u32,

    // 4. ef-card-search-filter
    pub search_catalog: Vec<SearchCard>,
    pub search_query: String,
    pub last_search_result: SearchResult,

    // 5. ef-deck-collection-manager
    pub deck_vault: DeckCollectionManager,
    pub vault_collection: Collection,
    pub selected_vault_deck_id: Option<String>,
    pub last_bracket_estimate: Option<BracketEstimate>,
    pub last_goldfish_stats: Option<GoldfishStats>,
    pub last_gap_report: Option<OwnershipGapReport>,

    // 6. ef-voice-emote-director
    pub voice_director: VoiceEmoteDirector,
    pub voice_clock_ms: u64,
    pub last_voice_decision: Option<DispatchDecision>,

    // 7. ef-quests-mastery-pass
    pub progression: ProgressionStore,

    // 8. ef-sideboard-bo3-ux
    pub sideboard: Bo3SideboardController,
    pub last_companion_summary: String,

    // 9. ef-arena-board-presets
    pub board_presets: BoardPresetsEngine,
    pub demo_500_token_groups: usize,
    pub demo_500_token_total: usize,

    // 10. ef-live-match-spectator-hud
    pub spectator_hud: BroadcastSpectatorHud,
    pub spectator_access_mode: BroadcastAccessMode,
    pub spectator_last_view: Option<HudFrameView>,

    /// Last status line shown across G73 panels.
    pub suite_status_message: Option<String>,
    last_live_turn: u32,
    last_spectator_tick: u64,
    last_spectator_timestamp_secs: u64,
}

impl Default for ArenaFullSuiteResource {
    fn default() -> Self {
        Self::new()
    }
}

impl ArenaFullSuiteResource {
    /// Creates a deterministic Desktop Full Suite resource with Smart Auto-Pass **ON**
    /// (`auto_pass_when_no_legal_moves == true`) for all 4 seats independently.
    #[must_use]
    pub fn new() -> Self {
        // 1. Stack / Priority (default auto_pass_when_no_legal_moves = true)
        let stack_priority =
            StackPriorityController::new(StackSeatId(0), StackSeatId(0), StackPhaseId::FirstMain);
        let seat_prefs = [
            PriorityPreferences::new(),
            PriorityPreferences::new(),
            PriorityPreferences::new(),
            PriorityPreferences::new(),
        ];

        // 2. Cosmetics / Playmats
        let cosmetics_catalog = CosmeticsCatalog::canonical();
        let loadout_store = PlayerLoadoutStore::new_default(&cosmetics_catalog);
        let cosmetics_profile = CosmeticsDistributionProfile::Commercial;

        // 3. Matchmaker / Tournament / Elo
        let matchmaker = MatchmakerQueue::new(MatchmakerConfig::default())
            .expect("default matchmaker config valid");
        let mut tournament =
            TournamentBracketEngine::new("desktop-commander-cup", TournamentFormat::CommanderPod);
        for (id, seed_elo) in [
            ("Stelle", 1540_i32),
            ("March 7th", 1495),
            ("Dan Heng", 1515),
            ("Himeko", 1480),
        ] {
            let _ = tournament.register_player(id, seed_elo);
        }
        let _ = tournament.pair_next_commander_round();
        let mut leaderboard = SeasonLeaderboard::new("Season 1", EloConfig::default())
            .expect("default elo leaderboard config valid");
        for (id, rating) in [
            ("Stelle", 1540_i32),
            ("March 7th", 1495),
            ("Dan Heng", 1515),
            ("Himeko", 1480),
        ] {
            let _ = leaderboard.register_player(id, Some(rating));
        }

        // 4. Scryfall Search Filter
        let search_catalog = sample_catalog();
        let search_query = String::new();
        let last_search_result = search_cards(&search_catalog, &search_query, SortOrder::Name)
            .expect("empty search query always parses");

        // 5. Deck Vault / Goldfish / Bracket / Collection Gap
        let mut deck_vault = DeckCollectionManager::new();
        let starter_draft = build_starter_vault_draft();
        let starter_deck = deck_vault
            .create_deck(starter_draft)
            .expect("starter vault deck valid")
            .clone();
        let starter_id = starter_deck.id.clone();
        let vault_collection = build_starter_collection();
        let last_bracket_estimate = Some(estimate_bracket(&starter_deck));
        let last_goldfish_stats = Some(simulate_mulligans(
            &starter_deck,
            0x0073_0001_u64,
            25,
            &MulliganPolicy::default(),
        ));
        let last_gap_report = Some(check_ownership_gap(&starter_deck, &vault_collection));

        // 6. Voice & Emote Director
        let voice_director = VoiceEmoteDirector::new(VoiceDirectorConfig {
            distribution_profile: VoiceDistributionProfile::NonCommercial,
            ..VoiceDirectorConfig::default()
        })
        .expect("default voice director config valid");

        // 7. Quests / 50-level Mastery / 18 Achievements
        let progression = ProgressionStore::new("stelle-desktop", 0x0073_0007_u64, 0)
            .expect("default progression store valid");

        // 8. Bo3 Sideboard UX
        let sideboard = build_demo_sideboard_controller();
        let last_companion_summary = check_sideboard_companion_summary(&sideboard);

        // 9. Board Presets / Zone Browser / 500-token grouping
        let mut board_presets = BoardPresetsEngine::new(CameraPreset::Commander2x2, 4, 0)
            .expect("Commander2x2 layout valid");
        populate_demo_zones_and_500_tokens(&mut board_presets);
        let demo_500_token_total = board_presets.tokens().len();
        let demo_500_token_groups = board_presets.grouped_tokens().len();

        // 10. Live Match Spectator HUD
        let mut spectator_hud =
            BroadcastSpectatorHud::new("desktop-commander-live", 30, 128).expect("hud config ok");
        seed_demo_spectator_hud(&mut spectator_hud);
        let spectator_last_view = spectator_hud.latest_view(BroadcastAccessMode::PublicDelayed);

        Self {
            stack_priority,
            seat_prefs,
            active_stack_phase: StackPhaseId::FirstMain,
            cosmetics_catalog,
            loadout_store,
            cosmetics_profile,
            cosmetics_clock_ms: 1_000,
            last_fidget_summary: None,
            matchmaker,
            tournament,
            leaderboard,
            selected_queue_bracket: 3,
            matched_pod_count: 0,
            tournament_round: 1,
            search_catalog,
            search_query,
            last_search_result,
            deck_vault,
            vault_collection,
            selected_vault_deck_id: Some(starter_id),
            last_bracket_estimate,
            last_goldfish_stats,
            last_gap_report,
            voice_director,
            voice_clock_ms: 1_000,
            last_voice_decision: None,
            progression,
            sideboard,
            last_companion_summary,
            board_presets,
            demo_500_token_groups,
            demo_500_token_total,
            spectator_hud,
            spectator_access_mode: BroadcastAccessMode::PublicDelayed,
            spectator_last_view,
            suite_status_message: None,
            last_live_turn: 0,
            last_spectator_tick: 60,
            last_spectator_timestamp_secs: 75,
        }
    }

    /// Resets transient live-match state (LIFO stack, pending CR 603.3b triggers,
    /// active stack phase, turn tracker, and transient status banner) while preserving
    /// per-seat priority preferences, cosmetics, vault, progression, Elo, and sideboard state.
    pub fn reset_for_new_match(&mut self) {
        let mut stack_priority =
            StackPriorityController::new(StackSeatId(0), StackSeatId(0), StackPhaseId::FirstMain);
        stack_priority
            .priority_prefs_mut()
            .set_mode(self.seat_prefs[0].mode());
        self.stack_priority = stack_priority;
        self.active_stack_phase = StackPhaseId::FirstMain;
        self.last_live_turn = 0;
        self.suite_status_message = None;
    }

    // --- 1. Smart Auto-Pass & Stack / Trigger UX ---

    /// Returns whether Smart Auto-Pass When No Legal Moves is enabled for `seat`.
    #[must_use]
    pub fn auto_pass_when_no_legal_moves(&self, seat: u8) -> bool {
        let (idx, _) = clamp_seat(seat);
        self.seat_prefs[idx].auto_pass_when_no_legal_moves()
    }

    /// Sets Smart Auto-Pass When No Legal Moves for a single `seat` without altering other seats.
    pub fn set_auto_pass_when_no_legal_moves(&mut self, seat: u8, enabled: bool) {
        let (idx, _) = clamp_seat(seat);
        self.seat_prefs[idx].set_auto_pass_when_no_legal_moves(enabled);
        self.suite_status_message = Some(format!(
            "Seat {} Smart Auto-Pass: {}",
            idx + 1,
            if enabled { "ON" } else { "OFF" }
        ));
    }

    /// Toggles Smart Auto-Pass When No Legal Moves for a single `seat`.
    pub fn toggle_auto_pass_when_no_legal_moves(&mut self, seat: u8) -> bool {
        let (idx, _) = clamp_seat(seat);
        let new_val = self.seat_prefs[idx].toggle_auto_pass_when_no_legal_moves();
        self.suite_status_message = Some(format!(
            "Seat {} Smart Auto-Pass: {}",
            idx + 1,
            if new_val { "ON" } else { "OFF" }
        ));
        new_val
    }

    /// Toggles `HoldFullControl` for `seat` independently.
    pub fn toggle_full_control(&mut self, seat: u8) -> PriorityHoldMode {
        let (idx, _) = clamp_seat(seat);
        let next = if self.seat_prefs[idx].mode() == PriorityHoldMode::HoldFullControl {
            PriorityHoldMode::Normal
        } else {
            PriorityHoldMode::HoldFullControl
        };
        self.seat_prefs[idx].set_mode(next);
        if idx == 0 {
            self.stack_priority.priority_prefs_mut().set_mode(next);
        }
        self.suite_status_message = Some(format!("Seat {} Priority Mode: {next:?}", idx + 1));
        next
    }

    /// Toggles a manual step stop pin for `seat` on `phase`.
    pub fn toggle_step_stop(&mut self, seat: u8, phase: StackPhaseId) -> bool {
        let (idx, seat_id) = clamp_seat(seat);
        let pinned = self.seat_prefs[idx].toggle_phase_stop(seat_id, phase);
        self.suite_status_message = Some(format!(
            "Seat {} stop on {phase:?}: {}",
            idx + 1,
            if pinned { "PINNED" } else { "CLEARED" }
        ));
        pinned
    }

    /// Evaluates strictly per-seat Smart Auto-Pass via [`should_auto_pass_priority`].
    #[must_use]
    pub fn evaluate_seat_auto_pass(
        &self,
        seat: u8,
        current_step_pinned: bool,
        moves: &LegalMovesSummary,
    ) -> bool {
        let (idx, seat_id) = clamp_seat(seat);
        should_auto_pass_priority(seat_id, &self.seat_prefs[idx], current_step_pinned, moves)
    }

    /// Evaluates all 4 seats in cyclic priority order starting from `start_seat` via
    /// [`next_seat_needing_priority`], guaranteeing seats with legal moves still receive priority
    /// even when Seat 0 auto-passes.
    #[must_use]
    pub fn evaluate_next_priority_seat(
        &self,
        start_seat: u8,
        pinned_steps: [bool; 4],
        moves: [LegalMovesSummary; 4],
    ) -> Option<StackSeatId> {
        let (_, start_seat_id) = clamp_seat(start_seat);
        let checks = [
            SeatPriorityCheck {
                seat: StackSeatId(0),
                prefs: &self.seat_prefs[0],
                current_step_pinned: pinned_steps[0],
                moves: moves[0],
            },
            SeatPriorityCheck {
                seat: StackSeatId(1),
                prefs: &self.seat_prefs[1],
                current_step_pinned: pinned_steps[1],
                moves: moves[1],
            },
            SeatPriorityCheck {
                seat: StackSeatId(2),
                prefs: &self.seat_prefs[2],
                current_step_pinned: pinned_steps[2],
                moves: moves[2],
            },
            SeatPriorityCheck {
                seat: StackSeatId(3),
                prefs: &self.seat_prefs[3],
                current_step_pinned: pinned_steps[3],
                moves: moves[3],
            },
        ];
        next_seat_needing_priority(&checks, start_seat_id)
    }

    /// Pushes a demo instant spell onto the LIFO stack tower.
    pub fn demo_push_stack_spell(&mut self) {
        let id = self.stack_priority.push_item(StackItemInput {
            source_name: "Starlight Counter".to_owned(),
            ability_key: Some("starlight.counter".to_owned()),
            controller_seat: StackSeatId(0),
            kind: StackItemKind::Spell,
            targets: vec![],
            modal_summary: Some("Counter target spell".to_owned()),
            x_value: None,
            mana_value_paid: Some(2),
            rules_tag: Some("CR 115".to_owned()),
            copied_from: None,
        });
        self.suite_status_message = Some(format!("Pushed stack item #{}", id.0));
    }

    /// Resolves the top item on the LIFO stack tower.
    pub fn demo_resolve_top_stack(&mut self) {
        match self.stack_priority.pop_resolve() {
            Ok(resolved) => {
                self.suite_status_message = Some(format!("Resolved {}", resolved.source_name));
            }
            Err(_) => {
                self.suite_status_message = Some("Stack is empty".to_owned());
            }
        }
    }

    /// Enqueues two simultaneous CR 603.3b triggers for Seat 0.
    pub fn demo_enqueue_triggers(&mut self) {
        if let Ok(queue) = TriggerOrderQueue::new(
            StackSeatId(0),
            vec![
                PendingTrigger {
                    trigger_id: "trig-101".to_owned(),
                    source_name: "Pom-Pom's Welcome".to_owned(),
                    ability_key: "pompom.draw".to_owned(),
                    controller_seat: StackSeatId(0),
                    summary: "Draw a card.".to_owned(),
                    targets: vec![],
                    heuristic_role: TriggerHeuristicRole::DrawOrFilter,
                    weight_override: None,
                },
                PendingTrigger {
                    trigger_id: "trig-102".to_owned(),
                    source_name: "Trailblaze Beacon".to_owned(),
                    ability_key: "beacon.pump".to_owned(),
                    controller_seat: StackSeatId(0),
                    summary: "Put a +1/+1 counter on target creature.".to_owned(),
                    targets: vec![],
                    heuristic_role: TriggerHeuristicRole::BuffOrCounter,
                    weight_override: None,
                },
            ],
        ) {
            match self.stack_priority.enqueue_simultaneous_triggers(queue) {
                Ok(()) => {
                    self.suite_status_message =
                        Some("Enqueued 2 simultaneous CR 603.3b triggers".to_owned());
                }
                Err(err) => {
                    self.suite_status_message = Some(format!(
                        "Trigger enqueue error: {}",
                        scrub_ascii_text(&err.to_string())
                    ));
                }
            }
        }
    }

    /// Flushes all pending CR 603.3b triggers onto the stack in APNAP order.
    pub fn demo_flush_triggers(&mut self) {
        let seat_order = [
            StackSeatId(0),
            StackSeatId(1),
            StackSeatId(2),
            StackSeatId(3),
        ];
        for seat in seat_order {
            if let Some(q) = self.stack_priority.trigger_queue_mut(seat) {
                let _ = q.confirm_order();
            }
        }
        let count = self
            .stack_priority
            .commit_apnap_triggers(&seat_order)
            .map(|ids| ids.len())
            .unwrap_or(0);
        self.suite_status_message = Some(format!("Flushed {count} trigger(s) onto stack"));
    }

    /// Returns the number of pending CR 603.3b triggers queued for `seat`.
    #[must_use]
    pub fn pending_trigger_count(&self, seat: u8) -> usize {
        self.stack_priority
            .trigger_queue(StackSeatId(seat))
            .map(|q| q.len())
            .unwrap_or(0)
    }

    // --- 2. Cosmetics / Playmats ---

    pub fn select_sleeve(&mut self, sleeve_id: &str) {
        let _ = self
            .loadout_store
            .unlock(&self.cosmetics_catalog, sleeve_id);
        let safe_id = scrub_ascii_text(sleeve_id);
        match self
            .loadout_store
            .equip_sleeve(&self.cosmetics_catalog, sleeve_id)
        {
            Ok(()) => self.suite_status_message = Some(format!("Equipped sleeve {safe_id}")),
            Err(err) => {
                self.suite_status_message = Some(format!(
                    "Sleeve error: {}",
                    scrub_ascii_text(&err.to_string())
                ));
            }
        }
    }

    pub fn select_playmat(&mut self, playmat_id: &str) {
        let _ = self
            .loadout_store
            .unlock(&self.cosmetics_catalog, playmat_id);
        let safe_id = scrub_ascii_text(playmat_id);
        match self
            .loadout_store
            .equip_playmat(&self.cosmetics_catalog, playmat_id)
        {
            Ok(()) => self.suite_status_message = Some(format!("Equipped playmat {safe_id}")),
            Err(err) => {
                self.suite_status_message = Some(format!(
                    "Playmat error: {}",
                    scrub_ascii_text(&err.to_string())
                ));
            }
        }
    }

    pub fn toggle_cosmetics_commercial_profile(&mut self) {
        self.cosmetics_profile = match self.cosmetics_profile {
            CosmeticsDistributionProfile::Commercial => CosmeticsDistributionProfile::NonCommercial,
            CosmeticsDistributionProfile::NonCommercial => CosmeticsDistributionProfile::Commercial,
        };
        self.loadout_store
            .set_distribution_profile(self.cosmetics_profile);
        self.suite_status_message =
            Some(format!("Cosmetics profile: {:?}", self.cosmetics_profile));
    }

    pub fn fidget_board_pet(&mut self) {
        self.cosmetics_clock_ms = self.cosmetics_clock_ms.saturating_add(5_000);
        if let Some(pet) = self.cosmetics_catalog.board_pet(DEFAULT_BOARD_PET_ID)
            && let Some(trigger) = pet.fidget_triggers.first()
        {
            match self.loadout_store.trigger_board_pet_fidget(
                &self.cosmetics_catalog,
                &pet.id,
                &trigger.id,
                self.cosmetics_clock_ms,
                false,
            ) {
                Ok(outcome) => {
                    let msg = format!(
                        "{} triggered {} (total {})",
                        scrub_ascii_text(&pet.name),
                        scrub_ascii_text(&outcome.effective_animation_tag),
                        outcome.total_fidgets
                    );
                    self.last_fidget_summary = Some(msg.clone());
                    self.suite_status_message = Some(msg);
                }
                Err(err) => {
                    self.suite_status_message =
                        Some(format!("Board pet: {}", scrub_ascii_text(&err.to_string())));
                }
            }
        }
    }

    // --- 3. Matchmaker / Tournament / Elo ---

    pub fn select_queue_bracket(&mut self, bracket: u8) {
        self.selected_queue_bracket = bracket.clamp(1, 5);
        self.suite_status_message = Some(format!(
            "Selected Commander Bracket {}",
            self.selected_queue_bracket
        ));
    }

    pub fn enqueue_demo_pod_and_match(&mut self) {
        let b = self.selected_queue_bracket;
        for (i, name) in ["Stelle", "March 7th", "Dan Heng", "Himeko"]
            .iter()
            .enumerate()
        {
            if let Ok(entry) = QueueEntry::new(
                format!("{name}-b{b}-{i}"),
                b,
                1500 + (i as i32 * 15),
                MatchFormat::Commander,
                ["no-mass-ld"],
                true,
            ) {
                let _ = self.matchmaker.enqueue(entry);
            }
        }
        let pods = self.matchmaker.match_pods();
        self.matched_pod_count = self.matched_pod_count.saturating_add(pods.len());
        self.suite_status_message = Some(format!(
            "Formed {} pod(s) at Bracket {b} (total {})",
            pods.len(),
            self.matched_pod_count
        ));
    }

    pub fn advance_demo_tournament(&mut self) {
        if let Some(last_round) = self.tournament.commander_rounds().last()
            && let Some(first_pod) = last_round.first()
        {
            let pod_id = first_pod.pod_id.clone();
            let _ = self.tournament.report_commander_result(
                &pod_id,
                CommanderPodResult::SingleWinner {
                    winner_id: "Stelle".to_owned(),
                },
            );
        }
        match self.tournament.pair_next_commander_round() {
            Ok(_) => {
                self.tournament_round = self.tournament_round.saturating_add(1);
                let _ = self.leaderboard.record_multiplayer_scores(&[
                    ("Stelle".to_owned(), 100),
                    ("Dan Heng".to_owned(), 60),
                    ("March 7th".to_owned(), 40),
                    ("Himeko".to_owned(), 20),
                ]);
                self.suite_status_message = Some(format!(
                    "Recorded pod result & updated Elo (round {})",
                    self.tournament_round
                ));
            }
            Err(err) => {
                self.suite_status_message = Some(format!(
                    "Tournament round error: {}",
                    scrub_ascii_text(&err.to_string())
                ));
            }
        }
    }

    // --- 4. Scryfall Search Filter ---

    pub fn apply_search_query(&mut self, query: impl Into<String>) {
        self.search_query = query.into();
        let safe_query = scrub_ascii_text(&self.search_query);
        match search_cards(&self.search_catalog, &self.search_query, SortOrder::Name) {
            Ok(res) => {
                self.suite_status_message = Some(format!(
                    "Search '{}': {} match(es)",
                    safe_query,
                    res.matches.len()
                ));
                self.last_search_result = res;
            }
            Err(err) => {
                self.suite_status_message = Some(format!(
                    "Search syntax error: {}",
                    scrub_ascii_text(&err.to_string())
                ));
            }
        }
    }

    // --- 5. Deck Vault / Goldfish / Bracket / Ownership Gap ---

    pub fn create_demo_vault_deck(&mut self) {
        let mut draft = build_starter_vault_draft();
        let next_num = self.deck_vault.deck_count().saturating_add(1);
        draft.name = format!("Astral Express Brew #{next_num}");
        match self.deck_vault.create_deck(draft) {
            Ok(deck) => {
                let id = deck.id.clone();
                self.selected_vault_deck_id = Some(id.clone());
                self.suite_status_message =
                    Some(format!("Saved deck {} to Vault", scrub_ascii_text(&id)));
            }
            Err(err) => {
                self.suite_status_message = Some(format!(
                    "Vault error: {}",
                    scrub_ascii_text(&err.to_string())
                ));
            }
        }
    }

    pub fn delete_selected_vault_deck(&mut self) {
        if let Some(id) = self.selected_vault_deck_id.clone()
            && self.deck_vault.delete_deck(&id).is_ok()
        {
            self.selected_vault_deck_id = self
                .deck_vault
                .filter_decks(&DeckFilter::default())
                .first()
                .map(|d| d.id.clone());
            self.suite_status_message = Some(format!("Deleted deck {id} from Vault"));
        }
    }

    pub fn run_goldfish_and_gap_check(&mut self, seed: u64) {
        let deck_opt = self
            .selected_vault_deck_id
            .as_deref()
            .and_then(|id| self.deck_vault.get_deck(id))
            .cloned();
        if let Some(deck) = deck_opt {
            self.last_bracket_estimate = Some(estimate_bracket(&deck));
            self.last_goldfish_stats = Some(simulate_mulligans(
                &deck,
                seed,
                25,
                &MulliganPolicy::default(),
            ));
            self.last_gap_report = Some(check_ownership_gap(&deck, &self.vault_collection));
            self.suite_status_message = Some(format!(
                "Simulated 25 London Mulligans (seed {seed:#x}) & checked collection gaps"
            ));
        }
    }

    // --- 6. Voice & Emote Director ---

    pub fn trigger_voice_event(&mut self, event: VoiceEventKind) {
        self.voice_clock_ms = self.voice_clock_ms.saturating_add(4_500);
        let decision = self
            .voice_director
            .dispatch_event(event, self.voice_clock_ms);
        self.suite_status_message = Some(format!("Voice dispatched: {decision:?}"));
        self.last_voice_decision = Some(decision);
    }

    pub fn toggle_voice_commercial_fallback(&mut self) {
        let next = match self.voice_director.config().distribution_profile {
            VoiceDistributionProfile::Commercial => VoiceDistributionProfile::NonCommercial,
            VoiceDistributionProfile::NonCommercial => VoiceDistributionProfile::Commercial,
        };
        let mut cfg = self.voice_director.config().clone();
        cfg.distribution_profile = next;
        if let Ok(new_dir) = VoiceEmoteDirector::new(cfg) {
            self.voice_director = new_dir;
            self.suite_status_message = Some(format!("Voice compliance profile: {next:?}"));
        }
    }

    // --- 7. Quests / 50-level Mastery / 18 Achievements ---

    pub fn record_demo_progression(&mut self) {
        let _ = self
            .progression
            .record_event(&ProgressionEvent::PlayLands { count: 3 });
        let _ = self
            .progression
            .record_event(&ProgressionEvent::CastCommander { count: 1 });
        let _ = self
            .progression
            .record_event(&ProgressionEvent::CompleteCommanderPod { won: true });
        let _ = self
            .progression
            .unlock_achievement("first_commander_win", 1, "desktop-live-01");
        self.suite_status_message = Some(format!(
            "Progression updated: Lv {} ({} Jades)",
            self.progression.mastery.level, self.progression.wallet.stellar_jades
        ));
    }

    pub fn claim_ready_quests_and_mastery(&mut self) {
        let mut claimed = 0usize;
        let ready_ids: Vec<String> = self
            .progression
            .quests
            .dailies
            .iter()
            .chain(self.progression.quests.weeklies.iter())
            .filter(|q| q.is_complete() && !q.claimed)
            .map(|q| q.id.clone())
            .collect();
        for id in ready_ids {
            if self.progression.claim_quest(&id).is_ok() {
                claimed += 1;
            }
        }
        let lvl = self.progression.mastery.level;
        if self
            .progression
            .claim_mastery_reward(lvl, MasteryLane::Free)
            .is_ok()
        {
            claimed += 1;
        }
        self.suite_status_message = Some(format!("Claimed {claimed} quest/mastery reward(s)"));
    }

    // --- 8. Bo3 Sideboard UX ---

    pub fn sideboard_demo_swap(&mut self) {
        match self
            .sideboard
            .swap_pair(SbSeatId::SeatA, "Fatal Push", "Soul-Guide Lantern", 1)
        {
            Ok(_) => {
                self.last_companion_summary = check_sideboard_companion_summary(&self.sideboard);
                self.suite_status_message =
                    Some("Swapped Fatal Push -> Soul-Guide Lantern".to_owned());
            }
            Err(err) => {
                self.suite_status_message = Some(format!("Sideboard swap: {err}"));
            }
        }
    }

    pub fn sideboard_undo(&mut self) {
        match self.sideboard.undo(SbSeatId::SeatA) {
            Ok(_) => {
                self.last_companion_summary = check_sideboard_companion_summary(&self.sideboard);
                self.suite_status_message = Some("Undid last sideboard swap".to_owned());
            }
            Err(err) => self.suite_status_message = Some(format!("Undo: {err}")),
        }
    }

    pub fn sideboard_reset(&mut self) {
        let _ = self.sideboard.reset_to_registered(SbSeatId::SeatA);
        self.last_companion_summary = check_sideboard_companion_summary(&self.sideboard);
        self.suite_status_message = Some("Reset deck to registered Game-1 list".to_owned());
    }

    pub fn sideboard_tick_timer(&mut self, delta_ms: u64) {
        let _ = self.sideboard.tick(delta_ms);
        self.suite_status_message = Some(format!(
            "Sideboard timer: {}",
            self.sideboard.formatted_timer()
        ));
    }

    pub fn sideboard_choose_play_draw(&mut self, choice: PlayDrawChoice) {
        match self.sideboard.choose_play_or_draw(SbSeatId::SeatA, choice) {
            Ok(_) => {
                self.suite_status_message = Some(format!("Game 2 Play/Draw: {choice:?}"));
            }
            Err(err) => {
                self.suite_status_message = Some(format!(
                    "Play/Draw error: {}",
                    scrub_ascii_text(&err.to_string())
                ));
            }
        }
    }

    // --- 9. Board Presets / Zone Browser / 500-Token Grouping ---

    pub fn set_board_preset(&mut self, preset: CameraPreset) {
        let seats = match preset {
            CameraPreset::OneVsOne | CameraPreset::CompactMobile => 2,
            CameraPreset::Commander2x2
            | CameraPreset::TwoHeadedGiant
            | CameraPreset::SpectatorBroadcast => 4,
        };
        if self.board_presets.set_preset(preset, seats).is_ok() {
            self.suite_status_message = Some(format!("Camera preset: {preset:?}"));
        }
    }

    pub fn set_zone_browser_zone(&mut self, zone: BrowsableZone) {
        self.board_presets.zone_browser_mut().open(zone);
        self.suite_status_message = Some(format!("Zone browser: {zone:?}"));
    }

    // --- 10. Live Match Spectator HUD ---

    pub fn adjust_spectator_delay(&mut self, delay_ticks: u64) {
        let clamped = delay_ticks.min(600);
        if self.spectator_hud.set_delay_ticks(clamped).is_ok() {
            self.spectator_last_view = self.spectator_hud.latest_view(self.spectator_access_mode);
            self.suite_status_message = Some(format!("Anti-snipe delay: {clamped} ticks"));
        }
    }

    pub fn toggle_spectator_caster_live(&mut self) {
        let next = !self.spectator_hud.is_caster_live_enabled();
        self.spectator_hud.set_caster_live_override(next);
        self.spectator_access_mode = if next {
            BroadcastAccessMode::CasterLive
        } else {
            BroadcastAccessMode::PublicDelayed
        };
        self.spectator_last_view = self.spectator_hud.latest_view(self.spectator_access_mode);
        self.suite_status_message = Some(format!(
            "Spectator mode: {}",
            if next { "CasterLive" } else { "PublicDelayed" }
        ));
    }

    pub fn add_demo_spectator_bookmark(&mut self) {
        let idx = self.spectator_hud.bookmarks().len().saturating_add(1);
        let (tick, turn, ts) = self
            .spectator_hud
            .latest_view(BroadcastAccessMode::CasterLive)
            .map(|v| (v.tick, v.turn, v.timestamp_secs))
            .unwrap_or((
                40,
                4,
                180_u64.saturating_add((idx as u64).saturating_mul(10)),
            ));
        if self
            .spectator_hud
            .add_bookmark(
                format!("bm-{idx}"),
                tick,
                turn,
                ts,
                HighlightKind::LethalThreat,
                format!("Highlight Swing #{idx}"),
                0,
            )
            .is_some()
        {
            self.suite_status_message = Some(format!("Added bookmark bm-{idx}"));
        } else {
            self.suite_status_message = Some(format!(
                "Bookmark bm-{idx} skipped: tick {tick} unavailable"
            ));
        }
    }

    pub fn sync_from_live_table(&mut self, table: &GuiTableView) {
        if table.turn_number == self.last_live_turn {
            return;
        }
        self.last_live_turn = table.turn_number;
        let local_hand_len = u32::try_from(table.local_player.hand.len()).unwrap_or(u32::MAX);
        let mut seats = vec![SeatWinProbInput {
            seat_id: table.local_player.seat,
            display_name: table.local_player.player_name.clone(),
            life: table.local_player.life,
            board_power: local_hand_len.saturating_add(2),
            board_toughness: local_hand_len.saturating_add(3),
            hand_count: local_hand_len,
            open_mana: 4,
            commander_damage_taken: 0,
            poison_counters: u32::from(table.local_player.poison),
            is_monarch: true,
            has_initiative: false,
        }];
        for opp in &table.opponents {
            seats.push(SeatWinProbInput {
                seat_id: opp.seat,
                display_name: opp.player_name.clone(),
                life: opp.life,
                board_power: opp.hand_count.saturating_add(2),
                board_toughness: opp.hand_count.saturating_add(3),
                hand_count: opp.hand_count,
                open_mana: 3,
                commander_damage_taken: 0,
                poison_counters: u32::from(opp.poison),
                is_monarch: false,
                has_initiative: false,
            });
        }
        if !seats.is_empty() {
            self.last_spectator_tick = self.last_spectator_tick.saturating_add(1);
            self.last_spectator_timestamp_secs =
                self.last_spectator_timestamp_secs.saturating_add(45);
            let _ = self.spectator_hud.ingest_frame(
                self.last_spectator_tick,
                table.turn_number,
                self.last_spectator_timestamp_secs,
                0,
                seats,
                BTreeMap::new(),
                None,
            );
            self.spectator_last_view = self.spectator_hud.latest_view(self.spectator_access_mode);
        }
    }
}

const fn clamp_seat(seat: u8) -> (usize, StackSeatId) {
    let idx = if seat > 3 { 3 } else { seat as usize };
    (idx, StackSeatId(idx as u8))
}

fn scrub_ascii_text(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii() && (0x20..=0x7E).contains(&(c as u8)) {
                c
            } else {
                '?'
            }
        })
        .collect()
}

// --- Inline & Hub Panel Renderers ---

/// Inline Live Tabletop strip for Smart Auto-Pass (default ON), Full Control,
/// LIFO Stack Tower & CR 603.3b Trigger-Order Queue (`ef-stack-trigger-ux`).
pub(crate) fn spawn_smart_autopass_and_stack_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    let ap_on = suite.auto_pass_when_no_legal_moves(0);
    let fc_mode = suite.seat_prefs[0].mode();
    let stack_len = suite.stack_priority.stack_len();
    let pending_len = suite.pending_trigger_count(0);

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(6.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(if ap_on { COLOR_EMERALD } else { COLOR_AMBER }),
        ))
        .with_children(|panel| {
            spawn_label(
                panel,
                format!(
                    "Smart Auto-Pass (Seat 1): {} | Mode: {fc_mode:?} | Stack: {stack_len} | Triggers: {pending_len}",
                    if ap_on { "ON" } else { "OFF" }
                ),
                11.0,
                if ap_on { COLOR_EMERALD } else { COLOR_AMBER },
            );
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_button(
                        row,
                        if ap_on {
                            "Auto-Pass: ON"
                        } else {
                            "Auto-Pass: OFF"
                        },
                        ArenaButtonAction::G73ToggleAutoPass(StackSeatId(0)),
                        if ap_on { COLOR_EMERALD } else { COLOR_AMBER },
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Full Control",
                        ArenaButtonAction::G73ToggleFullControl(StackSeatId(0)),
                        COLOR_GOLD,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Push Stack",
                        ArenaButtonAction::G73StackPushDemo,
                        COLOR_SAPPHIRE,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Resolve Top",
                        ArenaButtonAction::G73StackResolveTop,
                        COLOR_TEAL,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Queue Triggers",
                        ArenaButtonAction::G73TriggersEnqueueDemo,
                        COLOR_AMBER,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Flush APNAP",
                        ArenaButtonAction::G73TriggersFlush,
                        COLOR_EMERALD,
                        COLOR_CARD,
                    );
                });
        });
}

/// Inline Live Tabletop strip for HSR character & `aha_narrator` voice quips.
pub(crate) fn spawn_voice_quip_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    let profile = suite.voice_director.config().distribution_profile;
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(4.0)),
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|row| {
            spawn_label(row, format!("Voice ({profile:?}):"), 10.0, COLOR_TEXT_MUTED);
            spawn_button(
                row,
                "Commander Quip",
                ArenaButtonAction::G73TriggerVoice(VoiceEventKind::CommanderCast),
                COLOR_GOLD,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Aha Victory",
                ArenaButtonAction::G73TriggerVoice(VoiceEventKind::MatchVictory),
                COLOR_TEAL,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Commercial Gate",
                ArenaButtonAction::G73ToggleVoiceCommercial,
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
        });
}

/// Inline Desktop Deckbuilder Scryfall-syntax filter + live facet counts.
pub(crate) fn spawn_scryfall_search_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    let res = &suite.last_search_result;
    let f = &res.facets;
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_TEAL),
        ))
        .with_children(|panel| {
            let safe_query = if suite.search_query.is_empty() {
                "*".to_owned()
            } else {
                scrub_ascii_text(&suite.search_query)
            };
            spawn_label(
                panel,
                format!(
                    "Scryfall Search: '{}' -> {} card(s) | W:{} U:{} B:{} R:{} G:{} C:{} | Mythic:{} Rare:{}",
                    safe_query,
                    res.matches.len(),
                    f.by_color.white,
                    f.by_color.blue,
                    f.by_color.black,
                    f.by_color.red,
                    f.by_color.green,
                    f.by_color.colorless,
                    f.by_rarity.mythic,
                    f.by_rarity.rare,
                ),
                11.0,
                COLOR_TEAL,
            );
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for (label, q) in [
                        ("All", ""),
                        ("c:u", "c:u"),
                        ("t:creature mv<=3", "t:creature mv<=3"),
                        ("r:mythic", "r:mythic"),
                        ("t:instant", "t:instant"),
                    ] {
                        spawn_button(
                            row,
                            label,
                            ArenaButtonAction::G73ApplySearchQuery(q.to_owned()),
                            COLOR_TEAL,
                            COLOR_CARD,
                        );
                    }
                });
        });
}

/// Marker component tagging the Cosmetics Kinetic Theme summary pill container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CosmeticsThemeSummaryPillMarker;

/// Marker component tagging the Cosmetics Kinetic Theme summary text label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CosmeticsThemeSummaryTextMarker;

/// Marker component tagging the Cosmetics Kinetic Theme quick-swatch button row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CosmeticsThemeSwatchBarMarker;

/// Marker component tagging an individual Cosmetics Kinetic Theme quick-swatch button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CosmeticsThemeSwatchButtonMarker(pub KineticThemeStyle);

fn srgb_channel_to_linear(v: f32) -> f32 {
    let c = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn wcag_contrast_ratio(fg: Color, bg: Color) -> f32 {
    let lum = |color: Color| -> f32 {
        let s = color.to_srgba();
        0.2126 * srgb_channel_to_linear(s.red)
            + 0.7152 * srgb_channel_to_linear(s.green)
            + 0.0722 * srgb_channel_to_linear(s.blue)
    };
    let l1 = lum(fg);
    let l2 = lum(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn color_to_hex_rgb(color: Color) -> String {
    let srgba = color.to_srgba();
    let ch = |v: f32| -> u8 {
        if v.is_finite() {
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            0
        }
    };
    format!(
        "#{:02X}{:02X}{:02X}",
        ch(srgba.red),
        ch(srgba.green),
        ch(srgba.blue)
    )
}

/// Formats the pure-ASCII Desktop Cosmetics Kinetic Theme summary (`P5 / Metaphor / ZZZ`)
/// reading live hex tokens and WCAG contrast directly from
/// [`crate::kinetic_foreground::p5_menu_palette`].
#[must_use]
pub fn format_cosmetics_kinetic_theme_summary(style: KineticThemeStyle) -> String {
    let pal = crate::kinetic_foreground::p5_menu_palette(style);
    let label = match style {
        KineticThemeStyle::PunkCutout => "P5 (PunkCutout)",
        KineticThemeStyle::PainterlySerif => "Metaphor (PainterlySerif)",
        KineticThemeStyle::StickerOrbit => "ZZZ (StickerOrbit)",
    };
    let cr = wcag_contrast_ratio(pal.ink, pal.backdrop);
    format!(
        "Theme: {label} | Accent {} | Backdrop {} | Ink {} | CR {cr:.2}:1",
        color_to_hex_rgb(pal.accent),
        color_to_hex_rgb(pal.backdrop),
        color_to_hex_rgb(pal.ink)
    )
}

pub(crate) fn spawn_cosmetics_playmats_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
    fg: &crate::kinetic_foreground::KineticForegroundState,
) {
    let theme_pal = crate::kinetic_foreground::p5_menu_palette(fg.style);
    let theme_summary = format_cosmetics_kinetic_theme_summary(fg.style);
    parent
        .spawn((
            CosmeticsThemeSummaryPillMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(2.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(theme_pal.accent),
        ))
        .with_children(|pill| {
            spawn_label(pill, "Kinetic Theme:", 10.5, COLOR_GOLD);
            pill.spawn((
                CosmeticsThemeSummaryTextMarker,
                Text::new(theme_summary),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.5),
                    ..Default::default()
                },
                TextColor(COLOR_TEAL),
            ));
        });

    parent
        .spawn((
            CosmeticsThemeSwatchBarMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(4.0),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
        ))
        .with_children(|row| {
            spawn_label(row, "Theme Swatches:", 10.0, COLOR_TEXT_MUTED);
            for (style, label) in [
                (KineticThemeStyle::PunkCutout, "P5"),
                (KineticThemeStyle::PainterlySerif, "Metaphor"),
                (KineticThemeStyle::StickerOrbit, "ZZZ"),
            ] {
                let pal = crate::kinetic_foreground::p5_menu_palette(style);
                let active = fg.style == style;
                let border = if active { COLOR_GOLD } else { pal.accent };
                let bg = if active { COLOR_CARD } else { COLOR_PANEL_ALT };
                #[allow(deprecated)]
                row.spawn((
                    CosmeticsThemeSwatchButtonMarker(style),
                    ArenaButtonAction::KineticSelectStyle(style),
                    bevy::ui::Interaction::default(),
                    crate::ui::ArenaButtonStyle::from_base(bg),
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: bevy::ui::JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(border),
                ))
                .with_children(|b| {
                    spawn_label(
                        b,
                        format!("{label} {}", color_to_hex_rgb(pal.accent)),
                        10.0,
                        if active { COLOR_GOLD } else { COLOR_TEXT },
                    );
                });
            }
        });

    let cat = &suite.cosmetics_catalog;
    let resolved = suite.loadout_store.resolve_active_loadout(cat).ok();
    let profile = suite.cosmetics_profile;
    spawn_label(
        parent,
        format!(
            "Catalog: {} SVG sleeves | {} planetary playmats | {} card styles | Profile: {profile:?}",
            cat.sleeves.len(),
            cat.playmats.len(),
            cat.card_styles.len()
        ),
        12.0,
        COLOR_GOLD,
    );
    if let Some(r) = resolved {
        spawn_label(
            parent,
            format!(
                "Active Loadout -> Sleeve: {} | Playmat: {} | Style: {:?} | Fallback: {}",
                r.sleeve_id,
                r.playmat_id,
                r.card_style,
                r.any_fallback_applied()
            ),
            11.0,
            COLOR_TEXT,
        );
    }
    if let Some(f) = &suite.last_fidget_summary {
        spawn_label(parent, format!("Board Pet: {f}"), 11.0, COLOR_TEAL);
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            spawn_button(
                row,
                "Fidget Board Pet",
                ArenaButtonAction::G73FidgetBoardPet,
                COLOR_GOLD,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Toggle Commercial Gate",
                ArenaButtonAction::G73ToggleCosmeticsCommercial,
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
            if let Some(sleeve) = cat.sleeves.get(1) {
                spawn_button(
                    row,
                    format!("Sleeve: {}", sleeve.name),
                    ArenaButtonAction::G73SelectSleeve(sleeve.id.clone()),
                    COLOR_TEAL,
                    COLOR_CARD,
                );
            }
            if let Some(mat) = cat.playmats.get(1) {
                spawn_button(
                    row,
                    format!("Playmat: {}", mat.name),
                    ArenaButtonAction::G73SelectPlaymat(mat.id.clone()),
                    COLOR_EMERALD,
                    COLOR_CARD,
                );
            }
        });
}

pub(crate) fn spawn_matchmaker_ladder_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    let rows = suite.leaderboard.top_n(4);
    spawn_label(
        parent,
        format!(
            "Queue Bracket: {} | Pods Formed: {} | Tournament Round: {} | Leaderboard Players: {}",
            suite.selected_queue_bracket,
            suite.matched_pod_count,
            suite.tournament_round,
            rows.len()
        ),
        12.0,
        COLOR_GOLD,
    );
    for row in rows {
        spawn_label(
            parent,
            format!(
                "#{} {} - Elo {} ({:?})",
                row.rank, row.player_id, row.elo, row.tier
            ),
            11.0,
            COLOR_TEXT,
        );
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            ..Default::default()
        })
        .with_children(|row| {
            for b in 1..=5_u8 {
                spawn_button(
                    row,
                    format!("B{b}"),
                    ArenaButtonAction::G73SelectQueueBracket(b),
                    if suite.selected_queue_bracket == b {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
            }
            spawn_button(
                row,
                "Queue & Form Pod",
                ArenaButtonAction::G73EnqueueAndFormPod,
                COLOR_EMERALD,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Record Round & Elo",
                ArenaButtonAction::G73AdvanceTournamentRound,
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
        });
}

pub(crate) fn spawn_deck_vault_goldfish_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    spawn_label(
        parent,
        format!("Deck Vault: {} deck(s)", suite.deck_vault.deck_count(),),
        12.0,
        COLOR_GOLD,
    );
    if let Some(br) = &suite.last_bracket_estimate {
        spawn_label(
            parent,
            format!(
                "Bracket Estimator: Bracket {} ({}) score={}",
                br.bracket.as_u8(),
                br.bracket.label(),
                br.score
            ),
            11.0,
            COLOR_TEAL,
        );
    }
    if let Some(gf) = &suite.last_goldfish_stats {
        spawn_label(
            parent,
            format!(
                "Goldfish ({} trials): keep-at-7 {} bps | avg mulligans {}x100",
                gf.iterations, gf.keep_at_7_bps, gf.avg_mulligans_x100
            ),
            11.0,
            COLOR_TEXT,
        );
    }
    if let Some(gap) = &suite.last_gap_report {
        spawn_label(
            parent,
            format!(
                "Ownership Gap: {} owned / {} missing ({} unique missing)",
                gap.total_owned,
                gap.total_missing,
                gap.missing_items.len()
            ),
            11.0,
            COLOR_AMBER,
        );
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            ..Default::default()
        })
        .with_children(|row| {
            spawn_button(
                row,
                "Save Demo Deck",
                ArenaButtonAction::G73VaultCreateDemoDeck,
                COLOR_EMERALD,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Delete Selected",
                ArenaButtonAction::G73VaultDeleteSelected,
                COLOR_CRIMSON,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Run 25x Goldfish + Gap",
                ArenaButtonAction::G73VaultRunGoldfish,
                COLOR_GOLD,
                COLOR_CARD,
            );
        });
}

pub(crate) fn spawn_quests_mastery_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    let ach_total = default_achievement_catalog().len();
    let unlocked = suite.progression.achievements.unlocked.len();
    let lvl = suite.progression.mastery.level;
    spawn_label(
        parent,
        format!(
            "Trailblaze Mastery: Lv {lvl}/50 | Stellar Jades: {} | Achievements: {unlocked}/{ach_total}",
            suite.progression.wallet.stellar_jades
        ),
        12.0,
        COLOR_GOLD,
    );
    for q in suite
        .progression
        .quests
        .dailies
        .iter()
        .chain(suite.progression.quests.weeklies.iter())
        .take(4)
    {
        spawn_label(
            parent,
            format!(
                "- [{:?}] {} ({}/{}) {}",
                q.cadence,
                q.title,
                q.progress,
                q.target,
                if q.claimed {
                    "[CLAIMED]"
                } else if q.is_complete() {
                    "[READY]"
                } else {
                    ""
                }
            ),
            11.0,
            COLOR_TEXT,
        );
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(6.0),
            ..Default::default()
        })
        .with_children(|row| {
            spawn_button(
                row,
                "Record Match Progress",
                ArenaButtonAction::G73RecordDemoProgression,
                COLOR_EMERALD,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Claim Ready Rewards",
                ArenaButtonAction::G73ClaimReadyRewards,
                COLOR_GOLD,
                COLOR_CARD,
            );
        });
}

pub(crate) fn spawn_sideboard_bo3_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    spawn_label(
        parent,
        format!(
            "Bo3 Sideboard | Timer: {} (max {SIDEBOARD_TIMER_SECS}s) | {}",
            suite.sideboard.formatted_timer(),
            suite.last_companion_summary
        ),
        12.0,
        COLOR_GOLD,
    );
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            ..Default::default()
        })
        .with_children(|row| {
            spawn_button(
                row,
                "Swap In Lantern",
                ArenaButtonAction::G73SideboardSwapDemo,
                COLOR_TEAL,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Undo Swap",
                ArenaButtonAction::G73SideboardUndo,
                COLOR_AMBER,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Reset G1 List",
                ArenaButtonAction::G73SideboardReset,
                COLOR_CRIMSON,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Tick -15s",
                ArenaButtonAction::G73SideboardTickTimer(15_000),
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Choose Play",
                ArenaButtonAction::G73SideboardPlayDraw(PlayDrawChoice::Play),
                COLOR_EMERALD,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Choose Draw",
                ArenaButtonAction::G73SideboardPlayDraw(PlayDrawChoice::Draw),
                COLOR_GOLD,
                COLOR_CARD,
            );
        });
}

pub(crate) fn spawn_board_presets_zones_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    let zview = suite.board_presets.zone_view();
    spawn_label(
        parent,
        format!(
            "Active Preset: {:?} | 500-Token Grouping: {} raw -> {} stacks | Zone View: {:?} ({} card(s))",
            suite.board_presets.preset(),
            suite.demo_500_token_total,
            suite.demo_500_token_groups,
            zview.zone,
            zview.total_matching,
        ),
        12.0,
        COLOR_GOLD,
    );
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            for (label, preset) in [
                ("Commander2x2", CameraPreset::Commander2x2),
                ("OneVsOne", CameraPreset::OneVsOne),
                ("2HG", CameraPreset::TwoHeadedGiant),
                ("CompactMobile", CameraPreset::CompactMobile),
                ("Spectator", CameraPreset::SpectatorBroadcast),
            ] {
                spawn_button(
                    row,
                    label,
                    ArenaButtonAction::G73SetBoardPreset(preset),
                    COLOR_SAPPHIRE,
                    COLOR_CARD,
                );
            }
            for (label, zone) in [
                ("Graveyard", BrowsableZone::Graveyard),
                ("Exile", BrowsableZone::Exile),
                ("CommandZone", BrowsableZone::CommandZone),
            ] {
                spawn_button(
                    row,
                    label,
                    ArenaButtonAction::G73SetZoneBrowser(zone),
                    COLOR_TEAL,
                    COLOR_CARD,
                );
            }
        });
}

pub(crate) fn spawn_spectator_hud_panel(
    parent: &mut ChildSpawnerCommands,
    suite: &ArenaFullSuiteResource,
) {
    let delay = suite.spectator_hud.delay_ticks();
    let live = suite.spectator_hud.is_caster_live_enabled();
    let bm_count = suite.spectator_hud.bookmarks().len();
    let wp_sum: u32 = suite
        .spectator_last_view
        .as_ref()
        .map(|v| {
            v.win_probs.iter().fold(0_u32, |acc, w| {
                acc.saturating_add(u32::from(w.win_prob_bps))
            })
        })
        .unwrap_or(0);
    spawn_label(
        parent,
        format!(
            "Spectator HUD | Anti-Snipe Delay: {delay}t | Mode: {} | WinProb Sum: {wp_sum}/{TOTAL_WIN_PROB_BPS} bps | Bookmarks: {bm_count}",
            if live { "CasterLive" } else { "PublicDelayed" }
        ),
        12.0,
        COLOR_GOLD,
    );
    if let Some(view) = &suite.spectator_last_view {
        let bar: Vec<String> = view
            .win_probs
            .iter()
            .map(|s| format!("S{}: {} bps", u16::from(s.seat_id) + 1, s.win_prob_bps))
            .collect();
        spawn_label(parent, bar.join(" | "), 11.0, COLOR_TEAL);
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            ..Default::default()
        })
        .with_children(|row| {
            for ticks in [0_u64, 30, 120] {
                spawn_button(
                    row,
                    format!("Delay {ticks}t"),
                    ArenaButtonAction::G73SetSpectatorDelay(ticks),
                    COLOR_SAPPHIRE,
                    COLOR_CARD,
                );
            }
            spawn_button(
                row,
                "Toggle Caster Live",
                ArenaButtonAction::G73ToggleSpectatorCasterLive,
                COLOR_GOLD,
                COLOR_CARD,
            );
            spawn_button(
                row,
                "Add Bookmark",
                ArenaButtonAction::G73AddSpectatorBookmark,
                COLOR_EMERALD,
                COLOR_CARD,
            );
        });
}

// --- Deterministic Seed Helpers ---

fn build_starter_vault_draft() -> DeckDraft {
    let mut draft = DeckDraft::commander("Astral Express Starter");
    draft.description = "Desktop starter Commander vault list".to_owned();
    draft.commanders.push(
        DeckCard::new("Stelle, Trailblazer", 1, 3).with_colors([VaultColor::W, VaultColor::U]),
    );
    draft
        .mainboard
        .push(DeckCard::land("Plains", 18, [VaultColor::W], true));
    draft
        .mainboard
        .push(DeckCard::land("Island", 18, [VaultColor::U], true));
    draft.mainboard.push(
        DeckCard::new("Command Tower", 1, 0)
            .with_produced_colors([VaultColor::W, VaultColor::U])
            .with_roles([VaultCardRole::Land]),
    );
    draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
    draft
        .mainboard
        .push(DeckCard::new("Counterspell", 1, 2).with_colors([VaultColor::U]));
    draft
        .mainboard
        .push(DeckCard::new("Swords to Plowshares", 1, 1).with_colors([VaultColor::W]));
    draft
}

fn build_starter_collection() -> Collection {
    let mut col = Collection::new();
    col.add_copies("Plains", 24);
    col.add_copies("Island", 24);
    col.add_copies("Command Tower", 1);
    col.add_copies("Sol Ring", 1);
    col.add_copies("Stelle, Trailblazer", 1);
    col
}

fn build_demo_sideboard_controller() -> Bo3SideboardController {
    let mut catalog = BTreeMap::new();
    for meta in [
        CardMeta::basic_land("Swamp"),
        CardMeta::spell("Fatal Push", "{B}", 1, vec![SbCardType::Instant], vec![]),
        CardMeta::spell(
            "Soul-Guide Lantern",
            "{1}",
            1,
            vec![SbCardType::Artifact],
            vec![],
        )
        .with_activated_ability(),
        CardMeta::spell(
            "Lurrus of the Dream-Den",
            "{1}{W/B}{W/B}",
            3,
            vec![SbCardType::Creature],
            vec!["Cat", "Nightmare"],
        )
        .with_legendary(),
    ] {
        catalog.insert(meta.name.clone(), meta);
    }
    let mut main = BTreeMap::new();
    main.insert("Swamp".to_owned(), 56);
    main.insert("Fatal Push".to_owned(), 4);
    let mut side = BTreeMap::new();
    side.insert("Soul-Guide Lantern".to_owned(), 2);
    let pool = DeckPool {
        mainboard: main,
        sideboard: side,
        companion: Some("Lurrus of the Dream-Den".to_owned()),
    };
    let mut ctrl = Bo3SideboardController::new(pool.clone(), pool, catalog, SbSeatId::SeatA);
    let _ = ctrl.choose_play_or_draw(SbSeatId::SeatA, PlayDrawChoice::Play);
    let _ = ctrl.record_game_result(
        GameOutcomeKind::Win {
            winner: SbSeatId::SeatB,
        },
        7,
        "Combat damage",
    );
    ctrl
}

fn check_sideboard_companion_summary(ctrl: &Bo3SideboardController) -> String {
    let check = ctrl.preview_companion(SbSeatId::SeatA, CompanionKind::Lurrus);
    if check.is_legal {
        format!("Companion {:?}: LEGAL", check.companion)
    } else {
        format!(
            "Companion {:?}: {} violation(s)",
            check.companion,
            check.violations.len()
        )
    }
}

fn populate_demo_zones_and_500_tokens(engine: &mut BoardPresetsEngine) {
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "gy-0",
        "Swords to Plowshares",
        0,
        BrowsableZone::Graveyard,
        1,
        "Instant",
    ));
    engine
        .zone_browser_mut()
        .add_card(ZoneCardEntry::exile_face_down(
            "ex-dn-1",
            "Cyclonic Rift",
            1,
            2,
            "Instant",
        ));
    engine.zone_browser_mut().open(BrowsableZone::Exile);

    for i in 0..300_u32 {
        let mut t = TokenCard::simple(
            format!("soldier-{i}"),
            0,
            "Soldier",
            1,
            1,
            vec![PresetCardColor::White],
        );
        if i >= 200 {
            t.tap_state = TapState::Tapped;
        }
        engine.add_token(t);
    }
    for i in 0..200_u32 {
        let mut t = TokenCard::simple(
            format!("saproling-{i}"),
            0,
            "Saproling",
            1,
            1,
            vec![PresetCardColor::Green],
        );
        t.counters = vec![CounterEntry::new(PresetCounterKind::PlusOnePlusOne, 2)];
        engine.add_token(t);
    }
}

fn seed_demo_spectator_hud(hud: &mut BroadcastSpectatorHud) {
    hud.register_decklist(
        0,
        vec![
            DecklistEntry {
                card_name: "Plains".to_owned(),
                category: DeckCardCategory::Land,
                registered_count: 18,
            },
            DecklistEntry {
                card_name: "Swords to Plowshares".to_owned(),
                category: DeckCardCategory::Removal,
                registered_count: 4,
            },
        ],
    );
    let seats = vec![
        SeatWinProbInput {
            seat_id: 0,
            display_name: "Stelle".to_owned(),
            life: 40,
            board_power: 6,
            board_toughness: 6,
            hand_count: 5,
            open_mana: 4,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: true,
            has_initiative: false,
        },
        SeatWinProbInput {
            seat_id: 1,
            display_name: "March 7th".to_owned(),
            life: 38,
            board_power: 4,
            board_toughness: 5,
            hand_count: 5,
            open_mana: 4,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: false,
            has_initiative: false,
        },
        SeatWinProbInput {
            seat_id: 2,
            display_name: "Dan Heng".to_owned(),
            life: 36,
            board_power: 5,
            board_toughness: 4,
            hand_count: 4,
            open_mana: 3,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: false,
            has_initiative: false,
        },
        SeatWinProbInput {
            seat_id: 3,
            display_name: "Himeko".to_owned(),
            life: 35,
            board_power: 3,
            board_toughness: 4,
            hand_count: 6,
            open_mana: 5,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: false,
            has_initiative: false,
        },
    ];
    let mut zones = BTreeMap::new();
    zones.insert(0, SeatZoneState::default());
    let _ = hud.ingest_frame(10, 1, 30, 0, seats.clone(), zones.clone(), None);
    let _ = hud.ingest_frame(40, 2, 75, 1, seats, zones, None);
    let _ = hud.add_bookmark(
        "bm-opening",
        10,
        1,
        30,
        HighlightKind::CommanderCast,
        "Opening Commander Play",
        0,
    );
}
