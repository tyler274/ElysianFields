//! Stateful [`WasmArenaController`] coordinating navigation, 13-format deck import/export,
//! Rule-0 overrides, live 4-player Commander sessions, and multiplayer WebSocket hooks.

#![forbid(unsafe_code)]

use ef_arena_board_presets::{BrowsableZone, ExileSubFilter};
use ef_card_search_filter::SearchCard;
use ef_commander_deck_compiler::{
    CardCatalogResolver, CompiledPlayableDeck, CompilerOptions, UnknownCardPolicy,
    commander_archetype_precons, compile_commander_deck,
};
use ef_commander_live_session::{ClientCommand, CommanderLiveSession, SessionPhase};
use ef_cosmetics_playmats::{CosmeticsCatalog, DEFAULT_PLAYMAT_ID, DEFAULT_SLEEVE_ID};
use ef_deck_collection_manager::VaultDeck;
use ef_decklist_import::ImportedDecklist;
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_mechanic_explainer::{ExplainDepth, MechanicExplainer, RejectionExplanation};
use ef_mtg_rules::{ObjectId, PlayerId, PlayerStatus};
use ef_stack_trigger_ux::{PriorityHoldMode, PriorityPreferences};
use ef_turn_phase_cinema_ux::{
    EmoteDispatchOutcome, EmoteWheelController, PhaseRailState, PhaseRailStep,
};

use crate::arena_features::{
    MAX_SMART_AUTO_PASSES, build_auto_tapper_preview_view, build_cosmetics_view,
    build_deck_vault_view, build_live_targeting_overlay_view, build_onboarding_view,
    build_priority_controls_view, build_stack_tower_view, build_zone_browser_modal_view,
    default_search_catalog, default_vault_decks, parse_browsable_zone, parse_exile_sub_filter,
    run_card_search, run_smart_auto_pass_loop,
};
use crate::card_ui::{build_inspected_card_view, explain_error_message};
use crate::deck_ops::{
    all_deck_format_options, all_format_rule_options, build_deckbuilder_snapshot,
    build_rule0_summary, compile_imported_for_ui, export_imported_decklist, import_raw_decklist,
    parse_decklist_format, parse_format_id, sample_decklist_for,
};
use crate::game_ops::{
    all_starter_deck_options, apply_game_action, project_tabletop, start_solo_session,
};
use crate::protocol::{
    DeckExportResult, MultiplayerHookState, MultiplayerStatus, ToastLevel, ToastMessage,
    WasmCommand, WasmError, WasmGameAction, WasmScreen, WasmSnapshot,
};
use crate::ux_cinema::{
    build_attack_all_declarations, build_emote_wheel_view, build_phase_rail_view,
    default_opponent_seat, dispatch_wheel_emote, parse_emote_kind, parse_phase_rail_step,
    rail_step_display_label, toggle_phase_stop_pin,
};

const MAX_TOASTS: usize = 8;

#[derive(Default)]
struct G76UiState {
    targeting_arrows_enabled: bool,
    onboarding_skipped: bool,
}

struct G77G78UiState {
    synergy_report: ef_commander_synergy_graph::SynergyDiagnosticReport,
    profile: ef_match_stats_profile_ux::PlayerProfileV1,
    profile_mode_filter: Option<ef_match_stats_profile_ux::MatchMode>,
    shortcuts_a11y: ef_tabletop_shortcuts_a11y::TabletopShortcutsA11yBundle,
    colorblind_mode: ef_tabletop_shortcuts_a11y::ColorblindMode,
    share_diff: ef_deck_share_diff_ux::ShowcaseDeckShareDiff,
    share_crc_verified: bool,
    chat_log: ef_table_chat_whispers::TableChatLog,
    chat_tick: u64,
    chat_viewer: Option<ef_table_chat_whispers::SeatId>,
    stem_mixer: ef_stem_mixer_hud::StemMixerHud,
}

impl Default for G77G78UiState {
    fn default() -> Self {
        let mut cfg = ef_table_chat_whispers::TableChatConfig::default();
        cfg.rate_limit.capacity_tokens = 24;
        cfg.rate_limit.refill_tokens = 12;
        cfg.rate_limit.window_ticks = 10;
        cfg.privacy_mode = ef_table_chat_whispers::WhisperPrivacyMode::StrictHidden;
        let mut chat_log = ef_table_chat_whispers::TableChatLog::new(cfg)
            .expect("default TableChatLog config must succeed offline");
        let _ = chat_log.send_callout(
            ef_table_chat_whispers::SEAT_0,
            ef_table_chat_whispers::QuickCallout::Ready,
            None,
            1,
        );
        let _ = chat_log.send_public(
            ef_table_chat_whispers::SEAT_0,
            2,
            "Good luck everyone, keeping a steady hand.",
        );
        let _ = chat_log.send_whisper(
            ef_table_chat_whispers::SEAT_0,
            ef_table_chat_whispers::SEAT_2,
            4,
            "Secret whisper: hold interaction for Seat 1.",
        );
        let _ = chat_log.send_alliance(
            ef_table_chat_whispers::SEAT_1,
            &[
                ef_table_chat_whispers::SEAT_1,
                ef_table_chat_whispers::SEAT_3,
            ],
            6,
            "Secret alliance: truce against Seat 0 engine.",
        );
        let _ = chat_log.send_callout(
            ef_table_chat_whispers::SEAT_3,
            ef_table_chat_whispers::QuickCallout::BoardWipeWarning,
            None,
            8,
        );

        let stem_mixer = ef_stem_mixer_hud::showcase_stem_mixer_hud().mixer;

        Self {
            synergy_report: ef_commander_synergy_graph::showcase_commander_synergy_graph()
                .expect("showcase_commander_synergy_graph must succeed offline"),
            profile: ef_match_stats_profile_ux::showcase_match_stats_profile(),
            profile_mode_filter: None,
            shortcuts_a11y: ef_tabletop_shortcuts_a11y::showcase_tabletop_shortcuts_a11y(),
            colorblind_mode: ef_tabletop_shortcuts_a11y::ColorblindMode::HighContrast,
            share_diff: ef_deck_share_diff_ux::showcase_deck_share_diff()
                .expect("showcase_deck_share_diff must succeed offline"),
            share_crc_verified: true,
            chat_log,
            chat_tick: 8,
            chat_viewer: Some(ef_table_chat_whispers::SEAT_0),
            stem_mixer,
        }
    }
}

