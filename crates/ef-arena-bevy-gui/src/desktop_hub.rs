//! First-class Desktop Bevy `0.20.1` All-Modes Hub, reusable card layout/rich-text
//! inspector, stacked mechanic explainer popovers, searchable 99-mechanic glossary,
//! arc hand-fan & pre-cast auto-tap preview, smart HSR-personality bot selector, and
//! WCAG AAA accessibility / perf HUD.

use std::collections::BTreeMap;

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::resource::Resource;
use bevy::text::{TextColor, TextFont};
#[allow(deprecated)]
use bevy::ui::Interaction;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, JustifyContent, Node,
    Overflow, PositionType, UiRect, Val, ZIndex,
};
use ef_arena_gui_state::{CardKindFlag, CardZone, GuiCardView, GuiTableView, LegalityStatus};
use ef_card_renderer_core::{
    CardFrameStyle, CardLayoutScene, CardRarity, CardRenderLod, CardRenderModel,
    CounterBadge as RenderCounterBadge, CounterKind as RenderCounterKind, DecklistLegality,
    ManaColor as RenderManaColor, ManaPip as RenderManaPip, PlayableAura, PowerToughnessState,
    compose_card_layout, parse_mana_cost as parse_render_mana_cost,
};
use ef_commander_live_session::DeckId;
use ef_commander_smart_bots::BotPersonality;
use ef_crossplatform_perf_hud::{
    ColorblindPalette, CrossPlatformPerfHud, FrameSample, ManaColor as HudManaColor,
    PlatformCapabilities, RenderQualityTier, build_mana_palette,
};
use ef_divergent_roguelike_session::{DivergentRunSession, NodeKind, RunConfig, WalletMode};
use ef_hsr_story_mode_campaign::session::ChapterAccessState;
use ef_hsr_story_mode_campaign::{PlanetaryChapterId, StoryCampaignSession, StoryNodeKind};
use ef_interactive_tutorial_flow::{
    HintPayload, InteractiveTutorialEngine, PlayerStepCommand, StepOutcome, TutorialChapterId,
};
use ef_lapidary_bevy_ui::{ALL_CUTS, ALL_MINERALS, IntaglioTierPreview, LapidaryBenchState};
use ef_live_settings::{
    CardArtResolution, CardArtSettings, CardArtStylePreference, GameSettingsV1, GpuVramTier,
    GraphicsPreset, HardwarePreset, HardwareProfile, VramStatus, estimate_vram,
};
use ef_mechanic_explainer::{
    CardExplainRequest, CardTooltipStack, ExplainDepth, MechanicCategory, MechanicExplainer,
    RejectionCode, RejectionExplanation, explain_rejection_code,
};
use ef_mtg_rules::PlayerId;
use ef_pvpve_raccoon_mode::{
    BetrayalGuard, DEFAULT_BETRAY_HP_THRESHOLD_PCT, RaccoonRaidSession, SeatId, SeatSetup,
    TrashPandaAgenda,
};
use ef_rich_card_text::{
    LaidOutTextBox, RichCardTypesetter, RichTextSpan, TextBoxConstraints, tokenize_oracle_text,
};
use ef_roguelike_bevy_screens::{ActiveScreen, RoguelikeScreensState, ScreensAction};
use ef_tabletop_hand_layout::{
    AutoTapPreview, CardKind as HandCardKind, CardRole, CastTiming, HandCardInput, HandFanConfig,
    HandFanLayout, HandOrCommandZone, ManaColor as HandManaColor, ManaCost as HandManaCost,
    ManaSource, ManaSourceKind, ManaSourceStatus, SourceUtilityFlag, TargetingRequirement,
    TimingWindow, TurnContext, compute_hand_fan, preview_auto_tap,
};

use crate::arena_polish::{
    ArenaPolishResource, spawn_draft_sealed_panel, spawn_expansion_packs_panel,
    spawn_replay_theater_panel,
};
use crate::g73_suite::{
    ArenaFullSuiteResource, spawn_board_presets_zones_panel, spawn_cosmetics_playmats_panel,
    spawn_deck_vault_goldfish_panel, spawn_matchmaker_ladder_panel, spawn_quests_mastery_panel,
    spawn_sideboard_bo3_panel, spawn_spectator_hud_panel,
};
use crate::g76_ux::{G76UxResource, spawn_color_challenge_panel};
use crate::g77_g78_ux::{
    G77G78UxResource, spawn_deck_share_diff_panel, spawn_profile_replays_panel,
    spawn_shortcuts_a11y_panel, spawn_stem_mixer_panel, spawn_synergy_combos_panel,
    spawn_table_chat_panel,
};
use crate::kinetic_foreground::{
    KineticControlRole, KineticForegroundState, KineticPanelRole, KineticSkewedPanel,
    KineticSpringControl, spawn_kinetic_cutout_backing, spawn_kinetic_ghost_layer,
    spawn_kinetic_slash_plate,
};
use crate::ui::{
    ArenaButtonAction, ArenaButtonStyle, COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD,
    COLOR_CRIMSON, COLOR_EMERALD, COLOR_GOLD, COLOR_PANEL, COLOR_PANEL_ALT, COLOR_SAPPHIRE,
    COLOR_TEAL, COLOR_TEXT, COLOR_TEXT_MUTED, spawn_button, spawn_label,
};

/// Active overlay panel in the Desktop All-Modes Hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DesktopHubTab {
    /// No overlay open (showing normal Main Menu or Live Tabletop).
    #[default]
    None,
    /// 6-chapter Honkai: Star Rail Story Campaign with multi-phase bosses.
    StoryCampaign,
    /// Divergent Universe Star-Map, 3-Card Blessing Draft, Currency Wars Shop & Raccoon Betrayal.
    RoguelikeAndBetrayal,
    /// 5-Chapter Guided Arena Tutorial with Spotlight, Hints & Undo.
    Tutorial,
    /// Searchable 99-mechanic offline Glossary with depth toggle.
    Glossary,
    /// Desktop Ultra/Solari tier, P50/P95/P99 frame profiler & 5 WCAG AAA palettes.
    PerfHud,
    /// 8-player Booster Draft Pod & 6-pack Sealed Pool builder.
    DraftSealed,
    /// Interactive Match Replay Theater scrubber, perspectives & analytics.
    ReplayTheater,
    /// All 7 HSR planetary packs / 8 precons (including EFX DFC, Sagas & Planeswalkers).
    ExpansionPacks,
    /// 12 SVG sleeves, 7 planetary playmats, board pet & 6 card style treatments.
    CosmeticsPlaymats,
    /// Commander Bracket 1-5 pod matchmaker, tournament bracket & Season Elo leaderboard.
    MatchmakerAndLadder,
    /// Deck Vault CRUD, Bracket 1-5 estimator, Goldfish mulligans & ownership gap check.
    DeckVaultAndGoldfish,
    /// Daily/Weekly Quests, 50-level Trailblaze Mastery track & 18 Achievements.
    QuestsMastery,
    /// Best-of-3 sideboard swaps, undo/reset, Companion re-check, 120s timer & Play/Draw.
    SideboardBo3,
    /// 5 camera/board layout presets, seat-redacted Zone Browser & 500-token grouping.
    BoardPresetsAndZones,
    /// Broadcast win-probability bar, top-deck odds ticker, anti-snipe delay & bookmarks.
    SpectatorHud,
    /// 5-Color Challenge & HSR Trailblazer guided onboarding with 0 ms skip toggle.
    ColorChallenge,
    /// Commander synergy graph, combos, near-misses, dead cards & Bracket 1-5 diagnostics.
    SynergyAndCombos,
    /// Pure-integer player profile, commander leaderboard & verified `.efreplay` launcher.
    ProfileAndReplays,
    /// Rebindable keyboard shortcuts, 8-wedge radial menu, WCAG contrast & screen reader queue.
    ShortcutsAndA11y,
    /// Deterministic `EFDECK1:` share codes, CRC-32 validation & decklist import diff viewer.
    DeckShareAndDiff,
    /// Bounded 4-player table chat, political callouts & strictly redacted whispers/alliances.
    TableChatAndWhispers,
    /// Live 7-stem HOYO-MiX & Voicebox mixer with fail-closed Commercial fallback gate.
    AudioStemMixer,
}

/// Bevy `Resource` owning all first-class Desktop Mode Hub state, rich card tools,
/// mechanic explainer, tutorial engine, roguelike/raid sessions, and perf/a11y HUD.
#[allow(clippy::struct_excessive_bools)]
#[derive(Resource)]
pub struct DesktopModeHubResource {
    /// Currently visible mode hub overlay tab.
    pub active_tab: DesktopHubTab,
    /// Authoritative 6-chapter HSR Story Campaign session.
    pub story: StoryCampaignSession,
    /// Authoritative Divergent Universe roguelike + Co-op Raccoon Betrayal screen controller.
    pub roguelike: RoguelikeScreensState,
    /// Authoritative 5-chapter guided tutorial engine.
    pub tutorial: InteractiveTutorialEngine,
    /// Last tutorial hint returned by [`InteractiveTutorialEngine::request_hint`].
    pub last_tutorial_hint: Option<HintPayload>,
    /// Selected HSR AI bot personality for solo Commander pods.
    pub selected_bot_personality: BotPersonality,
    /// Desktop-first perf profiler, render-tier negotiator & WCAG AAA accessibility HUD.
    pub perf_hud: CrossPlatformPerfHud,
    /// Offline 99-mechanic explainer & glossary engine.
    pub explainer: MechanicExplainer,
    /// Active verbosity depth for hover tooltips & glossary entries.
    pub explain_depth: ExplainDepth,
    /// Active category filter in the 99-mechanic glossary overlay (`None` = All).
    pub glossary_category: Option<MechanicCategory>,
    /// Active search query in the 99-mechanic glossary overlay.
    pub glossary_query: String,
    /// Currently hovered/previewed hand card ID for Arc Hand-Fan & Pre-Cast Auto-Tap preview.
    pub hovered_hand_card_id: Option<u64>,
    /// Object IDs of battlefield lands/sources highlighted to tap before casting.
    pub auto_tap_highlight_ids: Vec<u64>,
    /// Most recent pre-cast auto-tap preview summary.
    pub last_auto_tap_preview: Option<AutoTapPreview>,
    /// Most recent arc hand-fan layout computed for the local player's hand.
    pub last_hand_fan: Option<HandFanLayout>,
    /// Most recent plain-English "Why Can't I Play This?" coach tip attached to a rules error.
    pub last_coach_tip: Option<RejectionExplanation>,
    /// Last status/toast message emitted inside the mode hub.
    pub hub_status_message: Option<String>,
    /// Selected Story chapter number (`1..=6`) for browsing.
    pub selected_story_chapter: u8,
    /// Active `CardRenderModel` digest cache for the currently inspected card.
    pub last_inspector_scene_digest: Option<u64>,
    /// Whether the collapsible Tabletop Tools/Debug drawer is open (default `false`).
    pub tabletop_drawer_open: bool,
    /// Whether the floating Tabletop Card Inspector drawer is open (default `false`).
    pub tabletop_inspector_open: bool,
    /// Whether the floating Tabletop Action Log drawer is open (default `false`).
    pub tabletop_log_open: bool,
    /// Whether the Tabletop phase/hover quick-help tooltip strip is open (default `false`).
    pub tabletop_quick_help_open: bool,
    /// Zero-restart local card-art style, resolution, and cache budget settings.
    pub card_art_settings: CardArtSettings,
}

impl Default for DesktopModeHubResource {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopModeHubResource {
    /// Creates a fresh Desktop Mode Hub initialized with all 6 Story chapters,
    /// Divergent Universe + Raccoon Raid, 5-chapter Tutorial, 99-mechanic Glossary,
    /// Desktop Ultra RTX 4090 Perf HUD, and smart HSR-personality bots.
    #[must_use]
    pub fn new() -> Self {
        let story = StoryCampaignSession::new("stelle-desktop")
            .expect("bundled planetary story packs must load cleanly");

        let run_cfg = RunConfig::coop(
            0xD35C_0065_u64,
            vec![
                (PlayerId(1), "Stelle".to_owned(), DeckId::BelobogCitadel),
                (PlayerId(2), "March 7th".to_owned(), DeckId::XianzhouLuofu),
            ],
            WalletMode::Individual,
        );
        let run = DivergentRunSession::new(run_cfg).expect("default roguelike run config valid");

        let raid_setups = vec![
            SeatSetup {
                seat: SeatId(0),
                name: "Stelle".to_owned(),
                max_hp: 40,
                starting_fragments: 10,
                agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                    hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
                },
            },
            SeatSetup {
                seat: SeatId(1),
                name: "March 7th".to_owned(),
                max_hp: 40,
                starting_fragments: 10,
                agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
            },
            SeatSetup {
                seat: SeatId(2),
                name: "Dan Heng".to_owned(),
                max_hp: 40,
                starting_fragments: 10,
                agenda: TrashPandaAgenda::DealKillingBlowToBoss,
            },
            SeatSetup {
                seat: SeatId(3),
                name: "Silver Wolf".to_owned(),
                max_hp: 40,
                starting_fragments: 10,
                agenda: TrashPandaAgenda::HoardCurios { target: 2 },
            },
        ];
        let raid = RaccoonRaidSession::new(
            "desktop-coop-raid",
            raid_setups,
            "Lordly Trashcan Prime",
            100,
            100,
            BetrayalGuard::default(),
        )
        .expect("default raccoon raid session valid");

        let roguelike = RoguelikeScreensState::new(run, Some(raid));

        let mut tutorial = InteractiveTutorialEngine::new();
        let _ = tutorial.start_chapter(TutorialChapterId::LandsManaCasting);

        let mut perf_hud =
            CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
        // Seed initial Desktop 120 Hz baseline samples so P50/P95/P99 readouts are populated.
        for frame_us in [4_100_u64, 4_350, 4_600, 5_100, 4_250, 4_400, 4_900, 6_200] {
            let _ = perf_hud.record_frame(FrameSample {
                frame_us,
                draw_calls: 64,
                hologram_summons: 2,
                network_rtt_ms: 12,
            });
        }

