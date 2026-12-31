//! JSON command, view-model snapshot, and error types for the browser WASM client.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_commander_deck_compiler::{CompilerDiagnostic, DeckAnalyticsSummary};
use ef_commander_live_session::{RedactedTableSnapshot, SessionPhase};
use ef_decklist_import::{DecklistFormat, ImportWarning};
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride, Rule0DiffEntry};
use ef_mechanic_explainer::{ExplainDepth, RejectionExplanation, SearchResult};
use ef_mtg_rules::{ActionTarget, AttackerDeclaration, BlockerDeclaration, Color, ObjectId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::arena_features::{
    AutoTapperPreviewView, CardSearchView, CosmeticsView, DeckVaultView, OnboardingView,
    PriorityControlsView, ProfilePanelView, ShareDiffPanelView, ShortcutsA11yPanelView,
    StackTowerView, StemMixerPanelView, SynergyPanelView, TableChatPanelView, TargetingOverlayView,
    ZoneBrowserModalView,
};
use crate::card_ui::{HandHoverPreview, InspectedCardView, RenderedCardView};
use crate::ux_cinema::{CombatPreviewView, EmoteWheelView, PhaseRailView};

/// Top-level screen displayed by the browser Arena client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WasmScreen {
    /// Entry screen with solo Commander launch, deckbuilder, multiplayer connect, and Rule-0 sandbox.
    #[default]
    MainMenu,
    /// Deckbuilder, 13-format importer/exporter, legality diagnostics, and Rule-0 editor.
    Deckbuilder,
    /// Multiplayer pod lobby, WebSocket endpoint hook, and Rule-0 preset sandbox.
    Lobby,
    /// Active 4-player Commander tabletop with redacted hands, stack, battlefield, and controls.
    Tabletop,
    /// Post-match standings and rematch / return-to-menu controls.
    MatchSummary,
}

impl WasmScreen {
    /// Stable lowercase screen slug for UI data attributes and telemetry.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::MainMenu => "main_menu",
            Self::Deckbuilder => "deckbuilder",
            Self::Lobby => "lobby",
            Self::Tabletop => "tabletop",
            Self::MatchSummary => "match_summary",
        }
    }
}