/// Headless browser WASM controller for Elysian Fields.
pub struct WasmArenaController {
    revision: u64,
    screen: WasmScreen,
    format_id: FormatId,
    ruleset_override: LobbyRulesetOverride,
    resolver: CardCatalogResolver,
    imported_deck: Option<ImportedDecklist>,
    compiled_deck: Option<CompiledPlayableDeck>,
    last_export: Option<DeckExportResult>,
    last_import_text: Option<String>,
    session: Option<CommanderLiveSession>,
    session_seed: u64,
    selected_deck_id: String,
    last_bot_steps: usize,
    multiplayer: MultiplayerHookState,
    last_status: String,
    next_toast_id: u64,
    toasts: Vec<ToastMessage>,
    explainer: MechanicExplainer,
    explain_depth: ExplainDepth,
    inspected_card_id: Option<ObjectId>,
    hovered_card_id: Option<ObjectId>,
    glossary_query: String,
    phase_rail: PhaseRailState,
    emotes: EmoteWheelController,
    emote_clock_ms: u64,
    last_emote_notice: Option<String>,
    priority_prefs: PriorityPreferences,
    last_auto_passed_count: u32,
    last_auto_pass_reason: Option<String>,
    search_catalog: Vec<SearchCard>,
    card_search_query: String,
    vault_decks: Vec<VaultDeck>,
    selected_vault_deck_id: String,
    goldfish_seed: u64,
    goldfish_mulligans: u8,
    goldfish_kept: bool,
    goldfish_drawn: bool,
    cosmetics_catalog: CosmeticsCatalog,
    selected_sleeve_id: String,
    selected_playmat_id: String,
    zone_browser_open: bool,
    zone_browser_zone: BrowsableZone,
    zone_browser_seat_filter: Option<u8>,
    zone_browser_exile_sub: ExileSubFilter,
    zone_browser_search: String,
    g76: G76UiState,
    g77_g78: G77G78UiState,
    onboarding_catalog: ef_arena_onboarding_quests::OnboardingCatalog,
    onboarding_progress: ef_arena_onboarding_quests::OnboardingProgress,
}

impl Default for WasmArenaController {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmArenaController {
    /// Constructs a fresh controller starting on the Main Menu with Commander rules active.
    #[must_use]
    pub fn new() -> Self {
        Self {
            revision: 1,
            screen: WasmScreen::MainMenu,
            format_id: FormatId::Commander,
            ruleset_override: LobbyRulesetOverride::none(),
            resolver: CardCatalogResolver::default_offline(),
            imported_deck: None,
            compiled_deck: None,
            last_export: None,
            last_import_text: None,
            session: None,
            session_seed: 42,
            selected_deck_id: "astral_express".to_owned(),
            last_bot_steps: 0,
            multiplayer: MultiplayerHookState {
                status: MultiplayerStatus::Disconnected,
                url: None,
                detail: "Offline solo mode ready. Connect to a WebSocket gateway for pod play."
                    .to_owned(),
            },
            last_status: "ready".to_owned(),
            next_toast_id: 1,
            toasts: Vec::new(),
            explainer: MechanicExplainer::new(),
            explain_depth: ExplainDepth::Standard,
            inspected_card_id: None,
            hovered_card_id: None,
            glossary_query: String::new(),
            phase_rail: PhaseRailState::new(1, 0, 0, PhaseRailStep::Main1),
            emotes: EmoteWheelController::default(),
            emote_clock_ms: 0,
            last_emote_notice: None,
            priority_prefs: PriorityPreferences::default(),
            last_auto_passed_count: 0,
            last_auto_pass_reason: None,
            search_catalog: default_search_catalog(),
            card_search_query: String::new(),
            vault_decks: default_vault_decks(),
            selected_vault_deck_id: "astral_express".to_owned(),
            goldfish_seed: 2026,
            goldfish_mulligans: 0,
            goldfish_kept: false,
            goldfish_drawn: false,
            cosmetics_catalog: CosmeticsCatalog::canonical(),
            selected_sleeve_id: DEFAULT_SLEEVE_ID.to_owned(),
            selected_playmat_id: DEFAULT_PLAYMAT_ID.to_owned(),
            zone_browser_open: false,
            zone_browser_zone: BrowsableZone::Graveyard,
            zone_browser_seat_filter: None,
            zone_browser_exile_sub: ExileSubFilter::All,
            zone_browser_search: String::new(),
            g76: G76UiState::default(),
            g77_g78: G77G78UiState::default(),
            onboarding_catalog: ef_arena_onboarding_quests::default_onboarding_catalog(),
            onboarding_progress: ef_arena_onboarding_quests::OnboardingProgress::new(
                "trailblazer.web",
            ),
        }
    }

    /// Parses and executes a JSON-encoded [`WasmCommand`], returning the full JSON [`WasmSnapshot`].
    pub fn handle_command_json(&mut self, raw_json: &str) -> String {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw_json)
            && let Some(cmd_name) = value.get("cmd").and_then(serde_json::Value::as_str)
        {
            if cmd_name == "load_combat_stack_showcase" {
                let seed = value
                    .get("payload")
                    .and_then(|p| p.get("seed"))
                    .and_then(serde_json::Value::as_u64)
                    .or_else(|| value.get("seed").and_then(serde_json::Value::as_u64))
                    .unwrap_or(ef_commander_live_session::SHOWCASE_SEED);
                match self.load_combat_stack_showcase(seed) {
                    Ok(status) => {
                        self.last_status = status;
                    }
                    Err(err) => {
                        self.record_error(err);
                    }
                }
                self.revision = self.revision.saturating_add(1);
                return self.snapshot_json();
            }
            if cmd_name == "load_precon" {
                let precon_id = value
                    .get("payload")
                    .and_then(|p| p.get("precon_id"))
                    .and_then(serde_json::Value::as_str)
                    .or_else(|| value.get("precon_id").and_then(serde_json::Value::as_str));
                let precon_idx = value
                    .get("payload")
                    .and_then(|p| p.get("index"))
                    .and_then(serde_json::Value::as_u64)
                    .or_else(|| value.get("index").and_then(serde_json::Value::as_u64));
                let outcome = if let Some(id) = precon_id {
                    self.load_precon(id)
                } else if let Some(idx) = precon_idx {
                    usize::try_from(idx)
                        .map_err(|err| {
                            WasmError::Rejected(format!("invalid precon index {idx}: {err}"))
                        })
                        .and_then(|i| self.load_precon_by_index(i))
                } else {
                    Err(WasmError::Rejected(
                        "missing precon_id or index for load_precon".to_owned(),
                    ))
                };
                match outcome {
                    Ok(status) => {
                        self.last_status = status;
                    }
                    Err(err) => {
                        self.record_error(err);
                    }
                }
                self.revision = self.revision.saturating_add(1);
                return self.snapshot_json();
            }
        }
        match serde_json::from_str::<WasmCommand>(raw_json) {
            Ok(cmd) => self.handle_command(cmd),
            Err(err) => {
                self.record_error(WasmError::InvalidCommandJson(err.to_string()));
                self.snapshot()
            }
        };
        self.snapshot_json()
    }