        Self {
            active_tab: DesktopHubTab::None,
            story,
            roguelike,
            tutorial,
            last_tutorial_hint: None,
            selected_bot_personality: BotPersonality::HertaComboControl,
            perf_hud,
            explainer: MechanicExplainer::new(),
            explain_depth: ExplainDepth::Standard,
            glossary_category: None,
            glossary_query: String::new(),
            hovered_hand_card_id: None,
            auto_tap_highlight_ids: Vec::new(),
            last_auto_tap_preview: None,
            last_hand_fan: None,
            last_coach_tip: None,
            hub_status_message: None,
            selected_story_chapter: 1,
            last_inspector_scene_digest: None,
            tabletop_drawer_open: false,
            tabletop_inspector_open: false,
            tabletop_log_open: false,
            tabletop_quick_help_open: false,
            card_art_settings: CardArtSettings::default(),
        }
    }

    /// Active WCAG AAA colorblind mana-pip palette.
    #[must_use]
    pub const fn colorblind_palette(&self) -> ColorblindPalette {
        self.perf_hud.accessibility().palette
    }

    /// Switches the active hub overlay tab, clearing transient per-tab feedback
    /// when the tab changes while preserving persistent campaign and preference state.
    pub fn switch_tab(&mut self, next: DesktopHubTab) {
        if self.active_tab == next {
            return;
        }
        let prev = self.active_tab;
        self.active_tab = next;
        self.hub_status_message = None;
        self.last_coach_tip = None;
        if prev == DesktopHubTab::Tutorial && next != DesktopHubTab::Tutorial {
            self.last_tutorial_hint = None;
        }
        if prev == DesktopHubTab::Glossary && next != DesktopHubTab::Glossary {
            self.glossary_query.clear();
        }
        if next != DesktopHubTab::None {
            self.hovered_hand_card_id = None;
            self.auto_tap_highlight_ids.clear();
            self.last_auto_tap_preview = None;
        }
    }

    /// Closes any open hub overlay tab and clears transient overlay state.
    pub fn close_overlay(&mut self) {
        self.switch_tab(DesktopHubTab::None);
    }

    /// Updates the active WCAG AAA colorblind palette across inspector, pips, and HUD.
    pub fn set_colorblind_palette(&mut self, palette: ColorblindPalette) {
        self.perf_hud.accessibility_mut().palette = palette;
        self.hub_status_message = Some(format!(
            "Palette set to {} (WCAG AAA >= 7:1)",
            palette.as_str()
        ));
    }

    /// Cycles through the 5 supported colorblind mana-pip palettes.
    pub fn cycle_colorblind_palette(&mut self) {
        let cur = self.colorblind_palette();
        let idx = ColorblindPalette::ALL
            .iter()
            .position(|p| *p == cur)
            .unwrap_or(0);
        let next = ColorblindPalette::ALL[(idx + 1) % ColorblindPalette::ALL.len()];
        self.set_colorblind_palette(next);
    }

    /// Toggles reduced-motion mode (`0 ms` summon skip).
    pub fn toggle_reduced_motion(&mut self) {
        let cur = self.perf_hud.accessibility().reduced_motion;
        self.perf_hud.accessibility_mut().reduced_motion = !cur;
        self.hub_status_message = Some(format!(
            "Reduced motion: {}",
            if !cur { "ON (0 ms skip)" } else { "OFF" }
        ));
    }

    /// Cycles through the 3 `ExplainDepth` tiers (`Beginner` -> `Standard` -> `ComprehensiveRules`).
    pub fn cycle_explain_depth(&mut self) {
        self.explain_depth = match self.explain_depth {
            ExplainDepth::Beginner => ExplainDepth::Standard,
            ExplainDepth::Standard => ExplainDepth::ComprehensiveRules,
            ExplainDepth::ComprehensiveRules => ExplainDepth::Beginner,
        };
    }

    /// Builds a reusable [`RichCardTypesetter`] configured with the active colorblind palette.
    #[must_use]
    pub const fn typesetter(&self) -> RichCardTypesetter {
        RichCardTypesetter::new(
            self.colorblind_palette(),
            TextBoxConstraints::standard_card_oracle_box(),
        )
    }

    /// Fits oracle text and optional flavor text using pure-integer box-fit typesetting.
    #[must_use]
    pub fn typeset_oracle(&self, oracle_text: &str, flavor_text: Option<&str>) -> LaidOutTextBox {
        self.typesetter().fit(oracle_text, flavor_text)
    }

    /// Generates a stacked, deduplicated mechanic tooltip & synergy tip report for a card.
    #[must_use]
    pub fn explain_card_stack(
        &self,
        card_name: &str,
        keywords: &[String],
        oracle_text: &str,
    ) -> CardTooltipStack {
        self.explainer.explain_card(&CardExplainRequest {
            card_name: card_name.to_owned(),
            keywords: keywords.to_vec(),
            oracle_text: oracle_text.to_owned(),
            depth: self.explain_depth,
            max_tooltips: None,
        })
    }

    /// Updates plain-English "Why Can't I Play This?" coach tip from a rules violation code/message.
    pub fn record_rules_error_coach_tip(&mut self, code: &str, message: &str) {
        self.last_coach_tip = coach_tip_for_rules_error(code, message);
    }

    /// Computes the live Arc Hand-Fan layout and Pre-Cast Auto-Tap Preview for `table`.
    pub fn update_hand_fan_and_auto_tap(&mut self, table: &GuiTableView) {
        let lp = &table.local_player;
        let sources: Vec<ManaSource> = lp
            .battlefield
            .iter()
            .filter(|p| p.type_line.contains("Land") || p.oracle_text.contains("Add {"))
            .map(gui_permanent_to_mana_source)
            .collect();

        let cards: Vec<HandCardInput> = lp
            .hand
            .iter()
            .map(|c| gui_card_to_hand_input(c, HandOrCommandZone::Hand))
            .collect();
        let commander = lp
            .commanders
            .first()
            .map(|c| gui_card_to_hand_input(c, HandOrCommandZone::CommandZone));

        let timing_window = if table.priority_seat == lp.seat {
            if table.active_seat == lp.seat && table.stack.is_empty() {
                TimingWindow::SorceryMainEmptyStack
            } else {
                TimingWindow::InstantPriority
            }
        } else {
            TimingWindow::Locked
        };

        let ctx = TurnContext {
            timing_window,
            land_drops_remaining: lp.land_drops_remaining,
            available_life: u16::try_from(lp.life.max(0)).unwrap_or(0),
            mana_sources: sources.clone(),
        };
        let hovered_str = self.hovered_hand_card_id.map(|id| id.to_string());
        let config = HandFanConfig::default();

        let fan = compute_hand_fan(
            &cards,
            commander.as_ref(),
            &ctx,
            hovered_str.as_deref(),
            &config,
        );
        self.last_hand_fan = Some(fan);

        // Compute explicit pre-cast auto-tap preview for the hovered card (if nonland).
        self.auto_tap_highlight_ids.clear();
        self.last_auto_tap_preview = None;
        if let Some(target_id) = self.hovered_hand_card_id
            && let Some(card) = lp
                .hand
                .iter()
                .chain(lp.commanders.iter())
                .find(|c| c.object_id == target_id)
            && !card.type_line.contains("Land")
        {
            let cost = parse_hand_mana_cost(&card.mana_cost);
            let cmdr_casts = u8::try_from(card.commander_tax / 2).unwrap_or(0);
            let life = u16::try_from(lp.life.max(0)).unwrap_or(0);
            let preview = preview_auto_tap(&cost, cmdr_casts, &sources, life);
            self.auto_tap_highlight_ids = preview
                .sources_to_tap
                .iter()
                .filter_map(|s| s.source_id.parse::<u64>().ok())
                .collect();
            self.last_auto_tap_preview = Some(preview);
        }
    }

    /// Starts a Story Campaign node (or opens its active boss encounter) by node ID.
    pub fn start_story_node(&mut self, node_id: &str) {
        match self.story.start_node(node_id) {
            Ok(beats) => {
                self.hub_status_message = Some(format!(
                    "Started {node_id} ({} dialogue beat(s)) | OST: {}",
                    beats.len(),
                    self.story.active_music_stem_cue()
                ));
            }
            Err(err) => {
                self.hub_status_message = Some(format!("Story error: {err}"));
            }
        }
    }

    /// Deals deterministic combat damage to the active Story boss, triggering phase transitions.
    pub fn deal_story_boss_damage(&mut self, amount: u32) {
        match self.story.deal_boss_damage(amount) {
            Ok(events) => {
                if events.is_empty() {
                    if let Some(view) = self.story.active_encounter_view() {
                        self.hub_status_message = Some(format!(
                            "{}: {}/{} HP (Phase {}/{})",
                            view.boss_name,
                            view.current_hp,
                            view.max_hp,
                            view.active_phase_number,
                            view.total_phases
                        ));
                    }
                } else {
                    let ev = &events[events.len() - 1];
                    self.hub_status_message = Some(format!(
                        "PHASE {} TRANSITION: {} | OST: {}",
                        ev.to_phase, ev.new_emblem, ev.new_music_stem_cue
                    ));
                }
            }
            Err(err) => {
                self.hub_status_message = Some(format!("Boss damage error: {err}"));
            }
        }
    }

    /// Completes the currently active non-boss story node to unlock the next node.
    pub fn complete_story_non_boss_node(&mut self) {
        match self.story.complete_current_non_boss_node() {
            Ok(summary) => {
                self.hub_status_message = Some(format!(
                    "Cleared {}! Next chapter unlocked: {}",
                    summary.node_id,
                    summary
                        .chapter_unlocked
                        .map_or("Current Chapter Continues", |c| c.title())
                ));
            }
            Err(err) => {
                self.hub_status_message = Some(format!("Story advance error: {err}"));
            }
        }
    }

    /// Resolves a roguelike screen action and surfaces status feedback.
    pub fn apply_roguelike_action(&mut self, action: ScreensAction) {
        match self.roguelike.apply(action) {
            Ok(()) => {
                if let Some(toast) = self.roguelike.toasts.last() {
                    self.hub_status_message = Some(format!("{}: {}", toast.title, toast.detail));
                }
            }
            Err(err) => {
                self.hub_status_message = Some(format!("Roguelike/Raid notice: {err}"));
            }
        }
    }

    /// Advances the current tutorial step using the canonical guided command for the step.
    pub fn tutorial_auto_advance_demo_step(&mut self) {
        let Some(step_id) = self.tutorial.current_step_id() else {
            self.hub_status_message = Some("No active tutorial step.".to_owned());
            return;
        };
        let cmd = match step_id {
            "c1_play_land" => PlayerStepCommand::PlayLand {
                card_id: "island_1".to_owned(),
            },
            "c1_tap_land_1" => PlayerStepCommand::TapManaSource {
                card_id: "island_1".to_owned(),
            },
            "c1_tap_land_2" => PlayerStepCommand::TapManaSource {
                card_id: "plains_1".to_owned(),
            },
            "c1_cast_creature" => PlayerStepCommand::CastSpell {
                card_id: "trail_scout".to_owned(),
                target: None,
            },
            "c1_pass_turn" => PlayerStepCommand::PassTurn,
            _ => PlayerStepCommand::AcknowledgeStep,
        };
        self.tutorial_submit(cmd);
    }

    /// Submits a typed command into the 5-chapter tutorial engine.
    pub fn tutorial_submit(&mut self, cmd: PlayerStepCommand) {
        match self.tutorial.submit_command(cmd) {
            Ok(outcome) => {
                self.last_tutorial_hint = None;
                let msg = match outcome {
                    StepOutcome::Advanced {
                        step_index,
                        total_steps,
                        chapter_completed,
                        ..
                    } => format!(
                        "Tutorial step {step_index}/{total_steps} (chapter_done={chapter_completed})"
                    ),
                    StepOutcome::MistakePaused {
                        mistake_kind,
                        explanation,
                        ..
                    } => format!("Mistake paused ({mistake_kind}): {explanation}"),
                    StepOutcome::NoOp { reason } => reason,
                    StepOutcome::Undone { .. } => "Undid last tutorial step.".to_owned(),
                    StepOutcome::HintIssued { .. } => "Hint issued.".to_owned(),
                    StepOutcome::PreviewUpdated { .. } => "Combat preview updated.".to_owned(),
                };
                self.hub_status_message = Some(msg);
            }
            Err(err) => {
                self.hub_status_message = Some(format!("Tutorial notice: {err}"));
            }
        }
    }

    /// Escalates and records a 3-tier tutorial hint (`Nudge -> Specific -> ShowExactClick`).
    pub fn tutorial_request_hint(&mut self) {
        match self.tutorial.request_hint() {
            Ok(hint) => {
                self.hub_status_message = Some(format!("Hint ({:?}): {}", hint.tier, hint.text));
                self.last_tutorial_hint = Some(hint);
            }
            Err(err) => {
                self.hub_status_message = Some(format!("Hint unavailable: {err}"));
            }
        }
    }

    /// Executes zero-penalty `UndoLastStep` recovery in the tutorial engine.
    pub fn tutorial_undo(&mut self) {
        match self.tutorial.undo_last_step() {
            Ok(_) => {
                self.hub_status_message = Some("Undid last tutorial step (no penalty).".to_owned());
            }
            Err(err) => {
                self.hub_status_message = Some(format!("Undo unavailable: {err}"));
            }
        }
    }

    /// Records a frame sample into the live perf profiler HUD.
    pub fn record_perf_sample(&mut self, frame_us: u64, draw_calls: u32, summons: u32) {
        let _ = self.perf_hud.record_frame(FrameSample {
            frame_us,
            draw_calls,
            hologram_summons: summons,
            network_rtt_ms: 12,
        });
    }
}

/// Converts a hex string `#rrggbb` into a Bevy sRGB [`Color`].
fn hex_to_bevy_color(hex: &str) -> Color {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        )
    {
        return Color::srgb_u8(r, g, b);
    }
    COLOR_TEXT
}

fn hud_color_for_code(code: &str) -> HudManaColor {
    match code {
        "W" => HudManaColor::White,
        "U" => HudManaColor::Blue,
        "B" => HudManaColor::Black,
        "R" => HudManaColor::Red,
        "G" => HudManaColor::Green,
        _ => HudManaColor::Colorless,
    }
}

fn hud_color_slot(color: HudManaColor) -> usize {
    match color {
        HudManaColor::White => 0,
        HudManaColor::Blue => 1,
        HudManaColor::Black => 2,
        HudManaColor::Red => 3,
        HudManaColor::Green => 4,
        HudManaColor::Colorless => 5,
    }
}

