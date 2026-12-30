//! Pure-Rust MTG Arena GUI ViewModel and deterministic interaction reducer.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::view::{
    ArenaScreen, CardBadgeKind, CardKindFlag, CardZone, CombatStepMode, DeckChoice,
    GuiActionIntent, GuiCardView, GuiTableView, LegalityStatus, LobbySeatStatus, LobbySeatView,
    LobbyView, MatchSummaryView, MulliganView, PhaseStop, SeatKind, default_decks,
};

/// Maximum concurrent error/notification toasts kept in the queue.
pub const MAX_TOASTS: usize = 8;
/// Maximum scrolling action log entries retained (oldest entries evicted first).
pub const MAX_ACTION_LOG_ENTRIES: usize = 200;
/// Hard ceiling on individual badges emitted when expanding a token stack cluster.
pub const MAX_EXPANDED_TOKEN_BADGES: u32 = 4_096;
/// Default toast lifetime in deterministic UI ticks (3 seconds at 60 Hz).
pub const DEFAULT_TOAST_TTL_TICKS: u64 = 180;
/// Canonical Commander mulligan hand size.
pub const DEFAULT_HAND_SIZE: usize = 7;

/// Severity level rendered on a toast banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToastSeverity {
    /// Informational notification.
    Info,
    /// Soft warning or UX hint.
    Warning,
    /// Authoritative or client-side MTG rules rejection.
    RulesViolation,
}

/// Expiring notification banner stored in the toast queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorToast {
    /// Monotonic toast ID.
    pub id: u64,
    /// Short machine-readable reason code (e.g. `"NON_HOST_START"`).
    pub code: String,
    /// Human-readable message rendered in the Arena error toast.
    pub message: String,
    /// Visual severity tier.
    pub severity: ToastSeverity,
    /// Tick when the toast was pushed.
    pub created_tick: u64,
    /// Tick at or after which the toast expires and is pruned.
    pub expires_at_tick: u64,
}

/// Controlled form fields on the Main Menu join/host panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinFormState {
    /// Target TCP server address (`host:port`).
    pub server_address: String,
    /// Local player display name.
    pub player_name: String,
    /// Selected deck ID from [`default_decks`].
    pub selected_deck_id: String,
}

impl Default for JoinFormState {
    fn default() -> Self {
        Self {
            server_address: "127.0.0.1:47700".to_string(),
            player_name: "Trailblazer".to_string(),
            selected_deck_id: "astral-express".to_string(),
        }
    }
}

/// Hover and pin selection state for the floating Card Inspector panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct InspectorState {
    /// Card currently under the pointer.
    pub hovered_card_id: Option<u64>,
    /// Card locked open by clicking inspect / middle-click.
    pub pinned_card_id: Option<u64>,
}

impl InspectorState {
    /// Returns the object ID that the inspector should display (pinned overrides hovered).
    #[must_use]
    pub const fn active_card_id(&self) -> Option<u64> {
        if self.pinned_card_id.is_some() {
            self.pinned_card_id
        } else {
            self.hovered_card_id
        }
    }
}

/// Context for interactive spell/ability target selection mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSelectionContext {
    /// Source card/permanent object ID.
    pub source_object_id: u64,
    /// Source card name for the targeting banner.
    pub source_name: String,
    /// User-facing prompt string.
    pub prompt: String,
    /// Legal target object IDs highlighted on the tabletop.
    pub valid_target_ids: Vec<u64>,
    /// Required number of distinct targets before emitting the intent.
    pub required_targets: u8,
    /// Targets chosen so far.
    pub selected_target_ids: Vec<u64>,
    /// Origin kind of the targeted action.
    pub origin: TargetOrigin,
}

/// Distinguishes what intent fires once target selection completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetOrigin {
    /// Non-commander spell cast from hand.
    HandSpell,
    /// Commander cast from the Command Zone.
    CommanderCast,
    /// Activated ability on a permanent.
    ActivatedAbility,
}

/// Current target-selection mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TargetMode {
    /// No active targeting prompt.
    #[default]
    Inactive,
    /// Actively collecting targets; cancelled cleanly by `Esc` or right-click.
    Selecting(TargetSelectionContext),
}

/// Semantic kind of the contextual bottom-right Arena primary button (`Space`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PrimaryActionKind {
    /// Button disabled (e.g. opponent holds priority or targeting active).
    #[default]
    Disabled,
    /// Pass priority to the next seat in APNAP order.
    PassPriority,
    /// Resolve the top spell/ability on the LIFO stack.
    ResolveStack,
    /// Confirm staged attacker-to-opponent assignments.
    ConfirmAttackers,
    /// Confirm staged blocker-to-attacker assignments.
    ConfirmBlockers,
    /// Confirm keeping the current mulligan hand.
    ConfirmKeepHand,
    /// Host starts the match from the lobby.
    StartMatch,
}

/// Ready-to-render state for the Arena primary action button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrimaryActionView {
    /// Semantic action kind.
    pub kind: PrimaryActionKind,
    /// Display label on the button.
    pub label: String,
    /// Whether pressing the button or `Space` currently triggers an action.
    pub enabled: bool,
    /// Keyboard shortcut hint (`"Space"`).
    pub hotkey_hint: String,
}