/// Typed commands dispatched from JavaScript (or native tests) into [`crate::WasmArenaController`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", content = "payload")]
pub enum WasmCommand {
    /// Switches the active UI screen.
    Navigate(WasmScreen),
    /// Starts a live 2-4 player rules-enforced Commander match with AI bots.
    StartSoloCommander {
        /// Human seat display name.
        player_name: String,
        /// Starter deck identifier (e.g., `"astral_express"`, `"belobog_citadel"`).
        deck_id: String,
        /// Number of AI opponent seats (clamped to `1..=3` for a 2-4 player pod).
        bot_count: usize,
        /// Deterministic shuffle seed.
        seed: u64,
    },
    /// Auto-detects (or honors `format_hint`) and imports any of the 13 internet decklist formats.
    ImportDecklist {
        /// Raw decklist text, CSV, JSON, or XML.
        raw_text: String,
        /// Optional explicit format identifier (`"moxfield_text"`, `"archidekt_text"`, `"mtga_text"`, etc.).
        #[serde(default)]
        format_hint: Option<String>,
    },
    /// Exports the active imported decklist into the requested target interchange format.
    ExportDecklist {
        /// Target format slug (e.g., `"moxfield_text"`, `"mtgo_dek"`, `"cockatrice_cod"`).
        format: String,
    },
    /// Loads a built-in sample decklist for quick interactive testing.
    LoadSampleDecklist {
        /// Sample format slug (e.g., `"moxfield_text"`, `"archidekt_text"`, `"mtga_text"`, `"edhrec_text"`).
        format: String,
    },
    /// Switches the active format ruleset used for live legality validation.
    ToggleFormat(String),
    /// Applies a Lobby Admin Rule-0 override JSON payload on top of the active format.
    ApplyRule0Override(serde_json::Value),
    /// Clears all active Rule-0 overrides back to strict format defaults.
    ResetRule0Overrides,
    /// Executes an in-game Commander action or advances AI bot turns.
    GameAction(serde_json::Value),
    /// Records a WebSocket multiplayer pod endpoint hook for gateway play.
    ConnectWebSocket {
        /// Target WebSocket URL (`ws://...` or `wss://...`).
        url: String,
    },
    /// Disconnects the recorded WebSocket multiplayer hook.
    DisconnectWebSocket,
    /// Opens the zoomed Card Inspector & Mechanic Explainer for any visible card.
    InspectCard {
        /// Backing card object ID in any visible zone.
        card_id: ObjectId,
        /// Optional verbosity depth update applied simultaneously.
        #[serde(default)]
        depth: Option<ExplainDepth>,
    },
    /// Closes the Card Inspector & Mechanic Explainer drawer.
    CloseInspector,
    /// Changes the active mechanic explanation verbosity (`Beginner` / `Standard` / `ComprehensiveRules`).
    SetExplainDepth(ExplainDepth),
    /// Searches all 99 offline MTG/HSR mechanics via `ef-mechanic-explainer::search_mechanics`.
    SearchGlossary {
        /// Free-text search query (empty string returns the full sorted catalog).
        query: String,
    },
    /// Previews auto-tap lands, playability glow, and plain-English rejection guidance on hand hover.
    HoverHandCard {
        /// Hovered hand or command-zone card object ID (`null` clears the hover preview).
        card_id: Option<ObjectId>,
    },
    /// Clears all currently displayed toast notifications.
    ClearToasts,
    /// Toggles a clickable stop pin on one of the 11 MTG Arena phase rail steps.
    TogglePhaseStop {
        /// Step identifier (e.g., `"Untap"`, `"Main1"`, `"DeclareAttackers"`, `"EndStep"`).
        step: String,
    },
    /// Dispatches one of the 10 HSR character emotes through the 3-per-10s anti-spam wheel.
    SendEmote {
        /// Emote code or label (e.g., `"hello"`, `"watch_the_trash_panda"`, `"Good Game"`).
        emote: String,
        /// Optional monotonic client timestamp in milliseconds for anti-spam window checks.
        #[serde(default)]
        now_ms: Option<u64>,
    },
    /// One-click Arena combat shortcut declaring all legal attackers against a defending seat.
    AttackAllLegal {
        /// Optional target opponent seat ID (defaults to the first living opponent).
        #[serde(default)]
        defender_seat: Option<u32>,
    },
    /// Toggles Smart Auto-Pass When No Legal Moves (default ON).
    ToggleAutoPassNoMoves,
    /// Toggles Hold Full Control override for priority windows.
    ToggleFullControl,
    /// Evaluates a Scryfall-syntax card search query in the Browser Deckbuilder.
    SearchCards {
        /// Raw Scryfall query (e.g., `"c:ub mv<=3 is:commander"`).
        query: String,
    },
    /// Selects a Vault deck for live Bracket 1-5 badge and London Mulligan Goldfish stats.
    SelectVaultDeck {
        /// Vault deck identifier (e.g., `"astral_express"`, `"penacony_reverie"`).
        deck_id: String,
    },
    /// Draws a fresh 7-card London Mulligan opening hand in the Goldfish simulator.
    GoldfishDrawHand {
        /// Optional deterministic seed override.
        #[serde(default)]
        seed: Option<u64>,
    },
    /// Takes a London Mulligan in the Goldfish simulator (capped at 6).
    GoldfishMulligan,
    /// Locks in (keeps) the current simulated Goldfish opening hand.
    GoldfishKeep,
    /// Selects one of the 12 procedural SVG card sleeves.
    SelectSleeve {
        /// Sleeve identifier from `ef-cosmetics-playmats`.
        sleeve_id: String,
    },
    /// Selects one of the 7 planetary playmats and updates active CSS palette tokens.
    SelectPlaymat {
        /// Playmat identifier from `ef-cosmetics-playmats`.
        playmat_id: String,
    },
    /// Opens or updates the seat-redacted Graveyard / Exile / Command Zone browser modal.
    OpenZoneBrowser {
        /// Target zone slug (`"graveyard"`, `"exile"`, `"command_zone"`).
        zone: String,
        /// Optional owner seat filter (`null` = all seats).
        #[serde(default)]
        seat_filter: Option<u8>,
        /// Optional Exile sub-filter (`"all"`, `"face_up_only"`, `"face_down_only"`).
        #[serde(default)]
        exile_sub_filter: Option<String>,
        /// Optional free-text search filter inside the zone.
        #[serde(default)]
        search_query: Option<String>,
    },
    /// Closes the Graveyard / Exile / Command Zone browser modal.
    CloseZoneBrowser,
    /// Toggles the scoped SVG targeting arrow & legality tooltip overlay.
    ToggleTargetingArrows,
    /// Marks a 5-Color Challenge onboarding lesson complete and claims its reward.
    CompleteOnboardingLesson {
        /// Lesson identifier (e.g., `"ch.w.01"`).
        lesson_id: String,
    },
    /// Toggles the veteran `0 ms` onboarding skip state.
    ToggleOnboardingSkip,
    /// Cycles the active match mode filter in the Profile & Replays modal.
    CycleProfileMode,
    /// Cycles the active colorblind palette preset in Shortcuts & A11y.
    CycleColorblindMode,
    /// Re-verifies the active `EFDECK1:` share codes via CRC-32 decoding.
    VerifyShareCodes,
    /// Sets the active table chat redaction viewer (`None` = Spectator).
    SetChatViewer {
        /// Optional seat index (`0..=3`); `None` projects for Spectator.
        seat: Option<u8>,
    },
    /// Toggles whisper privacy mode between `StrictHidden` and `RedactedStub`.
    ToggleChatPrivacy,
    /// Posts a political quick callout from Seat 0 into the bounded chat log.
    SendChatCallout {
        /// Callout variant slug (`truce`, `threat`, `nice_play`, etc.).
        callout: String,
    },
    /// Toggles `Commercial` vs `NonCommercial` licensing profile on the 7-stem mixer.
    ToggleMixerProfile,
    /// Toggles instant `0 ms` accessibility fade skip on the 7-stem mixer.
    ToggleMixerInstantSkip,
    /// Applies a built-in preset (`balanced`, `story_focus`, `stream_safe`, `late_night`, `sfx_only`).
    SetMixerPreset {
        /// Preset slug.
        preset: String,
    },
    /// Toggles mute on a stem channel (`master`, `music`, `ambient`, `sfx`, `voice`, `narrator`, `card_foley`).
    ToggleStemMute {
        /// Channel slug.
        channel: String,
    },
}