/// Maps a rules violation code/message into a plain-English [`RejectionExplanation`] + CR cite.
#[must_use]
pub fn coach_tip_for_rules_error(code: &str, message: &str) -> Option<RejectionExplanation> {
    let upper = code.to_ascii_uppercase();
    let lower = message.to_ascii_lowercase();
    let rejection = if upper.contains("LAND") || lower.contains("land drop") {
        RejectionCode::LandDropUsed
    } else if upper.contains("MANA")
        || lower.contains("insufficient mana")
        || lower.contains("not enough mana")
    {
        RejectionCode::InsufficientMana
    } else if upper.contains("PRIORITY") || lower.contains("not your priority") {
        RejectionCode::NotYourPriority
    } else if upper.contains("SORCERY") || lower.contains("main phase") {
        RejectionCode::SorcerySpeedOnly
    } else if upper.contains("SICK") || lower.contains("summoning sickness") {
        RejectionCode::SummoningSickness
    } else if upper.contains("COLOR_ID") || lower.contains("color identity") {
        RejectionCode::ColorIdentityViolation
    } else if upper.contains("BAN") || lower.contains("banned") {
        RejectionCode::BannedInFormat
    } else if upper.contains("DUP") || lower.contains("singleton") || lower.contains("copy limit") {
        RejectionCode::DuplicateCopyViolation
    } else if upper.contains("HEXPROOF") || lower.contains("hexproof") {
        RejectionCode::InvalidTargetHexproof
    } else if upper.contains("WARD") || lower.contains("ward") {
        RejectionCode::WardCostUnpaid
    } else if upper.contains("MENACE") || lower.contains("menace") {
        RejectionCode::MenaceNeedsTwoBlockers
    } else if upper.contains("FLYING") || lower.contains("flying") {
        RejectionCode::CantBlockFlying
    } else if upper.contains("ADMIN") || lower.contains("rule-0") {
        RejectionCode::Rule0AdminRequired
    } else if upper.contains("BETRAY") || lower.contains("turn 1") {
        RejectionCode::Turn1BetrayalBlocked
    } else {
        return None;
    };
    Some(explain_rejection_code(rejection, Some(message)))
}

/// Converts a [`GuiCardView`] into a reusable [`CardRenderModel`] for `ef-card-renderer-core`.
#[must_use]
pub fn gui_card_to_render_model(card: &GuiCardView) -> CardRenderModel {
    let parsed_pips = parse_render_mana_cost(&card.mana_cost);
    let mut color_identity = Vec::new();
    for pip in &parsed_pips {
        match pip {
            RenderManaPip::Colored(c) | RenderManaPip::Phyrexian(c) => {
                if !color_identity.contains(c) {
                    color_identity.push(*c);
                }
            }
            RenderManaPip::Hybrid(a, b) => {
                if !color_identity.contains(a) {
                    color_identity.push(*a);
                }
                if !color_identity.contains(b) {
                    color_identity.push(*b);
                }
            }
            _ => {}
        }
    }
    let frame_style = match color_identity.as_slice() {
        [] if card.type_line.contains("Land") => CardFrameStyle::LandPinline,
        [] if card.type_line.contains("Artifact") => CardFrameStyle::ArtifactSilver,
        [] => CardFrameStyle::ColorlessTranslucent,
        [RenderManaColor::White] => CardFrameStyle::MonoW,
        [RenderManaColor::Blue] => CardFrameStyle::MonoU,
        [RenderManaColor::Black] => CardFrameStyle::MonoB,
        [RenderManaColor::Red] => CardFrameStyle::MonoR,
        [RenderManaColor::Green] => CardFrameStyle::MonoG,
        [RenderManaColor::Colorless] => CardFrameStyle::ColorlessTranslucent,
        [a, b] => CardFrameStyle::HybridSplit(*a, *b),
        _ => CardFrameStyle::MulticolorGold,
    };
    let counters = card
        .counters
        .iter()
        .filter(|(_, count)| **count > 0)
        .map(|(label, count)| RenderCounterBadge {
            kind: match label.as_str() {
                "+1/+1" => RenderCounterKind::PlusOnePlusOne,
                "Shield" => RenderCounterKind::Shield,
                "Loyalty" => RenderCounterKind::Loyalty,
                "Stun" => RenderCounterKind::Stun,
                "Poison" => RenderCounterKind::Poison,
                other => RenderCounterKind::Custom(other.to_owned()),
            },
            count: u32::try_from(*count).unwrap_or(0),
        })
        .collect();
    let power_toughness = match (card.power, card.toughness) {
        (Some(p), Some(t)) => Some(PowerToughnessState::base(p, t)),
        _ => None,
    };
    let playable_aura = if card.is_glow_playable() {
        if card.type_line.contains("Land") {
            PlayableAura::PlayLand
        } else if card.type_line.contains("Instant") || card.oracle_text.contains("Flash") {
            PlayableAura::CastInstant
        } else {
            PlayableAura::CastSorcery
        }
    } else {
        PlayableAura::None
    };

    CardRenderModel {
        title: card.name.clone(),
        mana_cost: card.mana_cost.clone(),
        color_identity,
        frame_style,
        hsr_path_accent: None,
        typeline: card.type_line.clone(),
        rarity: if card.type_line.contains("Legendary") {
            CardRarity::Mythic
        } else {
            CardRarity::Rare
        },
        set_code: "EFX".to_owned(),
        collector_number: format!("{:03}", card.object_id % 999),
        oracle_text: card.oracle_text.clone(),
        flavor_text: None,
        power_toughness,
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords: extract_keywords_from_oracle(&card.oracle_text),
        counters,
        tapped: card.tapped,
        summoning_sick: false,
        playable_aura,
        foil_sheen: card.commander_tax > 0 || card.type_line.contains("Legendary"),
        token_cluster_count: card.token_count.max(1),
        attachment_stack_count: 0,
        art_seed: card.object_id,
        target_tag: None,
        seat_color: None,
        copy_count: 1,
        legality: DecklistLegality::Legal,
    }
}

/// Composes a reusable [`CardLayoutScene`] for a [`GuiCardView`] at the given `lod`.
#[must_use]
pub fn compose_gui_card_scene(card: &GuiCardView, lod: CardRenderLod) -> CardLayoutScene {
    let model = gui_card_to_render_model(card);
    compose_card_layout(&model, lod)
}

/// Extracts common MTG/HSR keywords appearing in `oracle_text` for explainer lookup.
#[must_use]
pub fn extract_keywords_from_oracle(oracle_text: &str) -> Vec<String> {
    let lower = oracle_text.to_ascii_lowercase();
    let known = [
        "Flying",
        "Vigilance",
        "Deathtouch",
        "Lifelink",
        "Trample",
        "Haste",
        "First Strike",
        "Double Strike",
        "Reach",
        "Menace",
        "Hexproof",
        "Indestructible",
        "Ward",
        "Flash",
        "Defender",
        "Protection",
        "Landfall",
        "Cascade",
        "Storm",
        "Flashback",
        "Kicker",
        "Proliferate",
    ];
    known
        .iter()
        .filter(|kw| lower.contains(&kw.to_ascii_lowercase()))
        .map(|kw| (*kw).to_owned())
        .collect()
}

/// Parses a `{1}{W}{U}` style mana cost string into [`HandManaCost`].
#[must_use]
pub fn parse_hand_mana_cost(cost: &str) -> HandManaCost {
    let mut out = HandManaCost::zero();
    for pip in parse_render_mana_cost(cost) {
        match pip {
            RenderManaPip::Generic(n) => out.generic = out.generic.saturating_add(n),
            RenderManaPip::Colored(c) => match c {
                RenderManaColor::White => out.white = out.white.saturating_add(1),
                RenderManaColor::Blue => out.blue = out.blue.saturating_add(1),
                RenderManaColor::Black => out.black = out.black.saturating_add(1),
                RenderManaColor::Red => out.red = out.red.saturating_add(1),
                RenderManaColor::Green => out.green = out.green.saturating_add(1),
                RenderManaColor::Colorless => out.colorless = out.colorless.saturating_add(1),
            },
            RenderManaPip::Phyrexian(c) => {
                out.phyrexian.push(match c {
                    RenderManaColor::White => HandManaColor::White,
                    RenderManaColor::Blue => HandManaColor::Blue,
                    RenderManaColor::Black => HandManaColor::Black,
                    RenderManaColor::Red => HandManaColor::Red,
                    RenderManaColor::Green => HandManaColor::Green,
                    RenderManaColor::Colorless => HandManaColor::Colorless,
                });
            }
            RenderManaPip::Hybrid(a, _) => match a {
                RenderManaColor::White => out.white = out.white.saturating_add(1),
                RenderManaColor::Blue => out.blue = out.blue.saturating_add(1),
                RenderManaColor::Black => out.black = out.black.saturating_add(1),
                RenderManaColor::Red => out.red = out.red.saturating_add(1),
                RenderManaColor::Green => out.green = out.green.saturating_add(1),
                RenderManaColor::Colorless => out.colorless = out.colorless.saturating_add(1),
            },
            RenderManaPip::Snow | RenderManaPip::Raw(_) | RenderManaPip::Variable(_) => {}
        }
    }
    out
}

fn gui_permanent_to_mana_source(perm: &GuiCardView) -> ManaSource {
    let lower_name = perm.name.to_ascii_lowercase();
    let lower_oracle = perm.oracle_text.to_ascii_lowercase();
    let mut colors = Vec::new();
    if lower_name.contains("plains") || lower_oracle.contains("{w}") {
        colors.push(HandManaColor::White);
    }
    if lower_name.contains("island") || lower_oracle.contains("{u}") {
        colors.push(HandManaColor::Blue);
    }
    if lower_name.contains("swamp") || lower_oracle.contains("{b}") {
        colors.push(HandManaColor::Black);
    }
    if lower_name.contains("mountain") || lower_oracle.contains("{r}") {
        colors.push(HandManaColor::Red);
    }
    if lower_name.contains("forest") || lower_oracle.contains("{g}") {
        colors.push(HandManaColor::Green);
    }
    if lower_name.contains("command tower") || lower_oracle.contains("any color") {
        colors = vec![
            HandManaColor::White,
            HandManaColor::Blue,
            HandManaColor::Black,
            HandManaColor::Red,
            HandManaColor::Green,
        ];
    }
    if colors.is_empty() {
        colors.push(HandManaColor::Colorless);
    }
    let kind = if !perm.type_line.contains("Land") {
        ManaSourceKind::ManaRock
    } else if colors.len() >= 3 {
        ManaSourceKind::TriOrRainbowLand
    } else if colors.len() == 2 {
        ManaSourceKind::DualLand
    } else if perm.type_line.contains("Basic") {
        ManaSourceKind::BasicLand
    } else {
        ManaSourceKind::MonoLand
    };
    let amount = if lower_oracle.contains("{c}{c}") || lower_name == "sol ring" {
        2
    } else {
        1
    };
    let status = if perm.tapped {
        ManaSourceStatus::Tapped
    } else {
        ManaSourceStatus::Ready
    };

    ManaSource {
        source_id: perm.object_id.to_string(),
        name: perm.name.clone(),
        kind,
        produced_colors: colors,
        amount_per_tap: amount,
        status,
        utility: SourceUtilityFlag::ManaOnly,
        life_cost_per_tap: 0,
        tap_priority_override: None,
    }
}

fn gui_card_to_hand_input(card: &GuiCardView, zone: HandOrCommandZone) -> HandCardInput {
    let kind = if card.type_line.contains("Land") {
        HandCardKind::Land
    } else if card.type_line.contains("Creature") {
        HandCardKind::Creature
    } else if card.type_line.contains("Instant") {
        HandCardKind::Instant
    } else if card.type_line.contains("Sorcery") {
        HandCardKind::Sorcery
    } else if card.type_line.contains("Artifact") {
        HandCardKind::Artifact
    } else if card.type_line.contains("Enchantment") {
        HandCardKind::Enchantment
    } else if card.type_line.contains("Planeswalker") {
        HandCardKind::Planeswalker
    } else {
        HandCardKind::Artifact
    };
    let timing = if kind == HandCardKind::Land {
        CastTiming::LandDrop
    } else if kind == HandCardKind::Instant || card.oracle_text.contains("Flash") {
        CastTiming::InstantSpeed
    } else {
        CastTiming::SorcerySpeed
    };
    let role = if zone == HandOrCommandZone::CommandZone {
        CardRole::Commander {
            previous_casts: u8::try_from(card.commander_tax / 2).unwrap_or(0),
        }
    } else {
        CardRole::Regular
    };

    HandCardInput {
        card_id: card.object_id.to_string(),
        name: card.name.clone(),
        card_kind: kind,
        mana_cost: parse_hand_mana_cost(&card.mana_cost),
        zone,
        timing,
        targeting: TargetingRequirement::None,
        role,
    }
}

