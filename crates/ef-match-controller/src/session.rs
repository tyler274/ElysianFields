//! Full match lifecycle state machine unifying rules, deckbuilder, bot AI, and tabletop UX.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    ArenaTableLayoutFrame, ArrowFilterMode, ArrowKind, BattlefieldLayout, Board3dBudget,
    CameraFocusTarget, CastZoneSource, CastabilityGlow, ClusterError, ClusterSplitRequest,
    CombatRole, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, FullControlMode, HandCardInput, HandFanLayout,
    HoverInspectorInput, LoopAction, ModelCandidate, ModelLodTier, ModelPriorityKind,
    PeripheralCastDock, PeripheralCastItem, PermanentCluster, PermanentVisualSnapshot,
    PhaseStripModel, SeatSnapshotInput, SfxCue, StackOverlayLayout, StackVisualEntry,
    StaticAbilityBadge, TableArrow, TableArrowSet, TacticalClarityMode, allocate_3d_model_budgets,
    build_arrow_set, build_battlefield_layout, build_hand_fan, build_hover_inspector,
    build_phase_strip, build_stack_overlay, cluster_permanents, format_arrow_label, split_cluster,
};
use ef_arena_ux::{
    PauseDecision, RewindOffer, TooltipTone, UiTooltipCard, should_pause_for_player,
};
use ef_mtg_bot_ai::{
    BotActionChoice, DeckArchetype, LegalActionFlags, SeatBoardSummary, choose_multiplayer_action,
};
use ef_mtg_deckbuilder::{
    BO1_MAX_WISHBOARD, CardCatalogSnapshot, DeckFormat, DeckLegalityReport, DeckList,
    HSR_STORY_DUEL_MAX_SIDEBOARD, LIMITED_MIN_MAINBOARD, LondonMulliganState, MulliganError,
    MulliganPhase, MulliganSplitMixExt, STANDARD_MAX_SIDEBOARD, STANDARD_MIN_MAINBOARD,
    SideboardError, SideboardSwap, SplitMix64, apply_sideboard_swap, is_basic_land_name,
    validate_deck_legality,
};
use ef_mtg_rules::{
    ActionLegality, ActionTarget, AttackerDeclaration, BeginningStep, CardDefId, CardKind, Color,
    ColorIdentity, CombatStep, CommanderStatus, EndingStep, FormatRules, GameAction, GameEngine,
    IllegalityReason, KeywordAbility, ManaCost, ObjectId, ObjectMetadata, Phase, PlayerId,
    PlayerStatus, SpellTiming, StackItemKind, StepOrPhase, SummoningSickness, TapState,
    TargetRequirement, ZoneKind,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::replay::MatchTranscript;

/// Default seat colors cycled across players in 1v1 and Commander pods.
const SEAT_COLOR_PALETTE: [&str; 6] = [
    "#3B82F6", "#EF4444", "#10B981", "#F59E0B", "#8B5CF6", "#EC4899",
];

/// High-level lifecycle phase of a match session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchPhase {
    /// Initial pre-match lobby before deck legality verification.
    Lobby,
    /// Deck validation failed or is currently awaiting legal decklists.
    DeckValidation,
    /// Deterministic coin flip winner chooses to play first or draw.
    CoinFlipPlayDraw,
    /// Seats are completing London Mulligan decisions (CR 103.5).
    LondonMulligan,
    /// Active rules-engine game in progress.
    ActiveGame,
    /// Inter-game sideboard window in Best-of-3 matches (CR 100.4a).
    BetweenGamesSideboard,
    /// Match has concluded with a champion (or final state).
    MatchComplete,
}

/// Static match configuration controlling format, Bo1/Bo3, seats, and 3D LOD budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchFormatConfig {
    /// Deck construction and rules format.
    pub format: DeckFormat,
    /// Match length: `1` (single game) or `3` (first to 2 wins).
    pub best_of: u8,
    /// Whether the first mulligan requires zero cards bottomed (Commander / casual).
    pub free_first_mulligan: bool,
    /// Fixed clockwise seating order.
    pub seat_order: Vec<PlayerId>,
    /// Seats controlled by human players (non-listed seats run `ef-mtg-bot-ai`).
    pub human_seats: Vec<PlayerId>,
    /// Adaptive 3D model density budget for tabletop layout frames.
    pub budget_3d: Board3dBudget,
}

impl MatchFormatConfig {
    /// Returns the number of game wins required to win the match.
    #[must_use]
    pub const fn target_wins(&self) -> u8 {
        if self.best_of >= 3 { 2 } else { 1 }
    }

    /// Maps the deck format onto the rules-engine [`FormatRules`].
    #[must_use]
    pub const fn format_rules(&self) -> FormatRules {
        match self.format {
            DeckFormat::Commander100 => FormatRules::Commander,
            DeckFormat::HsrStoryDuel => FormatRules::HsrStoryDuel,
            DeckFormat::Standard60 | DeckFormat::Limited40 | DeckFormat::Bo1Wishboard => {
                FormatRules::Standard
            }
        }
    }

    /// Returns `(min_mainboard, max_sideboard)` thresholds for sideboarding.
    #[must_use]
    pub const fn sideboard_limits(&self) -> (usize, usize) {
        match self.format {
            DeckFormat::Standard60 => (STANDARD_MIN_MAINBOARD, STANDARD_MAX_SIDEBOARD),
            DeckFormat::Bo1Wishboard => (STANDARD_MIN_MAINBOARD, BO1_MAX_WISHBOARD),
            DeckFormat::HsrStoryDuel => (LIMITED_MIN_MAINBOARD, HSR_STORY_DUEL_MAX_SIDEBOARD),
            DeckFormat::Limited40 => (LIMITED_MIN_MAINBOARD, usize::MAX),
            DeckFormat::Commander100 => (100, 0),
        }
    }
}

/// Ordered, serde-tagged commands accepted by [`MatchController::submit_player_command`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum MatchCommand {
    /// Validates every seat's deck against the configured format and card catalog.
    ValidateDecks,
    /// Coin-flip winner selects play-first (`go_first: true`) or draw (`go_first: false`).
    ChoosePlayOrDraw {
        /// Acting seat (must equal `coin_flip_winner`).
        player: PlayerId,
        /// `true` to take the first turn, `false` to defer to the next seat.
        go_first: bool,
    },
    /// Draws the opening 7-card hand or takes a London Mulligan redraw.
    MulliganDraw {
        /// Acting seat.
        player: PlayerId,
    },
    /// Keeps the current opening hand and bottoms `bottom_indices` in order.
    KeepHand {
        /// Acting seat.
        player: PlayerId,
        /// Hand indices moved to the bottom of the library in exact order.
        bottom_indices: Vec<usize>,
    },
    /// Submits a rules-engine [`GameAction`] during [`MatchPhase::ActiveGame`].
    SubmitGameAction {
        /// Acting seat.
        player: PlayerId,
        /// Rules action to execute.
        action: GameAction,
    },
    /// Toggles a priority stop pip for `step_key` on the seat's [`PhaseStripModel`].
    TogglePhaseStop {
        /// Acting seat.
        player: PlayerId,
        /// Step key (short code like `"M1"`, `"EN"` or full name like `"precombat_main"`).
        step_key: String,
    },
    /// Updates the seat's [`FullControlMode`].
    SetFullControl {
        /// Acting seat.
        player: PlayerId,
        /// Requested full-control mode.
        mode: FullControlMode,
    },
    /// Switches the seat's [`TacticalClarityMode`] and emits [`SfxCue::ClarityToggleWhoosh`].
    SetTacticalClarityMode {
        /// Acting seat.
        player: PlayerId,
        /// Target clarity mode.
        mode: TacticalClarityMode,
    },
    /// Peels `split_count` tokens out of an active cluster into a new [`CombatRole`].
    SplitTokenClusterForAttack {
        /// Acting seat.
        player: PlayerId,
        /// Cluster split request conserving exact token count.
        request: ClusterSplitRequest,
    },
    /// Shortcuts resolution of a compressed consecutive stack cluster.
    ShortcutStackCluster {
        /// Acting seat.
        player: PlayerId,
        /// Zero-based index into `stack_overlay.clusters` (`0` = top of stack).
        cluster_index: usize,
        /// Requested shortcut resolution mode.
        action: LoopAction,
    },
    /// Applies a Best-of-3 sideboard swap between games.
    SubmitSideboardSwap {
        /// Acting seat.
        player: PlayerId,
        /// Cards moving out of mainboard and in from sideboard.
        swap: SideboardSwap,
    },
    /// Starts the next game after completing inter-game sideboarding.
    StartNextGame,
    /// Concedes the entire match immediately (running CR 800.4a cleanup if in a game).
    ConcedeMatch {
        /// Conceding seat.
        player: PlayerId,
    },
}

/// Typed outcome returned by [`MatchController::submit_player_command`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchCommandOutcome {
    /// Phase after executing the command.
    pub phase: MatchPhase,
    /// Concise summary of the applied transition.
    pub summary: String,
    /// Newly emitted SFX cues triggered by this command.
    pub emitted_sfx_cues: Vec<SfxCue>,
    /// Game winner if this command ended the current game.
    pub game_winner: Option<PlayerId>,
    /// Match winner if this command ended the entire match.
    pub match_winner: Option<PlayerId>,
    /// Number of stack items resolved (populated for `ShortcutStackCluster`).
    pub stack_items_resolved: usize,
}

/// Errors emitted by [`MatchController`] and deterministic replay verification.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MatchError {
    /// Invalid match configuration supplied at construction.
    #[error("invalid match configuration: {reason}")]
    InvalidConfig {
        /// Explanation of the invalid configuration.
        reason: String,
    },
    /// Command is not allowed in the current [`MatchPhase`].
    #[error("command not allowed in phase {actual:?} (expected one of {expected})")]
    InvalidPhase {
        /// Human-readable description of acceptable phase(s).
        expected: String,
        /// Current match phase.
        actual: MatchPhase,
    },
    /// Player ID is not seated in this match.
    #[error("unknown player seat {player}")]
    UnknownPlayer {
        /// Offending player ID.
        player: PlayerId,
    },
    /// Missing decklist for one or more seated players.
    #[error("missing decklist for player {player}")]
    MissingDeck {
        /// Missing seat player ID.
        player: PlayerId,
    },
    /// Only the coin-flip winner may choose play or draw.
    #[error("player {player} is not the coin flip winner")]
    NotCoinFlipWinner {
        /// Acting player ID.
        player: PlayerId,
    },
    /// One or more decks failed legality validation.
    #[error("deck validation failed for {failed_count} seat(s)")]
    DeckValidationFailed {
        /// Number of seats with illegal decks.
        failed_count: usize,
    },
    /// London Mulligan transition failed.
    #[error("mulligan error: {0}")]
    Mulligan(String),
    /// Sideboard swap transition failed.
    #[error("sideboard error: {0}")]
    Sideboard(String),
    /// Rules-engine action was illegal.
    #[error("illegal game action: {reason:?} ({cr_ref})")]
    IllegalGameAction {
        /// Structured rules illegality reason.
        reason: IllegalityReason,
        /// Comprehensive Rules citation.
        cr_ref: String,
    },
    /// Unknown step key passed to `TogglePhaseStop`.
    #[error("invalid phase step key `{step_key}`")]
    InvalidPhaseStepKey {
        /// Unrecognized step key.
        step_key: String,
    },
    /// Cluster split request failed.
    #[error("cluster split error: {0}")]
    ClusterSplit(String),
    /// Requested stack cluster index does not exist.
    #[error("stack cluster index {cluster_index} out of bounds (available: {available})")]
    StackClusterOutOfBounds {
        /// Requested index.
        cluster_index: usize,
        /// Current cluster count.
        available: usize,
    },
    /// Attempted to resolve a non-top stack cluster out of LIFO order.
    #[error("stack cluster {cluster_index} is not at top of LIFO stack")]
    StackClusterNotTop {
        /// Non-zero cluster index.
        cluster_index: usize,
    },
    /// Sideboarding is disabled for this format.
    #[error("sideboarding is not permitted in format {format:?}")]
    SideboardingNotAllowed {
        /// Active deck format.
        format: DeckFormat,
    },
    /// Replay coin-flip winner disagreed with deterministic calculation from seed.
    #[error("replay coin flip mismatch: expected {expected:?}, got {recorded:?}")]
    CoinFlipMismatch {
        /// Deterministically computed coin-flip winner.
        expected: Option<PlayerId>,
        /// Winner recorded inside the transcript.
        recorded: Option<PlayerId>,
    },
    /// Active game engine has not been initialized yet.
    #[error("active game engine is not initialized")]
    GameNotInitialized,
    /// Bot AI evaluation failed.
    #[error("bot AI error: {0}")]
    BotAi(String),
    /// JSON serialization error encountered while computing digests.
    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<MulliganError> for MatchError {
    fn from(value: MulliganError) -> Self {
        Self::Mulligan(value.to_string())
    }
}