/// Supported in-game actions parsed from [`WasmCommand::GameAction`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action")]
pub enum WasmGameAction {
    /// Keeps the current opening hand, bottoming the given cards (or auto-selecting the tail if omitted).
    KeepHand {
        /// Optional explicit cards to move to the bottom of the library.
        #[serde(default)]
        bottom_card_ids: Vec<ObjectId>,
    },
    /// Takes a London Mulligan (first Commander mulligan is free).
    Mulligan,
    /// Plays a land card from hand onto the battlefield.
    PlayLand {
        /// Hand land object ID.
        object_id: ObjectId,
    },
    /// Casts a non-commander spell from hand (optionally auto-tapping mana).
    CastSpell {
        /// Hand spell object ID.
        object_id: ObjectId,
        /// Optional spell targets.
        #[serde(default)]
        targets: Vec<ActionTarget>,
        /// When `true`, deterministically taps available lands/rocks first.
        #[serde(default = "default_true")]
        auto_tap: bool,
    },
    /// Casts a commander from the command zone, applying accumulating `+2` tax.
    CastCommander {
        /// Commander object ID in the command zone.
        object_id: ObjectId,
        /// Optional spell targets.
        #[serde(default)]
        targets: Vec<ActionTarget>,
        /// When `true`, deterministically taps available lands/rocks first.
        #[serde(default = "default_true")]
        auto_tap: bool,
    },
    /// Taps a controlled mana source for colored mana.
    TapForMana {
        /// Permanent object ID to tap.
        object_id: ObjectId,
        /// Mana color to add.
        color: Color,
    },
    /// Declares attackers during the Declare Attackers step.
    DeclareAttackers {
        /// Attacker-to-defender assignments.
        #[serde(default)]
        declarations: Vec<AttackerDeclaration>,
    },
    /// Declares blockers during the Declare Blockers step.
    DeclareBlockers {
        /// Blocker-to-attacker assignments.
        #[serde(default)]
        declarations: Vec<BlockerDeclaration>,
    },
    /// Passes priority along APNAP order.
    PassPriority,
    /// Runs deterministic AI bot actions until a human seat must act, the match ends, or `max_steps` is hit.
    AdvanceBotTurns {
        /// Upper bound on bot commands to execute in one batch.
        #[serde(default = "default_bot_steps")]
        max_steps: usize,
    },
    /// Concedes the current match immediately.
    Concede,
    /// Sends a harmless table chat emote.
    ChatEmote {
        /// Short emote token.
        emote_id: String,
        /// Emote display message.
        message: String,
    },
}