/// Every UI input event accepted by [`ArenaGuiState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArenaUiInput {
    // --- Main Menu ---
    /// Update the server address field on the Main Menu join form.
    SetJoinAddress(String),
    /// Update the player name field on the Main Menu join form.
    SetPlayerName(String),
    /// Select a deck on the Main Menu or Multiplayer Lobby.
    SelectDeck(String),
    /// Click "Play Solo vs 3 Bots".
    ClickPlaySoloVsBots,
    /// Click "Host Multiplayer Pod".
    ClickHostMultiplayerPod,
    /// Click "Join Pod".
    ClickJoinPod,

    // --- Multiplayer Lobby ---
    /// Apply an authoritative lobby snapshot from the server.
    SyncLobby(LobbyView),
    /// Toggle local ready status in the lobby.
    ToggleLobbyReady,
    /// Host clicks "Add Bot".
    AddBotSeat,
    /// Host removes a bot at the specified seat.
    RemoveBotSeat { seat: u8 },
    /// Host clicks "Start Match".
    ClickStartMatch,

    // --- Mulligan Modal ---
    /// Apply an authoritative mulligan hand snapshot.
    SyncMulligan(MulliganView),
    /// Toggle a card ID in the London Mulligan bottom-N selection.
    ToggleMulliganBottomCard { card_id: u64 },
    /// Click "Keep Hand" (validates bottom-N count strictly).
    ClickKeepHand,
    /// Click "Mulligan" (applies free first Commander mulligan when available).
    ClickMulligan,

    // --- Live Tabletop ---
    /// Apply an authoritative per-seat redacted tabletop snapshot.
    ApplyTableSnapshot(Box<GuiTableView>),
    /// Hover a card to preview it in the Card Inspector.
    HoverCard(Option<u64>),
    /// Toggle pinning a card in the Card Inspector.
    TogglePinCard(u64),
    /// Clear pinned card in the Card Inspector.
    ClearPinnedCard,
    /// Click a phase stop pill to toggle pausing on that step.
    TogglePhaseStop(PhaseStop),
    /// Toggle the auto-tapper preview flag.
    ToggleAutoTapper,
    /// Play a land directly from hand.
    PlayLandFromHand { card_id: u64 },
    /// Click a hand spell (immediately casts if no targets required, else enters target mode).
    PlayHandSpell {
        card_id: u64,
        required_targets: u8,
        valid_target_ids: Vec<u64>,
    },
    /// Click the Command Zone cast badge (respects target mode and tax badge).
    CastCommander {
        card_id: u64,
        required_targets: u8,
        valid_target_ids: Vec<u64>,
    },
    /// Start targeting mode explicitly for a spell or ability.
    BeginTargetMode {
        source_object_id: u64,
        source_name: String,
        prompt: String,
        valid_target_ids: Vec<u64>,
        required_targets: u8,
        origin: TargetOrigin,
    },
    /// Pick a candidate target while in target selection mode.
    SelectTarget { target_id: u64 },
    /// Cancel target selection mode.
    CancelTargetMode,
    /// Press `Esc` key (cancels target mode, clears pinned inspector, etc.).
    PressEscape,
    /// Secondary mouse click (cancels target mode cleanly).
    RightClick,
    /// Assign or update an attacking creature to a defending opponent seat.
    AssignAttacker { attacker_id: u64, defender_seat: u8 },
    /// Remove a creature from the staged attacker map.
    UnassignAttacker { attacker_id: u64 },
    /// Assign or update a blocking creature to an attacking creature.
    AssignBlocker { blocker_id: u64, attacker_id: u64 },
    /// Remove a creature from the staged blocker map.
    UnassignBlocker { blocker_id: u64 },
    /// Click the primary contextual action button (`Pass Priority` / `Confirm Attackers` / `Confirm Blockers`).
    ClickPrimaryAction,
    /// Press the `Space` hotkey (maps to the contextual primary action).
    PressSpace,
    /// Click `Pass Priority` explicitly.
    ClickPassPriority,
    /// Click `Confirm Attackers` explicitly.
    ClickConfirmAttackers,
    /// Click `Confirm Blockers` explicitly.
    ClickConfirmBlockers,
    /// Toggle expansion of a grouped token stack badge (supports 1,024+ tokens).
    ToggleTokenCluster { cluster_id: String },
    /// Explicitly set expanded/collapsed state of a token cluster.
    SetTokenClusterExpanded { cluster_id: String, expanded: bool },
    /// Push a rules-violation or info toast into the queue.
    PushToast {
        code: String,
        message: String,
        severity: ToastSeverity,
        ttl_ticks: Option<u64>,
    },
    /// Dismiss a specific toast by ID.
    DismissToast { toast_id: u64 },
    /// Append a line to the scrolling action log (enforces cap).
    AppendActionLog(String),
    /// Scroll the action log view (`positive` scrolls toward older history).
    ScrollActionLog { delta: i32 },
    /// Click `Concede`.
    ClickConcede,
    /// Advance deterministic UI clock ticks (prunes expired toasts).
    AdvanceTicks { delta: u64 },

    // --- Match Summary ---
    /// Transition to the post-match summary screen.
    ShowMatchSummary(MatchSummaryView),
    /// Click "Rematch".
    ClickRematch,
    /// Click "Return to Menu".
    ClickReturnToMenu,

    // --- Deckbuilder & Lobby Admin Rule-0 ---
    /// Open the MTG Arena Deckbuilder screen from Main Menu or Multiplayer Lobby.
    OpenDeckbuilder,
    /// Close the Deckbuilder and return to the screen that opened it.
    CloseDeckbuilder,
    /// Select a custom deck built in the Deckbuilder for use in the lobby/solo game.
    UseDeckInLobby {
        deck_id: String,
        deck_name: String,
        mtga_text: String,
    },
    /// Toggle visibility of the Lobby Admin Rule-0 Editor panel.
    ToggleRule0Panel,
    /// Sync active lobby format and Rule-0 diff badges received from the server.
    SyncLobbyRuleset {
        format_id: String,
        label: String,
        diff_badges: Vec<String>,
        ruleset_hash: u64,
    },
    /// Request applying a Rule-0 ruleset JSON payload (host/admin only).
    ApplyLobbyRulesetRequested { ruleset_json: String },
}

/// Output actions emitted by [`ArenaGuiState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArenaUiAction {
    /// Outbound command intent for networking or local session execution.
    EmitIntent(GuiActionIntent),
    /// Screen transition notification for the Bevy shell.
    FocusScreen(ArenaScreen),
    /// Audio cue identifier to trigger via the sound director.
    PlaySfxCue(String),
    /// Toast notification added to the queue.
    ShowToast(ErrorToast),
    /// Local diagnostic/log entry appended.
    LogLocal(String),
}

/// Pure-Rust headless MTG Arena GUI ViewModel and interaction reducer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaGuiState {
    /// Active top-level screen.
    pub screen: ArenaScreen,
    /// Available built-in Commander decks (4 canonical decks).
    pub deck_catalog: Vec<DeckChoice>,
    /// Main menu host/join form fields.
    pub join_form: JoinFormState,
    /// Multiplayer lobby snapshot (`0..=3` seats).
    pub lobby: LobbyView,
    /// London Mulligan modal state.
    pub mulligan: MulliganView,
    /// Latest redacted tabletop projection.
    pub table: Option<GuiTableView>,
    /// Post-match summary snapshot.
    pub summary: Option<MatchSummaryView>,
    /// Hover/pinned Card Inspector state.
    pub inspector: InspectorState,
    /// Enabled phase stops along the Arena stop bar.
    pub phase_stops: BTreeSet<PhaseStop>,
    /// Active target selection mode (cancelled by `Esc` / right-click).
    pub target_mode: TargetMode,
    /// Staged attacker assignments (`attacker_object_id -> defending_opponent_seat`).
    pub attacker_assignments: BTreeMap<u64, u8>,
    /// Staged blocker assignments (`blocker_object_id -> attacker_object_id`).
    pub blocker_assignments: BTreeMap<u64, u64>,
    /// Auto-tapper land preview toggle.
    pub auto_tapper_enabled: bool,
    /// Token cluster IDs currently expanded into individual stack badges.
    pub expanded_token_clusters: BTreeSet<String>,
    /// Active expiring toast banners.
    pub toasts: Vec<ErrorToast>,
    /// Scrolling action log capped at [`MAX_ACTION_LOG_ENTRIES`].
    pub action_log: Vec<String>,
    /// Current scroll offset into `action_log` (`0` = pinned to newest entry).
    pub action_log_scroll_offset: usize,
    /// Monotonic deterministic UI tick counter used for toast expiry.
    pub current_tick: u64,
    /// Next monotonic toast ID.
    next_toast_id: u64,
}

impl Default for ArenaGuiState {
    fn default() -> Self {
        Self::new()
    }
}

fn sanitize_form_text(raw: &str) -> String {
    raw.chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
        .collect::<String>()
        .trim()
        .to_string()
}

impl ArenaGuiState {
    /// Creates a fresh [`ArenaGuiState`] positioned on [`ArenaScreen::MainMenu`].
    #[must_use]
    pub fn new() -> Self {
        let mut phase_stops = BTreeSet::new();
        // Default Arena-style stops: Main 1, Attackers, Blockers, Main 2, End Step.
        for stop in [
            PhaseStop::Main1,
            PhaseStop::Attackers,
            PhaseStop::Blockers,
            PhaseStop::Main2,
            PhaseStop::End,
        ] {
            phase_stops.insert(stop);
        }

        Self {
            screen: ArenaScreen::MainMenu,
            deck_catalog: default_decks(),
            join_form: JoinFormState::default(),
            lobby: LobbyView::default(),
            mulligan: MulliganView::default(),
            table: None,
            summary: None,
            inspector: InspectorState::default(),
            phase_stops,
            target_mode: TargetMode::Inactive,
            attacker_assignments: BTreeMap::new(),
            blocker_assignments: BTreeMap::new(),
            auto_tapper_enabled: true,
            expanded_token_clusters: BTreeSet::new(),
            toasts: Vec::new(),
            action_log: Vec::new(),
            action_log_scroll_offset: 0,
            current_tick: 0,
            next_toast_id: 1,
        }
    }