    /// Loads a genuine rules-backed mid-combat + active-stack 4-player Commander showcase
    /// session into the tabletop view without altering `targeting_arrows_enabled`.
    pub fn load_combat_stack_showcase(&mut self, seed: u64) -> Result<String, WasmError> {
        let session = CommanderLiveSession::new_mid_combat_stack_showcase(seed)
            .map_err(|err| WasmError::Rejected(format!("failed to load showcase: {err}")))?;
        let turn = session.turn_number();
        let step = crate::arena_features::phase_to_rail_step(session.phase());
        let attackers = session.engine().state.current_attackers.len();
        let blockers = session.engine().state.current_blockers.len();
        let stack_len = session.engine().state.game.stack.len();
        self.session = Some(session);
        self.session_seed = seed;
        self.selected_deck_id = "astral_express".to_owned();
        self.last_bot_steps = 0;
        self.last_auto_passed_count = 0;
        self.last_auto_pass_reason = None;
        self.inspected_card_id = None;
        self.hovered_card_id = None;
        self.zone_browser_open = false;
        self.zone_browser_search.clear();
        self.phase_rail = PhaseRailState::new(turn, 0, 0, step);
        self.screen = WasmScreen::Tabletop;
        self.push_toast(
            ToastLevel::Success,
            format!(
                "Loaded mid-combat showcase: {attackers} attacker(s), {blockers} blocker(s), {stack_len} stack spell(s)."
            ),
        );
        Ok("combat_stack_showcase_loaded".to_owned())
    }

    /// Loads one of the six strictly legal 100-card Commander archetype precons by index (`0..=5`).
    pub fn load_precon_by_index(&mut self, index: usize) -> Result<String, WasmError> {
        let precons = commander_archetype_precons();
        let spec = precons
            .get(index)
            .ok_or_else(|| WasmError::Rejected(format!("unknown precon index: {index}")))?;
        self.apply_precon_spec(spec)
    }

    /// Loads one of the six strictly legal 100-card Commander archetype precons by `archetype_id`
    /// or short commander alias (`ur_dragon`, `atraxa`, `raffine`, `muldrotha`, `isshin`, `korvold`).
    pub fn load_precon(&mut self, selector: &str) -> Result<String, WasmError> {
        let key = selector.trim().to_ascii_lowercase();
        let precons = commander_archetype_precons();
        let spec = precons
            .iter()
            .find(|p| p.archetype_id == key || p.archetype_id.contains(&key))
            .ok_or_else(|| WasmError::Rejected(format!("unknown precon_id: {selector}")))?;
        self.apply_precon_spec(spec)
    }

    fn apply_precon_spec(
        &mut self,
        spec: &ef_commander_deck_compiler::ArchetypePreconSpec,
    ) -> Result<String, WasmError> {
        let strict_opts = CompilerOptions {
            unknown_card_policy: UnknownCardPolicy::Strict,
            allow_illegal_output: false,
            ..CompilerOptions::default()
        };
        let compiled = compile_commander_deck(&spec.input, &self.resolver, &strict_opts)
            .map_err(|err| WasmError::Rejected(format!("precon failed strict compile: {err}")))?;
        if !compiled.legality.is_legal {
            return Err(WasmError::Rejected(format!(
                "precon {} is not strictly legal",
                spec.archetype_id
            )));
        }

        let mut lines =
            Vec::with_capacity(spec.input.commanders.len() + spec.input.mainboard.len() + 6);
        lines.push(format!("Name: {}", spec.display_name));
        lines.push("COMMANDER:".to_owned());
        for c in &spec.input.commanders {
            lines.push(format!("{} {}", c.quantity, c.name));
        }
        lines.push(String::new());
        lines.push("DECK:".to_owned());
        for c in &spec.input.mainboard {
            lines.push(format!("{} {}", c.quantity, c.name));
        }
        let raw_text = lines.join("\n");
        let imported = import_raw_decklist(&raw_text, Some("moxfield_text"))?;
        let total = imported
            .commanders
            .iter()
            .chain(&imported.companions)
            .chain(&imported.mainboard)
            .chain(&imported.sideboard)
            .fold(0_u32, |acc, e| acc.saturating_add(e.quantity));

        self.format_id = FormatId::Commander;
        self.ruleset_override = LobbyRulesetOverride::none();
        self.imported_deck = Some(imported);
        self.compiled_deck = Some(compiled);
        self.last_export = None;
        self.last_import_text = Some(raw_text);
        self.screen = WasmScreen::Deckbuilder;
        self.push_toast(
            ToastLevel::Success,
            format!(
                "Loaded precon {} ({total}/100, {}).",
                spec.display_name, spec.color_identity
            ),
        );
        Ok(format!("precon_loaded:{}", spec.archetype_id))
    }

    /// Executes a typed [`WasmCommand`] and returns the updated [`WasmSnapshot`].
    pub fn handle_command(&mut self, command: WasmCommand) -> WasmSnapshot {
        let outcome = self.execute_command(command);
        match outcome {
            Ok(status) => {
                self.last_status = status;
            }
            Err(err) => {
                self.record_error(err);
            }
        }
        self.revision = self.revision.saturating_add(1);
        self.snapshot()
    }

    /// Records an external bridge error (such as invalid UTF-8) as a toast notification.
    pub fn record_external_error(&mut self, message: String) {
        self.record_error(WasmError::InvalidCommandJson(message));
        self.revision = self.revision.saturating_add(1);
    }