const fn default_true() -> bool {
    true
}

const fn default_bot_steps() -> usize {
    250
}

/// Errors produced internally by command parsing or controller validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WasmError {
    /// Failed to parse a JSON command payload.
    #[error("invalid command JSON: {0}")]
    InvalidCommandJson(String),
    /// Failed to parse a `GameAction` payload.
    #[error("invalid game action JSON: {0}")]
    InvalidGameAction(String),
    /// Failed to parse a `LobbyRulesetOverride` payload.
    #[error("invalid Rule-0 override JSON: {0}")]
    InvalidRule0Override(String),
    /// Unknown format identifier supplied.
    #[error("unknown format identifier `{0}`")]
    UnknownFormat(String),
    /// Unknown decklist interchange format supplied.
    #[error("unknown decklist format `{0}`")]
    UnknownDecklistFormat(String),
    /// No active match is currently running.
    #[error("no active Commander match is running")]
    NoActiveMatch,
    /// Requested card ID was not found in any visible zone.
    #[error("card `{0}` is not visible in any public zone or your hand")]
    CardNotVisible(u64),
    /// No decklist has been imported yet for export.
    #[error("no active decklist is loaded to export")]
    NoActiveDecklist,
    /// Supplied WebSocket URL did not use `ws://` or `wss://`.
    #[error("invalid WebSocket URL `{0}` (expected ws:// or wss://)")]
    InvalidWebSocketUrl(String),
    /// Decklist import failed.
    #[error("decklist import failed: {0}")]
    ImportFailed(String),
    /// Rules engine or Rule-0 validator rejected an action.
    #[error("{0}")]
    Rejected(String),
}

/// Severity badge for UI toast notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToastLevel {
    /// Informational message.
    Info,
    /// Positive confirmation.
    Success,
    /// Non-fatal caution.
    Warning,
    /// Rejected action or parse error.
    Error,
}

/// Transient toast notification rendered in the browser HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToastMessage {
    /// Monotonic toast identifier.
    pub id: u64,
    /// Visual severity.
    pub level: ToastLevel,
    /// Human-readable message text.
    pub text: String,
    /// Optional plain-English mechanic explainer coaching tip & CR citation for rejected actions.
    #[serde(default)]
    pub coach_tip: Option<RejectionExplanation>,
}

/// Descriptor for one of the 13 supported internet decklist interchange formats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckFormatOption {
    /// Stable format slug (matches `DecklistFormat::as_str`).
    pub id: String,
    /// Human-readable display label.
    pub label: String,
    /// Whether this format is serialized as JSON.
    pub is_json: bool,
    /// Whether this format is serialized as XML.
    pub is_xml: bool,
    /// Whether this format is serialized as CSV.
    pub is_csv: bool,
}

/// Descriptor for one of the built-in format rulesets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatRuleOption {
    /// Stable kebab-case slug.
    pub id: String,
    /// Human-readable display name.
    pub label: String,
    /// Starting life total in this format.
    pub starting_life: i32,
    /// Minimum mainboard/total deck size.
    pub min_deck_size: u32,
    /// Whether commander color identity applies by default.
    pub uses_commander: bool,
}

/// Descriptor for a built-in 100-card Commander starter deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarterDeckOption {
    /// Stable snake_case identifier.
    pub id: String,
    /// Full display title.
    pub name: String,
    /// Compact color identity label.
    pub color_identity: String,
    /// Bot/deck archetype label.
    pub archetype: String,
}

/// Summary of the currently active format ruleset and Rule-0 deviations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0Summary {
    /// Active base format.
    pub format_id: FormatId,
    /// Active base format slug.
    pub format_slug: String,
    /// Human-readable format name.
    pub format_label: String,
    /// Deterministic FNV-1a hash of the effective ruleset.
    pub effective_ruleset_hash: u64,
    /// Raw active override state.
    pub active_override: LobbyRulesetOverride,
    /// Active human-readable deviation badges.
    pub diffs: Vec<Rule0DiffEntry>,
    /// Whether any Rule-0 deviation is active.
    pub has_overrides: bool,
}

/// Export payload produced by [`WasmCommand::ExportDecklist`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckExportResult {
    /// Target format enum variant.
    pub format: DecklistFormat,
    /// Target format slug.
    pub format_slug: String,
    /// Deterministic exported text/CSV/JSON/XML output.
    pub text: String,
}