/// Renders the All-Modes Hub launch bar + Smart HSR-Personality Bots selector on the Main Menu.
pub(crate) fn spawn_all_modes_hub_bar(
    parent: &mut ChildSpawnerCommands,
    hub: &DesktopModeHubResource,
    fg: &KineticForegroundState,
) {
    let preset = fg.preset();
    let colors = fg.palette_colors();
    let motion_mode = fg.motion_mode();
    let glossary_label = format_glossary_hub_label(&hub.explainer);
    parent
        .spawn((
            KineticSkewedPanel::from_preset(KineticPanelRole::PlayModeHub, &preset),
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(colors.accent),
        ))
        .with_children(|panel| {
            spawn_kinetic_cutout_backing(panel, fg);
            spawn_kinetic_ghost_layer(panel, KineticPanelRole::PlayModeHub, "GAME MODES", fg);
            spawn_kinetic_slash_plate(
                panel,
                KineticPanelRole::PlayModeHub,
                fg,
                hub.active_tab != DesktopHubTab::None,
            );
            spawn_label(panel, "All Game Modes Hub", 14.0, COLOR_GOLD);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(6.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    let buttons = [
                        (
                            "Story Campaign (6 Ch)",
                            DesktopHubTab::StoryCampaign,
                            COLOR_GOLD,
                        ),
                        (
                            "Roguelike & Betrayal",
                            DesktopHubTab::RoguelikeAndBetrayal,
                            COLOR_CRIMSON,
                        ),
                        ("5-Ch Tutorial", DesktopHubTab::Tutorial, COLOR_EMERALD),
                        (glossary_label.as_str(), DesktopHubTab::Glossary, COLOR_TEAL),
                        ("Perf & A11y HUD", DesktopHubTab::PerfHud, COLOR_SAPPHIRE),
                        ("Draft & Sealed", DesktopHubTab::DraftSealed, COLOR_EMERALD),
                        (
                            "Replay Theater",
                            DesktopHubTab::ReplayTheater,
                            COLOR_SAPPHIRE,
                        ),
                        (
                            "7 Packs / 8 Precons (EFX)",
                            DesktopHubTab::ExpansionPacks,
                            COLOR_GOLD,
                        ),
                        (
                            "Cosmetics & Playmats",
                            DesktopHubTab::CosmeticsPlaymats,
                            COLOR_TEAL,
                        ),
                        (
                            "Pod Matchmaker & Elo",
                            DesktopHubTab::MatchmakerAndLadder,
                            COLOR_SAPPHIRE,
                        ),
                        (
                            "Deck Vault & Goldfish",
                            DesktopHubTab::DeckVaultAndGoldfish,
                            COLOR_EMERALD,
                        ),
                        ("Quests & Mastery", DesktopHubTab::QuestsMastery, COLOR_GOLD),
                        ("Bo3 Sideboard", DesktopHubTab::SideboardBo3, COLOR_AMBER),
                        (
                            "Board Presets & Zones",
                            DesktopHubTab::BoardPresetsAndZones,
                            COLOR_SAPPHIRE,
                        ),
                        ("Spectator HUD", DesktopHubTab::SpectatorHud, COLOR_CRIMSON),
                        ("Color Challenge", DesktopHubTab::ColorChallenge, COLOR_GOLD),
                        (
                            "Synergy & Combos",
                            DesktopHubTab::SynergyAndCombos,
                            COLOR_EMERALD,
                        ),
                        (
                            "Profile & Replays",
                            DesktopHubTab::ProfileAndReplays,
                            COLOR_SAPPHIRE,
                        ),
                        (
                            "Shortcuts & A11y",
                            DesktopHubTab::ShortcutsAndA11y,
                            COLOR_TEAL,
                        ),
                        (
                            "Deck Share & Diff",
                            DesktopHubTab::DeckShareAndDiff,
                            COLOR_AMBER,
                        ),
                        (
                            "Table Chat & Whispers",
                            DesktopHubTab::TableChatAndWhispers,
                            COLOR_CRIMSON,
                        ),
                        (
                            "Audio Stem Mixer",
                            DesktopHubTab::AudioStemMixer,
                            COLOR_GOLD,
                        ),
                    ];
                    let btn_count = buttons.len().max(1);
                    for (idx, (label, tab, color)) in buttons.into_iter().enumerate() {
                        let active = hub.active_tab == tab;
                        let pan = ((idx as f32 / btn_count as f32) * 2.0 - 1.0).clamp(-1.0, 1.0);
                        let ctrl = KineticSpringControl::for_preset(
                            KineticControlRole::ModeHubTile,
                            &preset,
                            active,
                            pan,
                        );
                        let tf = ctrl.to_ui_transform(motion_mode);
                        let bg = if active { COLOR_CARD } else { COLOR_PANEL };
                        let border = if active { COLOR_EMERALD } else { color };
                        let text_label = if active {
                            format!("[OPEN] {label}")
                        } else {
                            label.to_owned()
                        };
                        #[allow(deprecated)]
                        row.spawn((
                            ArenaButtonAction::HubOpenTab(if active {
                                DesktopHubTab::None
                            } else {
                                tab
                            }),
                            bevy::ui::Interaction::default(),
                            ArenaButtonStyle {
                                normal: bg,
                                hover: COLOR_PANEL_ALT,
                                pressed: COLOR_CARD,
                            },
                            ctrl,
                            tf,
                            Node {
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..Default::default()
                            },
                            BackgroundColor(bg),
                            BorderColor::all(border),
                        ))
                        .with_children(|b| {
                            spawn_label(b, text_label, 13.0, COLOR_TEXT);
                        });
                    }
                });

            // Smart HSR-Personality Bots selector
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_label(row, "Smart Bot AI:", 11.0, COLOR_TEXT_MUTED);
                    let p_count = BotPersonality::ALL.len().max(1);
                    for (idx, personality) in BotPersonality::ALL.into_iter().enumerate() {
                        let short = personality
                            .display_name()
                            .split(" - ")
                            .next()
                            .unwrap_or(personality.display_name());
                        let selected = hub.selected_bot_personality == personality;
                        let pan = ((idx as f32 / p_count as f32) * 2.0 - 1.0).clamp(-1.0, 1.0);
                        let ctrl = KineticSpringControl::for_preset(
                            KineticControlRole::ActionButton,
                            &preset,
                            selected,
                            pan,
                        );
                        let tf = ctrl.to_ui_transform(motion_mode);
                        let bg = if selected { COLOR_CARD } else { COLOR_PANEL };
                        let border = if selected {
                            COLOR_GOLD
                        } else {
                            COLOR_BORDER_MUTED
                        };
                        let text_label = if selected {
                            format!("[*] {short}")
                        } else {
                            short.to_owned()
                        };
                        #[allow(deprecated)]
                        row.spawn((
                            ArenaButtonAction::HubSelectBotPersonality(personality),
                            bevy::ui::Interaction::default(),
                            ArenaButtonStyle {
                                normal: bg,
                                hover: COLOR_PANEL_ALT,
                                pressed: COLOR_CARD,
                            },
                            ctrl,
                            tf,
                            Node {
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..Default::default()
                            },
                            BackgroundColor(bg),
                            BorderColor::all(border),
                        ))
                        .with_children(|b| {
                            spawn_label(b, text_label, 13.0, COLOR_TEXT);
                        });
                    }
                });
        });
}

/// Renders whichever Desktop Mode Hub overlay is currently active.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_desktop_hub_overlay(
    parent: &mut ChildSpawnerCommands,
    hub: &DesktopModeHubResource,
    polish: &ArenaPolishResource,
    suite: &ArenaFullSuiteResource,
    g76: &G76UxResource,
    g77: &G77G78UxResource,
    fg: &crate::kinetic_foreground::KineticForegroundState,
    lapidary_bench: Option<&LapidaryBenchState>,
    g144_weather: Option<&crate::g144_weather_hud_bridge::G144WeatherHudState>,
) {
    if hub.active_tab == DesktopHubTab::None {
        return;
    }

    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(18.0)),
                ..Default::default()
            },
            BackgroundColor(Color::srgba(0.03, 0.04, 0.07, 0.90)),
            ZIndex(100),
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    Node {
                        width: Val::Percent(96.0),
                        max_height: Val::Percent(92.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(14.0)),
                        row_gap: Val::Px(8.0),
                        border: UiRect::all(Val::Px(2.0)),
                        overflow: Overflow::scroll_y(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL),
                    BorderColor::all(COLOR_GOLD),
                ))
                .with_children(|panel| {
                    // Header + Close
                    panel
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..Default::default()
                        })
                        .with_children(|hdr| {
                            let title = match hub.active_tab {
                                DesktopHubTab::None => "",
                                DesktopHubTab::StoryCampaign => {
                                    "HSR Story Mode Campaign - 6 Planetary Chapters"
                                }
                                DesktopHubTab::RoguelikeAndBetrayal => {
                                    "Divergent Universe Roguelike & PvPvE Raccoon Betrayal"
                                }
                                DesktopHubTab::Tutorial => "5-Chapter Guided Arena Tutorial",
                                DesktopHubTab::Glossary => "Offline 104-Mechanic Glossary",
                                DesktopHubTab::PerfHud => {
                                    "Desktop Performance Profiler & WCAG AAA Accessibility HUD"
                                }
                                DesktopHubTab::DraftSealed => {
                                    "8-Player Booster Draft Pod & 6-Pack Sealed Builder"
                                }
                                DesktopHubTab::ReplayTheater => {
                                    "Interactive Match Replay Theater & Analytics"
                                }
                                DesktopHubTab::ExpansionPacks => {
                                    "HSR Expansion Packs (7 Packs / 8 Precons incl. EFX)"
                                }
                                DesktopHubTab::CosmeticsPlaymats => {
                                    "Cosmetics, SVG Sleeves, Planetary Playmats & Board Pet"
                                }
                                DesktopHubTab::MatchmakerAndLadder => {
                                    "Commander Pod Matchmaker, Tournament Bracket & Elo Ladder"
                                }
                                DesktopHubTab::DeckVaultAndGoldfish => {
                                    "Deck Vault, Bracket Estimator, Goldfish Mulligans & Gap Check"
                                }
                                DesktopHubTab::QuestsMastery => {
                                    "Daily/Weekly Quests, 50-Level Mastery & 18 Achievements"
                                }
                                DesktopHubTab::SideboardBo3 => {
                                    "Best-of-3 Sideboard, Companion Check, 120s Timer & Play/Draw"
                                }
                                DesktopHubTab::BoardPresetsAndZones => {
                                    "5 Board Layout Presets, Zone Browser & 500-Token Grouping"
                                }
                                DesktopHubTab::SpectatorHud => {
                                    "Live Match Spectator HUD, Win-Prob Bar & Anti-Snipe Delay"
                                }
                                DesktopHubTab::ColorChallenge => {
                                    "5-Color Challenge & HSR Trailblazer Onboarding"
                                }
                                DesktopHubTab::SynergyAndCombos => {
                                    "Commander Synergy Graph, Combos & Bracket Diagnostics"
                                }
                                DesktopHubTab::ProfileAndReplays => {
                                    "Player Profile, Win-Rate Stats & .efreplay Launcher"
                                }
                                DesktopHubTab::ShortcutsAndA11y => {
                                    "Tabletop Shortcuts, Radial Menu & WCAG A11y Palette"
                                }
                                DesktopHubTab::DeckShareAndDiff => {
                                    "Deck Share Codes (EFDECK1:) & Import Diff Viewer"
                                }
                                DesktopHubTab::TableChatAndWhispers => {
                                    "4-Player Table Chat & Redacted Whispers"
                                }
                                DesktopHubTab::AudioStemMixer => {
                                    "Live 7-Stem Audio Mixer & Commercial Fallback Gate"
                                }
                            };
                            spawn_label(hdr, title, 16.0, COLOR_GOLD);
                            spawn_button(
                                hdr,
                                "Close Hub Panel",
                                ArenaButtonAction::HubOpenTab(DesktopHubTab::None),
                                COLOR_BORDER_MUTED,
                                COLOR_PANEL_ALT,
                            );
                        });

                    if let Some(msg) = &hub.hub_status_message {
                        spawn_label(panel, format!("Status: {msg}"), 11.0, COLOR_TEAL);
                    }

                    match hub.active_tab {
                        DesktopHubTab::None => {}
                        DesktopHubTab::StoryCampaign => {
                            spawn_story_panel(panel, hub, lapidary_bench)
                        }
                        DesktopHubTab::RoguelikeAndBetrayal => spawn_roguelike_panel(panel, hub),
                        DesktopHubTab::Tutorial => spawn_tutorial_panel(panel, hub),
                        DesktopHubTab::Glossary => spawn_glossary_panel(panel, hub),
                        DesktopHubTab::PerfHud => spawn_perf_hud_panel(panel, hub, g144_weather),
                        DesktopHubTab::DraftSealed => spawn_draft_sealed_panel(panel, polish),
                        DesktopHubTab::ReplayTheater => spawn_replay_theater_panel(panel, polish),
                        DesktopHubTab::ExpansionPacks => spawn_expansion_packs_panel(panel, polish),
                        DesktopHubTab::CosmeticsPlaymats => {
                            spawn_cosmetics_playmats_panel(panel, suite, fg)
                        }
                        DesktopHubTab::MatchmakerAndLadder => {
                            spawn_matchmaker_ladder_panel(panel, suite)
                        }
                        DesktopHubTab::DeckVaultAndGoldfish => {
                            spawn_deck_vault_goldfish_panel(panel, suite)
                        }
                        DesktopHubTab::QuestsMastery => spawn_quests_mastery_panel(panel, suite),
                        DesktopHubTab::SideboardBo3 => spawn_sideboard_bo3_panel(panel, suite),
                        DesktopHubTab::BoardPresetsAndZones => {
                            spawn_board_presets_zones_panel(panel, suite)
                        }
                        DesktopHubTab::SpectatorHud => spawn_spectator_hud_panel(panel, suite),
                        DesktopHubTab::ColorChallenge => spawn_color_challenge_panel(panel, g76),
                        DesktopHubTab::SynergyAndCombos => spawn_synergy_combos_panel(panel, g77),
                        DesktopHubTab::ProfileAndReplays => spawn_profile_replays_panel(panel, g77),
                        DesktopHubTab::ShortcutsAndA11y => spawn_shortcuts_a11y_panel(panel, g77),
                        DesktopHubTab::DeckShareAndDiff => spawn_deck_share_diff_panel(panel, g77),
                        DesktopHubTab::TableChatAndWhispers => spawn_table_chat_panel(panel, g77),
                        DesktopHubTab::AudioStemMixer => {
                            spawn_stem_mixer_panel(panel, g77, g144_weather)
                        }
                    }
                });
        });
}

#[derive(Clone, Copy)]
struct StoryPlanetTheme {
    accent: Color,
    tint: Color,
    code_accent: Color,
}

#[derive(Clone, Copy)]
struct StoryNodeStyle {
    kind_label: &'static str,
    border: Color,
    bg: Color,
    hover: Color,
    pressed: Color,
}

fn blend_srgb(from: Color, to: Color, t: f32) -> Color {
    let a = from.to_srgba();
    let b = to.to_srgba();
    let k = t.clamp(0.0, 1.0);
    Color::srgb(
        a.red + (b.red - a.red) * k,
        a.green + (b.green - a.green) * k,
        a.blue + (b.blue - a.blue) * k,
    )
}