impl From<SideboardError> for MatchError {
    fn from(value: SideboardError) -> Self {
        Self::Sideboard(value.to_string())
    }
}

impl From<ClusterError> for MatchError {
    fn from(value: ClusterError) -> Self {
        Self::ClusterSplit(value.to_string())
    }
}

/// Serializable legal-action descriptor embedded in [`ArenaFrameSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalActionSnapshot {
    /// Concrete legal action ready for [`MatchCommand::SubmitGameAction`].
    pub action: GameAction,
    /// Player-facing label.
    pub label: String,
    /// Comprehensive Rules reference string.
    pub cr_rule_ref: String,
}

/// Serializable match scoreboard summary included in [`ArenaFrameSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchScoreboard {
    /// Game wins accumulated per seat.
    pub wins: BTreeMap<PlayerId, u8>,
    /// Match format length (`1` or `3`).
    pub best_of: u8,
    /// Number of game wins needed to claim the match.
    pub target_wins: u8,
    /// Match winner once [`MatchPhase::MatchComplete`] is reached.
    pub match_winner: Option<PlayerId>,
    /// Winner of the opening coin flip.
    pub coin_flip_winner: Option<PlayerId>,
}

/// Complete headless frame snapshot uniting tabletop layout, rules legality, tooltips, and SFX.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaFrameSnapshot {
    /// Viewer perspective player ID.
    pub viewer: PlayerId,
    /// Current match lifecycle phase.
    pub phase: MatchPhase,
    /// Current 1-based game number in the match.
    pub game_number: u8,
    /// Current turn number (`0` before the first game starts).
    pub turn_number: u32,
    /// Active turn player during [`MatchPhase::ActiveGame`].
    pub active_player: Option<PlayerId>,
    /// Current priority holder during [`MatchPhase::ActiveGame`].
    pub priority_holder: Option<PlayerId>,
    /// Bo1/Bo3 scoreboard summary.
    pub scoreboard: MatchScoreboard,
    /// Complete headless Beyond-Arena tabletop presentation frame.
    pub table_layout: ArenaTableLayoutFrame,
    /// Currently legal actions for `viewer`.
    pub legal_actions: Vec<LegalActionSnapshot>,
    /// Adaptive tooltip cards summarizing top legal actions or current phase state.
    pub tooltips: Vec<UiTooltipCard>,
    /// Pending discrete SFX cues awaiting consumption by the audio layer.
    pub pending_sfx_cues: Vec<SfxCue>,
    /// Viewer's opening hand while in [`MatchPhase::LondonMulligan`].
    pub mulligan_hand: Vec<String>,
    /// Required bottom count while in [`MatchPhase::LondonMulligan`].
    pub mulligan_required_bottoms: usize,
    /// Current London Mulligan phase for `viewer`, if initialized.
    pub mulligan_phase: Option<MulliganPhase>,
}

/// Per-seat UI and deck controller state maintained across a match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatControllerState {
    /// Seat player ID.
    pub player_id: PlayerId,
    /// Display name for ribbons and tooltips.
    pub display_name: String,
    /// Assigned hex color for arrows, ribbons, and stack entries.
    pub seat_color_hex: String,
    /// Whether this seat is controlled by a human player.
    pub is_human: bool,
    /// AI archetype used when `is_human` is `false`.
    pub archetype: DeckArchetype,
    /// Active decklist (updated by inter-game sideboarding).
    pub deck: DeckList,
    /// Most recent legality validation report.
    pub validation_report: Option<DeckLegalityReport>,
    /// Current London Mulligan state for the active game.
    pub mulligan: Option<LondonMulliganState>,
    /// Per-seat 12-step phase strip and stop pip configuration.
    pub phase_strip: PhaseStripModel,
    /// Active 3D vs tactical clarity toggle mode.
    pub clarity_mode: TacticalClarityMode,
    /// Active camera framing target.
    pub camera_focus: CameraFocusTarget,
    /// Requested tabletop arrow filter mode.
    pub arrow_filter_mode: ArrowFilterMode,
    /// Currently hovered object/cluster ID for arrow filtering and inspection.
    pub hovered_object_id: Option<ObjectId>,
    /// Pauses automatically once the next distinct stack item reaches the top.
    pub stop_at_next_distinct_stack: bool,
}

/// Complete headless match controller uniting rules, deckbuilder, bot AI, and tabletop UX.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchController {
    seed: u64,
    config: MatchFormatConfig,
    catalog: CardCatalogSnapshot,
    phase: MatchPhase,
    phase_history: Vec<MatchPhase>,
    game_number: u8,
    coin_flip_winner: Option<PlayerId>,
    active_first_player: Option<PlayerId>,
    last_game_loser: Option<PlayerId>,
    wins: BTreeMap<PlayerId, u8>,
    match_winner: Option<PlayerId>,
    seats: BTreeMap<PlayerId, SeatControllerState>,
    engine: Option<GameEngine>,
    token_object_ids: BTreeSet<ObjectId>,
    mythic_object_ids: BTreeSet<ObjectId>,
    split_cluster_overrides: Option<Vec<PermanentCluster>>,
    pending_sfx: Vec<SfxCue>,
    next_object_id: u64,
    bot_step_counter: u64,
    initial_decks: BTreeMap<PlayerId, DeckList>,
    command_log: Vec<MatchCommand>,
    recording_enabled: bool,
}

impl MatchController {
    /// Creates a new match controller in [`MatchPhase::Lobby`].
    pub fn new(
        seed: u64,
        config: MatchFormatConfig,
        decks: BTreeMap<PlayerId, DeckList>,
        catalog: CardCatalogSnapshot,
    ) -> Result<Self, MatchError> {
        if config.seat_order.len() < 2 {
            return Err(MatchError::InvalidConfig {
                reason: "at least two seats are required".to_owned(),
            });
        }
        if config.best_of != 1 && config.best_of != 3 {
            return Err(MatchError::InvalidConfig {
                reason: format!("best_of must be 1 or 3, got {}", config.best_of),
            });
        }
        let mut seen = BTreeSet::new();
        for &seat in &config.seat_order {
            if !seen.insert(seat) {
                return Err(MatchError::InvalidConfig {
                    reason: format!("duplicate seat {seat} in seat_order"),
                });
            }
            if !decks.contains_key(&seat) {
                return Err(MatchError::MissingDeck { player: seat });
            }
        }
        for &human in &config.human_seats {
            if !seen.contains(&human) {
                return Err(MatchError::InvalidConfig {
                    reason: format!("human seat {human} is not in seat_order"),
                });
            }
        }

        let human_set: BTreeSet<PlayerId> = config.human_seats.iter().copied().collect();
        let mut seats = BTreeMap::new();
        let mut wins = BTreeMap::new();
        let mut initial_decks = BTreeMap::new();

        for (idx, &seat_id) in config.seat_order.iter().enumerate() {
            let deck = decks[&seat_id].clone();
            let _ = initial_decks.insert(seat_id, deck.clone());
            let _ = wins.insert(seat_id, 0u8);
            let is_human = human_set.contains(&seat_id);
            let default_stops = if is_human {
                vec![
                    (seat_id, Phase::PrecombatMain),
                    (seat_id, Phase::Combat(CombatStep::DeclareAttackers)),
                    (seat_id, Phase::PostcombatMain),
                ]
            } else {
                Vec::new()
            };
            let phase_strip = build_phase_strip(
                Phase::Beginning(BeginningStep::Untap),
                config.seat_order[0],
                &default_stops,
                FullControlMode::Off,
                Vec::new(),
                Vec::new(),
            );
            let _ = seats.insert(
                seat_id,
                SeatControllerState {
                    player_id: seat_id,
                    display_name: format!("Seat {}", seat_id.0),
                    seat_color_hex: SEAT_COLOR_PALETTE[idx % SEAT_COLOR_PALETTE.len()].to_owned(),
                    is_human,
                    archetype: default_archetype_for_seat(idx),
                    deck,
                    validation_report: None,
                    mulligan: None,
                    phase_strip,
                    clarity_mode: TacticalClarityMode::Cinematic3d,
                    camera_focus: if config.seat_order.len() > 2 {
                        CameraFocusTarget::ActiveSeat(config.seat_order[0])
                    } else {
                        CameraFocusTarget::Overview
                    },
                    arrow_filter_mode: ArrowFilterMode::AllActive,
                    hovered_object_id: None,
                    stop_at_next_distinct_stack: false,
                },
            );
        }

        Ok(Self {
            seed,
            config,
            catalog,
            phase: MatchPhase::Lobby,
            phase_history: vec![MatchPhase::Lobby],
            game_number: 1,
            coin_flip_winner: None,
            active_first_player: None,
            last_game_loser: None,
            wins,
            match_winner: None,
            seats,
            engine: None,
            token_object_ids: BTreeSet::new(),
            mythic_object_ids: BTreeSet::new(),
            split_cluster_overrides: None,
            pending_sfx: Vec::new(),
            next_object_id: 1,
            bot_step_counter: 0,
            initial_decks,
            command_log: Vec::new(),
            recording_enabled: true,
        })
    }

    /// Overrides AI archetypes per seat.
    #[must_use]
    pub fn with_seat_archetypes(mut self, archetypes: BTreeMap<PlayerId, DeckArchetype>) -> Self {
        for (player, archetype) in archetypes {
            if let Some(seat) = self.seats.get_mut(&player) {
                seat.archetype = archetype;
            }
        }
        self
    }

    /// Overrides human-readable seat display names.
    #[must_use]
    pub fn with_display_names(mut self, names: BTreeMap<PlayerId, String>) -> Self {
        for (player, name) in names {
            if let Some(seat) = self.seats.get_mut(&player) {
                seat.display_name = name;
            }
        }
        self
    }

    /// Returns the deterministic seed used for coin flips, shuffles, and bot decisions.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Returns the current match phase.
    #[must_use]
    pub const fn phase(&self) -> MatchPhase {
        self.phase
    }

    /// Returns the ordered list of phases visited during this match.
    #[must_use]
    pub fn phase_history(&self) -> &[MatchPhase] {
        &self.phase_history
    }

    /// Returns the static match configuration.
    #[must_use]
    pub const fn config(&self) -> &MatchFormatConfig {
        &self.config
    }

    /// Returns the 1-based current game number.
    #[must_use]
    pub const fn game_number(&self) -> u8 {
        self.game_number
    }

    /// Returns the opening coin-flip winner once validated.
    #[must_use]
    pub const fn coin_flip_winner(&self) -> Option<PlayerId> {
        self.coin_flip_winner
    }