/// Complete Deckbuilder & 13-Format Importer projection.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DeckbuilderSnapshot {
    /// Active deck name (if imported).
    pub deck_name: Option<String>,
    /// Format auto-detected or forced during import.
    pub detected_format: Option<DecklistFormat>,
    /// Human-readable detected format slug.
    pub detected_format_slug: Option<String>,
    /// Auto-detection confidence (`0..=100`).
    pub confidence: u8,
    /// Card counts by section.
    pub commander_count: u32,
    pub companion_count: u32,
    pub mainboard_count: u32,
    pub sideboard_count: u32,
    pub total_cards: u32,
    /// Commander name list.
    pub commanders: Vec<String>,
    /// Mainboard preview entries (`"<qty>x <name>"`).
    pub mainboard_preview: Vec<String>,
    /// Importer digest (`FNV-1a`).
    pub deck_digest: u64,
    /// Whether the deck is legal under the active format + Rule-0 overrides.
    pub is_legal: bool,
    /// Count of structural + per-card legality issues.
    pub issue_count: usize,
    /// Human-readable legality issues (deck + card level).
    pub legality_issues: Vec<String>,
    /// Cards made legal due to Rule-0 unbans or banlist disable.
    pub rule0_unbanned_hits: Vec<String>,
    /// Cards made illegal due to house bans.
    pub rule0_house_banned_hits: Vec<String>,
    /// Cards made legal due to color-identity or hybrid relaxation.
    pub rule0_relaxed_hits: Vec<String>,
    /// Compiler resolution and legality diagnostics.
    pub diagnostics: Vec<CompilerDiagnostic>,
    /// Non-fatal importer warnings.
    pub warnings: Vec<ImportWarning>,
    /// Mana curve, color pips, and type breakdowns (when compiled).
    pub analytics: Option<DeckAnalyticsSummary>,
    /// Last exported decklist payload (if requested).
    pub last_export: Option<DeckExportResult>,
    /// Raw text of the most recently imported or sample-loaded decklist.
    #[serde(default)]
    pub last_import_text: Option<String>,
}

/// Connection lifecycle state for the multiplayer WebSocket gateway hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultiplayerStatus {
    /// No remote multiplayer gateway endpoint configured.
    #[default]
    Disconnected,
    /// Browser client should open a WebSocket to `url` (ready state hook).
    Connecting,
    /// Endpoint validated and queued for live gateway transport.
    Ready,
}

/// State hook for multiplayer pod play over a WebSocket gateway.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MultiplayerHookState {
    /// Current connection hook state.
    pub status: MultiplayerStatus,
    /// Configured `ws://` or `wss://` gateway URL, if any.
    pub url: Option<String>,
    /// Human-readable status detail for the lobby banner.
    pub detail: String,
}

/// UI-ready view of an active or finished Commander match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabletopView {
    /// Deterministic match seed.
    pub seed: u64,
    /// Configured starter deck id for the human seat.
    pub selected_deck_id: String,
    /// Human player seat ID (always `0` in solo Commander).
    pub human_seat: u32,
    /// High-level session lifecycle phase.
    pub session_phase: SessionPhase,
    /// Number of bot commands executed during the most recent batch advance.
    pub last_bot_steps: usize,
    /// Whether the human player is currently expected to act.
    pub awaiting_human: bool,
    /// Strict per-seat redacted table snapshot for the human viewer.
    pub snapshot: RedactedTableSnapshot,
    /// Render models, `HandCard` SVGs, rich oracle HTML/SVG, and tooltips for hand cards.
    #[serde(default)]
    pub hand_cards: Vec<RenderedCardView>,
    /// Render models, `HandCard` SVGs, rich oracle HTML/SVG, and tooltips for command-zone cards.
    #[serde(default)]
    pub commander_cards: Vec<RenderedCardView>,
    /// Render models, `BattlefieldPermanent` SVGs, rich oracle HTML/SVG, and tooltips keyed by `object_id`.
    #[serde(default)]
    pub battlefield_cards: BTreeMap<String, RenderedCardView>,
    /// Active hover preview containing golden auto-tap land IDs and rejection coaching.
    #[serde(default)]
    pub hover_preview: Option<HandHoverPreview>,
    /// Combat choreography outcome preview, predicted damage, and Skull/Crown badges.
    #[serde(default)]
    pub combat_preview: Option<CombatPreviewView>,
    /// Whether the human viewer seat (`PlayerId(0)`) has been eliminated from the match.
    #[serde(default)]
    pub viewer_eliminated: bool,
    /// Human-readable loss reason for the viewer seat when eliminated, if any.
    #[serde(default)]
    pub viewer_loss_reason: Option<String>,
}