    /// Builds the complete current [`WasmSnapshot`].
    #[must_use]
    pub fn snapshot(&self) -> WasmSnapshot {
        let rule0 = build_rule0_summary(self.format_id, &self.ruleset_override)
            .map(|(_, summary)| summary)
            .unwrap_or_else(|_| crate::protocol::Rule0Summary {
                format_id: self.format_id,
                format_slug: self.format_id.slug().to_owned(),
                format_label: self.format_id.display_name().to_owned(),
                effective_ruleset_hash: 0,
                active_override: self.ruleset_override.clone(),
                diffs: Vec::new(),
                has_overrides: false,
            });

        let tabletop = self.session.as_ref().and_then(|session| {
            project_tabletop(
                session,
                self.session_seed,
                &self.selected_deck_id,
                self.last_bot_steps,
                &self.explainer,
                self.explain_depth,
                self.hovered_card_id,
            )
            .ok()
        });

        let inspected_card = self.inspected_card_id.and_then(|card_id| {
            let snap = &tabletop.as_ref()?.snapshot;
            build_inspected_card_view(snap, card_id, &self.explainer, self.explain_depth)
        });
        let glossary_total_count = self.explainer.entries().len();
        let glossary_results = self.explainer.search_mechanics(&self.glossary_query);
        let phase_rail =
            build_phase_rail_view(&self.phase_rail, tabletop.as_ref().map(|t| &t.snapshot), 0);
        let mut emotes_clone = self.emotes.clone();
        let emote_wheel = build_emote_wheel_view(
            &mut emotes_clone,
            0,
            self.emote_clock_ms,
            self.last_emote_notice.as_deref(),
        );
        let tabletop_snap = tabletop.as_ref().map(|t| &t.snapshot);
        let priority_controls = build_priority_controls_view(
            &self.priority_prefs,
            &self.phase_rail,
            tabletop_snap,
            self.last_auto_passed_count,
            self.last_auto_pass_reason.as_deref(),
        );
        let stack_tower = build_stack_tower_view(tabletop_snap);
        let card_search = run_card_search(&self.search_catalog, &self.card_search_query);
        let deck_vault = build_deck_vault_view(
            &self.vault_decks,
            &self.selected_vault_deck_id,
            self.goldfish_seed,
            self.goldfish_mulligans,
            self.goldfish_kept,
            self.goldfish_drawn,
        );
        let cosmetics = build_cosmetics_view(
            &self.cosmetics_catalog,
            &self.selected_sleeve_id,
            &self.selected_playmat_id,
        );
        let zone_browser = build_zone_browser_modal_view(
            tabletop_snap,
            self.zone_browser_open,
            self.zone_browser_zone,
            self.zone_browser_seat_filter,
            self.zone_browser_exile_sub,
            &self.zone_browser_search,
        );
        let full_control = matches!(
            self.priority_prefs.mode(),
            PriorityHoldMode::HoldFullControl | PriorityHoldMode::FullControlThisPhase
        );
        let auto_tapper = build_auto_tapper_preview_view(full_control);
        let targeting_overlay = build_live_targeting_overlay_view(
            self.g76.targeting_arrows_enabled,
            "wasm-tabletop",
            tabletop_snap,
        );
        let onboarding = build_onboarding_view(
            &self.onboarding_catalog,
            &self.onboarding_progress,
            self.g76.onboarding_skipped,
        );
        let synergy = crate::arena_features::build_synergy_panel_view(&self.g77_g78.synergy_report);
        let profile = crate::arena_features::build_profile_panel_view(
            &self.g77_g78.profile,
            self.g77_g78.profile_mode_filter,
        );
        let shortcuts_a11y = crate::arena_features::build_shortcuts_a11y_panel_view(
            &self.g77_g78.shortcuts_a11y,
            self.g77_g78.colorblind_mode,
        );
        let share_diff = crate::arena_features::build_share_diff_panel_view(
            &self.g77_g78.share_diff,
            self.g77_g78.share_crc_verified,
        );
        let table_chat = crate::arena_features::build_table_chat_panel_view(
            &self.g77_g78.chat_log,
            self.g77_g78.chat_viewer,
        );
        let stem_mixer =
            crate::arena_features::build_stem_mixer_panel_view(&self.g77_g78.stem_mixer);

        WasmSnapshot {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            revision: self.revision,
            screen: self.screen,
            deck_formats: all_deck_format_options(),
            format_rules: all_format_rule_options(),
            starter_decks: all_starter_deck_options(),
            rule0,
            deckbuilder: build_deckbuilder_snapshot(
                self.imported_deck.as_ref(),
                self.compiled_deck.as_ref(),
                self.last_export.as_ref(),
                self.last_import_text.as_deref(),
            ),
            tabletop,
            multiplayer: self.multiplayer.clone(),
            last_status: self.last_status.clone(),
            toasts: self.toasts.clone(),
            explain_depth: self.explain_depth,
            inspected_card,
            glossary_query: self.glossary_query.clone(),
            glossary_total_count,
            glossary_results,
            phase_rail,
            emote_wheel,
            priority_controls,
            stack_tower,
            card_search,
            deck_vault,
            cosmetics,
            zone_browser,
            auto_tapper,
            targeting_overlay,
            onboarding,
            synergy,
            profile,
            shortcuts_a11y,
            share_diff,
            table_chat,
            stem_mixer,
        }
    }

    /// Serializes the current [`WasmSnapshot`] to JSON.
    #[must_use]
    pub fn snapshot_json(&self) -> String {
        serde_json::to_string(&self.snapshot()).unwrap_or_else(|err| {
            serde_json::json!({
                "version": env!("CARGO_PKG_VERSION"),
                "last_status": format!("serialization_error: {}", scrub_ascii_text(&err.to_string())),
            })
            .to_string()
        })
    }