    /// Returns the seat taking the first turn of the current game.
    #[must_use]
    pub const fn active_first_player(&self) -> Option<PlayerId> {
        self.active_first_player
    }

    /// Returns the game win count map.
    #[must_use]
    pub const fn wins(&self) -> &BTreeMap<PlayerId, u8> {
        &self.wins
    }

    /// Returns the match winner once [`MatchPhase::MatchComplete`] is reached.
    #[must_use]
    pub const fn match_winner(&self) -> Option<PlayerId> {
        self.match_winner
    }

    /// Returns a reference to the live rules engine during or after a game.
    #[must_use]
    pub const fn engine(&self) -> Option<&GameEngine> {
        self.engine.as_ref()
    }

    /// Returns a mutable reference to the live rules engine for scenario setup or inspection.
    pub fn engine_mut(&mut self) -> Option<&mut GameEngine> {
        self.engine.as_mut()
    }

    /// Returns the active decklist for `player`.
    #[must_use]
    pub fn deck_for(&self, player: PlayerId) -> Option<&DeckList> {
        self.seats.get(&player).map(|seat| &seat.deck)
    }

    /// Returns the latest deck validation report for `player`.
    #[must_use]
    pub fn validation_report(&self, player: PlayerId) -> Option<&DeckLegalityReport> {
        self.seats
            .get(&player)
            .and_then(|seat| seat.validation_report.as_ref())
    }

    /// Returns the current London Mulligan state for `player`.
    #[must_use]
    pub fn mulligan_state(&self, player: PlayerId) -> Option<&LondonMulliganState> {
        self.seats
            .get(&player)
            .and_then(|seat| seat.mulligan.as_ref())
    }

    /// Returns the current phase strip model for `player`.
    #[must_use]
    pub fn phase_strip(&self, player: PlayerId) -> Option<&PhaseStripModel> {
        self.seats.get(&player).map(|seat| &seat.phase_strip)
    }

    /// Returns the active [`TacticalClarityMode`] for `player`.
    #[must_use]
    pub fn clarity_mode(&self, player: PlayerId) -> Option<TacticalClarityMode> {
        self.seats.get(&player).map(|seat| seat.clarity_mode)
    }

    /// Returns the active [`CameraFocusTarget`] for `player`.
    #[must_use]
    pub fn camera_focus(&self, player: PlayerId) -> Option<CameraFocusTarget> {
        self.seats.get(&player).map(|seat| seat.camera_focus)
    }

    /// Returns the currently queued SFX cues without draining them.
    #[must_use]
    pub fn pending_sfx(&self) -> &[SfxCue] {
        &self.pending_sfx
    }

    /// Drains and returns all queued SFX cues.
    pub fn drain_sfx(&mut self) -> Vec<SfxCue> {
        std::mem::take(&mut self.pending_sfx)
    }

    /// Updates a seat's hovered object ID for arrow filtering and inspection.
    pub fn set_hovered_object(&mut self, player: PlayerId, object_id: Option<ObjectId>) {
        if let Some(seat) = self.seats.get_mut(&player) {
            seat.hovered_object_id = object_id;
        }
    }

    /// Updates a seat's requested arrow filter mode.
    pub fn set_arrow_filter_mode(&mut self, player: PlayerId, mode: ArrowFilterMode) {
        if let Some(seat) = self.seats.get_mut(&player) {
            seat.arrow_filter_mode = mode;
        }
    }

    /// Updates a seat's camera focus target.
    pub fn set_camera_focus(&mut self, player: PlayerId, target: CameraFocusTarget) {
        if let Some(seat) = self.seats.get_mut(&player) {
            seat.camera_focus = target;
        }
    }

    /// Marks an object ID as a token for accurate clustering metadata.
    pub fn mark_token_object(&mut self, object_id: ObjectId) {
        let _ = self.token_object_ids.insert(object_id);
    }

    /// Marks an object ID as mythic rarity for 3D LOD priority allocation.
    pub fn mark_mythic_object(&mut self, object_id: ObjectId) {
        let _ = self.mythic_object_ids.insert(object_id);
    }

    /// Registers a permanent directly onto the active battlefield and records token/mythic flags.
    pub fn register_battlefield_permanent(
        &mut self,
        meta: ObjectMetadata,
        is_token: bool,
        is_mythic: bool,
    ) -> Result<(), MatchError> {
        let object_id = meta.object_id;
        let engine = self.engine.as_mut().ok_or(MatchError::GameNotInitialized)?;
        engine.register_card_in_zone(meta, ZoneKind::Battlefield, None);
        if is_token {
            let _ = self.token_object_ids.insert(object_id);
        }
        if is_mythic {
            let _ = self.mythic_object_ids.insert(object_id);
        }
        self.split_cluster_overrides = None;
        Ok(())
    }

    /// Exports a self-contained deterministic [`MatchTranscript`] for replay verification.
    #[must_use]
    pub fn transcript(&self) -> MatchTranscript {
        let seat_archetypes = self
            .seats
            .iter()
            .map(|(&pid, seat)| (pid, seat.archetype))
            .collect();
        let display_names = self
            .seats
            .iter()
            .map(|(&pid, seat)| (pid, seat.display_name.clone()))
            .collect();
        MatchTranscript {
            seed: self.seed,
            config: self.config.clone(),
            initial_decks: self.initial_decks.clone(),
            catalog: self.catalog.clone(),
            coin_flip_winner: self.coin_flip_winner,
            seat_archetypes,
            display_names,
            commands: self.command_log.clone(),
        }
    }

    /// Applies one ordered [`MatchCommand`] to the session state machine.
    pub fn submit_player_command(
        &mut self,
        command: MatchCommand,
    ) -> Result<MatchCommandOutcome, MatchError> {
        let outcome = self.execute_command(&command)?;
        if self.recording_enabled {
            self.command_log.push(command);
        }
        Ok(outcome)
    }

    /// Drives non-human seats via `ef-mtg-bot-ai`, stopping immediately whenever a human seat
    /// holds priority under `ef-arena-ux` priority-stop / full-control rules.
    pub fn step_bots(&mut self, max_steps: usize) -> Result<usize, MatchError> {
        if self.phase != MatchPhase::ActiveGame || max_steps == 0 {
            return Ok(0);
        }

        let mut steps_taken = 0usize;
        while steps_taken < max_steps && self.phase == MatchPhase::ActiveGame {
            let Some(holder) = self
                .engine
                .as_ref()
                .and_then(|eng| eng.state.game.priority.holder())
            else {
                break;
            };

            let seat_is_human = self.seats.get(&holder).is_some_and(|seat| seat.is_human);
            if seat_is_human {
                let Some(engine) = self.engine.as_ref() else {
                    break;
                };
                let legal_count = engine.legal_actions(holder).len();
                let stack_non_empty = !engine.state.game.stack.is_empty();
                let stop_config = self.seats[&holder]
                    .phase_strip
                    .to_priority_stop_config(holder);
                let pause = should_pause_for_player(
                    &engine.state.game,
                    holder,
                    legal_count,
                    stack_non_empty,
                    &stop_config,
                );
                if matches!(pause, PauseDecision::Pause { .. }) {
                    break;
                }
                // SmartPass auto-passes unstopped priority windows.
                let _ = self.submit_player_command(MatchCommand::SubmitGameAction {
                    player: holder,
                    action: GameAction::PassPriority,
                })?;
                steps_taken += 1;
                continue;
            }

            let action = self.choose_bot_game_action(holder)?;
            let _ = self.submit_player_command(MatchCommand::SubmitGameAction {
                player: holder,
                action,
            })?;
            steps_taken += 1;
            self.bot_step_counter = self.bot_step_counter.saturating_add(1);
        }

        Ok(steps_taken)
    }