fn story_planet_theme(chapter_id: PlanetaryChapterId) -> StoryPlanetTheme {
    match chapter_id {
        // HSS: cyan
        PlanetaryChapterId::HertaSpaceStation => StoryPlanetTheme {
            accent: Color::srgb(0.18, 0.88, 0.96),
            tint: Color::srgb(0.08, 0.20, 0.27),
            code_accent: Color::srgb(0.45, 0.93, 0.99),
        },
        // BLB: ice-blue
        PlanetaryChapterId::JariloBelobog => StoryPlanetTheme {
            accent: Color::srgb(0.58, 0.82, 1.00),
            tint: Color::srgb(0.11, 0.17, 0.28),
            code_accent: Color::srgb(0.76, 0.90, 1.00),
        },
        // XLF: jade-gold
        PlanetaryChapterId::XianzhouLuofu => StoryPlanetTheme {
            accent: Color::srgb(0.46, 0.84, 0.56),
            tint: Color::srgb(0.11, 0.20, 0.17),
            code_accent: Color::srgb(0.90, 0.79, 0.42),
        },
        // PNC: champagne-gold
        PlanetaryChapterId::Penacony => StoryPlanetTheme {
            accent: Color::srgb(0.94, 0.82, 0.56),
            tint: Color::srgb(0.21, 0.18, 0.12),
            code_accent: Color::srgb(0.97, 0.88, 0.67),
        },
        // AMP: amber-coral
        PlanetaryChapterId::Amphoreus => StoryPlanetTheme {
            accent: Color::srgb(0.98, 0.54, 0.36),
            tint: Color::srgb(0.23, 0.13, 0.12),
            code_accent: Color::srgb(1.00, 0.71, 0.52),
        },
        // COS: astral-violet
        PlanetaryChapterId::CosmicPaths => StoryPlanetTheme {
            accent: Color::srgb(0.72, 0.50, 0.98),
            tint: Color::srgb(0.17, 0.12, 0.26),
            code_accent: Color::srgb(0.84, 0.68, 1.00),
        },
    }
}

fn story_node_style(kind: StoryNodeKind) -> StoryNodeStyle {
    match kind {
        // Briefing: cyan
        StoryNodeKind::Briefing => StoryNodeStyle {
            kind_label: "BRIEFING",
            border: Color::srgb(0.18, 0.86, 0.96),
            bg: Color::srgb(0.09, 0.17, 0.24),
            hover: Color::srgb(0.13, 0.24, 0.34),
            pressed: Color::srgb(0.18, 0.31, 0.44),
        },
        // Skirmish: gold
        StoryNodeKind::Skirmish => StoryNodeStyle {
            kind_label: "SKIRMISH",
            border: COLOR_GOLD,
            bg: Color::srgb(0.19, 0.16, 0.10),
            hover: Color::srgb(0.27, 0.22, 0.13),
            pressed: Color::srgb(0.35, 0.28, 0.17),
        },
        // Boss: crimson
        StoryNodeKind::BossEncounter => StoryNodeStyle {
            kind_label: "BOSS",
            border: COLOR_CRIMSON,
            bg: Color::srgb(0.22, 0.10, 0.12),
            hover: Color::srgb(0.31, 0.14, 0.16),
            pressed: Color::srgb(0.40, 0.18, 0.21),
        },
    }
}

#[allow(deprecated)]
fn spawn_story_chapter_tab(
    row: &mut ChildSpawnerCommands,
    entry: &ef_hsr_story_mode_campaign::session::ChapterSelectEntry,
    is_selected: bool,
) {
    let theme = story_planet_theme(entry.chapter_id);
    let (badge, badge_border, badge_bg, badge_text) = match entry.access_state {
        ChapterAccessState::ClearedReplayable => (
            "[CLEARED]",
            COLOR_EMERALD,
            Color::srgb(0.06, 0.22, 0.16),
            COLOR_EMERALD,
        ),
        ChapterAccessState::Available => (
            "[READY]",
            COLOR_GOLD,
            Color::srgb(0.24, 0.19, 0.08),
            Color::srgb(1.00, 0.89, 0.48),
        ),
        ChapterAccessState::Locked => (
            "[LOCKED]",
            COLOR_BORDER_MUTED,
            Color::srgb(0.08, 0.10, 0.14),
            COLOR_TEXT_MUTED,
        ),
    };

    let (border_color, bg_color, stripe_color, title_color, code_color) = match entry.access_state {
        ChapterAccessState::ClearedReplayable => (
            if is_selected {
                theme.accent
            } else {
                blend_srgb(theme.accent, COLOR_EMERALD, 0.28)
            },
            if is_selected {
                blend_srgb(theme.tint, theme.accent, 0.16)
            } else {
                blend_srgb(COLOR_PANEL, theme.tint, 0.85)
            },
            COLOR_EMERALD,
            COLOR_TEXT,
            theme.code_accent,
        ),
        ChapterAccessState::Available => (
            theme.accent,
            if is_selected {
                blend_srgb(theme.tint, theme.accent, 0.20)
            } else {
                theme.tint
            },
            theme.accent,
            COLOR_TEXT,
            theme.code_accent,
        ),
        ChapterAccessState::Locked => (
            blend_srgb(
                COLOR_PANEL,
                theme.accent,
                if is_selected { 0.72 } else { 0.54 },
            ),
            blend_srgb(
                COLOR_PANEL,
                theme.tint,
                if is_selected { 0.82 } else { 0.55 },
            ),
            blend_srgb(
                COLOR_PANEL,
                theme.accent,
                if is_selected { 0.70 } else { 0.48 },
            ),
            blend_srgb(
                COLOR_TEXT_MUTED,
                COLOR_TEXT,
                if is_selected { 0.5 } else { 0.2 },
            ),
            blend_srgb(
                COLOR_TEXT_MUTED,
                theme.code_accent,
                if is_selected { 0.65 } else { 0.45 },
            ),
        ),
    };

    let hover_bg = blend_srgb(bg_color, theme.accent, 0.22);
    let pressed_bg = blend_srgb(bg_color, theme.accent, 0.34);
    let border_px = if is_selected { 2.0 } else { 1.5 };

    row.spawn((
        ArenaButtonAction::HubStorySelectChapter(entry.chapter_number),
        Interaction::default(),
        ArenaButtonStyle {
            normal: bg_color,
            hover: hover_bg,
            pressed: pressed_bg,
        },
        Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(150.0),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(Val::Px(border_px)),
            overflow: Overflow::clip(),
            ..Default::default()
        },
        BackgroundColor(bg_color),
        BorderColor::all(border_color),
    ))
    .with_children(|tab| {
        // Thematic planet accent top bar
        tab.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(3.0),
                ..Default::default()
            },
            BackgroundColor(stripe_color),
        ));
        tab.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(Val::Px(9.0), Val::Px(6.0)),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|inner| {
            // Top line: Ch.N CODE   (Np)
            inner
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|top| {
                    top.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(5.0),
                        ..Default::default()
                    })
                    .with_children(|left| {
                        spawn_label(
                            left,
                            format!("Ch.{}", entry.chapter_number),
                            12.0,
                            title_color,
                        );
                        spawn_label(left, entry.set_code.clone(), 12.0, code_color);
                    });
                    spawn_label(
                        top,
                        format!("({}p)", entry.phase_count),
                        10.0,
                        if entry.access_state == ChapterAccessState::Locked {
                            COLOR_TEXT_MUTED
                        } else {
                            COLOR_TEXT
                        },
                    );
                });

            // Bottom line: status pill   ACTIVE
            inner
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|bottom| {
                    bottom
                        .spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..Default::default()
                            },
                            BackgroundColor(badge_bg),
                            BorderColor::all(badge_border),
                        ))
                        .with_children(|pill| {
                            spawn_label(pill, badge, 10.0, badge_text);
                        });
                    if is_selected {
                        spawn_label(bottom, "VIEW", 9.0, theme.code_accent);
                    }
                });
        });
    });
}

fn spawn_story_node_connector(row: &mut ChildSpawnerCommands, target_color: Color) {
    let line_color = blend_srgb(COLOR_PANEL, target_color, 0.72);
    row.spawn(Node {
        width: Val::Px(34.0),
        height: Val::Px(64.0),
        flex_shrink: 0.0,
        flex_direction: FlexDirection::Row,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: Val::Px(2.0),
        ..Default::default()
    })
    .with_children(|conn| {
        conn.spawn((
            Node {
                width: Val::Px(8.0),
                height: Val::Px(2.0),
                ..Default::default()
            },
            BackgroundColor(line_color),
        ));
        spawn_label(conn, ">", 12.0, target_color);
        conn.spawn((
            Node {
                width: Val::Px(6.0),
                height: Val::Px(2.0),
                ..Default::default()
            },
            BackgroundColor(line_color),
        ));
    });
}

#[allow(deprecated)]
fn spawn_story_node_card(
    row: &mut ChildSpawnerCommands,
    step_number: usize,
    node: &ef_hsr_story_mode_campaign::catalog::StoryNodeDefinition,
) {
    let style = story_node_style(node.kind);
    row.spawn((
        ArenaButtonAction::HubStoryStartNode(node.node_id.clone()),
        Interaction::default(),
        ArenaButtonStyle {
            normal: style.bg,
            hover: style.hover,
            pressed: style.pressed,
        },
        Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(220.0),
            height: Val::Px(64.0),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(Val::Px(2.0)),
            overflow: Overflow::clip(),
            ..Default::default()
        },
        BackgroundColor(style.bg),
        BorderColor::all(style.border),
    ))
    .with_children(|card| {
        card.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(3.0),
                ..Default::default()
            },
            BackgroundColor(style.border),
        ));
        card.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|inner| {
            inner
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..Default::default()
                })
                .with_children(|hdr| {
                    spawn_label(
                        hdr,
                        format!("NODE {step_number}  |  {}", style.kind_label),
                        10.0,
                        style.border,
                    );
                    spawn_label(hdr, "START >", 10.0, COLOR_TEXT_MUTED);
                });
            spawn_label(inner, node.title.clone(), 13.0, COLOR_TEXT);
        });
    });
}

/// Marker component tagging the Desktop Lapidary Gem Optics readout strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LapidaryOpticsReadoutStripMarker;

/// Marker component tagging the Desktop Lapidary Gem Optics text label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LapidaryOpticsReadoutTextMarker;

/// Quick-preset definition for the Desktop Lapidary Forge Cut/Mineral selector strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LapidaryQuickPreset {
    /// Short pure-ASCII display label shown on the preset pill.
    pub label: &'static str,
    /// Index into `ef_lapidary_bevy_ui::ALL_MINERALS`.
    pub mineral_index: usize,
    /// Index into `ef_lapidary_bevy_ui::ALL_CUTS`.
    pub cut_index: usize,
    /// Intaglio / reverse-intaglio carving preview tier.
    pub intaglio_tier: IntaglioTierPreview,
}

/// Four canonical Desktop Lapidary quick presets covering standard and intaglio tiers.
pub const LAPIDARY_QUICK_PRESETS: [LapidaryQuickPreset; 4] = [
    LapidaryQuickPreset {
        label: "Quartz Brilliant",
        mineral_index: 0,
        cut_index: 0,
        intaglio_tier: IntaglioTierPreview::None,
    },
    LapidaryQuickPreset {
        label: "Emerald Step",
        mineral_index: 1,
        cut_index: 1,
        intaglio_tier: IntaglioTierPreview::FrontSignet,
    },
    LapidaryQuickPreset {
        label: "Corundum Intaglio",
        mineral_index: 5,
        cut_index: 2,
        intaglio_tier: IntaglioTierPreview::ReverseCharacter,
    },
    LapidaryQuickPreset {
        label: "Diamond Essex",
        mineral_index: 11,
        cut_index: 9,
        intaglio_tier: IntaglioTierPreview::EssexCrystalMasterwork,
    },
];

/// Marker component tagging the Desktop Lapidary Forge quick-preset pill strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LapidaryQuickPresetBarMarker;

/// Marker component tagging an individual Lapidary quick-preset button by index.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LapidaryQuickPresetButtonMarker(pub usize);

/// Applies a preset from [`LAPIDARY_QUICK_PRESETS`] onto a [`LapidaryBenchState`].
pub fn apply_lapidary_quick_preset(bench: &mut LapidaryBenchState, index: usize) -> bool {
    let Some(preset) = LAPIDARY_QUICK_PRESETS.get(index) else {
        return false;
    };
    bench.select_mineral(ALL_MINERALS[preset.mineral_index]);
    bench.select_cut(ALL_CUTS[preset.cut_index]);
    bench.select_intaglio_preview(preset.intaglio_tier);
    bench.sync_material_descriptor();
    true
}

/// Formats the pure-ASCII Desktop Lapidary Gem Optics readout (`RI / Disp / Cut / Relief`)
/// matching Browser WASM parity from a live [`LapidaryBenchState`].
#[must_use]
pub fn format_lapidary_optics_readout(bench: &LapidaryBenchState) -> String {
    let spec = bench.material_descriptor.preset.spec();
    let ior = if spec.ior_d.is_finite() {
        spec.ior_d
    } else {
        1.544
    };
    let disp = if spec.dispersion_fc.is_finite() {
        spec.dispersion_fc
    } else {
        0.013
    };
    let relief_um = match bench.selected_intaglio_preview {
        IntaglioTierPreview::None => 0_u32,
        IntaglioTierPreview::FrontSignet | IntaglioTierPreview::ReverseCharacter => 950_u32,
        IntaglioTierPreview::EssexCrystalMasterwork => 1_800_u32,
    };
    format!(
        "RI: {ior:.3} | Disp: {disp:.3} | Cut: {:?} | Relief: {relief_um} um ({})",
        bench.selected_cut,
        bench.selected_intaglio_preview.badge_label()
    )
}

/// Marker component tagging the Story panel guarantee pills row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryGuaranteePillsMarker;

/// Marker component tagging an always-visible `[SPOILER FIREWALL: ACTIVE]` pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpoilerFirewallPillMarker;

/// Marker component tagging an always-visible `[STARTERS SAFE]` pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartersSafePillMarker;