    fn execute_command(&mut self, command: WasmCommand) -> Result<String, WasmError> {
        match command {
            WasmCommand::Navigate(target) => {
                self.screen = target;
                Ok(format!("navigated:{}", target.slug()))
            }
            WasmCommand::StartSoloCommander {
                player_name,
                deck_id,
                bot_count,
                seed,
            } => {
                let (session, resolved_deck_id) =
                    start_solo_session(&player_name, &deck_id, bot_count, seed)?;
                let seat_count = session.seat_ids().len();
                self.session = Some(session);
                self.session_seed = seed;
                self.selected_deck_id = resolved_deck_id;
                self.last_bot_steps = 0;
                self.last_auto_passed_count = 0;
                self.last_auto_pass_reason = None;
                self.inspected_card_id = None;
                self.hovered_card_id = None;
                self.zone_browser_open = false;
                self.zone_browser_search.clear();
                self.phase_rail = PhaseRailState::new(1, 0, 0, PhaseRailStep::Main1);
                self.screen = WasmScreen::Tabletop;
                self.push_toast(
                    ToastLevel::Success,
                    format!("Started {seat_count}-player Commander pod (seed {seed})."),
                );
                Ok("match_started".to_owned())
            }
            WasmCommand::ImportDecklist {
                raw_text,
                format_hint,
            } => {
                let imported = import_raw_decklist(&raw_text, format_hint.as_deref())?;
                let fmt_slug = imported.source_format.as_str().to_owned();
                let confidence = imported.detected_confidence;
                let compiled = compile_imported_for_ui(
                    &imported,
                    self.format_id,
                    &self.ruleset_override,
                    &self.resolver,
                )?;
                let total = imported
                    .commanders
                    .iter()
                    .chain(&imported.companions)
                    .chain(&imported.mainboard)
                    .chain(&imported.sideboard)
                    .fold(0_u32, |acc, e| acc.saturating_add(e.quantity));
                let is_legal = compiled.legality.is_legal;
                self.imported_deck = Some(imported);
                self.compiled_deck = Some(compiled);
                self.last_export = None;
                self.last_import_text = Some(raw_text);
                self.screen = WasmScreen::Deckbuilder;
                self.push_toast(
                    if is_legal {
                        ToastLevel::Success
                    } else {
                        ToastLevel::Warning
                    },
                    format!("Imported {total} card(s) as {fmt_slug} ({confidence}% confidence)."),
                );
                Ok(format!("imported:{fmt_slug}"))
            }
            WasmCommand::LoadSampleDecklist { format } => {
                let fmt = parse_decklist_format(&format)
                    .ok_or_else(|| WasmError::UnknownDecklistFormat(format.clone()))?;
                let raw = sample_decklist_for(fmt);
                let imported = import_raw_decklist(raw, Some(fmt.as_str()))?;
                let compiled = compile_imported_for_ui(
                    &imported,
                    self.format_id,
                    &self.ruleset_override,
                    &self.resolver,
                )?;
                self.imported_deck = Some(imported);
                self.compiled_deck = Some(compiled);
                self.last_export = None;
                self.last_import_text = Some(raw.to_owned());
                self.screen = WasmScreen::Deckbuilder;
                self.push_toast(
                    ToastLevel::Info,
                    format!("Loaded {} sample decklist.", fmt.as_str()),
                );
                Ok(format!("sample_loaded:{}", fmt.as_str()))
            }
            WasmCommand::ExportDecklist { format } => {
                let deck = self
                    .imported_deck
                    .as_ref()
                    .ok_or(WasmError::NoActiveDecklist)?;
                let exported = export_imported_decklist(deck, &format)?;
                let slug = exported.format_slug.clone();
                self.last_export = Some(exported);
                self.push_toast(ToastLevel::Success, format!("Exported decklist as {slug}."));
                Ok(format!("exported:{slug}"))
            }
            WasmCommand::ToggleFormat(format_raw) => {
                let fmt = parse_format_id(&format_raw)
                    .ok_or_else(|| WasmError::UnknownFormat(format_raw.clone()))?;
                let _ = build_rule0_summary(fmt, &self.ruleset_override)?;
                self.format_id = fmt;
                self.recompile_active_deck()?;
                self.push_toast(
                    ToastLevel::Info,
                    format!("Switched active format to {}.", fmt.display_name()),
                );
                Ok(format!("format:{}", fmt.slug()))
            }
            WasmCommand::ApplyRule0Override(value) => {
                let parsed: LobbyRulesetOverride = serde_json::from_value(value)
                    .map_err(|err| WasmError::InvalidRule0Override(err.to_string()))?;
                let _ = build_rule0_summary(self.format_id, &parsed)?;
                self.ruleset_override = parsed;
                self.recompile_active_deck()?;
                self.push_toast(
                    ToastLevel::Info,
                    "Applied Lobby Admin Rule-0 override.".to_owned(),
                );
                Ok("rule0_applied".to_owned())
            }
            WasmCommand::ResetRule0Overrides => {
                self.ruleset_override = LobbyRulesetOverride::none();
                self.recompile_active_deck()?;
                self.push_toast(
                    ToastLevel::Info,
                    "Reset Rule-0 overrides to strict format defaults.".to_owned(),
                );
                Ok("rule0_reset".to_owned())
            }
            WasmCommand::GameAction(value) => {
                let action: WasmGameAction = serde_json::from_value(value)
                    .map_err(|err| WasmError::InvalidGameAction(err.to_string()))?;
                let should_auto_pass_after = matches!(
                    action,
                    WasmGameAction::PassPriority | WasmGameAction::AdvanceBotTurns { .. }
                );
                let session = self.session.as_mut().ok_or(WasmError::NoActiveMatch)?;
                let (mut summary, mut bot_steps) = apply_game_action(session, action)?;
                if should_auto_pass_after && session.session_phase() == SessionPhase::ActiveGame {
                    let (auto_passed, extra_bots, reason) = run_smart_auto_pass_loop(
                        session,
                        &self.priority_prefs,
                        &self.phase_rail,
                        MAX_SMART_AUTO_PASSES,
                    );
                    self.last_auto_passed_count = auto_passed as u32;
                    self.last_auto_pass_reason = reason.clone();
                    bot_steps = bot_steps.saturating_add(extra_bots);
                    if let Some(msg) = reason {
                        summary = format!("{summary} - {msg}");
                    }
                } else {
                    self.last_auto_passed_count = 0;
                    self.last_auto_pass_reason = None;
                }
                self.last_bot_steps = bot_steps;
                let human_eliminated = session
                    .engine()
                    .state
                    .game
                    .players
                    .get(&PlayerId(0))
                    .is_some_and(|p| p.status != PlayerStatus::Active);
                if matches!(session.session_phase(), SessionPhase::GameOver { .. })
                    || human_eliminated
                {
                    self.screen = WasmScreen::MatchSummary;
                }
                self.push_toast(ToastLevel::Success, summary.clone());
                Ok(summary)
            }
            WasmCommand::ConnectWebSocket { url } => {
                let normalized = crate::web_runtime_polish::normalize_ws_gateway_url(&url)?;
                self.multiplayer = MultiplayerHookState {
                    status: MultiplayerStatus::Ready,
                    url: Some(normalized.clone()),
                    detail: format!(
                        "WebSocket gateway hook ready for {normalized} (transport attached by browser)."
                    ),
                };
                self.screen = WasmScreen::Lobby;
                self.push_toast(
                    ToastLevel::Info,
                    format!("Multiplayer gateway hook prepared: {normalized}"),
                );
                Ok("ws_ready".to_owned())
            }
            WasmCommand::DisconnectWebSocket => {
                self.multiplayer = MultiplayerHookState {
                    status: MultiplayerStatus::Disconnected,
                    url: None,
                    detail: "Disconnected from multiplayer gateway.".to_owned(),
                };
                self.push_toast(
                    ToastLevel::Info,
                    "Multiplayer gateway disconnected.".to_owned(),
                );
                Ok("ws_disconnected".to_owned())
            }
            WasmCommand::InspectCard { card_id, depth } => {
                let session = self.session.as_ref().ok_or(WasmError::NoActiveMatch)?;
                if let Some(new_depth) = depth {
                    self.explain_depth = new_depth;
                }
                let snap = session
                    .snapshot_for(PlayerId(0))
                    .map_err(|err| WasmError::Rejected(err.message()))?;
                if crate::card_ui::find_visible_card(&snap, card_id).is_none() {
                    return Err(WasmError::CardNotVisible(card_id.0));
                }
                self.inspected_card_id = Some(card_id);
                Ok(format!("inspected:{}", card_id.0))
            }
            WasmCommand::CloseInspector => {
                self.inspected_card_id = None;
                Ok("inspector_closed".to_owned())
            }
            WasmCommand::SetExplainDepth(depth) => {
                self.explain_depth = depth;
                Ok(format!("depth:{}", depth.label()))
            }
            WasmCommand::SearchGlossary { query } => {
                let count = self.explainer.search_mechanics(&query).len();
                self.glossary_query = query;
                Ok(format!("glossary_matches:{count}"))
            }
            WasmCommand::HoverHandCard { card_id } => {
                self.hovered_card_id = card_id;
                match card_id {
                    Some(id) => Ok(format!("hovered:{}", id.0)),
                    None => Ok("hover_cleared".to_owned()),
                }
            }
            WasmCommand::ClearToasts => {
                self.toasts.clear();
                Ok("toasts_cleared".to_owned())
            }
            WasmCommand::TogglePhaseStop { step } => {
                let parsed = parse_phase_rail_step(&step).ok_or_else(|| {
                    WasmError::Rejected(format!("unknown phase rail step `{step}`"))
                })?;
                let enabled = toggle_phase_stop_pin(&mut self.phase_rail, 0, parsed);
                let label = rail_step_display_label(parsed);
                self.push_toast(
                    ToastLevel::Info,
                    if enabled {
                        format!("Stop pinned on {label}.")
                    } else {
                        format!("Stop cleared on {label}.")
                    },
                );
                Ok(format!(
                    "phase_stop:{}:{}",
                    parsed.short_label().to_ascii_lowercase(),
                    if enabled { "on" } else { "off" }
                ))
            }
            WasmCommand::SendEmote { emote, now_ms } => {
                let kind = parse_emote_kind(&emote)
                    .ok_or_else(|| WasmError::Rejected(format!("unknown emote `{emote}`")))?;
                let ts = now_ms.unwrap_or(self.emote_clock_ms);
                self.emote_clock_ms = self.emote_clock_ms.max(ts);
                match dispatch_wheel_emote(&mut self.emotes, 0, kind, ts) {
                    EmoteDispatchOutcome::Displayed(ev) => {
                        self.last_emote_notice = None;
                        if let Some(session) = self.session.as_mut() {
                            let _ = session.submit_command(
                                PlayerId(0),
                                ClientCommand::ChatEmote {
                                    emote_id: kind.code().to_owned(),
                                    message: ev.text.clone(),
                                },
                            );
                        }
                        self.push_toast(ToastLevel::Info, format!("Emote: \"{}\"", ev.text));
                        Ok(format!("emote:{}", kind.code()))
                    }
                    EmoteDispatchOutcome::RateLimited { retry_after_ms } => {
                        let secs = (retry_after_ms as f64) / 1000.0;
                        let notice = format!(
                            "Emote throttled (max 3 per 10s). Wait {secs:.1}s before sending another."
                        );
                        self.last_emote_notice = Some(notice.clone());
                        self.push_toast(ToastLevel::Warning, notice);
                        Ok(format!("emote_rate_limited:{retry_after_ms}"))
                    }
                    EmoteDispatchOutcome::MutedByViewer => {
                        let notice = "Emote muted by viewer preferences.".to_owned();
                        self.last_emote_notice = Some(notice.clone());
                        self.push_toast(ToastLevel::Info, notice);
                        Ok("emote_muted".to_owned())
                    }
                }
            }
            WasmCommand::AttackAllLegal { defender_seat } => {
                let session = self.session.as_mut().ok_or(WasmError::NoActiveMatch)?;
                let snap = session
                    .snapshot_for(PlayerId(0))
                    .map_err(|err| WasmError::Rejected(err.message()))?;
                let target = defender_seat
                    .map(PlayerId)
                    .or_else(|| default_opponent_seat(&snap, PlayerId(0)))
                    .ok_or_else(|| {
                        WasmError::Rejected("no living opponent available to attack".to_owned())
                    })?;
                let declarations = build_attack_all_declarations(&snap, PlayerId(0), target);
                let count = declarations.len();
                if count == 0 {
                    return Err(WasmError::Rejected(
                        "no legal attackers are available right now".to_owned(),
                    ));
                }
                let (mut summary, mut bot_steps) =
                    apply_game_action(session, WasmGameAction::DeclareAttackers { declarations })?;
                if session.session_phase() == SessionPhase::ActiveGame {
                    let (auto_passed, extra_bots, reason) = run_smart_auto_pass_loop(
                        session,
                        &self.priority_prefs,
                        &self.phase_rail,
                        MAX_SMART_AUTO_PASSES,
                    );
                    self.last_auto_passed_count = auto_passed as u32;
                    self.last_auto_pass_reason = reason.clone();
                    bot_steps = bot_steps.saturating_add(extra_bots);
                    if let Some(msg) = reason {
                        summary = format!("{summary} - {msg}");
                    }
                }
                self.last_bot_steps = bot_steps;
                self.push_toast(
                    ToastLevel::Success,
                    format!("Attack All ({count}): {summary}"),
                );
                Ok(format!("attack_all:{count}"))
            }
            WasmCommand::ToggleAutoPassNoMoves => {
                let enabled = self.priority_prefs.toggle_auto_pass_when_no_legal_moves();
                if enabled && let Some(session) = self.session.as_mut() {
                    let (auto_passed, extra_bots, reason) = run_smart_auto_pass_loop(
                        session,
                        &self.priority_prefs,
                        &self.phase_rail,
                        MAX_SMART_AUTO_PASSES,
                    );
                    self.last_auto_passed_count = auto_passed as u32;
                    self.last_auto_pass_reason = reason.clone();
                    self.last_bot_steps = self.last_bot_steps.saturating_add(extra_bots);
                    if let Some(msg) = reason {
                        self.push_toast(ToastLevel::Info, msg);
                    }
                }
                self.push_toast(
                    ToastLevel::Info,
                    if enabled {
                        "Auto-Pass (no legal moves): ON".to_owned()
                    } else {
                        "Auto-Pass (no legal moves): OFF".to_owned()
                    },
                );
                Ok(format!(
                    "auto_pass_no_moves:{}",
                    if enabled { "on" } else { "off" }
                ))
            }
            WasmCommand::ToggleFullControl => {
                let next_full = !matches!(
                    self.priority_prefs.mode(),
                    PriorityHoldMode::HoldFullControl | PriorityHoldMode::FullControlThisPhase
                );
                self.priority_prefs.set_mode(if next_full {
                    PriorityHoldMode::HoldFullControl
                } else {
                    PriorityHoldMode::Normal
                });
                self.push_toast(
                    ToastLevel::Info,
                    if next_full {
                        "Full Control: ON (holding every priority window)".to_owned()
                    } else {
                        "Full Control: OFF".to_owned()
                    },
                );
                Ok(format!(
                    "full_control:{}",
                    if next_full { "on" } else { "off" }
                ))
            }
            WasmCommand::SearchCards { query } => {
                let res = run_card_search(&self.search_catalog, &query);
                let count = res.match_count;
                let has_err = res.error.is_some();
                self.card_search_query = query;
                if has_err {
                    Ok("card_search:syntax_error".to_owned())
                } else {
                    Ok(format!("card_search:{count}"))
                }
            }
            WasmCommand::SelectVaultDeck { deck_id } => {
                if !self.vault_decks.iter().any(|d| d.id == deck_id) {
                    return Err(WasmError::Rejected(format!(
                        "unknown vault deck `{deck_id}`"
                    )));
                }
                self.selected_vault_deck_id = deck_id.clone();
                self.goldfish_mulligans = 0;
                self.goldfish_kept = false;
                self.goldfish_drawn = true;
                Ok(format!("vault_deck:{deck_id}"))
            }
            WasmCommand::GoldfishDrawHand { seed } => {
                self.goldfish_seed = seed.unwrap_or_else(|| self.goldfish_seed.wrapping_add(1));
                self.goldfish_mulligans = 0;
                self.goldfish_kept = false;
                self.goldfish_drawn = true;
                Ok(format!("goldfish_draw:{}", self.goldfish_seed))
            }
            WasmCommand::GoldfishMulligan => {
                self.goldfish_drawn = true;
                self.goldfish_kept = false;
                self.goldfish_mulligans = self.goldfish_mulligans.saturating_add(1).min(6);
                Ok(format!("goldfish_mulligan:{}", self.goldfish_mulligans))
            }
            WasmCommand::GoldfishKeep => {
                self.goldfish_drawn = true;
                self.goldfish_kept = true;
                Ok(format!("goldfish_keep:{}", self.goldfish_mulligans))
            }
            WasmCommand::SelectSleeve { sleeve_id } => {
                if self.cosmetics_catalog.sleeve(&sleeve_id).is_none() {
                    return Err(WasmError::Rejected(format!("unknown sleeve `{sleeve_id}`")));
                }
                self.selected_sleeve_id = sleeve_id.clone();
                Ok(format!("sleeve:{sleeve_id}"))
            }
            WasmCommand::SelectPlaymat { playmat_id } => {
                if self.cosmetics_catalog.playmat(&playmat_id).is_none() {
                    return Err(WasmError::Rejected(format!(
                        "unknown playmat `{playmat_id}`"
                    )));
                }
                self.selected_playmat_id = playmat_id.clone();
                Ok(format!("playmat:{playmat_id}"))
            }
            WasmCommand::OpenZoneBrowser {
                zone,
                seat_filter,
                exile_sub_filter,
                search_query,
            } => {
                let parsed = parse_browsable_zone(&zone).ok_or_else(|| {
                    WasmError::Rejected(format!("unknown browsable zone `{zone}`"))
                })?;
                self.zone_browser_open = true;
                self.zone_browser_zone = parsed;
                self.zone_browser_seat_filter = seat_filter;
                if let Some(sub) = exile_sub_filter {
                    self.zone_browser_exile_sub = parse_exile_sub_filter(&sub);
                }
                if let Some(q) = search_query {
                    self.zone_browser_search = q;
                }
                Ok(format!("zone_browser:{zone}"))
            }
            WasmCommand::CloseZoneBrowser => {
                self.zone_browser_open = false;
                Ok("zone_browser_closed".to_owned())
            }
            WasmCommand::ToggleTargetingArrows => {
                self.g76.targeting_arrows_enabled = !self.g76.targeting_arrows_enabled;
                Ok(format!(
                    "targeting_arrows:{}",
                    if self.g76.targeting_arrows_enabled {
                        "on"
                    } else {
                        "off"
                    }
                ))
            }
            WasmCommand::CompleteOnboardingLesson { lesson_id } => {
                let safe_id = scrub_ascii_text(&lesson_id);
                self.onboarding_progress
                    .record_lesson_completion(&self.onboarding_catalog, &lesson_id)
                    .map_err(|err| {
                        WasmError::Rejected(format!(
                            "onboarding lesson '{safe_id}' rejected: {err}"
                        ))
                    })?;
                if let Some(challenge) = self
                    .onboarding_catalog
                    .challenges
                    .iter()
                    .find(|c| c.lessons.iter().any(|l| l.lesson_id == lesson_id))
                    && let Some(lesson) =
                        challenge.lessons.iter().find(|l| l.lesson_id == lesson_id)
                {
                    let _ = self
                        .onboarding_progress
                        .claim_reward(&self.onboarding_catalog, &lesson.reward_id);
                }
                Ok(format!("onboarding_lesson:{safe_id}"))
            }
            WasmCommand::ToggleOnboardingSkip => {
                self.g76.onboarding_skipped = !self.g76.onboarding_skipped;
                if self.g76.onboarding_skipped {
                    let _ = self
                        .onboarding_progress
                        .skip_tutorial(&self.onboarding_catalog);
                } else {
                    self.onboarding_progress =
                        ef_arena_onboarding_quests::OnboardingProgress::new("trailblazer.web");
                }
                Ok(format!(
                    "onboarding_skip:{}",
                    if self.g76.onboarding_skipped {
                        "on"
                    } else {
                        "off"
                    }
                ))
            }
            WasmCommand::CycleProfileMode => {
                use ef_match_stats_profile_ux::MatchMode;
                self.g77_g78.profile_mode_filter = match self.g77_g78.profile_mode_filter {
                    None => Some(MatchMode::Commander4p),
                    Some(MatchMode::Commander4p) => Some(MatchMode::Standard),
                    Some(MatchMode::Standard) => Some(MatchMode::Story),
                    Some(_) => None,
                };
                Ok(format!(
                    "profile_mode:{}",
                    self.g77_g78
                        .profile_mode_filter
                        .map_or("all", MatchMode::as_tag)
                ))
            }
            WasmCommand::CycleColorblindMode => {
                use ef_tabletop_shortcuts_a11y::{ColorblindMode, ColorblindPalette};
                let next = match self.g77_g78.colorblind_mode {
                    ColorblindMode::Default => ColorblindMode::Deuteranopia,
                    ColorblindMode::Deuteranopia => ColorblindMode::Protanopia,
                    ColorblindMode::Protanopia => ColorblindMode::Tritanopia,
                    ColorblindMode::Tritanopia => ColorblindMode::HighContrast,
                    ColorblindMode::HighContrast => ColorblindMode::Default,
                };
                self.g77_g78.colorblind_mode = next;
                self.g77_g78.shortcuts_a11y.palette = ColorblindPalette::preset(next);
                Ok(format!("colorblind_mode:{next:?}"))
            }
            WasmCommand::VerifyShareCodes => {
                let ok = ef_deck_share_diff_ux::decode_share_code(
                    &self.g77_g78.share_diff.before_share_code,
                )
                .is_ok()
                    && ef_deck_share_diff_ux::decode_share_code(
                        &self.g77_g78.share_diff.after_share_code,
                    )
                    .is_ok();
                self.g77_g78.share_crc_verified = ok;
                Ok(format!("share_crc_verified:{ok}"))
            }
            WasmCommand::SetChatViewer { seat } => {
                let viewer = seat.and_then(|idx| ef_table_chat_whispers::SeatId::new(idx).ok());
                self.g77_g78.chat_viewer = viewer;
                Ok(format!(
                    "chat_viewer:{}",
                    viewer.map_or_else(|| "spectator".to_owned(), |s| s.index().to_string())
                ))
            }
            WasmCommand::ToggleChatPrivacy => {
                use ef_table_chat_whispers::WhisperPrivacyMode;
                let next = match self.g77_g78.chat_log.config().privacy_mode {
                    WhisperPrivacyMode::StrictHidden => WhisperPrivacyMode::RedactedStub,
                    WhisperPrivacyMode::RedactedStub => WhisperPrivacyMode::StrictHidden,
                };
                self.g77_g78.chat_log.set_privacy_mode(next);
                Ok(format!("chat_privacy:{next:?}"))
            }
            WasmCommand::SendChatCallout { callout } => {
                use ef_table_chat_whispers::{QuickCallout, SEAT_0, SEAT_1};
                let parsed = match callout.as_str() {
                    "truce" => QuickCallout::Truce,
                    "threat" => QuickCallout::Threat,
                    "nice_play" => QuickCallout::NicePlay,
                    "board_wipe_warning" => QuickCallout::BoardWipeWarning,
                    "pay_the_tax" => QuickCallout::PayTheTax,
                    "good_game" => QuickCallout::GoodGame,
                    "hold_priority" => QuickCallout::HoldPriority,
                    _ => QuickCallout::Ready,
                };
                self.g77_g78.chat_tick = self.g77_g78.chat_tick.saturating_add(1);
                let _ = self.g77_g78.chat_log.send_callout(
                    SEAT_0,
                    parsed,
                    Some(SEAT_1),
                    self.g77_g78.chat_tick,
                );
                Ok(format!("chat_callout:{}", parsed.as_str()))
            }
            WasmCommand::ToggleMixerProfile => {
                use ef_stem_mixer_hud::DistributionProfile;
                let next = match self.g77_g78.stem_mixer.distribution_profile() {
                    DistributionProfile::Commercial => DistributionProfile::NonCommercial,
                    DistributionProfile::NonCommercial => DistributionProfile::Commercial,
                };
                self.g77_g78.stem_mixer.set_distribution_profile(next);
                let safe = self.g77_g78.stem_mixer.assert_commercial_safe().is_ok();
                Ok(format!("mixer_profile:{}:safe={safe}", next.as_str()))
            }
            WasmCommand::ToggleMixerInstantSkip => {
                let next = !self.g77_g78.stem_mixer.instant_skip_a11y();
                self.g77_g78.stem_mixer.set_instant_skip_a11y(next);
                Ok(format!("mixer_skip:{next}"))
            }
            WasmCommand::SetMixerPreset { preset } => {
                use ef_stem_mixer_hud::MixerPreset;
                let p = match preset.as_str() {
                    "story_focus" => MixerPreset::StoryFocus,
                    "stream_safe" => MixerPreset::StreamSafe,
                    "late_night" => MixerPreset::LateNight,
                    "sfx_only" => MixerPreset::SfxOnly,
                    _ => MixerPreset::Balanced,
                };
                self.g77_g78.stem_mixer.apply_preset(p);
                Ok(format!("mixer_preset:{}", p.as_str()))
            }
            WasmCommand::ToggleStemMute { channel } => {
                use ef_stem_mixer_hud::StemChannel;
                let ch = match channel.as_str() {
                    "master" => StemChannel::Master,
                    "music" => StemChannel::Music,
                    "ambient" => StemChannel::Ambient,
                    "sfx" => StemChannel::Sfx,
                    "voice" => StemChannel::Voice,
                    "narrator" => StemChannel::Narrator,
                    _ => StemChannel::CardFoley,
                };
                let muted = self.g77_g78.stem_mixer.channel(ch).muted;
                self.g77_g78.stem_mixer.set_muted(ch, !muted);
                Ok(format!("stem_mute:{}:{}", ch.as_str(), !muted))
            }
        }
    }