    /// Projects a complete headless [`ArenaFrameSnapshot`] for `viewer`.
    #[must_use]
    pub fn snapshot_frame(&self, viewer: PlayerId) -> ArenaFrameSnapshot {
        let seat = self
            .seats
            .get(&viewer)
            .or_else(|| self.seats.values().next())
            .expect("MatchController always has at least two seats");

        let clarity_mode = seat.clarity_mode;
        let clusters = self.current_clusters(clarity_mode);
        let stack_overlay = self.current_stack_overlay();
        let battlefield = self.current_battlefield_layout(seat, &clusters);
        let (hand_fan, peripheral_dock) = self.current_hand_and_dock(viewer, seat);
        let arrows = self.current_arrow_set(seat, &clusters, &stack_overlay);
        let hover_inspector = self.current_hover_inspector(seat, &clusters);

        let table_layout = ArenaTableLayoutFrame {
            clarity_mode,
            budget: self.config.budget_3d,
            clusters,
            stack_overlay,
            battlefield,
            hand_fan,
            peripheral_dock,
            phase_strip: seat.phase_strip.clone(),
            arrows,
            hover_inspector,
            active_sfx_cues: self.pending_sfx.clone(),
        };

        let legal_actions = self
            .engine
            .as_ref()
            .filter(|_| self.phase == MatchPhase::ActiveGame)
            .map(|engine| {
                engine
                    .legal_actions(viewer)
                    .into_iter()
                    .map(|opt| LegalActionSnapshot {
                        action: opt.action,
                        label: opt.label,
                        cr_rule_ref: opt.cr_rule_ref.to_owned(),
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let tooltips = self.build_tooltips(viewer, &legal_actions);
        let (turn_number, active_player, priority_holder) = self.engine.as_ref().map_or(
            (0, self.active_first_player, self.active_first_player),
            |engine| {
                (
                    engine.state.game.turn_order.turn_number(),
                    Some(engine.state.game.turn_order.active_player()),
                    engine.state.game.priority.holder(),
                )
            },
        );

        let (mulligan_hand, mulligan_required_bottoms, mulligan_phase) = seat
            .mulligan
            .as_ref()
            .filter(|_| self.phase == MatchPhase::LondonMulligan)
            .map_or_else(
                || (Vec::new(), 0, None),
                |m| (m.hand.clone(), m.required_bottom_count(), Some(m.phase)),
            );

        ArenaFrameSnapshot {
            viewer,
            phase: self.phase,
            game_number: self.game_number,
            turn_number,
            active_player,
            priority_holder,
            scoreboard: MatchScoreboard {
                wins: self.wins.clone(),
                best_of: self.config.best_of,
                target_wins: self.config.target_wins(),
                match_winner: self.match_winner,
                coin_flip_winner: self.coin_flip_winner,
            },
            table_layout,
            legal_actions,
            tooltips,
            pending_sfx_cues: self.pending_sfx.clone(),
            mulligan_hand,
            mulligan_required_bottoms,
            mulligan_phase,
        }
    }

    pub(crate) fn compute_coin_flip_winner(seed: u64, seat_order: &[PlayerId]) -> Option<PlayerId> {
        if seat_order.is_empty() {
            return None;
        }
        let mut rng = SplitMix64::new(seed ^ 0xC01F_11F0_5EED_0001);
        let idx = rng.gen_range(seat_order.len());
        Some(seat_order[idx])
    }

    fn execute_command(
        &mut self,
        command: &MatchCommand,
    ) -> Result<MatchCommandOutcome, MatchError> {
        match command {
            MatchCommand::ValidateDecks => self.handle_validate_decks(),
            MatchCommand::ChoosePlayOrDraw { player, go_first } => {
                self.handle_choose_play_or_draw(*player, *go_first)
            }
            MatchCommand::MulliganDraw { player } => self.handle_mulligan_draw(*player),
            MatchCommand::KeepHand {
                player,
                bottom_indices,
            } => self.handle_keep_hand(*player, bottom_indices),
            MatchCommand::SubmitGameAction { player, action } => {
                self.handle_submit_game_action(*player, action.clone())
            }
            MatchCommand::TogglePhaseStop { player, step_key } => {
                self.handle_toggle_phase_stop(*player, step_key)
            }
            MatchCommand::SetFullControl { player, mode } => {
                self.handle_set_full_control(*player, *mode)
            }
            MatchCommand::SetTacticalClarityMode { player, mode } => {
                self.handle_set_clarity_mode(*player, *mode)
            }
            MatchCommand::SplitTokenClusterForAttack { player, request } => {
                self.handle_split_token_cluster(*player, request)
            }
            MatchCommand::ShortcutStackCluster {
                player,
                cluster_index,
                action,
            } => self.handle_shortcut_stack_cluster(*player, *cluster_index, *action),
            MatchCommand::SubmitSideboardSwap { player, swap } => {
                self.handle_sideboard_swap(*player, swap)
            }
            MatchCommand::StartNextGame => self.handle_start_next_game(),
            MatchCommand::ConcedeMatch { player } => self.handle_concede_match(*player),
        }
    }

    fn transition_phase(&mut self, next: MatchPhase) {
        self.phase = next;
        self.phase_history.push(next);
    }

    fn ensure_seat_exists(&self, player: PlayerId) -> Result<(), MatchError> {
        if self.seats.contains_key(&player) {
            Ok(())
        } else {
            Err(MatchError::UnknownPlayer { player })
        }
    }

    fn handle_validate_decks(&mut self) -> Result<MatchCommandOutcome, MatchError> {
        if !matches!(self.phase, MatchPhase::Lobby | MatchPhase::DeckValidation) {
            return Err(MatchError::InvalidPhase {
                expected: "Lobby or DeckValidation".to_owned(),
                actual: self.phase,
            });
        }

        self.transition_phase(MatchPhase::DeckValidation);
        let mut failed_count = 0usize;
        for &seat_id in &self.config.seat_order {
            let deck = self.seats[&seat_id].deck.clone();
            let report = validate_deck_legality(&deck, self.config.format, &self.catalog);
            if !report.is_legal {
                failed_count += 1;
            }
            if let Some(seat) = self.seats.get_mut(&seat_id) {
                seat.validation_report = Some(report);
            }
        }

        if failed_count > 0 {
            return Err(MatchError::DeckValidationFailed { failed_count });
        }

        let winner = Self::compute_coin_flip_winner(self.seed, &self.config.seat_order);
        self.coin_flip_winner = winner;
        self.transition_phase(MatchPhase::CoinFlipPlayDraw);

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!(
                "Validated {} deck(s); coin flip won by {:?}",
                self.config.seat_order.len(),
                winner
            ),
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_choose_play_or_draw(
        &mut self,
        player: PlayerId,
        go_first: bool,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if self.phase != MatchPhase::CoinFlipPlayDraw {
            return Err(MatchError::InvalidPhase {
                expected: "CoinFlipPlayDraw".to_owned(),
                actual: self.phase,
            });
        }
        if self.coin_flip_winner != Some(player) {
            return Err(MatchError::NotCoinFlipWinner { player });
        }

        let first_player = if go_first {
            player
        } else {
            next_seat_in_order(&self.config.seat_order, player)
        };
        self.active_first_player = Some(first_player);
        self.begin_london_mulligan();

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!(
                "{player} chose {}; {first_player} plays first",
                if go_first { "play" } else { "draw" }
            ),
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn begin_london_mulligan(&mut self) {
        self.engine = None;
        self.split_cluster_overrides = None;
        self.token_object_ids.clear();
        self.mythic_object_ids.clear();

        let free_first = self.config.free_first_mulligan;
        let game_num = u64::from(self.game_number);
        for &seat_id in &self.config.seat_order {
            if let Some(seat) = self.seats.get_mut(&seat_id) {
                let names = seat.deck.expand_mainboard_names();
                let seat_seed = self
                    .seed
                    .wrapping_add(game_num.wrapping_mul(0x9E37_79B9_7F4A_7C15))
                    .wrapping_add(u64::from(seat_id.0).wrapping_mul(0xBF58_476D_1CE4_E5B9));
                seat.mulligan = Some(LondonMulliganState::new(names, seat_seed, free_first));
                seat.stop_at_next_distinct_stack = false;
            }
        }
        self.transition_phase(MatchPhase::LondonMulligan);
    }

    fn handle_mulligan_draw(
        &mut self,
        player: PlayerId,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if self.phase != MatchPhase::LondonMulligan {
            return Err(MatchError::InvalidPhase {
                expected: "LondonMulligan".to_owned(),
                actual: self.phase,
            });
        }
        let mulligan = self
            .seats
            .get_mut(&player)
            .and_then(|s| s.mulligan.as_mut())
            .ok_or_else(|| MatchError::Mulligan("mulligan state missing".to_owned()))?;

        let summary = match mulligan.phase {
            MulliganPhase::ReadyToDraw => {
                let hand = mulligan.draw_opening_hand()?;
                format!("{player} drew opening hand ({} cards)", hand.len())
            }
            MulliganPhase::DecisionPending => {
                let hand_len = mulligan.mulligan()?.len();
                format!(
                    "{player} took mulligan #{} ({hand_len} cards, bottom {})",
                    mulligan.mulligans_taken,
                    mulligan.required_bottom_count()
                )
            }
            MulliganPhase::Kept => {
                return Err(MatchError::Mulligan(format!(
                    "{player} has already kept their opening hand"
                )));
            }
        };

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary,
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_keep_hand(
        &mut self,
        player: PlayerId,
        bottom_indices: &[usize],
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if self.phase != MatchPhase::LondonMulligan {
            return Err(MatchError::InvalidPhase {
                expected: "LondonMulligan".to_owned(),
                actual: self.phase,
            });
        }

        let kept = {
            let mulligan = self
                .seats
                .get_mut(&player)
                .and_then(|s| s.mulligan.as_mut())
                .ok_or_else(|| MatchError::Mulligan("mulligan state missing".to_owned()))?;
            mulligan.keep(bottom_indices)?
        };

        let all_kept = self.config.seat_order.iter().all(|sid| {
            self.seats
                .get(sid)
                .and_then(|s| s.mulligan.as_ref())
                .is_some_and(|m| m.phase == MulliganPhase::Kept)
        });

        let summary = if all_kept {
            self.initialize_game_engine()?;
            self.transition_phase(MatchPhase::ActiveGame);
            format!(
                "{player} kept {} cards; all seats ready - Game {} started",
                kept.hand.len(),
                self.game_number
            )
        } else {
            format!("{player} kept {} cards", kept.hand.len())
        };

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary,
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn initialize_game_engine(&mut self) -> Result<(), MatchError> {
        let first_player = self
            .active_first_player
            .unwrap_or(self.config.seat_order[0]);
        let mut rotated_seats = self.config.seat_order.clone();
        if let Some(pos) = rotated_seats.iter().position(|&p| p == first_player) {
            rotated_seats.rotate_left(pos);
        }

        let mut engine = GameEngine::new(self.config.format_rules(), rotated_seats.clone())
            .map_err(|err| MatchError::InvalidConfig {
                reason: err.to_string(),
            })?;

        self.next_object_id = 1;
        self.token_object_ids.clear();
        self.mythic_object_ids.clear();
        self.split_cluster_overrides = None;

        for &seat_id in &rotated_seats {
            let (commander_entries, hand_names, library_names) = {
                let seat = &self.seats[&seat_id];
                let mull = seat
                    .mulligan
                    .as_ref()
                    .ok_or_else(|| MatchError::Mulligan("missing mulligan state".to_owned()))?;
                (
                    seat.deck.commander.clone(),
                    mull.hand.clone(),
                    mull.library.clone(),
                )
            };

            // Place designated commanders in the shared Command zone (CR 903.3).
            for entry in commander_entries {
                for _ in 0..entry.quantity {
                    let obj_id = self.alloc_object_id();
                    let meta = self.build_object_metadata(
                        obj_id,
                        &entry.name,
                        seat_id,
                        CommanderStatus::Commander,
                    );
                    engine.register_card_in_zone(meta, ZoneKind::Command, None);
                }
            }

            // Place kept opening hand into the seat's hand zone.
            for card_name in hand_names {
                let obj_id = self.alloc_object_id();
                let meta = self.build_object_metadata(
                    obj_id,
                    &card_name,
                    seat_id,
                    CommanderStatus::Standard,
                );
                engine.register_card_in_zone(meta, ZoneKind::Hand, Some(seat_id));
            }

            // Push library in reverse order so index 0 sits at the top of the ZoneContents stack.
            for card_name in library_names.into_iter().rev() {
                let obj_id = self.alloc_object_id();
                let meta = self.build_object_metadata(
                    obj_id,
                    &card_name,
                    seat_id,
                    CommanderStatus::Standard,
                );
                engine.register_card_in_zone(meta, ZoneKind::Library, Some(seat_id));
            }
        }

        let active_step = engine.state.game.phase;
        let active_player = engine.state.game.turn_order.active_player();
        for seat in self.seats.values_mut() {
            seat.phase_strip.active_step = active_step;
            seat.phase_strip.active_player = active_player;
            for slot in &mut seat.phase_strip.steps {
                slot.is_active = slot.step == active_step;
            }
            if self.config.seat_order.len() > 2 {
                seat.camera_focus = CameraFocusTarget::ActiveSeat(active_player);
            }
        }

        self.engine = Some(engine);
        Ok(())
    }

    fn alloc_object_id(&mut self) -> ObjectId {
        let id = ObjectId(self.next_object_id);
        self.next_object_id = self.next_object_id.saturating_add(1);
        id
    }

    fn build_object_metadata(
        &mut self,
        object_id: ObjectId,
        name: &str,
        owner: PlayerId,
        commander_status: CommanderStatus,
    ) -> ObjectMetadata {
        let catalog_entry = self.catalog.find_by_name(name);
        let (card_def_id, kind, mana_cost, mana_production, power_toughness, color_identity, types) =
            if let Some(entry) = catalog_entry {
                if matches!(entry.rarity, ef_mtg_deckbuilder::Rarity::Mythic) {
                    let _ = self.mythic_object_ids.insert(object_id);
                }
                let kind = infer_card_kind(&entry.type_line, entry.is_land());
                let mana_production = if entry.is_land() {
                    infer_land_mana_production(&entry.name, entry.color_identity)
                } else {
                    Vec::new()
                };
                let mana_cost = if entry.is_land() {
                    ManaCost::default()
                } else {
                    synthesize_mana_cost(entry.mana_value, &entry.color_pips)
                };
                let pt = if kind == CardKind::Creature {
                    Some((2, 2))
                } else {
                    None
                };
                let types = parse_type_tags(&entry.type_line);
                (
                    entry.id.clone(),
                    kind,
                    mana_cost,
                    mana_production,
                    pt,
                    entry.color_identity,
                    types,
                )
            } else {
                let is_basic = is_basic_land_name(name);
                let kind = if is_basic {
                    CardKind::Land
                } else {
                    CardKind::Creature
                };
                let mana_production = if is_basic {
                    infer_land_mana_production(name, ColorIdentity::EMPTY)
                } else {
                    Vec::new()
                };
                let pt = if is_basic { None } else { Some((2, 2)) };
                let slug = name.to_ascii_lowercase().replace(' ', "_");
                let types = if is_basic {
                    vec!["Land".to_owned()]
                } else {
                    vec!["Creature".to_owned()]
                };
                (
                    CardDefId::new(slug),
                    kind,
                    ManaCost::default(),
                    mana_production,
                    pt,
                    ColorIdentity::EMPTY,
                    types,
                )
            };

        let timing = if kind == CardKind::Instant {
            SpellTiming::Instant
        } else {
            SpellTiming::Sorcery
        };

        ObjectMetadata {
            object_id,
            card_def_id,
            name: name.to_owned(),
            owner,
            controller: owner,
            kind,
            timing,
            mana_cost,
            mana_production,
            power_toughness,
            keywords: BTreeSet::new(),
            commander_status,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            abilities: Vec::new(),
            summoning_sickness: SummoningSickness::Ready,
            types,
            color_identity,
        }
    }

    fn handle_submit_game_action(
        &mut self,
        player: PlayerId,
        action: GameAction,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if self.phase != MatchPhase::ActiveGame {
            return Err(MatchError::InvalidPhase {
                expected: "ActiveGame".to_owned(),
                actual: self.phase,
            });
        }

        let (prev_phase, prev_turn) = {
            let engine = self.engine.as_ref().ok_or(MatchError::GameNotInitialized)?;
            (
                engine.state.game.phase,
                engine.state.game.turn_order.turn_number(),
            )
        };

        let action_sfx = sfx_for_game_action(&action);
        let result = {
            let engine = self.engine.as_mut().ok_or(MatchError::GameNotInitialized)?;
            engine
                .apply_action(player, action.clone())
                .map_err(|reason| MatchError::IllegalGameAction {
                    cr_ref: reason.cr_rule_ref().to_owned(),
                    reason,
                })?
        };

        // Any rules state mutation invalidates ad-hoc visual cluster splits.
        if !matches!(action, GameAction::TapForMana { .. }) {
            self.split_cluster_overrides = None;
        }

        let mut emitted = Vec::new();
        if let Some(cue) = action_sfx {
            emitted.push(cue);
        }

        let (new_phase, new_turn, new_active) = {
            let engine = self.engine.as_ref().ok_or(MatchError::GameNotInitialized)?;
            (
                engine.state.game.phase,
                engine.state.game.turn_order.turn_number(),
                engine.state.game.turn_order.active_player(),
            )
        };

        if new_phase != prev_phase || new_turn != prev_turn {
            emitted.push(SfxCue::PhaseShift);
        }
        if new_turn != prev_turn {
            for seat in self.seats.values_mut() {
                if seat.phase_strip.full_control == FullControlMode::SingleTurnCtrl {
                    seat.phase_strip.set_full_control(FullControlMode::Off);
                }
            }
        }
        if !result.spawned_triggers.is_empty() {
            emitted.push(SfxCue::TriggerChime);
        }

        self.sync_phase_strips(new_phase, new_active);
        self.pending_sfx.extend(emitted.iter().copied());

        let (game_winner, match_winner) = if let Some(winner) = result.game_over_winner {
            let mw = self.record_game_win(winner);
            (Some(winner), mw)
        } else {
            (None, None)
        };

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: result.record.summary,
            emitted_sfx_cues: emitted,
            game_winner,
            match_winner,
            stack_items_resolved: 0,
        })
    }

    fn record_game_win(&mut self, winner: PlayerId) -> Option<PlayerId> {
        let entry = self.wins.entry(winner).or_insert(0);
        *entry = entry.saturating_add(1);
        let winner_total = *entry;

        self.last_game_loser = self
            .config
            .seat_order
            .iter()
            .copied()
            .find(|&seat| seat != winner);

        if winner_total >= self.config.target_wins() {
            self.match_winner = Some(winner);
            self.transition_phase(MatchPhase::MatchComplete);
            Some(winner)
        } else {
            self.transition_phase(MatchPhase::BetweenGamesSideboard);
            None
        }
    }

    fn sync_phase_strips(&mut self, active_step: StepOrPhase, active_player: PlayerId) {
        let is_multiplayer = self.config.seat_order.len() > 2;
        for seat in self.seats.values_mut() {
            seat.phase_strip.active_step = active_step;
            seat.phase_strip.active_player = active_player;
            for slot in &mut seat.phase_strip.steps {
                slot.is_active = slot.step == active_step;
            }
            if is_multiplayer {
                seat.camera_focus = if matches!(
                    active_step,
                    Phase::Combat(
                        CombatStep::DeclareAttackers
                            | CombatStep::DeclareBlockers
                            | CombatStep::CombatDamage
                    )
                ) {
                    CameraFocusTarget::CombatLane
                } else {
                    CameraFocusTarget::ActiveSeat(active_player)
                };
            }
        }
    }

    fn handle_toggle_phase_stop(
        &mut self,
        player: PlayerId,
        step_key: &str,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        let step = parse_step_key(step_key).ok_or_else(|| MatchError::InvalidPhaseStepKey {
            step_key: step_key.to_owned(),
        })?;
        let target_turn_owner = self
            .engine
            .as_ref()
            .map_or(player, |eng| eng.state.game.turn_order.active_player());
        let enabled = {
            let seat = self.seats.get_mut(&player).expect("seat verified");
            seat.phase_strip.toggle_stop(target_turn_owner, step);
            seat.phase_strip.is_stop_enabled(target_turn_owner, step)
        };
        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!(
                "{player} {} stop on {step:?} (turn owner {target_turn_owner})",
                if enabled { "enabled" } else { "disabled" }
            ),
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_set_full_control(
        &mut self,
        player: PlayerId,
        mode: FullControlMode,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if let Some(seat) = self.seats.get_mut(&player) {
            seat.phase_strip.set_full_control(mode);
        }
        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!("{player} set full control to {mode:?}"),
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_set_clarity_mode(
        &mut self,
        player: PlayerId,
        mode: TacticalClarityMode,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if let Some(seat) = self.seats.get_mut(&player) {
            seat.clarity_mode = mode;
        }
        if let Some(ref mut overrides) = self.split_cluster_overrides {
            refresh_cluster_models(overrides, &self.config.budget_3d, mode);
        }
        self.pending_sfx.push(SfxCue::ClarityToggleWhoosh);
        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!("{player} switched clarity mode to {mode:?}"),
            emitted_sfx_cues: vec![SfxCue::ClarityToggleWhoosh],
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_split_token_cluster(
        &mut self,
        player: PlayerId,
        request: &ClusterSplitRequest,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        let clarity_mode = self.seats[&player].clarity_mode;
        let current = self.current_clusters(clarity_mode);
        let updated = split_cluster(&current, request)?;
        self.split_cluster_overrides = Some(updated);
        self.pending_sfx.push(SfxCue::SwarmSplitClick);
        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!(
                "{player} split {} permanent(s) from cluster {} into {:?}",
                request.split_count, request.cluster_id, request.new_role
            ),
            emitted_sfx_cues: vec![SfxCue::SwarmSplitClick],
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_shortcut_stack_cluster(
        &mut self,
        player: PlayerId,
        cluster_index: usize,
        action: LoopAction,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if self.phase != MatchPhase::ActiveGame {
            return Err(MatchError::InvalidPhase {
                expected: "ActiveGame".to_owned(),
                actual: self.phase,
            });
        }

        let overlay = self.current_stack_overlay();
        let Some(cluster) = overlay.clusters.get(cluster_index) else {
            return Err(MatchError::StackClusterOutOfBounds {
                cluster_index,
                available: overlay.clusters.len(),
            });
        };

        if cluster_index != 0 {
            return Err(MatchError::StackClusterNotTop { cluster_index });
        }

        let resolve_count = match action {
            LoopAction::ShortcutIterations(n) => (n as usize).min(cluster.count),
            LoopAction::ResolveAllIdentical => cluster.count,
            LoopAction::StopAtNextDistinct => {
                if let Some(seat) = self.seats.get_mut(&player) {
                    seat.stop_at_next_distinct_stack = true;
                }
                cluster.count
            }
        };

        let mut resolved = 0usize;
        let mut game_winner = None;
        let mut match_winner = None;
        for _ in 0..resolve_count {
            let holder = self
                .engine
                .as_ref()
                .and_then(|eng| eng.state.game.priority.holder())
                .unwrap_or(player);
            let res = {
                let engine = self.engine.as_mut().ok_or(MatchError::GameNotInitialized)?;
                if engine.state.game.stack.is_empty() {
                    break;
                }
                engine
                    .apply_action(holder, GameAction::ResolveTopOfStack)
                    .map_err(|reason| MatchError::IllegalGameAction {
                        cr_ref: reason.cr_rule_ref().to_owned(),
                        reason,
                    })?
            };
            resolved += 1;
            if let Some(winner) = res.game_over_winner {
                game_winner = Some(winner);
                match_winner = self.record_game_win(winner);
                break;
            }
        }

        let emitted = vec![SfxCue::TriggerChime];
        self.pending_sfx.extend(emitted.iter().copied());

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!(
                "{player} shortcut stack cluster {cluster_index} ({action:?}), resolved {resolved} item(s)"
            ),
            emitted_sfx_cues: emitted,
            game_winner,
            match_winner,
            stack_items_resolved: resolved,
        })
    }

    fn handle_sideboard_swap(
        &mut self,
        player: PlayerId,
        swap: &SideboardSwap,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if self.phase != MatchPhase::BetweenGamesSideboard {
            return Err(MatchError::InvalidPhase {
                expected: "BetweenGamesSideboard".to_owned(),
                actual: self.phase,
            });
        }
        let (min_main, max_side) = self.config.sideboard_limits();
        if max_side == 0 {
            return Err(MatchError::SideboardingNotAllowed {
                format: self.config.format,
            });
        }

        let updated_deck = {
            let seat = &self.seats[&player];
            apply_sideboard_swap(&seat.deck, swap, min_main, max_side)?
        };
        if let Some(seat) = self.seats.get_mut(&player) {
            seat.deck = updated_deck;
        }

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!(
                "{player} sideboarded {} out / {} in",
                swap.out_main.len(),
                swap.in_sideboard.len()
            ),
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_start_next_game(&mut self) -> Result<MatchCommandOutcome, MatchError> {
        if self.phase != MatchPhase::BetweenGamesSideboard {
            return Err(MatchError::InvalidPhase {
                expected: "BetweenGamesSideboard".to_owned(),
                actual: self.phase,
            });
        }

        self.game_number = self.game_number.saturating_add(1);
        let next_first = self
            .last_game_loser
            .or(self.active_first_player)
            .unwrap_or(self.config.seat_order[0]);
        self.active_first_player = Some(next_first);
        self.begin_london_mulligan();

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!(
                "Started London Mulligan for Game {} ({next_first} on the play)",
                self.game_number
            ),
            emitted_sfx_cues: Vec::new(),
            game_winner: None,
            match_winner: None,
            stack_items_resolved: 0,
        })
    }

    fn handle_concede_match(
        &mut self,
        player: PlayerId,
    ) -> Result<MatchCommandOutcome, MatchError> {
        self.ensure_seat_exists(player)?;
        if self.phase == MatchPhase::MatchComplete {
            return Err(MatchError::InvalidPhase {
                expected: "any active phase before MatchComplete".to_owned(),
                actual: self.phase,
            });
        }

        // Run real CR 800.4a cleanup inside the rules engine if a game is live.
        if let Some(engine) = self.engine.as_mut()
            && engine
                .state
                .game
                .players
                .get(&player)
                .is_some_and(|p| p.status == PlayerStatus::Active)
        {
            let _ = engine.apply_action(player, GameAction::Concede);
        }

        let winner = self
            .engine
            .as_ref()
            .and_then(GameEngine::winner)
            .or_else(|| {
                self.config
                    .seat_order
                    .iter()
                    .copied()
                    .find(|&seat| seat != player)
            });

        if let Some(win_id) = winner {
            let entry = self.wins.entry(win_id).or_insert(0);
            *entry = (*entry).max(self.config.target_wins());
        }
        self.match_winner = winner;
        self.transition_phase(MatchPhase::MatchComplete);

        Ok(MatchCommandOutcome {
            phase: self.phase,
            summary: format!("{player} conceded the match; winner is {winner:?}"),
            emitted_sfx_cues: Vec::new(),
            game_winner: winner,
            match_winner: winner,
            stack_items_resolved: 0,
        })
    }

    fn choose_bot_game_action(&self, bot: PlayerId) -> Result<GameAction, MatchError> {
        let engine = self.engine.as_ref().ok_or(MatchError::GameNotInitialized)?;
        let legal = engine.legal_actions(bot);
        if legal.is_empty() {
            return Ok(GameAction::PassPriority);
        }

        let mut flags = LegalActionFlags::PASS_PRIORITY;
        let mut first_play_land = None;
        let mut first_cast_spell = None;

        for opt in &legal {
            match &opt.action {
                GameAction::PlayLand { .. } => {
                    flags.insert(LegalActionFlags::PLAY_LAND);
                    if first_play_land.is_none() {
                        first_play_land = Some(opt.action.clone());
                    }
                }
                GameAction::CastSpell { .. } => {
                    flags.insert(LegalActionFlags::CAST_SPELL);
                    if first_cast_spell.is_none() {
                        first_cast_spell = Some(opt.action.clone());
                    }
                }
                _ => {}
            }
        }

        let active_phase = engine.state.game.phase;
        let can_attack = active_phase == Phase::Combat(CombatStep::DeclareAttackers)
            && engine.state.game.turn_order.active_player() == bot
            && engine.state.game.permanents.values().any(|p| {
                p.controller == bot && p.is_creature && p.tapped_state == TapState::Untapped
            });
        if can_attack {
            flags.insert(LegalActionFlags::ATTACK);
        }

        let summaries: Vec<SeatBoardSummary> = self
            .config
            .seat_order
            .iter()
            .filter_map(|&pid| {
                let pstate = engine.state.game.players.get(&pid)?;
                if pstate.status != PlayerStatus::Active {
                    return None;
                }
                let mut total_power = 0i32;
                let mut creature_count = 0usize;
                let mut open_mana = pstate.mana_pool.total();
                for perm in engine.state.game.permanents.values() {
                    if perm.controller != pid {
                        continue;
                    }
                    if perm.is_creature {
                        creature_count += 1;
                        total_power = total_power.saturating_add(perm.effective_power().max(0));
                    } else if perm.tapped_state == TapState::Untapped {
                        open_mana = open_mana.saturating_add(1);
                    }
                }
                let hand_count = engine
                    .state
                    .game
                    .zones
                    .values()
                    .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(pid))
                    .map_or(0, |z| z.len());
                let cmd_max = engine
                    .state
                    .game
                    .commander_tracker
                    .combat_damage
                    .iter()
                    .filter(|&(&(defender, cmd_id), _)| {
                        defender != pid
                            && engine
                                .state
                                .objects
                                .get(&cmd_id)
                                .is_some_and(|meta| meta.owner == pid)
                    })
                    .map(|(_, &dmg)| dmg)
                    .max()
                    .unwrap_or(0);

                Some(SeatBoardSummary {
                    player: pid,
                    life: pstate.life,
                    commander_damage_dealt_max: cmd_max,
                    total_power,
                    creature_count,
                    cards_in_hand: hand_count,
                    open_mana,
                    combo_pieces_in_play: 0,
                    is_monarch: false,
                    has_initiative: false,
                    is_goaded_by: None,
                })
            })
            .collect();

        if summaries.is_empty() {
            return Ok(GameAction::PassPriority);
        }

        let archetype = self.seats[&bot].archetype;
        let decision = choose_multiplayer_action(
            bot,
            archetype,
            &summaries,
            flags,
            self.seed.wrapping_add(self.bot_step_counter),
        );

        match decision.choice {
            BotActionChoice::PlayLand => Ok(first_play_land.unwrap_or(GameAction::PassPriority)),
            BotActionChoice::CastSpell => Ok(first_cast_spell.unwrap_or(GameAction::PassPriority)),
            BotActionChoice::AttackTarget => {
                if let Some(target) = decision.target_player {
                    let declarations: Vec<AttackerDeclaration> = engine
                        .state
                        .game
                        .permanents
                        .iter()
                        .filter(|(oid, p)| {
                            p.controller == bot
                                && p.is_creature
                                && p.tapped_state == TapState::Untapped
                                && engine.state.objects.get(oid).is_some_and(|m| {
                                    m.summoning_sickness == SummoningSickness::Ready
                                        || m.keywords.contains(&KeywordAbility::Haste)
                                })
                                && engine.state.objects.get(oid).is_some_and(|m| {
                                    !m.keywords.contains(&KeywordAbility::Defender)
                                })
                        })
                        .map(|(&attacker, _)| AttackerDeclaration {
                            attacker,
                            defender: target,
                        })
                        .collect();
                    let action = GameAction::DeclareAttackers { declarations };
                    if !matches!(
                        &action,
                        GameAction::DeclareAttackers { declarations } if declarations.is_empty()
                    ) && engine.explain_action_legality(bot, &action) == ActionLegality::Legal
                    {
                        return Ok(action);
                    }
                }
                Ok(GameAction::PassPriority)
            }
            BotActionChoice::DeclareBlockers
            | BotActionChoice::HoldInteraction
            | BotActionChoice::PassPriority
            | BotActionChoice::NegotiatePolitics => Ok(GameAction::PassPriority),
        }
    }

    fn current_clusters(&self, clarity_mode: TacticalClarityMode) -> Vec<PermanentCluster> {
        if let Some(ref overrides) = self.split_cluster_overrides {
            let mut cloned = overrides.clone();
            refresh_cluster_models(&mut cloned, &self.config.budget_3d, clarity_mode);
            return cloned;
        }
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };

        let snapshots: Vec<PermanentVisualSnapshot> = engine
            .state
            .game
            .permanents
            .iter()
            .filter_map(|(&obj_id, perm)| {
                let meta = engine.state.objects.get(&obj_id)?;
                let eff = engine.effective_characteristics(obj_id);
                let effective_power = eff.as_ref().map(|e| e.power).or(Some(perm.power));
                let effective_toughness =
                    eff.as_ref().map(|e| e.toughness).or(Some(perm.toughness));
                let keywords: BTreeSet<String> = eff
                    .as_ref()
                    .map_or(&meta.keywords, |e| &e.keywords)
                    .iter()
                    .map(|kw| format!("{kw:?}"))
                    .collect();
                let counters: BTreeMap<String, u32> = perm
                    .counters
                    .iter()
                    .filter(|(_, count)| **count > 0)
                    .map(|(kind, count)| (format!("{kind:?}"), *count))
                    .collect();
                let combat_role = if let Some(atk) = engine
                    .state
                    .current_attackers
                    .iter()
                    .find(|d| d.attacker == obj_id)
                {
                    let blockers: Vec<ObjectId> = engine
                        .state
                        .current_blockers
                        .iter()
                        .filter(|b| b.attacker == obj_id)
                        .map(|b| b.blocker)
                        .collect();
                    if blockers.is_empty() {
                        CombatRole::AttackingPlayer(atk.defender)
                    } else {
                        CombatRole::BlockedBy(blockers)
                    }
                } else if let Some(blk) = engine
                    .state
                    .current_blockers
                    .iter()
                    .find(|b| b.blocker == obj_id)
                {
                    CombatRole::Blocking(blk.attacker)
                } else {
                    CombatRole::Idle
                };

                Some(PermanentVisualSnapshot {
                    object_id: obj_id,
                    owner: perm.owner,
                    controller: perm.controller,
                    card_def_id: perm.card_def_id.clone(),
                    name: meta.name.clone(),
                    is_token: self.token_object_ids.contains(&obj_id),
                    is_commander: meta.commander_status == CommanderStatus::Commander,
                    is_mythic: self.mythic_object_ids.contains(&obj_id),
                    is_land: meta.kind == CardKind::Land,
                    is_creature: perm.is_creature,
                    tapped_state: perm.tapped_state,
                    summoning_sickness: meta.summoning_sickness,
                    base_power: meta.power_toughness.map(|(p, _)| p),
                    base_toughness: meta.power_toughness.map(|(_, t)| t),
                    effective_power: if perm.is_creature {
                        effective_power
                    } else {
                        None
                    },
                    effective_toughness: if perm.is_creature {
                        effective_toughness
                    } else {
                        None
                    },
                    marked_damage: perm.marked_damage,
                    counters,
                    keywords,
                    attachment_signature: Vec::new(),
                    combat_role,
                    path_aura_id: None,
                })
            })
            .collect();

        cluster_permanents(&snapshots, &self.config.budget_3d, clarity_mode)
    }

    fn current_stack_overlay(&self) -> StackOverlayLayout {
        let Some(engine) = self.engine.as_ref() else {
            return StackOverlayLayout::default();
        };

        let entries: Vec<StackVisualEntry> = engine
            .state
            .game
            .stack
            .iter_top_down()
            .map(|item| {
                let payload = engine.state.stack_payloads.get(&item.id);
                let controller = item.controller();
                let seat_color = self
                    .seats
                    .get(&controller)
                    .map_or("#94A3B8", |s| s.seat_color_hex.as_str())
                    .to_owned();
                let (source_card_def, ability_id) = match &item.kind {
                    StackItemKind::Spell { card_def_id, .. } => (card_def_id.clone(), None),
                    StackItemKind::ActivatedAbility {
                        source, ability_id, ..
                    }
                    | StackItemKind::TriggeredAbility {
                        source, ability_id, ..
                    } => {
                        let def = engine.state.objects.get(source).map_or_else(
                            || CardDefId::new(format!("obj_{}", source.0)),
                            |m| m.card_def_id.clone(),
                        );
                        (def, Some(*ability_id))
                    }
                };
                let (
                    label,
                    target_signature,
                    estimated_damage,
                    estimated_life_gain,
                    estimated_cards_drawn,
                ) = if let Some(p) = payload {
                    let target_sig = p
                        .targets
                        .iter()
                        .map(|t| match t {
                            ActionTarget::Player(pid) => format!("P{}", pid.0),
                            ActionTarget::Permanent(oid) => format!("O{}", oid.0),
                            ActionTarget::StackItem(idx) => format!("S{idx}"),
                        })
                        .collect::<Vec<_>>()
                        .join(",");
                    let (dmg, life, draw) = match &p.effect {
                        Some(ef_mtg_rules::AbilityEffectKind::DealDamage(n)) => {
                            (i32::try_from(*n).unwrap_or(i32::MAX), 0, 0)
                        }
                        Some(ef_mtg_rules::AbilityEffectKind::GainLife(n)) => {
                            (0, i32::try_from(*n).unwrap_or(i32::MAX), 0)
                        }
                        Some(ef_mtg_rules::AbilityEffectKind::DrawCards(n)) => (0, 0, *n),
                        _ => (0, 0, 0),
                    };
                    (p.name.clone(), target_sig, dmg, life, draw)
                } else {
                    (format!("Stack Item #{}", item.id.0), String::new(), 0, 0, 0)
                };

                StackVisualEntry {
                    stack_id: item.id.0,
                    source_card_def,
                    controller,
                    ability_id,
                    target_signature,
                    label,
                    estimated_damage,
                    estimated_life_gain,
                    estimated_cards_drawn,
                    seat_color_hex: seat_color,
                }
            })
            .collect();

        build_stack_overlay(&entries)
    }

    fn current_battlefield_layout(
        &self,
        viewer_seat: &SeatControllerState,
        clusters: &[PermanentCluster],
    ) -> BattlefieldLayout {
        let seat_inputs: Vec<SeatSnapshotInput> = self
            .config
            .seat_order
            .iter()
            .map(|&pid| {
                let seat = &self.seats[&pid];
                if let Some(engine) = self.engine.as_ref()
                    && let Some(pstate) = engine.state.game.players.get(&pid)
                {
                    let hand_count = engine
                        .state
                        .game
                        .zones
                        .values()
                        .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(pid))
                        .map_or(0, |z| z.len());
                    let library_count = engine
                        .state
                        .game
                        .zones
                        .values()
                        .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(pid))
                        .map_or(0, |z| z.len());
                    let graveyard_count = engine
                        .state
                        .game
                        .zones
                        .values()
                        .find(|z| z.kind() == ZoneKind::Graveyard && z.owner() == Some(pid))
                        .map_or(0, |z| z.len());
                    let mut cmd_dmg = BTreeMap::new();
                    for (&(defender, cmd_id), &dmg) in
                        &engine.state.game.commander_tracker.combat_damage
                    {
                        if defender == pid && dmg > 0 {
                            let _ = cmd_dmg.insert(cmd_id, dmg);
                        }
                    }
                    let static_badges = if pstate.status == PlayerStatus::Active {
                        Vec::new()
                    } else {
                        vec![StaticAbilityBadge::Custom("OUT".to_owned())]
                    };
                    SeatSnapshotInput {
                        player_id: pid,
                        display_name: seat.display_name.clone(),
                        life: pstate.life,
                        commander_damage_received: cmd_dmg,
                        hand_count,
                        library_count,
                        graveyard_count,
                        mana_pool: ef_arena_table_ux::ManaPoolSummary::from_mana_pool(
                            &pstate.mana_pool,
                        ),
                        static_badges,
                        seat_color_hex: seat.seat_color_hex.clone(),
                        is_active_turn: engine.state.game.turn_order.active_player() == pid,
                        has_priority: engine.state.game.priority.holder() == Some(pid),
                    }
                } else {
                    SeatSnapshotInput {
                        player_id: pid,
                        display_name: seat.display_name.clone(),
                        life: self.config.format_rules().starting_life(),
                        commander_damage_received: BTreeMap::new(),
                        hand_count: seat.mulligan.as_ref().map_or(0, |m| m.hand.len()),
                        library_count: seat
                            .mulligan
                            .as_ref()
                            .map_or(seat.deck.mainboard_count(), |m| m.library.len()),
                        graveyard_count: 0,
                        mana_pool: ef_arena_table_ux::ManaPoolSummary::default(),
                        static_badges: Vec::new(),
                        seat_color_hex: seat.seat_color_hex.clone(),
                        is_active_turn: self.active_first_player == Some(pid),
                        has_priority: self.active_first_player == Some(pid),
                    }
                }
            })
            .collect();

        build_battlefield_layout(
            viewer_seat.player_id,
            &seat_inputs,
            clusters,
            viewer_seat.camera_focus,
        )
    }

    fn current_hand_and_dock(
        &self,
        viewer: PlayerId,
        seat: &SeatControllerState,
    ) -> (HandFanLayout, PeripheralCastDock) {
        let Some(engine) = self.engine.as_ref() else {
            return (HandFanLayout::default(), PeripheralCastDock::default());
        };

        let hand_inputs: Vec<HandCardInput> = engine
            .state
            .game
            .zones
            .values()
            .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(viewer))
            .map(|zone| {
                zone.objects()
                    .iter()
                    .filter_map(|&oid| {
                        let meta = engine.state.objects.get(&oid)?;
                        let legal_land = engine.explain_action_legality(
                            viewer,
                            &GameAction::PlayLand { object_id: oid },
                        ) == ActionLegality::Legal;
                        let legal_spell = engine.explain_action_legality(
                            viewer,
                            &GameAction::CastSpell {
                                object_id: oid,
                                targets: Vec::new(),
                                from_command_zone: false,
                            },
                        );
                        let glow = if legal_land || legal_spell == ActionLegality::Legal {
                            CastabilityGlow::CastableNowBlue
                        } else if matches!(
                            legal_spell,
                            ActionLegality::Illegal(IllegalityReason::InsufficientMana { .. })
                        ) {
                            CastabilityGlow::ManaShortAmber
                        } else {
                            CastabilityGlow::TimingBlockedNone
                        };
                        Some(HandCardInput {
                            object_id: oid,
                            card_def_id: meta.card_def_id.clone(),
                            title: meta.name.clone(),
                            mana_cost_label: format_mana_cost(&meta.mana_cost),
                            glow,
                            is_hovered: seat.hovered_object_id == Some(oid),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let dock_items: Vec<PeripheralCastItem> = engine
            .state
            .game
            .zones
            .values()
            .find(|z| z.kind() == ZoneKind::Command && z.owner().is_none())
            .map(|zone| {
                zone.objects()
                    .iter()
                    .filter_map(|&oid| {
                        let meta = engine.state.objects.get(&oid)?;
                        if meta.owner != viewer {
                            return None;
                        }
                        let legality = engine.explain_action_legality(
                            viewer,
                            &GameAction::CastSpell {
                                object_id: oid,
                                targets: Vec::new(),
                                from_command_zone: true,
                            },
                        );
                        let glow = match legality {
                            ActionLegality::Legal => CastabilityGlow::CastableNowBlue,
                            ActionLegality::Illegal(
                                IllegalityReason::InsufficientMana { .. }
                                | IllegalityReason::CommanderTaxRequired { .. },
                            ) => CastabilityGlow::ManaShortAmber,
                            _ => CastabilityGlow::TimingBlockedNone,
                        };
                        Some(PeripheralCastItem {
                            object_id: oid,
                            card_def_id: meta.card_def_id.clone(),
                            title: meta.name.clone(),
                            source: CastZoneSource::CommandZone,
                            glow,
                            commander_tax: engine.state.game.commander_tracker.commander_tax(oid),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        (
            build_hand_fan(&hand_inputs),
            PeripheralCastDock {
                items: dock_items,
                ..PeripheralCastDock::default()
            },
        )
    }

    fn current_arrow_set(
        &self,
        seat: &SeatControllerState,
        clusters: &[PermanentCluster],
        stack_overlay: &StackOverlayLayout,
    ) -> TableArrowSet {
        let mut arrows = Vec::new();
        let mut next_arrow_id = 1u64;

        for cluster in clusters {
            match &cluster.signature.combat_role {
                CombatRole::AttackingPlayer(defender) => {
                    let per = cluster.signature.effective_power.unwrap_or(0).max(0);
                    let total_damage =
                        per.saturating_mul(i32::try_from(cluster.count).unwrap_or(i32::MAX));
                    let target_life = self
                        .engine
                        .as_ref()
                        .and_then(|e| e.state.game.players.get(defender))
                        .map_or(i32::MAX, |p| p.life);
                    let is_lethal = total_damage >= target_life && target_life > 0;
                    let label = format_arrow_label(
                        cluster.count,
                        &format!("Seat {}", defender.0),
                        total_damage,
                        is_lethal,
                    );
                    arrows.push(TableArrow {
                        arrow_id: next_arrow_id,
                        kind: ArrowKind::AttackRed,
                        source_cluster_id: Some(cluster.cluster_id),
                        source_object_id: cluster.representative_id,
                        target_player_id: Some(*defender),
                        target_object_id: None,
                        count: cluster.count,
                        total_damage,
                        is_lethal,
                        label,
                        is_highlighted: is_lethal
                            || seat.hovered_object_id == Some(cluster.representative_id),
                    });
                    next_arrow_id = next_arrow_id.saturating_add(1);
                }
                CombatRole::Blocking(attacker) => {
                    let label =
                        format_arrow_label(cluster.count, &format!("Obj {}", attacker.0), 0, false);
                    arrows.push(TableArrow {
                        arrow_id: next_arrow_id,
                        kind: ArrowKind::BlockCyan,
                        source_cluster_id: Some(cluster.cluster_id),
                        source_object_id: cluster.representative_id,
                        target_player_id: None,
                        target_object_id: Some(*attacker),
                        count: cluster.count,
                        total_damage: 0,
                        is_lethal: false,
                        label,
                        is_highlighted: seat.hovered_object_id == Some(cluster.representative_id),
                    });
                    next_arrow_id = next_arrow_id.saturating_add(1);
                }
                _ => {}
            }
        }

        for cluster in &stack_overlay.clusters {
            if !cluster.representative_entry.target_signature.is_empty() {
                arrows.push(TableArrow {
                    arrow_id: next_arrow_id,
                    kind: ArrowKind::SpellTargetGold,
                    source_cluster_id: Some(cluster.cluster_id),
                    source_object_id: ObjectId(cluster.representative_entry.stack_id),
                    target_player_id: None,
                    target_object_id: None,
                    count: cluster.count as u64,
                    total_damage: cluster.cumulative_damage,
                    is_lethal: false,
                    label: cluster.cumulative_summary.clone(),
                    is_highlighted: cluster.resolves_rank == 1,
                });
                next_arrow_id = next_arrow_id.saturating_add(1);
            }
        }

        build_arrow_set(
            &arrows,
            seat.arrow_filter_mode,
            DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
            seat.hovered_object_id.map(|id| id.0),
        )
    }

    fn current_hover_inspector(
        &self,
        seat: &SeatControllerState,
        clusters: &[PermanentCluster],
    ) -> Option<ef_arena_table_ux::CardHoverInspector> {
        let hovered_id = seat.hovered_object_id?;
        let engine = self.engine.as_ref()?;
        let meta = engine.state.objects.get(&hovered_id)?;
        let perm = engine.state.game.permanents.get(&hovered_id);
        let eff = engine.effective_characteristics(hovered_id);
        let base_keywords: BTreeSet<String> =
            meta.keywords.iter().map(|kw| format!("{kw:?}")).collect();
        let effective_keywords: BTreeSet<String> = eff
            .as_ref()
            .map_or(&meta.keywords, |e| &e.keywords)
            .iter()
            .map(|kw| format!("{kw:?}"))
            .collect();
        let counters = perm
            .map(|p| {
                p.counters
                    .iter()
                    .filter(|(_, c)| **c > 0)
                    .map(|(k, c)| (format!("{k:?}"), *c))
                    .collect()
            })
            .unwrap_or_default();
        let model_state = clusters
            .iter()
            .find(|c| c.representative_id == hovered_id || c.member_ids.contains(&hovered_id))
            .map(|c| c.champion_3d_model.clone())
            .unwrap_or_else(|| {
                let mut state = ef_arena_table_ux::Card3dModelState {
                    object_id: hovered_id,
                    card_def_id: meta.card_def_id.clone(),
                    lod_tier: ModelLodTier::TacticalCardSlab,
                    anim_clip: ef_arena_table_ux::AnimClipState::Idle,
                    mesh_opacity: 1.0,
                    elevation_scale: 0.2,
                    path_aura_id: None,
                    cloth_hair_lod_active: false,
                    priority_score: 0,
                };
                if seat.clarity_mode == TacticalClarityMode::TacticalFlatOverlay {
                    state.lod_tier = ModelLodTier::GhostSilhouette;
                    state.mesh_opacity = 0.20;
                    state.elevation_scale = 0.0;
                }
                state
            });

        Some(build_hover_inspector(HoverInspectorInput {
            object_id: hovered_id,
            card_def_id: meta.card_def_id.clone(),
            name: meta.name.clone(),
            base_power: meta.power_toughness.map(|(p, _)| p),
            base_toughness: meta.power_toughness.map(|(_, t)| t),
            effective_power: eff
                .as_ref()
                .map(|e| e.power)
                .or_else(|| perm.map(|p| p.power)),
            effective_toughness: eff
                .as_ref()
                .map(|e| e.toughness)
                .or_else(|| perm.map(|p| p.toughness)),
            base_keywords,
            effective_keywords,
            counters,
            commander_tax: engine
                .state
                .game
                .commander_tracker
                .commander_tax(hovered_id),
            active_sfx_cue: self.pending_sfx.last().copied(),
            active_model_state: model_state,
        }))
    }

    fn build_tooltips(
        &self,
        viewer: PlayerId,
        legal_actions: &[LegalActionSnapshot],
    ) -> Vec<UiTooltipCard> {
        if self.phase != MatchPhase::ActiveGame {
            return vec![UiTooltipCard {
                headline: format!("Match phase: {:?}", self.phase),
                body: format!("Game {} - waiting for {:?}", self.game_number, self.phase),
                cr_citation: String::new(),
                tone: TooltipTone::Neutral,
                offer_rewind: RewindOffer::Hide,
                highlight_kind: Some("match_phase".to_owned()),
            }];
        }

        let mut cards: Vec<UiTooltipCard> = legal_actions
            .iter()
            .take(6)
            .map(|opt| UiTooltipCard {
                headline: format!("Available: {}", opt.label),
                body: format!("\"{}\" is legal right now.", opt.label),
                cr_citation: opt.cr_rule_ref.clone(),
                tone: TooltipTone::Neutral,
                offer_rewind: RewindOffer::Hide,
                highlight_kind: Some("action_ready".to_owned()),
            })
            .collect();

        if cards.is_empty()
            && let Some(engine) = self.engine.as_ref()
            && engine.state.game.priority.holder() != Some(viewer)
        {
            cards.push(UiTooltipCard {
                headline: "Waiting for priority".to_owned(),
                body: "Another seat currently holds priority.".to_owned(),
                cr_citation: "CR 117.1".to_owned(),
                tone: TooltipTone::Encouraging,
                offer_rewind: RewindOffer::Hide,
                highlight_kind: Some("phase_badge".to_owned()),
            });
        }
        cards
    }

    pub(crate) fn disable_recording(&mut self) {
        self.recording_enabled = false;
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the authoritative controller state
    /// (excluding internal transcript-recording flags/buffer and bot-RNG step counter so live
    /// and replayed states match even after `step_bots()`).
    pub fn state_digest(&self) -> Result<u64, MatchError> {
        #[derive(Serialize)]
        struct CanonicalState<'a> {
            seed: u64,
            config: &'a MatchFormatConfig,
            catalog: &'a CardCatalogSnapshot,
            phase: MatchPhase,
            phase_history: &'a [MatchPhase],
            game_number: u8,
            coin_flip_winner: Option<PlayerId>,
            active_first_player: Option<PlayerId>,
            last_game_loser: Option<PlayerId>,
            wins: &'a BTreeMap<PlayerId, u8>,
            match_winner: Option<PlayerId>,
            seats: &'a BTreeMap<PlayerId, SeatControllerState>,
            engine: &'a Option<GameEngine>,
            token_object_ids: &'a BTreeSet<ObjectId>,
            mythic_object_ids: &'a BTreeSet<ObjectId>,
            split_cluster_overrides: &'a Option<Vec<PermanentCluster>>,
            pending_sfx: &'a [SfxCue],
            next_object_id: u64,
            initial_decks: &'a BTreeMap<PlayerId, DeckList>,
        }
        let view = CanonicalState {
            seed: self.seed,
            config: &self.config,
            catalog: &self.catalog,
            phase: self.phase,
            phase_history: &self.phase_history,
            game_number: self.game_number,
            coin_flip_winner: self.coin_flip_winner,
            active_first_player: self.active_first_player,
            last_game_loser: self.last_game_loser,
            wins: &self.wins,
            match_winner: self.match_winner,
            seats: &self.seats,
            engine: &self.engine,
            token_object_ids: &self.token_object_ids,
            mythic_object_ids: &self.mythic_object_ids,
            split_cluster_overrides: &self.split_cluster_overrides,
            pending_sfx: &self.pending_sfx,
            next_object_id: self.next_object_id,
            initial_decks: &self.initial_decks,
        };
        let bytes =
            serde_json::to_vec(&view).map_err(|err| MatchError::Serialization(err.to_string()))?;
        Ok(crate::replay::fnv1a_64(&bytes))
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the projected frame snapshot for `viewer`.
    pub fn frame_digest(&self, viewer: PlayerId) -> Result<u64, MatchError> {
        let frame = self.snapshot_frame(viewer);
        let bytes =
            serde_json::to_vec(&frame).map_err(|err| MatchError::Serialization(err.to_string()))?;
        Ok(crate::replay::fnv1a_64(&bytes))
    }
}

/// Parses a human-readable or 2-letter phase/step key into a rules [`StepOrPhase`].
#[must_use]
pub fn parse_step_key(step_key: &str) -> Option<StepOrPhase> {
    let normalized = step_key
        .trim()
        .to_ascii_lowercase()
        .replace(['-', ' '], "_");
    match normalized.as_str() {
        "ut" | "untap" => Some(Phase::Beginning(BeginningStep::Untap)),
        "up" | "upkeep" => Some(Phase::Beginning(BeginningStep::Upkeep)),
        "dr" | "draw" => Some(Phase::Beginning(BeginningStep::Draw)),
        "m1" | "main1" | "main_1" | "precombat_main" => Some(Phase::PrecombatMain),
        "bc" | "begin_combat" | "beginning_of_combat" => {
            Some(Phase::Combat(CombatStep::BeginningOfCombat))
        }
        "da" | "declare_attackers" | "attackers" => {
            Some(Phase::Combat(CombatStep::DeclareAttackers))
        }
        "db" | "declare_blockers" | "blockers" => Some(Phase::Combat(CombatStep::DeclareBlockers)),
        "cd" | "combat_damage" | "damage" => Some(Phase::Combat(CombatStep::CombatDamage)),
        "ec" | "end_combat" | "end_of_combat" => Some(Phase::Combat(CombatStep::EndOfCombat)),
        "m2" | "main2" | "main_2" | "postcombat_main" => Some(Phase::PostcombatMain),
        "en" | "end" | "end_step" => Some(Phase::Ending(EndingStep::End)),
        "cl" | "cleanup" => Some(Phase::Ending(EndingStep::Cleanup)),
        _ => None,
    }
}

fn next_seat_in_order(seats: &[PlayerId], current: PlayerId) -> PlayerId {
    if let Some(idx) = seats.iter().position(|&pid| pid == current) {
        seats[(idx + 1) % seats.len()]
    } else {
        seats[0]
    }
}

const fn default_archetype_for_seat(idx: usize) -> DeckArchetype {
    match idx % 4 {
        0 => DeckArchetype::CedhMidrangeValue,
        1 => DeckArchetype::VoltronCommanderDamage,
        2 => DeckArchetype::CedhRuleOfLawStax,
        _ => DeckArchetype::GroupHugPolitics,
    }
}

const fn sfx_for_game_action(action: &GameAction) -> Option<SfxCue> {
    match action {
        GameAction::TapForMana { .. } => Some(SfxCue::ManaClink),
        GameAction::CastSpell {
            from_command_zone: true,
            ..
        } => Some(SfxCue::CommanderVoiceLine),
        GameAction::DeclareAttackers { .. } => Some(SfxCue::CreatureHeavyThud),
        _ => None,
    }
}

fn refresh_cluster_models(
    clusters: &mut [PermanentCluster],
    budget: &Board3dBudget,
    clarity_mode: TacticalClarityMode,
) {
    let candidates: Vec<ModelCandidate> = clusters
        .iter()
        .map(|cluster| {
            let priority_kind = if cluster.is_commander {
                ModelPriorityKind::Commander
            } else if cluster.is_mythic {
                ModelPriorityKind::MythicOrTopStack
            } else if cluster.signature.combat_role.is_active_combatant() {
                ModelPriorityKind::ActiveCombatant
            } else if cluster.count > 1 && cluster.is_creature {
                ModelPriorityKind::SwarmChampion
            } else if cluster.is_creature {
                ModelPriorityKind::StandardCreature
            } else if cluster.is_land {
                ModelPriorityKind::Land
            } else {
                ModelPriorityKind::NonCreaturePermanent
            };
            ModelCandidate {
                object_id: cluster.representative_id,
                card_def_id: cluster.signature.card_def_id.clone(),
                priority_kind,
                is_top_of_stack: false,
                is_hovered_or_targeted: false,
                is_swarm_champion: cluster.count > 1,
                anim_clip: cluster.champion_3d_model.anim_clip,
                path_aura_id: cluster.champion_3d_model.path_aura_id.clone(),
                power_hint: cluster.signature.effective_power.unwrap_or(0),
            }
        })
        .collect();

    let allocated = allocate_3d_model_budgets(&candidates, budget, clarity_mode);
    for cluster in clusters.iter_mut() {
        if let Some(updated) = allocated
            .iter()
            .find(|m| m.object_id == cluster.representative_id)
        {
            cluster.champion_3d_model = updated.clone();
        }
    }
}

fn infer_card_kind(type_line: &str, is_land: bool) -> CardKind {
    if is_land {
        return CardKind::Land;
    }
    let lower = type_line.to_ascii_lowercase();
    if lower.contains("creature") {
        CardKind::Creature
    } else if lower.contains("instant") {
        CardKind::Instant
    } else if lower.contains("sorcery") {
        CardKind::Sorcery
    } else if lower.contains("artifact") {
        CardKind::Artifact
    } else if lower.contains("enchantment") {
        CardKind::Enchantment
    } else if lower.contains("planeswalker") {
        CardKind::Planeswalker
    } else {
        CardKind::Creature
    }
}

fn infer_land_mana_production(name: &str, identity: ColorIdentity) -> Vec<Color> {
    let lower = name.to_ascii_lowercase();
    let mut colors = Vec::new();
    if lower.contains("plains") {
        colors.push(Color::White);
    }
    if lower.contains("island") {
        colors.push(Color::Blue);
    }
    if lower.contains("swamp") {
        colors.push(Color::Black);
    }
    if lower.contains("mountain") {
        colors.push(Color::Red);
    }
    if lower.contains("forest") {
        colors.push(Color::Green);
    }
    if colors.is_empty() {
        colors.extend(identity.colors());
    }
    if colors.is_empty() {
        colors.push(Color::White);
    }
    colors
}

fn synthesize_mana_cost(mana_value: u32, color_pips: &BTreeMap<Color, u32>) -> ManaCost {
    const MAX_SYNTHESIZED_PIPS_PER_COLOR: u32 = 64;
    let mut symbols = Vec::new();
    let mut colored_total = 0u32;
    for (&color, &count) in color_pips {
        let bounded = count.min(MAX_SYNTHESIZED_PIPS_PER_COLOR);
        for _ in 0..bounded {
            symbols.push(ef_mtg_rules::ManaSymbol::Colored(color));
            colored_total = colored_total.saturating_add(1);
        }
    }
    let generic = mana_value.saturating_sub(colored_total);
    if generic > 0 {
        symbols.insert(0, ef_mtg_rules::ManaSymbol::Generic(generic));
    }
    ManaCost { symbols }
}

fn format_mana_cost(cost: &ManaCost) -> String {
    if cost.symbols.is_empty() {
        return "{0}".to_owned();
    }
    cost.symbols
        .iter()
        .map(|sym| match sym {
            ef_mtg_rules::ManaSymbol::Generic(n) => format!("{{{n}}}"),
            ef_mtg_rules::ManaSymbol::Colorless => "{C}".to_owned(),
            ef_mtg_rules::ManaSymbol::Colored(c) => format!("{{{}}}", c.code()),
            ef_mtg_rules::ManaSymbol::Phyrexian(c) => format!("{{{}/P}}", c.code()),
            ef_mtg_rules::ManaSymbol::Hybrid(a, b) => format!("{{{}/{}}}", a.code(), b.code()),
            ef_mtg_rules::ManaSymbol::VariableX => "{X}".to_owned(),
        })
        .collect::<Vec<_>>()
        .join("")
}

fn parse_type_tags(type_line: &str) -> Vec<String> {
    type_line
        .split(['\u{2014}', '-'])
        .next()
        .unwrap_or(type_line)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}