/// Spawns a compact wrapped, `B0004`-safe, pure-ASCII two-pill guarantee row with custom labels.
pub(crate) fn spawn_labeled_pill_pair<M: Component, L: Component, R: Component>(
    parent: &mut ChildSpawnerCommands,
    row_marker: M,
    left: (L, &'static str, Color),
    right: (R, &'static str, Color),
) {
    let (left_marker, left_label, left_color) = left;
    let (right_marker, right_label, right_color) = right;
    parent
        .spawn((
            row_marker,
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
            row.spawn((
                left_marker,
                Node {
                    padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_CARD),
                BorderColor::all(left_color),
            ))
            .with_children(|pill| {
                spawn_label(pill, left_label, 10.0, left_color);
            });
            row.spawn((
                right_marker,
                Node {
                    padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_CARD),
                BorderColor::all(right_color),
            ))
            .with_children(|pill| {
                spawn_label(pill, right_label, 10.0, right_color);
            });
        });
}

/// Spawns a compact wrapped, `B0004`-safe, pure-ASCII guarantee pill pair
/// (`[SPOILER FIREWALL: ACTIVE]` + `[STARTERS SAFE]`).
pub(crate) fn spawn_guarantee_pills_row<M: Component>(
    parent: &mut ChildSpawnerCommands,
    row_marker: M,
) {
    spawn_labeled_pill_pair(
        parent,
        row_marker,
        (
            SpoilerFirewallPillMarker,
            "[SPOILER FIREWALL: ACTIVE]",
            COLOR_TEAL,
        ),
        (StartersSafePillMarker, "[STARTERS SAFE]", COLOR_EMERALD),
    );
}

fn spawn_story_panel(
    parent: &mut ChildSpawnerCommands,
    hub: &DesktopModeHubResource,
    lapidary_bench: Option<&LapidaryBenchState>,
) {
    spawn_guarantee_pills_row(parent, StoryGuaranteePillsMarker);
    let chapters = hub.story.chapter_select();
    let cleared = chapters
        .iter()
        .filter(|c| c.access_state == ChapterAccessState::ClearedReplayable)
        .count();
    spawn_label(
        parent,
        format!(
            "Progress: {cleared}/6 Chapters Cleared  |  Active OST Stem: {}",
            hub.story.active_music_stem_cue()
        ),
        12.0,
        COLOR_TEXT,
    );

    let default_bench = LapidaryBenchState::default();
    let bench_ref = lapidary_bench.unwrap_or(&default_bench);
    let optics_text = format_lapidary_optics_readout(bench_ref);
    parent
        .spawn((
            LapidaryOpticsReadoutStripMarker,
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
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|strip| {
            spawn_label(strip, "Lapidary Optics:", 10.5, COLOR_GOLD);
            strip.spawn((
                LapidaryOpticsReadoutTextMarker,
                Text::new(optics_text),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.5),
                    ..Default::default()
                },
                TextColor(COLOR_TEAL),
            ));
        });

    parent
        .spawn((
            LapidaryQuickPresetBarMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(3.0),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
        ))
        .with_children(|row| {
            spawn_label(row, "Lapidary Presets:", 10.0, COLOR_TEXT_MUTED);
            for (idx, preset) in LAPIDARY_QUICK_PRESETS.iter().enumerate() {
                let active = bench_ref.selected_cut == ALL_CUTS[preset.cut_index]
                    && bench_ref.selected_intaglio_preview == preset.intaglio_tier;
                let border = if active { COLOR_GOLD } else { COLOR_TEAL };
                let bg = if active { COLOR_CARD } else { COLOR_PANEL_ALT };
                #[allow(deprecated)]
                row.spawn((
                    LapidaryQuickPresetButtonMarker(idx),
                    ArenaButtonAction::ApplyLapidaryQuickPreset(idx),
                    bevy::ui::Interaction::default(),
                    crate::ui::ArenaButtonStyle::from_base(bg),
                    Node {
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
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
                        preset.label,
                        10.0,
                        if active { COLOR_GOLD } else { COLOR_TEXT },
                    );
                });
            }
        });

    // 6 planetary chapter tabs with distinct thematic accent border/tint and clear state badges.
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(8.0),
            row_gap: Val::Px(6.0),
            ..Default::default()
        })
        .with_children(|row| {
            for entry in &chapters {
                spawn_story_chapter_tab(
                    row,
                    entry,
                    entry.chapter_number == hub.selected_story_chapter,
                );
            }
        });

    // Selected chapter header & connected 3-node progression row
    let target_id = PlanetaryChapterId::ALL
        .iter()
        .copied()
        .find(|c| c.chapter_number() == hub.selected_story_chapter)
        .unwrap_or(PlanetaryChapterId::HertaSpaceStation);
    let active_theme = story_planet_theme(target_id);
    if let Some(chapter) = hub
        .story
        .chapters()
        .iter()
        .find(|c| c.chapter_id == target_id)
    {
        parent
            .spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                margin: UiRect::top(Val::Px(6.0)),
                ..Default::default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Node {
                        width: Val::Px(4.0),
                        height: Val::Px(18.0),
                        ..Default::default()
                    },
                    BackgroundColor(active_theme.accent),
                ));
                spawn_label(
                    hdr,
                    format!("[{}]", chapter.set_code),
                    13.0,
                    active_theme.code_accent,
                );
                spawn_label(
                    hdr,
                    format!("{}  |  Boss: {}", chapter.title, chapter.boss_name),
                    13.0,
                    COLOR_GOLD,
                );
            });

        parent
            .spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::NoWrap,
                align_items: AlignItems::Center,
                margin: UiRect::top(Val::Px(2.0)),
                ..Default::default()
            })
            .with_children(|row| {
                for (idx, node) in chapter.nodes.iter().enumerate() {
                    if idx > 0 {
                        let style = story_node_style(node.kind);
                        spawn_story_node_connector(row, style.border);
                    }
                    spawn_story_node_card(row, idx + 1, node);
                }
            });
    }

    if let Some(enc) = hub.story.active_encounter_view() {
        parent
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    margin: UiRect::top(Val::Px(10.0)),
                    padding: UiRect::all(Val::Px(10.0)),
                    row_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
                BorderColor::all(COLOR_CRIMSON),
            ))
            .with_children(|box_node| {
                spawn_label(
                    box_node,
                    format!(
                        "ACTIVE BOSS: {}  |  HP: {}/{}  |  Phase {}/{}  |  Emblem: {}",
                        enc.boss_name,
                        enc.current_hp,
                        enc.max_hp,
                        enc.active_phase_number,
                        enc.total_phases,
                        enc.active_emblem
                    ),
                    13.0,
                    COLOR_AMBER,
                );
                spawn_label(
                    box_node,
                    format!(
                        "OST Stem: {}  |  Modifier: {}",
                        enc.active_music_stem_cue, enc.active_modifier
                    ),
                    11.0,
                    COLOR_TEAL,
                );
                box_node
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        margin: UiRect::top(Val::Px(4.0)),
                        ..Default::default()
                    })
                    .with_children(|btns| {
                        spawn_button(
                            btns,
                            "Strike Boss (25 DMG)",
                            ArenaButtonAction::HubStoryDealBossDamage(25),
                            COLOR_CRIMSON,
                            COLOR_PANEL,
                        );
                        spawn_button(
                            btns,
                            "Advance Non-Boss Node",
                            ArenaButtonAction::HubStoryCompleteNode,
                            COLOR_EMERALD,
                            COLOR_PANEL,
                        );
                    });
            });
    } else {
        parent
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    margin: UiRect::top(Val::Px(12.0)),
                    padding: UiRect::top(Val::Px(10.0)),
                    border: UiRect::top(Val::Px(1.0)),
                    column_gap: Val::Px(12.0),
                    ..Default::default()
                },
                BorderColor::all(COLOR_BORDER_MUTED),
            ))
            .with_children(|footer| {
                spawn_button(
                    footer,
                    "Advance Non-Boss Node",
                    ArenaButtonAction::HubStoryCompleteNode,
                    COLOR_EMERALD,
                    COLOR_PANEL_ALT,
                );
                spawn_label(
                    footer,
                    "Flow: Briefing -> Skirmish -> Boss Encounter",
                    11.0,
                    COLOR_TEXT_MUTED,
                );
            });
    }
}

fn spawn_roguelike_panel(parent: &mut ChildSpawnerCommands, hub: &DesktopModeHubResource) {
    let rl = &hub.roguelike;
    // Sub-screen tabs
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            for (label, screen) in [
                ("Star-Map", ActiveScreen::StarMap),
                ("Blessing Draft", ActiveScreen::BlessingDraft),
                ("Currency Shop", ActiveScreen::ShopRespite),
                ("Co-op Raid & Betrayal", ActiveScreen::RaccoonRaidHud),
            ] {
                let active = rl.active_screen == screen;
                spawn_button(
                    row,
                    label,
                    ArenaButtonAction::HubRoguelikeSwitchScreen(screen),
                    if active {
                        COLOR_EMERALD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    if active { COLOR_CARD } else { COLOR_PANEL_ALT },
                );
            }
        });

    match rl.active_screen {
        ActiveScreen::StarMap => {
            let map = rl.star_map_view();
            spawn_label(
                parent,
                format!(
                    "{} - {} Star-Map Nodes (Clickable highlighted)",
                    map.act_title,
                    map.nodes.len()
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
                .with_children(|grid| {
                    for node in map.nodes.iter().take(10) {
                        let tag = match node.kind {
                            NodeKind::Start => "Start",
                            NodeKind::Combat => "Combat",
                            NodeKind::Elite => "Elite",
                            NodeKind::CurioShop => "Shop",
                            NodeKind::Respite => "Respite",
                            NodeKind::Occurrence => "Event",
                            NodeKind::RewardVault => "Vault",
                            NodeKind::ActBoss => "Boss",
                        };
                        spawn_button(
                            grid,
                            format!("#{} {tag}", node.id),
                            ArenaButtonAction::HubRoguelikeTravelNode(node.id),
                            if node.clickable {
                                COLOR_EMERALD
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            COLOR_CARD,
                        );
                    }
                });
        }
        ActiveScreen::BlessingDraft => {
            if let Some(modal) = rl.blessing_draft_modal() {
                spawn_label(
                    parent,
                    format!("3-Card Blessing Draft ({} cards)", modal.cards.len()),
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
                        for (idx, opt) in modal.cards.iter().enumerate() {
                            spawn_button(
                                row,
                                format!("Pick: {} ({})", opt.name, opt.path_badge),
                                ArenaButtonAction::HubRoguelikePickBlessing(idx),
                                COLOR_SAPPHIRE,
                                COLOR_CARD,
                            );
                        }
                    });
            } else {
                spawn_label(
                    parent,
                    "No active Blessing Draft right now. Travel to a Combat or Reward Vault node.",
                    11.0,
                    COLOR_TEXT_MUTED,
                );
            }
        }
        ActiveScreen::ShopRespite => {
            let view = rl.shop_respite_view();
            spawn_label(
                parent,
                format!(
                    "Currency Wars Shop / Respite - Fragments: {} | {} Curios",
                    view.wallet_balance,
                    view.curio_offers.len()
                ),
                12.0,
                COLOR_GOLD,
            );
            parent
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(6.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_button(
                        row,
                        "Leave Shop",
                        ArenaButtonAction::HubRoguelikeLeaveShop,
                        COLOR_BORDER_MUTED,
                        COLOR_PANEL_ALT,
                    );
                });
        }
        ActiveScreen::Occurrence => {
            spawn_label(parent, "Occurrence Event Active", 12.0, COLOR_GOLD);
        }
        ActiveScreen::RaccoonRaidHud => {
            if let Some(hud) = rl.raccoon_raid_hud() {
                spawn_label(
                    parent,
                    format!(
                        "Co-op Raid Boss: {} ({}/{} HP)  |  Vault: {} frags  |  Turn {}",
                        hud.boss.name,
                        hud.boss.hp,
                        hud.boss.max_hp,
                        hud.vault.fragments,
                        hud.turn_number
                    ),
                    12.0,
                    COLOR_GOLD,
                );
                if let Some(banner) = &hud.alert_banner {
                    spawn_label(
                        parent,
                        format!(
                            "BETRAYAL ALERT: {} (Turn {}, Instigator Seat {})",
                            banner.headline, banner.turn_number, banner.instigator.0
                        ),
                        13.0,
                        COLOR_CRIMSON,
                    );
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
                            "Advance Raid Turn",
                            ArenaButtonAction::HubRaidAdvanceTurn,
                            COLOR_SAPPHIRE,
                            COLOR_PANEL_ALT,
                        );
                        spawn_button(
                            row,
                            "Strike Raid Boss (30)",
                            ArenaButtonAction::HubRaidAttackBoss(30),
                            COLOR_GOLD,
                            COLOR_PANEL_ALT,
                        );
                        if !hud.confirm_modal.open {
                            spawn_button(
                                row,
                                "Flip the Table (Betray!)",
                                ArenaButtonAction::HubRaidOpenBetrayalConfirm,
                                COLOR_CRIMSON,
                                COLOR_PANEL_ALT,
                            );
                        } else {
                            spawn_button(
                                row,
                                "CONFIRM BETRAYAL",
                                ArenaButtonAction::HubRaidConfirmBetrayal,
                                COLOR_CRIMSON,
                                COLOR_CARD,
                            );
                            spawn_button(
                                row,
                                "Cancel Betrayal",
                                ArenaButtonAction::HubRaidCancelBetrayal,
                                COLOR_BORDER_MUTED,
                                COLOR_PANEL_ALT,
                            );
                        }
                        if hud.response_bar.is_some() {
                            spawn_button(
                                row,
                                "Loyalist: Brace",
                                ArenaButtonAction::HubRaidRespondLoyalist,
                                COLOR_EMERALD,
                                COLOR_PANEL_ALT,
                            );
                        }
                    });
            }
        }
    }
}

fn spawn_tutorial_panel(parent: &mut ChildSpawnerCommands, hub: &DesktopModeHubResource) {
    let chapters = hub.tutorial.available_chapters();
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            for ch in &chapters {
                let active = hub.tutorial.current_chapter() == Some(ch.id);
                let tag = if ch.completed {
                    "DONE"
                } else if ch.unlocked {
                    "OPEN"
                } else {
                    "LOCKED"
                };
                spawn_button(
                    row,
                    format!("Ch.{} {} [{tag}]", ch.id.number(), ch.title),
                    ArenaButtonAction::HubTutorialStartChapter(ch.id),
                    if active {
                        COLOR_EMERALD
                    } else if ch.unlocked {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    if active { COLOR_CARD } else { COLOR_PANEL_ALT },
                );
            }
        });

    if let Some(prompt) = hub.tutorial.current_prompt() {
        spawn_label(
            parent,
            format!(
                "{}: {} - {}",
                prompt.speaker.name(),
                prompt.headline,
                prompt.body
            ),
            12.0,
            COLOR_TEXT,
        );
    }
    if let Some(spotlight) = hub.tutorial.current_spotlight() {
        spawn_label(
            parent,
            format!(
                "SPOTLIGHT: {} (pulse: {:?})",
                spotlight.target_widget_id, spotlight.pulse_hint
            ),
            12.0,
            COLOR_AMBER,
        );
    }
    if let Some(hint) = &hub.last_tutorial_hint {
        spawn_label(
            parent,
            format!("HINT [{:?}]: {}", hint.tier, hint.text),
            11.0,
            COLOR_TEAL,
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
                "Complete Guided Step",
                ArenaButtonAction::HubTutorialCompleteStep,
                COLOR_EMERALD,
                COLOR_PANEL_ALT,
            );
            spawn_button(
                row,
                "Hint (3-Tier)",
                ArenaButtonAction::HubTutorialRequestHint,
                COLOR_TEAL,
                COLOR_PANEL_ALT,
            );
            spawn_button(
                row,
                "Undo Last Step",
                ArenaButtonAction::HubTutorialUndo,
                COLOR_AMBER,
                COLOR_PANEL_ALT,
            );
        });
}