    /// Processes a single [`ArenaUiInput`] deterministically and returns emitted [`ArenaUiAction`]s.
    pub fn apply(&mut self, input: ArenaUiInput) -> Vec<ArenaUiAction> {
        let mut actions = Vec::new();
        match input {
            // --- Main Menu ---
            ArenaUiInput::SetJoinAddress(addr) => {
                self.join_form.server_address = sanitize_form_text(&addr);
            }
            ArenaUiInput::SetPlayerName(name) => {
                let sanitized = sanitize_form_text(&name);
                if sanitized.is_empty() {
                    self.push_toast_internal(
                        "EMPTY_NAME",
                        "Player name cannot be empty.",
                        ToastSeverity::RulesViolation,
                        None,
                        &mut actions,
                    );
                } else {
                    self.join_form.player_name = sanitized;
                }
            }
            ArenaUiInput::SelectDeck(deck_id) => {
                self.handle_select_deck(deck_id, &mut actions);
            }
            ArenaUiInput::ClickPlaySoloVsBots => {
                self.handle_play_solo(&mut actions);
            }
            ArenaUiInput::ClickHostMultiplayerPod => {
                self.handle_host_pod(&mut actions);
            }
            ArenaUiInput::ClickJoinPod => {
                self.handle_join_pod(&mut actions);
            }

            // --- Lobby ---
            ArenaUiInput::SyncLobby(lobby) => {
                self.lobby = lobby;
                if matches!(self.screen, ArenaScreen::MainMenu) {
                    self.screen = ArenaScreen::MultiplayerLobby;
                    actions.push(ArenaUiAction::FocusScreen(ArenaScreen::MultiplayerLobby));
                }
            }
            ArenaUiInput::ToggleLobbyReady => {
                self.handle_toggle_ready(&mut actions);
            }
            ArenaUiInput::AddBotSeat => {
                self.handle_add_bot(&mut actions);
            }
            ArenaUiInput::RemoveBotSeat { seat } => {
                self.handle_remove_bot(seat, &mut actions);
            }
            ArenaUiInput::ClickStartMatch => {
                self.handle_start_match(&mut actions);
            }

            // --- Mulligan ---
            ArenaUiInput::SyncMulligan(mulligan) => {
                self.target_mode = TargetMode::Inactive;
                self.mulligan = mulligan;
                self.screen = ArenaScreen::MulliganModal;
                actions.push(ArenaUiAction::FocusScreen(ArenaScreen::MulliganModal));
            }
            ArenaUiInput::ToggleMulliganBottomCard { card_id } => {
                self.handle_toggle_mulligan_bottom(card_id, &mut actions);
            }
            ArenaUiInput::ClickKeepHand => {
                self.handle_keep_hand(&mut actions);
            }
            ArenaUiInput::ClickMulligan => {
                self.handle_request_mulligan(&mut actions);
            }

            // --- Live Tabletop ---
            ArenaUiInput::ApplyTableSnapshot(snapshot) => {
                self.apply_table_snapshot(*snapshot, &mut actions);
            }
            ArenaUiInput::HoverCard(card_id) => {
                self.inspector.hovered_card_id = card_id;
            }
            ArenaUiInput::TogglePinCard(card_id) => {
                if self.inspector.pinned_card_id == Some(card_id) {
                    self.inspector.pinned_card_id = None;
                } else {
                    self.inspector.pinned_card_id = Some(card_id);
                }
                actions.push(ArenaUiAction::PlaySfxCue("ui_card_pin".to_string()));
            }
            ArenaUiInput::ClearPinnedCard => {
                self.inspector.pinned_card_id = None;
            }
            ArenaUiInput::TogglePhaseStop(stop) => {
                if !self.phase_stops.remove(&stop) {
                    self.phase_stops.insert(stop);
                }
                actions.push(ArenaUiAction::PlaySfxCue("ui_stop_toggle".to_string()));
            }
            ArenaUiInput::ToggleAutoTapper => {
                self.auto_tapper_enabled = !self.auto_tapper_enabled;
                self.push_log(format!(
                    "Auto-tapper preview {}",
                    if self.auto_tapper_enabled {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ));
                actions.push(ArenaUiAction::PlaySfxCue("ui_toggle".to_string()));
            }
            ArenaUiInput::PlayLandFromHand { card_id } => {
                self.handle_play_land(card_id, &mut actions);
            }
            ArenaUiInput::PlayHandSpell {
                card_id,
                required_targets,
                valid_target_ids,
            } => {
                self.handle_play_spell(
                    card_id,
                    required_targets,
                    valid_target_ids,
                    TargetOrigin::HandSpell,
                    &mut actions,
                );
            }
            ArenaUiInput::CastCommander {
                card_id,
                required_targets,
                valid_target_ids,
            } => {
                self.handle_play_spell(
                    card_id,
                    required_targets,
                    valid_target_ids,
                    TargetOrigin::CommanderCast,
                    &mut actions,
                );
            }
            ArenaUiInput::BeginTargetMode {
                source_object_id,
                source_name,
                prompt,
                valid_target_ids,
                required_targets,
                origin,
            } => {
                let mut seen = BTreeSet::new();
                let unique_targets: Vec<u64> = valid_target_ids
                    .into_iter()
                    .filter(|id| seen.insert(*id))
                    .collect();
                if unique_targets.len() < required_targets as usize {
                    self.push_toast_internal(
                        "NO_LEGAL_TARGETS",
                        "Not enough legal targets available.",
                        ToastSeverity::RulesViolation,
                        None,
                        &mut actions,
                    );
                } else {
                    self.target_mode = TargetMode::Selecting(TargetSelectionContext {
                        source_object_id,
                        source_name,
                        prompt,
                        valid_target_ids: unique_targets,
                        required_targets,
                        selected_target_ids: Vec::new(),
                        origin,
                    });
                    actions.push(ArenaUiAction::PlaySfxCue("ui_target_open".to_string()));
                }
            }
            ArenaUiInput::SelectTarget { target_id } => {
                self.handle_select_target(target_id, &mut actions);
            }
            ArenaUiInput::CancelTargetMode => {
                self.cancel_target_mode(&mut actions);
            }
            ArenaUiInput::PressEscape | ArenaUiInput::RightClick => {
                if matches!(self.target_mode, TargetMode::Selecting(_)) {
                    self.cancel_target_mode(&mut actions);
                } else if self.inspector.pinned_card_id.is_some() {
                    self.inspector.pinned_card_id = None;
                }
            }
            ArenaUiInput::AssignAttacker {
                attacker_id,
                defender_seat,
            } => {
                self.handle_assign_attacker(attacker_id, defender_seat, &mut actions);
            }
            ArenaUiInput::UnassignAttacker { attacker_id } => {
                self.attacker_assignments.remove(&attacker_id);
            }
            ArenaUiInput::AssignBlocker {
                blocker_id,
                attacker_id,
            } => {
                self.handle_assign_blocker(blocker_id, attacker_id, &mut actions);
            }
            ArenaUiInput::UnassignBlocker { blocker_id } => {
                self.blocker_assignments.remove(&blocker_id);
            }
            ArenaUiInput::ClickPrimaryAction | ArenaUiInput::PressSpace => {
                self.handle_primary_action(&mut actions);
            }
            ArenaUiInput::ClickPassPriority => {
                self.emit_pass_priority(&mut actions);
            }
            ArenaUiInput::ClickConfirmAttackers => {
                self.handle_confirm_attackers(&mut actions);
            }
            ArenaUiInput::ClickConfirmBlockers => {
                self.handle_confirm_blockers(&mut actions);
            }
            ArenaUiInput::ToggleTokenCluster { cluster_id } => {
                if !self.expanded_token_clusters.remove(&cluster_id) {
                    self.expanded_token_clusters.insert(cluster_id.clone());
                }
                actions.push(ArenaUiAction::PlaySfxCue("ui_token_expand".to_string()));
            }
            ArenaUiInput::SetTokenClusterExpanded {
                cluster_id,
                expanded,
            } => {
                if expanded {
                    self.expanded_token_clusters.insert(cluster_id);
                } else {
                    self.expanded_token_clusters.remove(&cluster_id);
                }
            }
            ArenaUiInput::PushToast {
                code,
                message,
                severity,
                ttl_ticks,
            } => {
                self.push_toast_internal(&code, &message, severity, ttl_ticks, &mut actions);
            }
            ArenaUiInput::DismissToast { toast_id } => {
                self.toasts.retain(|t| t.id != toast_id);
            }
            ArenaUiInput::AppendActionLog(line) => {
                self.push_log(line.clone());
                actions.push(ArenaUiAction::LogLocal(line));
            }
            ArenaUiInput::ScrollActionLog { delta } => {
                let max_offset = self.action_log.len().saturating_sub(1);
                let next = if delta >= 0 {
                    self.action_log_scroll_offset
                        .saturating_add(delta as usize)
                        .min(max_offset)
                } else {
                    self.action_log_scroll_offset
                        .saturating_sub(delta.unsigned_abs() as usize)
                };
                self.action_log_scroll_offset = next;
            }
            ArenaUiInput::ClickConcede => {
                if matches!(
                    self.screen,
                    ArenaScreen::LiveTabletop | ArenaScreen::MulliganModal
                ) {
                    actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::Concede));
                    actions.push(ArenaUiAction::PlaySfxCue("ui_concede".to_string()));
                    self.push_log("You conceded the match.".to_string());
                } else {
                    self.push_toast_internal(
                        "NOT_IN_MATCH",
                        "Concede is only available during a live match.",
                        ToastSeverity::Warning,
                        None,
                        &mut actions,
                    );
                }
            }
            ArenaUiInput::AdvanceTicks { delta } => {
                self.current_tick = self.current_tick.saturating_add(delta);
                let now = self.current_tick;
                self.toasts.retain(|toast| toast.expires_at_tick > now);
            }

            // --- Match Summary ---
            ArenaUiInput::ShowMatchSummary(summary) => {
                self.target_mode = TargetMode::Inactive;
                self.attacker_assignments.clear();
                self.blocker_assignments.clear();
                self.summary = Some(summary);
                self.screen = ArenaScreen::MatchSummary;
                actions.push(ArenaUiAction::FocusScreen(ArenaScreen::MatchSummary));
                actions.push(ArenaUiAction::PlaySfxCue("ui_match_summary".to_string()));
            }
            ArenaUiInput::ClickRematch => {
                self.table = None;
                self.mulligan = MulliganView::default();
                self.inspector = InspectorState::default();
                self.attacker_assignments.clear();
                self.blocker_assignments.clear();
                self.expanded_token_clusters.clear();
                self.target_mode = TargetMode::Inactive;
                self.summary = None;
                self.screen = ArenaScreen::MultiplayerLobby;
                actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::RequestRematch));
                actions.push(ArenaUiAction::FocusScreen(ArenaScreen::MultiplayerLobby));
            }
            ArenaUiInput::ClickReturnToMenu => {
                self.reset_to_menu(&mut actions);
            }

            // --- Deckbuilder & Lobby Admin Rule-0 ---
            ArenaUiInput::OpenDeckbuilder => {
                if matches!(
                    self.screen,
                    ArenaScreen::MainMenu | ArenaScreen::MultiplayerLobby
                ) {
                    self.screen = ArenaScreen::Deckbuilder;
                    actions.push(ArenaUiAction::FocusScreen(ArenaScreen::Deckbuilder));
                }
            }
            ArenaUiInput::CloseDeckbuilder => {
                let target = if self.lobby.seats.iter().any(LobbySeatView::is_occupied) {
                    ArenaScreen::MultiplayerLobby
                } else {
                    ArenaScreen::MainMenu
                };
                self.screen = target;
                actions.push(ArenaUiAction::FocusScreen(target));
            }
            ArenaUiInput::UseDeckInLobby {
                deck_id,
                deck_name,
                mtga_text,
            } => {
                self.join_form.selected_deck_id = deck_id;
                actions.push(ArenaUiAction::EmitIntent(
                    GuiActionIntent::SubmitCustomDeck {
                        deck_name: deck_name.clone(),
                        mtga_text,
                    },
                ));
                self.push_toast_internal(
                    "DECK_SELECTED",
                    &format!("Selected custom deck: {deck_name}"),
                    ToastSeverity::Info,
                    None,
                    &mut actions,
                );
                let target = if self.lobby.seats.iter().any(LobbySeatView::is_occupied) {
                    ArenaScreen::MultiplayerLobby
                } else {
                    ArenaScreen::MainMenu
                };
                self.screen = target;
                actions.push(ArenaUiAction::FocusScreen(target));
            }
            ArenaUiInput::ToggleRule0Panel => {
                actions.push(ArenaUiAction::PlaySfxCue("ui_rule0_toggle".to_string()));
            }
            ArenaUiInput::SyncLobbyRuleset {
                format_id,
                label,
                diff_badges,
                ruleset_hash: _,
            } => {
                self.lobby.rule_zero_bracket = if diff_badges.is_empty() {
                    if label.is_empty() { format_id } else { label }
                } else {
                    format!(
                        "{} (Rule-0: {} changes)",
                        if label.is_empty() { &format_id } else { &label },
                        diff_badges.len()
                    )
                };
            }
            ArenaUiInput::ApplyLobbyRulesetRequested { ruleset_json } => {
                if !self.lobby.local_is_host() && self.lobby.occupied_count() > 0 {
                    self.push_toast_internal(
                        "RULE0_NOT_ADMIN",
                        &format!(
                            "Only host seat {} may update Lobby Rule-0 rules.",
                            self.lobby.host_seat
                        ),
                        ToastSeverity::RulesViolation,
                        None,
                        &mut actions,
                    );
                } else {
                    actions.push(ArenaUiAction::EmitIntent(
                        GuiActionIntent::ApplyLobbyRuleset { ruleset_json },
                    ));
                }
            }
        }
        actions
    }

    /// Returns the active contextual bottom-right primary button label and enablement state.
    #[must_use]
    pub fn active_primary_action(&self) -> PrimaryActionView {
        let disabled = |label: &str| PrimaryActionView {
            kind: PrimaryActionKind::Disabled,
            label: label.to_string(),
            enabled: false,
            hotkey_hint: "Space".to_string(),
        };

        match self.screen {
            ArenaScreen::MainMenu | ArenaScreen::Deckbuilder => disabled("Ready"),
            ArenaScreen::MultiplayerLobby => {
                if self.lobby.can_start_match() {
                    PrimaryActionView {
                        kind: PrimaryActionKind::StartMatch,
                        label: "Start Match".to_string(),
                        enabled: true,
                        hotkey_hint: "Space".to_string(),
                    }
                } else {
                    disabled("Waiting for Players")
                }
            }
            ArenaScreen::MulliganModal => {
                if self.mulligan.can_confirm_keep() {
                    PrimaryActionView {
                        kind: PrimaryActionKind::ConfirmKeepHand,
                        label: "Keep Hand".to_string(),
                        enabled: true,
                        hotkey_hint: "Space".to_string(),
                    }
                } else {
                    disabled("Select Bottom Cards")
                }
            }
            ArenaScreen::LiveTabletop => {
                if matches!(self.target_mode, TargetMode::Selecting(_)) {
                    return disabled("Choose Target");
                }
                let Some(table) = &self.table else {
                    return disabled("Loading Table");
                };
                // Allow a human defender to declare blockers even while the attacking bot holds priority.
                if matches!(table.combat_mode, CombatStepMode::DeclareBlockers) {
                    return PrimaryActionView {
                        kind: PrimaryActionKind::ConfirmBlockers,
                        label: if self.blocker_assignments.is_empty() {
                            "No Blocks".to_string()
                        } else {
                            format!("Confirm Blockers ({})", self.blocker_assignments.len())
                        },
                        enabled: true,
                        hotkey_hint: "Space".to_string(),
                    };
                }
                if !table.local_player.turn_state.has_priority() {
                    return disabled("Opponent's Priority");
                }
                match table.combat_mode {
                    CombatStepMode::DeclareAttackers => PrimaryActionView {
                        kind: PrimaryActionKind::ConfirmAttackers,
                        label: if self.attacker_assignments.is_empty() {
                            "Skip Attackers".to_string()
                        } else {
                            format!("Confirm Attackers ({})", self.attacker_assignments.len())
                        },
                        enabled: true,
                        hotkey_hint: "Space".to_string(),
                    },
                    CombatStepMode::DeclareBlockers
                    | CombatStepMode::None
                    | CombatStepMode::CombatDamage => {
                        if table.stack.is_empty() {
                            PrimaryActionView {
                                kind: PrimaryActionKind::PassPriority,
                                label: "Pass Priority".to_string(),
                                enabled: true,
                                hotkey_hint: "Space".to_string(),
                            }
                        } else {
                            PrimaryActionView {
                                kind: PrimaryActionKind::ResolveStack,
                                label: "Resolve".to_string(),
                                enabled: true,
                                hotkey_hint: "Space".to_string(),
                            }
                        }
                    }
                }
            }
            ArenaScreen::MatchSummary => disabled("Match Complete"),
        }
    }

    /// Resolves the currently hovered or pinned card from either the mulligan modal or live table.
    #[must_use]
    pub fn inspected_card(&self) -> Option<&GuiCardView> {
        let id = self.inspector.active_card_id()?;
        if matches!(self.screen, ArenaScreen::MulliganModal) {
            return self.mulligan.hand.iter().find(|c| c.object_id == id);
        }
        self.table.as_ref()?.find_card(id)
    }

    /// Returns true if the specified phase stop is enabled.
    #[must_use]
    pub fn is_stop_enabled(&self, stop: PhaseStop) -> bool {
        self.phase_stops.contains(&stop)
    }

    /// Returns true if the given token cluster is currently expanded.
    #[must_use]
    pub fn is_token_cluster_expanded(&self, cluster_id: &str) -> bool {
        self.expanded_token_clusters.contains(cluster_id)
    }

    /// Returns the expanded individual card badges for a token cluster (supports `1_024+` tokens),
    /// or a single summary badge when collapsed.
    #[must_use]
    pub fn token_cluster_badges(&self, cluster_id: &str) -> Vec<GuiCardView> {
        let Some(cluster) = self
            .table
            .as_ref()
            .and_then(|t| t.token_clusters.iter().find(|c| c.cluster_id == cluster_id))
        else {
            return Vec::new();
        };

        let make_badge = |count: u32, tapped: bool, obj_id: u64| GuiCardView {
            object_id: obj_id,
            name: cluster.name.clone(),
            mana_cost: String::new(),
            mana_value: 0,
            type_line: "Token Creature".to_string(),
            oracle_text: format!("Grouped token badge ({count} represented)."),
            power: Some(cluster.power),
            toughness: Some(cluster.toughness),
            controller_seat: cluster.controller_seat,
            owner_seat: cluster.controller_seat,
            zone: CardZone::Battlefield,
            legality: LegalityStatus::NotPlayable,
            tapped,
            kind_flag: CardKindFlag::Token,
            token_count: count,
            commander_tax: 0,
            counters: BTreeMap::new(),
            badges: if count > 1 {
                vec![CardBadgeKind::TokenCluster]
            } else if tapped {
                vec![CardBadgeKind::Tapped]
            } else {
                Vec::new()
            },
            art_key: format!("token:{}", cluster.cluster_id),
            color_identity: cluster.color_identity.clone(),
        };

        if !self.is_token_cluster_expanded(cluster_id) {
            let root_id = cluster.sample_object_ids.first().copied().unwrap_or(0);
            return vec![make_badge(cluster.count, cluster.tapped_count > 0, root_id)];
        }

        let base_id = cluster
            .sample_object_ids
            .first()
            .copied()
            .unwrap_or(1_000_000)
            .saturating_mul(1_000);
        let badge_count = cluster.count.min(MAX_EXPANDED_TOKEN_BADGES);
        (0..badge_count)
            .map(|idx| {
                let obj_id = cluster
                    .sample_object_ids
                    .get(idx as usize)
                    .copied()
                    .unwrap_or_else(|| base_id.saturating_add(u64::from(idx)));
                let tapped = idx < cluster.tapped_count;
                make_badge(1, tapped, obj_id)
            })
            .collect()
    }

    /// Computes a deterministic preview list of untapped local land IDs for a given generic mana requirement.
    #[must_use]
    pub fn preview_auto_tap_lands(&self, required_mana: usize) -> Vec<u64> {
        if !self.auto_tapper_enabled || required_mana == 0 {
            return Vec::new();
        }
        let Some(table) = &self.table else {
            return Vec::new();
        };
        let mut ids: Vec<u64> = table
            .local_player
            .battlefield
            .iter()
            .filter(|c| c.is_untapped_land())
            .map(|c| c.object_id)
            .collect();
        ids.sort_unstable();
        ids.truncate(required_mana);
        ids
    }

    /// Returns the local player's fanned playable hand IDs (glow-highlighted cards).
    #[must_use]
    pub fn playable_hand_card_ids(&self) -> Vec<u64> {
        let Some(table) = &self.table else {
            return Vec::new();
        };
        table
            .local_player
            .hand
            .iter()
            .filter(|card| card.is_glow_playable())
            .map(|card| card.object_id)
            .collect()
    }

    /// Computes a deterministic FNV-1a 64-bit digest over the GUI ViewModel state.
    #[must_use]
    pub fn deterministic_digest(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let feed_bytes = |h: &mut u64, bytes: &[u8]| {
            for b in bytes {
                *h ^= u64::from(*b);
                *h = h.wrapping_mul(0x0100_0000_01b3);
            }
            *h ^= 0xff;
            *h = h.wrapping_mul(0x0100_0000_01b3);
        };

        let serialized = serde_json::to_string(self).unwrap_or_default();
        feed_bytes(&mut hash, serialized.as_bytes());
        hash
    }

    fn is_valid_deck(&self, deck_id: &str) -> bool {
        self.deck_catalog.iter().any(|d| d.id == deck_id)
    }

    fn handle_select_deck(&mut self, deck_id: String, actions: &mut Vec<ArenaUiAction>) {
        if !self.is_valid_deck(&deck_id) {
            self.push_toast_internal(
                "UNKNOWN_DECK",
                "Selected deck is not in the 4-deck Commander catalog.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        self.join_form.selected_deck_id = deck_id.clone();
        let local_seat = self.lobby.local_seat;
        if let Some(seat) = self.lobby.seats.iter_mut().find(|s| s.seat == local_seat) {
            seat.deck_id = deck_id.clone();
        }
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::SelectDeck {
            deck_id,
        }));
    }

    fn handle_play_solo(&mut self, actions: &mut Vec<ArenaUiAction>) {
        let deck_id = self.join_form.selected_deck_id.clone();
        let player_name = self.join_form.player_name.clone();
        let mut seats = Vec::with_capacity(4);
        seats.push(LobbySeatView {
            seat: 0,
            kind: SeatKind::Human,
            player_name,
            deck_id: deck_id.clone(),
            status: LobbySeatStatus::Ready,
            is_host: true,
        });
        for seat_idx in 1_u8..4 {
            let bot_deck_id = if self.deck_catalog.is_empty() {
                deck_id.clone()
            } else {
                self.deck_catalog[seat_idx as usize % self.deck_catalog.len()]
                    .id
                    .clone()
            };
            seats.push(LobbySeatView {
                seat: seat_idx,
                kind: SeatKind::Bot,
                player_name: format!("Bot {}", seat_idx),
                deck_id: bot_deck_id,
                status: LobbySeatStatus::Ready,
                is_host: false,
            });
        }
        self.lobby = LobbyView {
            room_address: "local://solo".to_string(),
            pod_code: "SOLO-BOT".to_string(),
            local_seat: 0,
            host_seat: 0,
            rule_zero_bracket: "Core".to_string(),
            seats,
        };
        self.screen = ArenaScreen::MultiplayerLobby;
        self.push_log("Started solo pod lobby vs 3 AI bots.".to_string());
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::StartSoloMatch {
            deck_id,
        }));
        actions.push(ArenaUiAction::FocusScreen(ArenaScreen::MultiplayerLobby));
    }

    fn handle_host_pod(&mut self, actions: &mut Vec<ArenaUiAction>) {
        if self.join_form.server_address.trim().is_empty() {
            self.push_toast_internal(
                "EMPTY_ADDRESS",
                "Host address cannot be empty.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        let deck_id = self.join_form.selected_deck_id.clone();
        let player_name = self.join_form.player_name.clone();
        let address = self.join_form.server_address.clone();
        let mut seats: Vec<LobbySeatView> = (0_u8..4).map(LobbySeatView::empty).collect();
        seats[0] = LobbySeatView {
            seat: 0,
            kind: SeatKind::Human,
            player_name: player_name.clone(),
            deck_id: deck_id.clone(),
            status: LobbySeatStatus::Ready,
            is_host: true,
        };
        self.lobby = LobbyView {
            room_address: address.clone(),
            pod_code: "HOST-POD".to_string(),
            local_seat: 0,
            host_seat: 0,
            rule_zero_bracket: "Core".to_string(),
            seats,
        };
        self.screen = ArenaScreen::MultiplayerLobby;
        self.push_log(format!("Hosting multiplayer pod at {address}."));
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::HostPod {
            player_name,
            deck_id,
            address,
        }));
        actions.push(ArenaUiAction::FocusScreen(ArenaScreen::MultiplayerLobby));
    }

    fn handle_join_pod(&mut self, actions: &mut Vec<ArenaUiAction>) {
        let address = self.join_form.server_address.trim().to_string();
        let player_name = self.join_form.player_name.trim().to_string();
        if address.is_empty() {
            self.push_toast_internal(
                "EMPTY_ADDRESS",
                "Enter a server host:port address before joining.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if player_name.is_empty() {
            self.push_toast_internal(
                "EMPTY_NAME",
                "Enter a player name before joining.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        let deck_id = self.join_form.selected_deck_id.clone();
        self.push_log(format!(
            "Joining multiplayer pod at {address} as {player_name}."
        ));
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::JoinPod {
            address,
            player_name,
            deck_id,
        }));
    }

    fn handle_toggle_ready(&mut self, actions: &mut Vec<ArenaUiAction>) {
        let local_seat = self.lobby.local_seat;
        let Some(seat) = self.lobby.seats.iter_mut().find(|s| s.seat == local_seat) else {
            return;
        };
        let next_ready = !seat.is_ready();
        seat.status = if next_ready {
            LobbySeatStatus::Ready
        } else {
            LobbySeatStatus::NotReady
        };
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::SetReady {
            ready: next_ready,
        }));
    }

    fn handle_add_bot(&mut self, actions: &mut Vec<ArenaUiAction>) {
        if !self.lobby.local_is_host() {
            self.push_toast_internal(
                "NON_HOST_BOT",
                "Only the pod host can add bot seats.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        let Some(empty_seat) = self.lobby.seats.iter_mut().find(|s| !s.is_occupied()) else {
            self.push_toast_internal(
                "POD_FULL",
                "All 4 pod seats are already occupied.",
                ToastSeverity::Warning,
                None,
                actions,
            );
            return;
        };
        let seat_idx = empty_seat.seat;
        let deck_id = if self.deck_catalog.is_empty() {
            self.join_form.selected_deck_id.clone()
        } else {
            let deck_idx = seat_idx as usize % self.deck_catalog.len();
            self.deck_catalog[deck_idx].id.clone()
        };
        empty_seat.kind = SeatKind::Bot;
        empty_seat.player_name = format!("Bot {seat_idx}");
        empty_seat.deck_id = deck_id;
        empty_seat.status = LobbySeatStatus::Ready;
        empty_seat.is_host = false;
        self.push_log(format!("Added AI bot to Seat {}.", seat_idx + 1));
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::AddBot));
    }

    fn handle_remove_bot(&mut self, seat: u8, actions: &mut Vec<ArenaUiAction>) {
        if !self.lobby.local_is_host() {
            self.push_toast_internal(
                "NON_HOST_BOT",
                "Only the pod host can remove bot seats.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        let Some(target) = self.lobby.seats.iter_mut().find(|s| s.seat == seat) else {
            self.push_toast_internal(
                "INVALID_SEAT",
                "Seat index is out of range.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        };
        if !matches!(target.kind, SeatKind::Bot) {
            self.push_toast_internal(
                "NOT_A_BOT",
                "Only AI bot seats can be removed with this control.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        *target = LobbySeatView::empty(seat);
        self.push_log(format!("Removed AI bot from Seat {}.", seat + 1));
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::RemoveBot {
            seat,
        }));
    }

    fn handle_start_match(&mut self, actions: &mut Vec<ArenaUiAction>) {
        if !self.lobby.local_is_host() {
            self.push_toast_internal(
                "NON_HOST_START",
                "Only the pod host can start the match.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if self.lobby.occupied_count() < 2 {
            self.push_toast_internal(
                "INSUFFICIENT_SEATS",
                "At least 2 players or bots are required to start a Commander match.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if !self.lobby.can_start_match() {
            self.push_toast_internal(
                "PLAYERS_NOT_READY",
                "All seated players must be ready before starting.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        self.push_log("Host started the Commander match.".to_string());
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::StartMatch));
        actions.push(ArenaUiAction::PlaySfxCue("ui_match_start".to_string()));
    }

    fn handle_toggle_mulligan_bottom(&mut self, card_id: u64, actions: &mut Vec<ArenaUiAction>) {
        if !self.mulligan.hand.iter().any(|c| c.object_id == card_id) {
            self.push_toast_internal(
                "INVALID_BOTTOM_CARD",
                "Selected card is not in the mulligan hand preview.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if let Some(pos) = self
            .mulligan
            .selected_bottom_ids
            .iter()
            .position(|id| *id == card_id)
        {
            self.mulligan.selected_bottom_ids.remove(pos);
            return;
        }
        if self.mulligan.selected_bottom_ids.len() >= self.mulligan.bottom_required as usize {
            self.push_toast_internal(
                "TOO_MANY_BOTTOM_CARDS",
                "You have already selected the required number of bottom cards.",
                ToastSeverity::Warning,
                None,
                actions,
            );
            return;
        }
        self.mulligan.selected_bottom_ids.push(card_id);
    }

    fn handle_keep_hand(&mut self, actions: &mut Vec<ArenaUiAction>) {
        if !self.mulligan.can_confirm_keep() {
            let msg = format!(
                "Select exactly {} card(s) to put on the bottom of your library before keeping.",
                self.mulligan.bottom_required
            );
            self.push_toast_internal(
                "MULLIGAN_BOTTOM_MISMATCH",
                &msg,
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        let bottom_ids = self.mulligan.selected_bottom_ids.clone();
        self.push_log(format!(
            "Kept hand (bottomed {} card(s)).",
            bottom_ids.len()
        ));
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::KeepHand {
            bottom_ids,
        }));
        actions.push(ArenaUiAction::PlaySfxCue("ui_mulligan_keep".to_string()));
    }

    fn handle_request_mulligan(&mut self, actions: &mut Vec<ArenaUiAction>) {
        if self.mulligan.free_first_mulligan_available {
            self.mulligan.free_first_mulligan_available = false;
            self.mulligan.mulligan_count = self.mulligan.mulligan_count.saturating_add(1);
            self.mulligan.bottom_required = 0;
            self.push_log("Used free first Commander mulligan (keep all 7).".to_string());
        } else {
            self.mulligan.mulligan_count = self.mulligan.mulligan_count.saturating_add(1);
            let max_bottom = self.mulligan.hand.len().min(DEFAULT_HAND_SIZE) as u32;
            self.mulligan.bottom_required = self
                .mulligan
                .bottom_required
                .saturating_add(1)
                .min(max_bottom);
            self.push_log(format!(
                "Took London Mulligan #{} (bottom {} card(s)).",
                self.mulligan.mulligan_count, self.mulligan.bottom_required
            ));
        }
        self.mulligan.selected_bottom_ids.clear();
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::RequestMulligan));
        actions.push(ArenaUiAction::PlaySfxCue("ui_mulligan_draw".to_string()));
    }

    fn apply_table_snapshot(&mut self, snapshot: GuiTableView, actions: &mut Vec<ArenaUiAction>) {
        for entry in &snapshot.action_log_entries {
            self.push_log(entry.clone());
        }
        if !matches!(snapshot.combat_mode, CombatStepMode::DeclareAttackers) {
            self.attacker_assignments.clear();
        }
        if !matches!(snapshot.combat_mode, CombatStepMode::DeclareBlockers) {
            self.blocker_assignments.clear();
        }
        let entered_table = !matches!(self.screen, ArenaScreen::LiveTabletop);
        self.table = Some(snapshot);
        if entered_table {
            self.screen = ArenaScreen::LiveTabletop;
            actions.push(ArenaUiAction::FocusScreen(ArenaScreen::LiveTabletop));
        }
    }

    fn handle_play_land(&mut self, card_id: u64, actions: &mut Vec<ArenaUiAction>) {
        let Some(table) = &self.table else {
            return;
        };
        if !table.local_player.turn_state.has_priority() {
            self.push_toast_internal(
                "NO_PRIORITY",
                "You do not have priority right now.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if table.local_player.land_drops_remaining == 0 {
            self.push_toast_internal(
                "NO_LAND_DROPS",
                "You have already played your land for this turn.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if !table
            .local_player
            .hand
            .iter()
            .any(|c| c.object_id == card_id && matches!(c.kind_flag, CardKindFlag::Land))
        {
            self.push_toast_internal(
                "NOT_A_LAND_IN_HAND",
                "Selected card is not a playable land in your hand.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::PlayLand {
            card_id,
        }));
        actions.push(ArenaUiAction::PlaySfxCue("ui_land_drop".to_string()));
    }

    fn handle_play_spell(
        &mut self,
        card_id: u64,
        required_targets: u8,
        valid_target_ids: Vec<u64>,
        origin: TargetOrigin,
        actions: &mut Vec<ArenaUiAction>,
    ) {
        let Some(table) = &self.table else {
            return;
        };
        if !table.local_player.turn_state.has_priority() {
            self.push_toast_internal(
                "NO_PRIORITY",
                "You do not have priority right now.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        let card_name = table
            .find_card(card_id)
            .map_or_else(|| format!("Card #{card_id}"), |c| c.name.clone());

        if required_targets > 0 {
            let raw_candidates = if valid_target_ids.is_empty() {
                table.legal_target_ids.clone()
            } else {
                valid_target_ids
            };
            let mut seen = BTreeSet::new();
            let candidates: Vec<u64> = raw_candidates
                .into_iter()
                .filter(|id| seen.insert(*id))
                .collect();
            if candidates.len() < required_targets as usize {
                self.push_toast_internal(
                    "NO_LEGAL_TARGETS",
                    "Not enough legal targets available to cast this spell.",
                    ToastSeverity::RulesViolation,
                    None,
                    actions,
                );
                return;
            }
            self.target_mode = TargetMode::Selecting(TargetSelectionContext {
                source_object_id: card_id,
                source_name: card_name.clone(),
                prompt: format!("Select {required_targets} target(s) for {card_name}"),
                valid_target_ids: candidates,
                required_targets,
                selected_target_ids: Vec::new(),
                origin,
            });
            actions.push(ArenaUiAction::PlaySfxCue("ui_target_open".to_string()));
            return;
        }

        let auto_tap = self.auto_tapper_enabled;
        let intent = match origin {
            TargetOrigin::CommanderCast => GuiActionIntent::CastCommander {
                card_id,
                target_ids: Vec::new(),
                auto_tap,
            },
            TargetOrigin::HandSpell => GuiActionIntent::CastSpell {
                card_id,
                target_ids: Vec::new(),
                auto_tap,
            },
            TargetOrigin::ActivatedAbility => GuiActionIntent::ActivateAbility {
                source_object_id: card_id,
                target_ids: Vec::new(),
            },
        };
        actions.push(ArenaUiAction::EmitIntent(intent));
        actions.push(ArenaUiAction::PlaySfxCue("ui_cast_spell".to_string()));
    }

    fn handle_select_target(&mut self, target_id: u64, actions: &mut Vec<ArenaUiAction>) {
        let TargetMode::Selecting(ctx) = &mut self.target_mode else {
            return;
        };
        if !ctx.valid_target_ids.contains(&target_id) {
            self.push_toast_internal(
                "ILLEGAL_TARGET",
                "That permanent or card is not a legal target.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if !ctx.selected_target_ids.contains(&target_id) {
            ctx.selected_target_ids.push(target_id);
        }
        if ctx.selected_target_ids.len() >= ctx.required_targets as usize {
            let card_id = ctx.source_object_id;
            let target_ids = ctx.selected_target_ids.clone();
            let origin = ctx.origin;
            let auto_tap = self.auto_tapper_enabled;
            self.target_mode = TargetMode::Inactive;
            let intent = match origin {
                TargetOrigin::HandSpell => GuiActionIntent::CastSpell {
                    card_id,
                    target_ids,
                    auto_tap,
                },
                TargetOrigin::CommanderCast => GuiActionIntent::CastCommander {
                    card_id,
                    target_ids,
                    auto_tap,
                },
                TargetOrigin::ActivatedAbility => GuiActionIntent::ActivateAbility {
                    source_object_id: card_id,
                    target_ids,
                },
            };
            actions.push(ArenaUiAction::EmitIntent(intent));
            actions.push(ArenaUiAction::PlaySfxCue("ui_target_confirm".to_string()));
        }
    }

    fn cancel_target_mode(&mut self, actions: &mut Vec<ArenaUiAction>) {
        if matches!(self.target_mode, TargetMode::Selecting(_)) {
            self.target_mode = TargetMode::Inactive;
            actions.push(ArenaUiAction::PlaySfxCue("ui_target_cancel".to_string()));
        }
    }

    fn handle_assign_attacker(
        &mut self,
        attacker_id: u64,
        defender_seat: u8,
        actions: &mut Vec<ArenaUiAction>,
    ) {
        let Some(table) = &self.table else {
            return;
        };
        if !matches!(table.combat_mode, CombatStepMode::DeclareAttackers) {
            self.push_toast_internal(
                "WRONG_STEP_ATTACKERS",
                "Attackers can only be assigned during Declare Attackers.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if !table.legal_attacker_ids.contains(&attacker_id) {
            self.push_toast_internal(
                "ILLEGAL_ATTACKER",
                "That creature cannot legally attack right now.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        let valid_opponent = table
            .opponents
            .iter()
            .any(|opp| opp.seat == defender_seat && !opp.turn_state.is_eliminated());
        if !valid_opponent {
            self.push_toast_internal(
                "ILLEGAL_DEFENDER",
                "Choose an active opponent seat to attack.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        self.attacker_assignments.insert(attacker_id, defender_seat);
    }

    fn handle_assign_blocker(
        &mut self,
        blocker_id: u64,
        attacker_id: u64,
        actions: &mut Vec<ArenaUiAction>,
    ) {
        let Some(table) = &self.table else {
            return;
        };
        if !matches!(table.combat_mode, CombatStepMode::DeclareBlockers) {
            self.push_toast_internal(
                "WRONG_STEP_BLOCKERS",
                "Blockers can only be assigned during Declare Blockers.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        if !table.legal_blocker_ids.contains(&blocker_id) {
            self.push_toast_internal(
                "ILLEGAL_BLOCKER",
                "That creature cannot legally block right now.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        self.blocker_assignments.insert(blocker_id, attacker_id);
    }

    fn handle_primary_action(&mut self, actions: &mut Vec<ArenaUiAction>) {
        let primary = self.active_primary_action();
        if !primary.enabled {
            return;
        }
        match primary.kind {
            PrimaryActionKind::Disabled => {}
            PrimaryActionKind::StartMatch => self.handle_start_match(actions),
            PrimaryActionKind::ConfirmKeepHand => self.handle_keep_hand(actions),
            PrimaryActionKind::ConfirmAttackers => self.handle_confirm_attackers(actions),
            PrimaryActionKind::ConfirmBlockers => self.handle_confirm_blockers(actions),
            PrimaryActionKind::PassPriority | PrimaryActionKind::ResolveStack => {
                self.emit_pass_priority(actions);
            }
        }
    }

    fn emit_pass_priority(&mut self, actions: &mut Vec<ArenaUiAction>) {
        let has_priority = self
            .table
            .as_ref()
            .is_some_and(|t| t.local_player.turn_state.has_priority());
        if !has_priority {
            self.push_toast_internal(
                "NO_PRIORITY",
                "Cannot pass priority while waiting on another seat.",
                ToastSeverity::RulesViolation,
                None,
                actions,
            );
            return;
        }
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::PassPriority));
        actions.push(ArenaUiAction::PlaySfxCue("ui_pass_priority".to_string()));
    }

    fn handle_confirm_attackers(&mut self, actions: &mut Vec<ArenaUiAction>) {
        let assignments = self.attacker_assignments.clone();
        actions.push(ArenaUiAction::EmitIntent(
            GuiActionIntent::ConfirmAttackers { assignments },
        ));
        actions.push(ArenaUiAction::PlaySfxCue("ui_attack_confirm".to_string()));
    }

    fn handle_confirm_blockers(&mut self, actions: &mut Vec<ArenaUiAction>) {
        let assignments = self.blocker_assignments.clone();
        actions.push(ArenaUiAction::EmitIntent(
            GuiActionIntent::ConfirmBlockers { assignments },
        ));
        actions.push(ArenaUiAction::PlaySfxCue("ui_block_confirm".to_string()));
    }

    fn push_toast_internal(
        &mut self,
        code: &str,
        message: &str,
        severity: ToastSeverity,
        ttl_ticks: Option<u64>,
        actions: &mut Vec<ArenaUiAction>,
    ) {
        let ttl = ttl_ticks.unwrap_or(DEFAULT_TOAST_TTL_TICKS);
        let toast = ErrorToast {
            id: self.next_toast_id,
            code: code.to_string(),
            message: message.to_string(),
            severity,
            created_tick: self.current_tick,
            expires_at_tick: self.current_tick.saturating_add(ttl),
        };
        self.next_toast_id = self.next_toast_id.saturating_add(1);
        while self.toasts.len() >= MAX_TOASTS {
            self.toasts.remove(0);
        }
        self.toasts.push(toast.clone());
        actions.push(ArenaUiAction::ShowToast(toast));
    }

    fn push_log(&mut self, line: String) {
        if self.action_log.len() >= MAX_ACTION_LOG_ENTRIES {
            let overflow = self.action_log.len() - MAX_ACTION_LOG_ENTRIES + 1;
            self.action_log.drain(0..overflow);
        }
        self.action_log.push(line);
        let max_offset = self.action_log.len().saturating_sub(1);
        self.action_log_scroll_offset = self.action_log_scroll_offset.min(max_offset);
    }

    fn reset_to_menu(&mut self, actions: &mut Vec<ArenaUiAction>) {
        self.screen = ArenaScreen::MainMenu;
        self.table = None;
        self.summary = None;
        self.mulligan = MulliganView::default();
        self.target_mode = TargetMode::Inactive;
        self.inspector = InspectorState::default();
        self.attacker_assignments.clear();
        self.blocker_assignments.clear();
        self.expanded_token_clusters.clear();
        actions.push(ArenaUiAction::EmitIntent(GuiActionIntent::ReturnToMenu));
        actions.push(ArenaUiAction::FocusScreen(ArenaScreen::MainMenu));
    }
}