/// Complete JSON snapshot returned after every [`WasmCommand`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WasmSnapshot {
    /// Controller crate version.
    pub version: String,
    /// Monotonic state revision counter.
    pub revision: u64,
    /// Currently visible screen.
    pub screen: WasmScreen,
    /// Catalog of all 13 supported internet decklist formats.
    pub deck_formats: Vec<DeckFormatOption>,
    /// Catalog of all 13 built-in format rulesets.
    pub format_rules: Vec<FormatRuleOption>,
    /// Catalog of built-in 100-card Commander starter decks.
    pub starter_decks: Vec<StarterDeckOption>,
    /// Active format ruleset and Rule-0 override state.
    pub rule0: Rule0Summary,
    /// Active deckbuilder, import/export, legality, and mana-curve state.
    pub deckbuilder: DeckbuilderSnapshot,
    /// Live or completed Commander tabletop state, when a match exists.
    pub tabletop: Option<TabletopView>,
    /// Multiplayer WebSocket gateway connection hook state.
    pub multiplayer: MultiplayerHookState,
    /// Last command outcome label (`"ok"` or error summary).
    pub last_status: String,
    /// Active toast notifications (oldest first, capped).
    pub toasts: Vec<ToastMessage>,
    /// Active explanation verbosity for hover tooltips and the Card Inspector.
    #[serde(default = "default_explain_depth")]
    pub explain_depth: ExplainDepth,
    /// Currently inspected card (`FullInspect` SVG + stacked tooltips + synergy tips).
    #[serde(default)]
    pub inspected_card: Option<InspectedCardView>,
    /// Last glossary search query.
    #[serde(default)]
    pub glossary_query: String,
    /// Total number of mechanics in the offline glossary catalog (99).
    #[serde(default)]
    pub glossary_total_count: usize,
    /// Ranked glossary search matches from `ef-mechanic-explainer`.
    #[serde(default)]
    pub glossary_results: Vec<SearchResult>,
    /// 11-step interactive MTG Arena phase rail with clickable stop pins.
    pub phase_rail: PhaseRailView,
    /// 10-emote HSR character emote wheel state, active bubbles, and anti-spam quota.
    pub emote_wheel: EmoteWheelView,
    /// Smart Auto-Pass & Full Control priority toolbar projection.
    pub priority_controls: PriorityControlsView,
    /// Bottom-to-top LIFO Stack Tower overlay projection with CR 603.3b indicator.
    pub stack_tower: StackTowerView,
    /// Live Scryfall-syntax card search and facet histogram projection.
    pub card_search: CardSearchView,
    /// Deck Vault selector, live Bracket 1-5 badge, and London Mulligan Goldfish projection.
    pub deck_vault: DeckVaultView,
    /// Procedural SVG sleeve picker (12) and planetary playmat theme switcher (7).
    pub cosmetics: CosmeticsView,
    /// Seat-redacted Graveyard / Exile / Command Zone browser modal projection.
    pub zone_browser: ZoneBrowserModalView,
    /// Smart mana auto-tapper preview badge projection.
    pub auto_tapper: AutoTapperPreviewView,
    /// Scoped SVG targeting arrow & legality tooltip overlay projection.
    pub targeting_overlay: TargetingOverlayView,
    /// 5-Color Challenge & HSR guided onboarding modal projection.
    pub onboarding: OnboardingView,
    /// G77 Commander synergy graph, combos & Bracket 1-5 diagnostics projection.
    pub synergy: SynergyPanelView,
    /// G77 player profile, win-rate bps & `.efreplay` launcher projection.
    pub profile: ProfilePanelView,
    /// G77 keyboard shortcuts, 8-wedge radial menu & WCAG contrast projection.
    pub shortcuts_a11y: ShortcutsA11yPanelView,
    /// G78 `EFDECK1:` share codes & decklist import diff viewer projection.
    pub share_diff: ShareDiffPanelView,
    /// G78 strictly redacted 4-player table chat & whispers projection.
    pub table_chat: TableChatPanelView,
    /// G78 live 7-stem HOYO-MiX & Voicebox mixer HUD projection.
    pub stem_mixer: StemMixerPanelView,
}

const fn default_explain_depth() -> ExplainDepth {
    ExplainDepth::Standard
}