/// Marker component tagging the Glossary canonical `MechanicCategory` filter strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlossaryCategoryStripMarker;

/// Marker component tagging a single Glossary category filter pill (`None` = All).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlossaryCategoryButtonMarker(pub Option<MechanicCategory>);

/// Marker component tagging the Glossary live category count readout label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlossaryCategoryReadoutMarker;

/// Marker component tagging the Settings zero-restart diagnostic & reset strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsDiagnosticStripMarker;

/// Marker component tagging the Settings diagnostic summary text label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsDiagnosticTextMarker;

/// Marker component tagging the Settings "Reset Defaults" button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsResetDefaultsButtonMarker;

/// Pure-ASCII short button label matching the canonical Browser WASM glossary categories.
#[must_use]
pub const fn glossary_category_short_label(category: MechanicCategory) -> &'static str {
    match category {
        MechanicCategory::EvergreenCombat => "Evergreen",
        MechanicCategory::CommanderCoreRules => "Core Rules",
        MechanicCategory::NonEvergreenCommander => "Commander",
        MechanicCategory::ElysianHsr => "HSR",
    }
}

/// Returns `(total_count, per_category_counts)` partitioning all offline glossary mechanics
/// across [`MechanicCategory::ALL`] deterministically.
#[must_use]
pub fn glossary_category_counts(
    explainer: &MechanicExplainer,
) -> (usize, Vec<(MechanicCategory, usize)>) {
    let entries = explainer.entries();
    let per_cat = MechanicCategory::ALL
        .iter()
        .copied()
        .map(|cat| (cat, entries.iter().filter(|e| e.category == cat).count()))
        .collect();
    (entries.len(), per_cat)
}

/// Formats the All-Modes Hub glossary button label from the live offline catalog count.
#[must_use]
pub fn format_glossary_hub_label(explainer: &MechanicExplainer) -> String {
    let total = explainer.entries().len();
    format!("Glossary ({total} Mechanics)")
}

fn spawn_glossary_panel(parent: &mut ChildSpawnerCommands, hub: &DesktopModeHubResource) {
    let (total_mechanics, cat_counts) = glossary_category_counts(&hub.explainer);
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            spawn_label(
                row,
                format!(
                    "Catalog: {total_mechanics} offline mechanics  |  Depth: {}  |  Query: \"{}\"",
                    hub.explain_depth.label(),
                    hub.glossary_query
                ),
                12.0,
                COLOR_TEXT,
            );
            for depth in ExplainDepth::ALL {
                let active = hub.explain_depth == depth;
                spawn_button(
                    row,
                    depth.label(),
                    ArenaButtonAction::HubSetExplainDepth(depth),
                    if active {
                        COLOR_EMERALD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    if active { COLOR_CARD } else { COLOR_PANEL_ALT },
                );
            }
        });

    let matching_entries: Vec<_> = if hub.glossary_query.trim().is_empty() {
        hub.explainer
            .entries()
            .iter()
            .filter(|e| hub.glossary_category.is_none_or(|c| e.category == c))
            .map(|entry| {
                (
                    entry.name.clone(),
                    entry.cr_citation.clone(),
                    entry.text_for(hub.explain_depth).to_owned(),
                )
            })
            .collect()
    } else {
        hub.explainer
            .search_mechanics(&hub.glossary_query)
            .into_iter()
            .filter_map(|res| {
                let entry = hub.explainer.get(&res.mechanic_id)?;
                if hub.glossary_category.is_some_and(|c| entry.category != c) {
                    return None;
                }
                Some((
                    res.name,
                    res.cr_citation,
                    entry.text_for(hub.explain_depth).to_owned(),
                ))
            })
            .collect()
    };
    let shown_count = matching_entries.len();
    let active_cat_label = hub
        .glossary_category
        .map_or("All", glossary_category_short_label);

    // Canonical MechanicCategory partition strip (pure ASCII, B0004-safe, wrapped)
    parent
        .spawn((
            GlossaryCategoryStripMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|strip| {
            let all_active = hub.glossary_category.is_none();
            #[allow(deprecated)]
            strip
                .spawn((
                    GlossaryCategoryButtonMarker(None),
                    ArenaButtonAction::HubGlossarySetCategory(None),
                    Interaction::default(),
                    ArenaButtonStyle::from_base(if all_active { COLOR_CARD } else { COLOR_PANEL_ALT }),
                    Node {
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(if all_active { COLOR_CARD } else { COLOR_PANEL_ALT }),
                    BorderColor::all(if all_active { COLOR_GOLD } else { COLOR_BORDER_MUTED }),
                ))
                .with_children(|b| {
                    spawn_label(b, format!("All ({total_mechanics})"), 10.0, COLOR_TEXT);
                });
            for (cat, count) in &cat_counts {
                let active = hub.glossary_category == Some(*cat);
                let label = format!("{} ({count})", glossary_category_short_label(*cat));
                #[allow(deprecated)]
                strip
                    .spawn((
                        GlossaryCategoryButtonMarker(Some(*cat)),
                        ArenaButtonAction::HubGlossarySetCategory(Some(*cat)),
                        Interaction::default(),
                        ArenaButtonStyle::from_base(if active { COLOR_CARD } else { COLOR_PANEL_ALT }),
                        Node {
                            padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(if active { COLOR_CARD } else { COLOR_PANEL_ALT }),
                        BorderColor::all(if active { COLOR_GOLD } else { COLOR_BORDER_MUTED }),
                    ))
                    .with_children(|b| {
                        spawn_label(b, label, 10.0, COLOR_TEXT);
                    });
            }
            strip.spawn((
                GlossaryCategoryReadoutMarker,
                Text::new(format!(
                    "Showing {shown_count} / {total_mechanics} Mechanics | Category: {active_cat_label}"
                )),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.0),
                    ..Default::default()
                },
                TextColor(COLOR_TEAL),
            ));
        });

    // Quick offline search filter buttons
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            for query in ["", "flying", "deathtouch", "ward", "command tax", "storm"] {
                let label = if query.is_empty() { "All" } else { query };
                let active = hub.glossary_query == query;
                spawn_button(
                    row,
                    label,
                    ArenaButtonAction::HubGlossarySetQuery(query.to_owned()),
                    if active {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_PANEL_ALT,
                );
            }
        });

    let results: Vec<(String, String, String)> = matching_entries.into_iter().take(8).collect();

    for (name, cr, body) in results {
        parent
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(6.0)),
                    row_gap: Val::Px(2.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
                BorderColor::all(COLOR_BORDER_MUTED),
            ))
            .with_children(|item| {
                spawn_label(item, format!("{name}  [{cr}]"), 12.0, COLOR_GOLD);
                spawn_label(item, body, 10.0, COLOR_TEXT);
            });
    }
}

/// Marker component tagging the 7-tier canonical VRAM badge row in the Perf/Settings panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramTierBadgeStripMarker;

/// Marker component tagging a single canonical VRAM tier badge (`2G..24G`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramTierBadgeMarker {
    /// Nominal VRAM tier size in GiB (`2`, `4`, `6`, `8`, `12`, `16`, or `24`).
    pub total_gib: u32,
    /// Usable VRAM budget in MiB after reserving 10% OS/compositor headroom.
    pub usable_mib: u32,
}

/// Returns the canonical 7-tier VRAM badge tuples `(label, total_gib, usable_mib)` derived
/// directly from [`GpuVramTier::ALL`] (`2G..24G`, 10% OS reserve).
#[must_use]
pub fn canonical_vram_tier_badges() -> Vec<(String, u32, u32)> {
    GpuVramTier::ALL
        .iter()
        .map(|tier| {
            let total_gib = tier.total_mib() / 1_024;
            (format!("{total_gib}G"), total_gib, tier.usable_budget_mib())
        })
        .collect()
}

/// Marker component tagging the Settings/Perf HUD live `343 m/s` thunder delay strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsThunderDelayStripMarker;

/// Marker component tagging the Settings/Perf HUD live `Motion: Full / Reduced (0ms)` badge.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsMotionBadgeMarker;

/// Formats the pure-ASCII Settings/Perf HUD motion status badge from accessibility state.
#[must_use]
pub const fn format_settings_motion_badge(reduced_motion: bool) -> &'static str {
    if reduced_motion {
        "Motion: Reduced (0ms)"
    } else {
        "Motion: Full"
    }
}

/// Marker component tagging the Settings/Perf HUD live zero-restart VRAM budget bar container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsVramBudgetBarMarker;

/// Marker component tagging the filled portion of the Settings/Perf HUD VRAM budget bar.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsVramBudgetFillMarker;

/// Marker component tagging the Settings/Perf HUD live VRAM budget readout badge text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsVramBudgetTextMarker;

/// Pure-ASCII live VRAM budget snapshot computed directly from [`ef_live_settings::estimate_vram`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsVramBudgetSummary {
    /// Total estimated VRAM usage (MiB).
    pub total_estimated_mb: u64,
    /// Available hardware budget ceiling (MiB) after OS reserve.
    pub available_budget_mb: u64,
    /// Clamped usage percentage (`0..=100`).
    pub usage_pct: u8,
    /// Safety tier emitted by `estimate_vram`.
    pub status: VramStatus,
    /// Single-line pure-ASCII readout text.
    pub label: String,
}