    fn recompile_active_deck(&mut self) -> Result<(), WasmError> {
        if let Some(imported) = self.imported_deck.as_ref() {
            let compiled = compile_imported_for_ui(
                imported,
                self.format_id,
                &self.ruleset_override,
                &self.resolver,
            )?;
            self.compiled_deck = Some(compiled);
        }
        Ok(())
    }

    fn record_error(&mut self, err: WasmError) {
        let msg = scrub_ascii_text(&err.to_string());
        let coach_tip = explain_error_message(&self.explainer, &msg);
        self.last_status = format!("error: {msg}");
        self.push_toast_with_tip(ToastLevel::Error, msg, coach_tip);
    }

    fn push_toast(&mut self, level: ToastLevel, text: String) {
        self.push_toast_with_tip(level, text, None);
    }

    fn push_toast_with_tip(
        &mut self,
        level: ToastLevel,
        text: String,
        coach_tip: Option<RejectionExplanation>,
    ) {
        let safe_text = scrub_ascii_text(&text);
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.saturating_add(1);
        self.toasts.push(ToastMessage {
            id,
            level,
            text: safe_text,
            coach_tip,
        });
        if self.toasts.len() > MAX_TOASTS {
            let excess = self.toasts.len() - MAX_TOASTS;
            let _ = self.toasts.drain(0..excess);
        }
    }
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