/// Computes the Settings/Perf HUD live zero-restart VRAM budget readout by delegating
/// directly to [`ef_live_settings::estimate_vram`] (zero duplicated math).
#[must_use]
pub fn compute_settings_vram_budget_summary(
    hub: &DesktopModeHubResource,
) -> SettingsVramBudgetSummary {
    let tier = hub.perf_hud.snapshot().tier;
    let (hw_preset, gfx_preset) = match tier {
        RenderQualityTier::DesktopUltraRaytraced => {
            (HardwarePreset::DesktopRtx4090_24Gb, GraphicsPreset::Ultra)
        }
        RenderQualityTier::DesktopHighSolari => {
            (HardwarePreset::MidRange_8Gb, GraphicsPreset::High)
        }
        RenderQualityTier::BrowserWebGpu | RenderQualityTier::BrowserWebGl2Fallback => {
            (HardwarePreset::IntegratedWebGpu_2Gb, GraphicsPreset::Low)
        }
        RenderQualityTier::MobileVulkanMetal => {
            (HardwarePreset::MobileSoc_4Gb, GraphicsPreset::Medium)
        }
        RenderQualityTier::MobileThermalSaver => {
            (HardwarePreset::MobileSoc_4Gb, GraphicsPreset::Low)
        }
    };
    let profile = HardwareProfile::from_preset(hw_preset);
    let mut settings = GameSettingsV1::from_preset(gfx_preset);
    settings.card_art = hub.card_art_settings.clone();
    let breakdown = estimate_vram(&profile, &settings);
    let ratio = if breakdown.usage_ratio.is_finite() {
        breakdown.usage_ratio.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let usage_pct = (ratio * 100.0).round() as u8;
    let tier_label = match breakdown.status {
        VramStatus::Green => "GREEN",
        VramStatus::Yellow => "YELLOW",
        VramStatus::Red => "RED",
    };
    let label = format!(
        "VRAM Budget: {}/{} MiB ({usage_pct}%) [{tier_label}] | Zero-Restart",
        breakdown.total_estimated_mb, breakdown.available_budget_mb
    );
    SettingsVramBudgetSummary {
        total_estimated_mb: breakdown.total_estimated_mb,
        available_budget_mb: breakdown.available_budget_mb,
        usage_pct,
        status: breakdown.status,
        label,
    }
}

/// Marker component tagging the Settings panel live Card Art style/cache strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsCardArtStripMarker;

/// Marker component tagging the Settings panel live Card Art cache coverage text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsCardArtCoverageTextMarker;

/// Formats the live Card Art cache coverage & settings summary string.
#[must_use]
pub fn format_card_art_cache_coverage_label(settings: &CardArtSettings) -> String {
    let fallback = if settings.auto_fallback_procedural {
        "ON"
    } else {
        "OFF"
    };
    format!(
        "Card Art: {} | Res: {} | Cache Cap: {} MiB | Procedural Fallback: {fallback} | Zero-Restart",
        settings.art_style.label(),
        settings.preferred_resolution.label(),
        settings.cache_max_mib,
    )
}

/// Marker component tagging the Settings/Perf HUD live `343 m/s` thunder delay readout text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsThunderDelayTextMarker;

/// Formats the Settings/Perf HUD live thunder speed-of-sound delay readout directly from
/// existing [`crate::g144_weather_hud_bridge::G144WeatherHudState`] and
/// [`crate::g77_g78_ux::format_thunder_binaural_readout`] helpers (zero duplicated physics).
#[must_use]
pub fn format_settings_thunder_delay_readout(
    g144_weather: Option<&crate::g144_weather_hud_bridge::G144WeatherHudState>,
) -> String {
    let dist_m = g144_weather.map_or(0.0, |w| {
        if let Some(preview_m) = w.preview_thunder_distance_m {
            preview_m as f32
        } else {
            (w.thunder_delay_ms as f32 / 1_000.0) * bevy_weather_core::SPEED_OF_SOUND_MPS
        }
    });
    let azimuth_deg = if dist_m > 0.0 { -45.0 } else { 0.0 };
    crate::g77_g78_ux::format_thunder_binaural_readout(
        dist_m,
        azimuth_deg,
        crate::g77_g78_ux::WOODWORTH_DEFAULT_HEAD_RADIUS_M,
    )
}

fn spawn_perf_hud_panel(
    parent: &mut ChildSpawnerCommands,
    hub: &DesktopModeHubResource,
    g144_weather: Option<&crate::g144_weather_hud_bridge::G144WeatherHudState>,
) {
    parent
        .spawn((
            SettingsDiagnosticStripMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(COLOR_EMERALD),
        ))
        .with_children(|strip| {
            strip.spawn((
                SettingsDiagnosticTextMarker,
                Text::new(
                    "Zero-Restart Hot-Reload: ACTIVE | VRAM Tiers: 2G..24G (10% OS Reserve) | Cloud Calls: 0",
                ),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.0),
                    ..Default::default()
                },
                TextColor(COLOR_EMERALD),
            ));
            #[allow(deprecated)]
            strip
                .spawn((
                    SettingsResetDefaultsButtonMarker,
                    ArenaButtonAction::HubResetSettingsDefaults,
                    Interaction::default(),
                    ArenaButtonStyle::from_base(COLOR_PANEL_ALT),
                    Node {
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_AMBER),
                ))
                .with_children(|b| {
                    spawn_label(b, "Reset Defaults", 10.0, COLOR_AMBER);
                });
        });

    let thunder_text = format_settings_thunder_delay_readout(g144_weather);
    parent
        .spawn((
            SettingsThunderDelayStripMarker,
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
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|strip| {
            spawn_label(strip, "Thunder Delay:", 10.0, COLOR_GOLD);
            strip.spawn((
                SettingsThunderDelayTextMarker,
                Text::new(thunder_text),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.0),
                    ..Default::default()
                },
                TextColor(COLOR_TEAL),
            ));
        });

    let snap = hub.perf_hud.snapshot();
    spawn_label(
        parent,
        format!(
            "Platform: {:?} (Rank {})  |  Tier: {:?}  |  Budget: {} us",
            snap.platform_target, snap.priority_rank, snap.tier, snap.frame_budget_us
        ),
        12.0,
        COLOR_GOLD,
    );
    spawn_label(
        parent,
        format!(
            "Frames: {}  |  P50: {} us  |  P95: {} us  |  P99: {} us  |  Draw Calls: {}",
            snap.percentiles.sample_count,
            snap.percentiles.p50_frame_us,
            snap.percentiles.p95_frame_us,
            snap.percentiles.p99_frame_us,
            snap.draw_calls
        ),
        11.0,
        COLOR_TEXT,
    );

    // 5 WCAG AAA Colorblind Mana-Pip Palettes
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            spawn_label(row, "Colorblind Palette:", 11.0, COLOR_TEXT_MUTED);
            for palette in ColorblindPalette::ALL {
                let active = hub.colorblind_palette() == palette;
                spawn_button(
                    row,
                    palette.as_str(),
                    ArenaButtonAction::HubSetColorblindPalette(palette),
                    if active {
                        COLOR_EMERALD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    if active { COLOR_CARD } else { COLOR_PANEL_ALT },
                );
            }
            let reduced_motion = hub.perf_hud.accessibility().reduced_motion;
            spawn_button(
                row,
                if reduced_motion {
                    "Reduced Motion: ON"
                } else {
                    "Reduced Motion: OFF"
                },
                ArenaButtonAction::HubToggleReducedMotion,
                COLOR_TEAL,
                COLOR_PANEL_ALT,
            );
            let motion_color = if reduced_motion {
                COLOR_AMBER
            } else {
                COLOR_EMERALD
            };
            row.spawn((
                SettingsMotionBadgeMarker,
                Node {
                    padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_CARD),
                BorderColor::all(motion_color),
            ))
            .with_children(|badge| {
                badge.spawn((
                    Text::new(format_settings_motion_badge(reduced_motion)),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.0),
                        ..Default::default()
                    },
                    bevy::text::TextLayout::no_wrap(),
                    TextColor(motion_color),
                ));
            });
        });

    // Live WCAG AAA Mana-Pip Swatches
    let glyphs = build_mana_palette(hub.colorblind_palette());
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            for g in &glyphs {
                let fg = hex_to_bevy_color(&g.foreground_hex);
                let bg = hex_to_bevy_color(&g.background_hex);
                row.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        ..Default::default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(fg),
                ))
                .with_children(|chip| {
                    chip.spawn((
                        Text::new(format!(
                            "{} {} ({:.1}:1)",
                            g.letter_badge,
                            g.ascii_symbol,
                            f32::from(u16::try_from(g.contrast_ratio_x100).unwrap_or(700)) / 100.0
                        )),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(10.0),
                            ..Default::default()
                        },
                        TextColor(fg),
                    ));
                });
            }
        });

    // Live Zero-Restart Card Art Style, Resolution & Cache Coverage Selector
    parent
        .spawn((
            SettingsCardArtStripMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|strip| {
            strip.spawn((
                SettingsCardArtCoverageTextMarker,
                Text::new(format_card_art_cache_coverage_label(&hub.card_art_settings)),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.0),
                    ..Default::default()
                },
                TextColor(COLOR_GOLD),
            ));
            strip
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_label(row, "Art Style:", 10.0, COLOR_TEXT_MUTED);
                    for style in CardArtStylePreference::ALL {
                        let active = hub.card_art_settings.art_style == style;
                        spawn_button(
                            row,
                            style.label(),
                            ArenaButtonAction::HubSetCardArtStyle(style),
                            if active {
                                COLOR_EMERALD
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if active { COLOR_CARD } else { COLOR_PANEL_ALT },
                        );
                    }
                });
            strip
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_label(row, "Art Res:", 10.0, COLOR_TEXT_MUTED);
                    for res in CardArtResolution::ALL {
                        let active = hub.card_art_settings.preferred_resolution == res;
                        spawn_button(
                            row,
                            res.label(),
                            ArenaButtonAction::HubSetCardArtResolution(res),
                            if active {
                                COLOR_TEAL
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if active { COLOR_CARD } else { COLOR_PANEL_ALT },
                        );
                    }
                    let fb = hub.card_art_settings.auto_fallback_procedural;
                    spawn_button(
                        row,
                        if fb { "Fallback: ON" } else { "Fallback: OFF" },
                        ArenaButtonAction::HubToggleCardArtFallback,
                        if fb {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_CARD,
                    );
                });
        });

    // Live Zero-Restart VRAM Budget Bar backed directly by ef_live_settings::estimate_vram
    let vram_summary = compute_settings_vram_budget_summary(hub);
    let vram_accent = match vram_summary.status {
        VramStatus::Green => COLOR_EMERALD,
        VramStatus::Yellow => COLOR_AMBER,
        VramStatus::Red => COLOR_CRIMSON,
    };
    parent
        .spawn((
            SettingsVramBudgetBarMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(vram_accent),
        ))
        .with_children(|bar| {
            bar.spawn((
                SettingsVramBudgetTextMarker,
                Text::new(vram_summary.label.clone()),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.0),
                    ..Default::default()
                },
                bevy::text::TextLayout::no_wrap(),
                TextColor(vram_accent),
            ));
            bar.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(6.0),
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
            ))
            .with_children(|track| {
                track.spawn((
                    SettingsVramBudgetFillMarker,
                    Node {
                        width: Val::Percent(f32::from(vram_summary.usage_pct)),
                        height: Val::Percent(100.0),
                        ..Default::default()
                    },
                    BackgroundColor(vram_accent),
                ));
            });
        });

    // Canonical 7-Tier VRAM Budgets (2G..24G, 10% OS reserve)
    parent
        .spawn((
            VramTierBadgeStripMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(4.0),
                overflow: Overflow::clip(),
                ..Default::default()
            },
        ))
        .with_children(|row| {
            spawn_label(row, "VRAM Tiers (10% OS reserve):", 10.5, COLOR_TEXT_MUTED);
            for (label, total_gib, usable_mib) in canonical_vram_tier_badges() {
                row.spawn((
                    VramTierBadgeMarker {
                        total_gib,
                        usable_mib,
                    },
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|chip| {
                    spawn_label(chip, format!("{label}: {usable_mib} MiB"), 9.5, COLOR_TEAL);
                });
            }
        });
}

/// Renders structured `ef-card-renderer-core` layout summary, `ef-rich-card-text` inline
/// mana pips & box-fit oracle text, `ef-mechanic-explainer` stacked hover popovers,
/// synergy interaction tips, and plain-English "Why Can't I Play This?" coach tips.
pub(crate) fn spawn_rich_inspector_sections(
    side: &mut ChildSpawnerCommands,
    hub: &DesktopModeHubResource,
    card_name: &str,
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
    keywords: &[String],
) {
    // 1. Structured compose_card_layout metadata
    let dummy_card = GuiCardView {
        object_id: 1,
        name: card_name.to_owned(),
        mana_cost: mana_cost.to_owned(),
        mana_value: 0,
        type_line: type_line.to_owned(),
        oracle_text: oracle_text.to_owned(),
        power: None,
        toughness: None,
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality: LegalityStatus::NotPlayable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: String::new(),
    };
    let scene = compose_gui_card_scene(&dummy_card, CardRenderLod::FullInspect);
    spawn_label(
        side,
        format!(
            "Frame: {} ({}L/{}T/{}I)",
            scene.frame_key,
            scene.layers.len(),
            scene.texts.len(),
            scene.icons.len()
        ),
        9.0,
        COLOR_TEXT_MUTED,
    );

    // 2. RichCardTypesetter dynamic box-fit + colored inline mana pips
    let laid_out = hub.typeset_oracle(oracle_text, None);
    let mut palette_colors = [COLOR_GOLD; 6];
    for g in build_mana_palette(hub.colorblind_palette()) {
        palette_colors[hud_color_slot(g.color)] = hex_to_bevy_color(&g.foreground_hex);
    }
    let rich_spans = tokenize_oracle_text(oracle_text, hub.colorblind_palette());
    let inline_pips: Vec<(String, Color)> = rich_spans
        .iter()
        .filter_map(|span| match span {
            RichTextSpan::InlineSymbol(sym) => {
                let code = sym.raw_token.trim_matches(|c| c == '{' || c == '}');
                let color = palette_colors[hud_color_slot(hud_color_for_code(code))];
                Some((sym.raw_token.clone(), color))
            }
            _ => None,
        })
        .collect();
    if !inline_pips.is_empty() {
        side.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(3.0),
            row_gap: Val::Px(2.0),
            ..Default::default()
        })
        .with_children(|row| {
            for (tok, color) in inline_pips.iter().take(10) {
                spawn_label(row, tok.clone(), 9.0, *color);
            }
        });
    }
    spawn_label(
        side,
        format!(
            "Box-fit: {:.1}pt ({} lines)",
            f32::from(u16::try_from(laid_out.font_milli_pt).unwrap_or(10_000)) / 1000.0,
            laid_out.lines.len()
        ),
        9.0,
        COLOR_TEXT_MUTED,
    );

    // 3. Depth toggle buttons
    side.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(4.0),
        row_gap: Val::Px(2.0),
        ..Default::default()
    })
    .with_children(|row| {
        for depth in ExplainDepth::ALL {
            let active = hub.explain_depth == depth;
            let short = match depth {
                ExplainDepth::Beginner => "Beg",
                ExplainDepth::Standard => "Std",
                ExplainDepth::ComprehensiveRules => "CR",
            };
            spawn_button(
                row,
                short,
                ArenaButtonAction::HubSetExplainDepth(depth),
                if active {
                    COLOR_EMERALD
                } else {
                    COLOR_BORDER_MUTED
                },
                if active { COLOR_CARD } else { COLOR_PANEL_ALT },
            );
        }
        spawn_button(
            row,
            "Glossary",
            ArenaButtonAction::HubOpenTab(DesktopHubTab::Glossary),
            COLOR_TEAL,
            COLOR_PANEL_ALT,
        );
    });

    // 4. Stacked Mechanic & Synergy Hover Explainer Popovers
    let stack = hub.explain_card_stack(card_name, keywords, oracle_text);
    for tooltip in stack.tooltips.iter().take(3) {
        side.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_TEAL),
        ))
        .with_children(|pop| {
            spawn_label(
                pop,
                format!("{} [{}]", tooltip.title, tooltip.cr_citation),
                9.0,
                COLOR_TEAL,
            );
            spawn_label(pop, tooltip.body.clone(), 9.0, COLOR_TEXT);
        });
    }
    for tip in stack.interaction_tips.iter().take(2) {
        side.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|pop| {
            spawn_label(
                pop,
                format!("SYNERGY: {} [{}]", tip.title, tip.cr_citation),
                9.0,
                COLOR_GOLD,
            );
            spawn_label(pop, tip.summary.clone(), 9.0, COLOR_TEXT);
        });
    }

    // 5. Plain-English "Why Can't I Play This?" coach tip
    if let Some(coach) = &hub.last_coach_tip {
        side.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_AMBER),
        ))
        .with_children(|tip| {
            spawn_label(
                tip,
                format!("COACH [{}]: {}", coach.cr_citation, coach.title),
                9.0,
                COLOR_AMBER,
            );
            spawn_label(tip, coach.summary.clone(), 9.0, COLOR_TEXT);
            spawn_label(
                tip,
                format!("Next: {}", coach.actionable_next_step),
                9.0,
                COLOR_TEAL,
            );
        });
    }
}

/// Renders the Pre-Cast Auto-Tap Preview banner above the fanned hand on the tabletop.
pub(crate) fn spawn_auto_tap_preview_banner(
    parent: &mut ChildSpawnerCommands,
    hub: &DesktopModeHubResource,
) {
    let Some(preview) = &hub.last_auto_tap_preview else {
        return;
    };
    let names: Vec<String> = preview
        .sources_to_tap
        .iter()
        .map(|s| format!("{} ({})", s.name, s.chosen_color.symbol()))
        .collect();
    let label = if preview.can_pay {
        format!(
            "Auto-Tap Preview ({} mana): [{}]",
            preview.total_mana_required,
            if names.is_empty() {
                "Free / 0 lands".to_owned()
            } else {
                names.join(", ")
            }
        )
    } else {
        format!(
            "Auto-Tap Preview: SHORTAGE - {}",
            preview
                .shortage_reason
                .as_deref()
                .unwrap_or("insufficient mana")
        )
    };
    let border = if preview.can_pay {
        COLOR_GOLD
    } else {
        COLOR_CRIMSON
    };
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(border),
        ))
        .with_children(|bar| {
            spawn_label(bar, label, 10.0, border);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glossary_hub_label_reflects_live_explainer_catalog_count() {
        let hub = DesktopModeHubResource::default();
        let (total, per_cat) = glossary_category_counts(&hub.explainer);
        let cat_sum: usize = per_cat.iter().map(|(_, count)| *count).sum();
        assert!(total >= 104, "expected >= 104 mechanics, got {total}");
        assert_eq!(cat_sum, total);

        let label = format_glossary_hub_label(&hub.explainer);
        assert_eq!(label, format!("Glossary ({total} Mechanics)"));
        assert!(!label.contains("99 Mechanics"));
        assert!(label.is_ascii());
    }
}
