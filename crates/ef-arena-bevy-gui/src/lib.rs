//! Launchable Bevy `0.20.1` 4-player MTG Arena Commander GUI client uniting
//! `ef-commander-live-session`, `ef-commander-tcp-net`, and `ef-arena-gui-state`.

#![forbid(unsafe_code)]

pub mod adapter;
pub mod arena_polish;
pub mod desktop_hub;
pub mod error;
pub mod g115_unified_mount;
pub mod g124_progression_audio_bridge;
pub mod g124_tabletop_ux_bridge;
pub mod g125_board_combat_tutorial_bridge;
pub mod g125_meta_deck_bridge;
pub mod g126_live_settings_autopass_bridge;
pub mod g127_dlss5_neural_gui_bridge;
pub mod g128_cloud_gateway_hud_bridge;
pub mod g143_analytics_hover_bridge;
pub mod g144_weather_hud_bridge;
pub mod g73_suite;
pub mod g76_ux;
pub mod g77_g78_ux;
pub mod gui_layout_and_modal_bounds;
pub mod keyword_inspector_strip;
pub mod kinetic_foreground;
pub mod kinetic_stage;
pub mod modal_parity_panels;
pub mod odds_persona_hud;
pub mod plugin;
pub mod replicon_ecs_bridge;
pub mod ruleset_bridge;
pub mod showcase;
#[cfg(feature = "native-window")]
pub mod tabletop_3d_bridge;
pub mod ui;
pub mod ux_overlays;
#[cfg(feature = "native-window")]
pub mod visual_qa;

pub use adapter::{
    DEFAULT_POD_SEED, LiveSessionPodHandler, SharedLiveSessionPodHandler, card_view_to_gui,
    deck_id_from_str, deck_slug_for_gui, dedicated_room_summary_to_ux, engine_format_from_lobby_ux,
    format_loss_reason, format_mana_cost, format_mana_pool, gui_intent_to_client_command,
    lobby_snapshot_to_gui_view, mana_pool_total, normalize_dedicated_snapshot,
    phase_to_combat_mode, phase_to_phase_stop, project_match_summary,
    project_match_summary_for_seat, project_mulligan_view, project_snapshot_to_gui_view, seat_id,
    seat_u8, spectator_snapshot_to_redacted,
};
pub use arena_polish::{
    ArenaPolishResource, HsrExpansionPackSummary, HsrPreconEntry, PoliticsGuaranteePillsMarker,
    apply_replay_control, build_hsr_pack_catalog, load_all_hsr_expansion_packs,
};
pub use desktop_hub::{
    DesktopHubTab, DesktopModeHubResource, GlossaryCategoryButtonMarker,
    GlossaryCategoryReadoutMarker, GlossaryCategoryStripMarker, LAPIDARY_QUICK_PRESETS,
    LapidaryOpticsReadoutStripMarker, LapidaryOpticsReadoutTextMarker, LapidaryQuickPreset,
    LapidaryQuickPresetBarMarker, LapidaryQuickPresetButtonMarker, SettingsDiagnosticStripMarker,
    SettingsDiagnosticTextMarker, SettingsMotionBadgeMarker, SettingsResetDefaultsButtonMarker,
    SettingsThunderDelayStripMarker, SettingsThunderDelayTextMarker, SettingsVramBudgetBarMarker,
    SettingsVramBudgetFillMarker, SettingsVramBudgetSummary, SettingsVramBudgetTextMarker,
    SpoilerFirewallPillMarker, StartersSafePillMarker, StoryGuaranteePillsMarker,
    VramTierBadgeMarker, VramTierBadgeStripMarker, apply_lapidary_quick_preset,
    canonical_vram_tier_badges, coach_tip_for_rules_error, compose_gui_card_scene,
    compute_settings_vram_budget_summary, extract_keywords_from_oracle, format_glossary_hub_label,
    format_lapidary_optics_readout, format_settings_motion_badge,
    format_settings_thunder_delay_readout, glossary_category_counts, glossary_category_short_label,
    gui_card_to_render_model, parse_hand_mana_cost,
};
pub use error::ArenaGuiError;
pub use g73_suite::{
    ArenaFullSuiteResource, CosmeticsThemeSummaryPillMarker, CosmeticsThemeSummaryTextMarker,
    CosmeticsThemeSwatchBarMarker, CosmeticsThemeSwatchButtonMarker,
    format_cosmetics_kinetic_theme_summary,
};
pub use g76_ux::{
    G76UxResource, OnboardingWubrgProgressPillMarker, OnboardingWubrgProgressTextMarker,
    format_onboarding_wubrg_progress,
};
pub use g77_g78_ux::{
    ChatGuardPillsMarker, ClosedDecklistsPillMarker, G77G78UxPlugin, G77G78UxResource,
    ProfilePrivacyPillsMarker, StemMixerThunderItdReadoutMarker, StemMixerThunderItdStripMarker,
    StemMixerWeatherControlsMarker, THUNDER_MAX_DISTANCE_M, ThunderDistanceButtonMarker,
    WOODWORTH_DEFAULT_HEAD_RADIUS_M, WOODWORTH_MAX_HEAD_RADIUS_M, WeatherPresetButtonMarker,
    WhisperIsolatedPillMarker, compute_thunder_woodworth_itd_ms, format_thunder_binaural_readout,
};
pub use g115_unified_mount::{
    G115UnifiedGuiState, G115UnifiedMountPlugin, G115UnifiedSystems,
    sync_live_settings_to_subsystems_system, sync_mobile_touch_and_hud_system,
    sync_thunder_to_banter_and_compass_system,
};
pub use g124_progression_audio_bridge::{
    G124_COMMERCIAL_FALLBACK_NARRATOR_UUID, G124AccessibilityPrefs,
    G124ProgressionAudioBridgePlugin, G124ProgressionAudioBridgeState,
    G124ProgressionAudioSummarySnapshot, G124ProgressionAudioSystems,
    sync_g124_cosmetics_and_haptics_system, sync_g124_progression_and_vault_system,
    sync_g124_voice_and_digest_system,
};
pub use g124_tabletop_ux_bridge::{
    G124BridgeSummarySnapshot, G124TabletopUxBridgePlugin, G124TabletopUxBridgeState,
    G124TabletopUxSystems, sync_g124_hand_and_stack_system, sync_g124_phase_and_mana_system,
    sync_g124_spectator_and_digest_system,
};
pub use g125_board_combat_tutorial_bridge::{
    G125BoardCombatTutorialBridgePlugin, G125BoardCombatTutorialState,
    G125BoardCombatTutorialSummary, G125BoardCombatTutorialSystems, sanitize_rain_intensity_bps,
    sync_g125_board_and_combat_system, sync_g125_replay_and_digest_system,
    sync_g125_ruleset_and_tutorial_system,
};
pub use g125_meta_deck_bridge::{
    G125MetaDeckBridgePlugin, G125MetaDeckBridgeState, G125MetaDeckSummarySnapshot,
    G125MetaDeckSystems, sync_g125_search_and_library_system,
    sync_g125_share_clock_and_digest_system, sync_g125_upgrade_and_matchmaker_system,
};
pub use g126_live_settings_autopass_bridge::{
    AutoPassDecision, AutoPassSeatSnapshot, G126_DEFAULT_VRAM_BUDGET_MIB, G126_MAX_SEAT_SNAPSHOTS,
    G126_MAX_VRAM_BUDGET_MIB, G126_MIN_VRAM_BUDGET_MIB, G126GraphicsPipelineMode,
    G126LiveSettingsAutopassBridgePlugin, G126LiveSettingsAutopassState,
    G126LiveSettingsAutopassSystems, G126LiveSettingsFlags, UpdateG126LiveSettingsCommand,
    apply_g126_live_settings_commands_system, evaluate_arena_autopass,
    evaluate_g126_autopass_and_digest_system, format_autopass_hud_badge,
};
pub use g127_dlss5_neural_gui_bridge::{
    DLSS5_ALL_SEMANTIC_CLASSES_MASK, DLSS5_BASE_NEURAL_VRAM_MIB, DLSS5_DEFAULT_STYLE_LOCK_BPS,
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_PER_CLASS_VRAM_MIB, DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS,
    Dlss5NeuralBackendMode, G127Dlss5NeuralGuiBridgePlugin, G127Dlss5NeuralGuiState,
    G127Dlss5NeuralGuiSystems, UpdateDlss5NeuralGuiSettings,
    apply_dlss5_neural_gui_messages_system, compute_neural_vram_mib,
    sync_dlss5_motion_vram_and_digest_system,
};
pub use g128_cloud_gateway_hud_bridge::{
    CloudAiBackendKind, G128_COMMERCIAL_FALLBACK_NARRATOR_UUID, G128_DOWNLOAD_PLATFORM_COUNT,
    G128_SPOILER_BOOK_5A_CHAPTER, G128CloudGatewayHudBridgePlugin, G128CloudGatewayHudState,
    G128CloudGatewayHudSystems, GATEWAY_HEALTHZ_PATH, GATEWAY_READYZ_PATH, GatewayDownloadEntry,
    GatewayPolicyGuard, GatewayProbeStatus, UpdateCloudGatewayHudCommand,
    apply_cloud_gateway_hud_commands_system, default_gateway_downloads_catalog,
    is_valid_narrator_uuid, resolve_gateway_narrator_uuid,
    sync_cloud_gateway_firewall_and_digest_system,
};
pub use g143_analytics_hover_bridge::{
    G143AnalyticsHoverBridgePlugin, G143AnalyticsHoverState, G143AnalyticsHoverSystems,
    GuiCardHoverSummary, build_gui_card_hover_summary, deckbuilder_state_to_deck_list,
    format_mana_curve_summary, format_pips_badge_summary, sync_g143_card_hover_explainer_system,
    sync_g143_deck_analytics_system, sync_g143_rule0_diff_system,
};
pub use g144_weather_hud_bridge::{
    G144_MAX_THUNDER_DELAY_MS, G144WeatherHudBridgePlugin, G144WeatherHudState,
    G144WeatherHudSystems, QUICK_WEATHER_PRESETS, THUNDER_DISTANCE_PRESETS_M,
    format_weather_hud_readout, next_weather_preset, sanitize_unit_f32,
    sync_g144_weather_hud_system, thunder_distance_m_to_delay_ms,
};
pub use gui_layout_and_modal_bounds::{
    GUI_BANTER_TICKER_HEIGHT_PX, GUI_BANTER_TICKER_TOP_PX, GUI_LAYOUT_BOUNDS_KANI_HARNESS_COUNT,
    GUI_MAIN_MENU_BAR_TOP_PX, GUI_MAIN_MENU_OVERLAY_TOP_PX, GUI_OVERLAY_LEFT_PX,
    GUI_OVERLAY_WIDTH_PX, GUI_REF_VIEWPORT_1280X720_H, GUI_REF_VIEWPORT_1280X720_W,
    GUI_REF_VIEWPORT_1440X900_H, GUI_REF_VIEWPORT_1440X900_W, GUI_TABLETOP_BAR_TOP_PX,
    GUI_TABLETOP_OVERLAY_TOP_PX, GUI_TOGGLE_BAR_HEIGHT_PX, GuiIntRect, GuiScreenBandLayout,
    clamp_modal_rect_to_viewport_pure, gui_screen_band_layout_pure,
    validate_screen_vertical_non_overlap_pure,
};
pub use keyword_inspector_strip::{
    CORE_KEYWORD_COUNT, CORE_KEYWORDS, CoreKeywordId, KEYWORD_INSPECTOR_BOTTOM_PX,
    KEYWORD_INSPECTOR_RIGHT_PX, KEYWORD_INSPECTOR_WIDTH_PX, KeywordInspectorAction,
    KeywordInspectorCardTitleMarker, KeywordInspectorEntryMarker, KeywordInspectorPanelMarker,
    KeywordInspectorPlugin, KeywordInspectorState, KeywordInspectorStripRootMarker, KeywordSpec,
    apply_keyword_inspector_actions, extract_core_keywords, keyword_spec,
    setup_keyword_inspector_strip_root, spawn_keyword_inspector_strip,
    sync_keyword_inspector_strip_system,
};
pub use kinetic_foreground::{
    KINETIC_VIEWPORT_HEIGHT_FHD, KINETIC_VIEWPORT_HEIGHT_MIN, KINETIC_VIEWPORT_WIDTH_FHD,
    KINETIC_VIEWPORT_WIDTH_MIN, KineticAudioCueSpec, KineticCalloutRailMarker, KineticControlRole,
    KineticCutoutBackingMarker, KineticForegroundRootMarker, KineticForegroundState,
    KineticGhostTypography, KineticModeCardMarker, KineticPaletteColors, KineticPanelRole,
    KineticReducedMotionToggleMarker, KineticSfxCounts, KineticSkewedPanel,
    KineticSkipTransitionButtonMarker, KineticSlashPlate, KineticSpringControl,
    KineticStarburstStripMarker, KineticThemePillMarker, KineticThemeSwitcherBarMarker,
    KineticViewportCheck, KineticWipeOverlayMarker, MAX_KINETIC_OFFSET_PX,
    MAX_KINETIC_ROTATION_DEG, MAX_KINETIC_SPRING_SCALE, MIN_KINETIC_SPRING_SCALE, P5_CRIMSON,
    P5_GOLD, P5_IVORY, P5_OBSIDIAN, P5_SLANT_DEG, evaluate_kinetic_viewport_fit,
    kinetic_sfx_cue_id, kinetic_sfx_to_audio_cue_spec, p5_menu_palette, preset_color_to_bevy_ldr,
    spawn_kinetic_callout_rail, spawn_kinetic_cutout_backing, spawn_kinetic_ghost_layer,
    spawn_kinetic_slash_plate, spawn_kinetic_starburst_strip, spawn_kinetic_theme_controls,
    spawn_kinetic_wipe_overlay, sync_kinetic_foreground_state, sync_kinetic_spring_controls,
};
pub use kinetic_stage::{
    CARD_FAN_COUNT, CardFanSlotSpec, CenterpieceGemSpec, KineticMenuStagePlugin,
    KineticStyleSelection, MAX_PENDING_SFX_EVENTS, MODE_MONOLITH_COUNT, MenuStageCameraState,
    MenuStageFrameState, MenuStageRigSpec, MenuStageScreen, PLAY_MODES_DUTCH_ROLL_DEG,
    PLAY_MODES_PAINTERLY_ROLL_DEG, ReducedMotion, STAR_MOTE_COUNT, StageTransform, StarMoteSpec,
    StudioLightRig, StudioLightRole, StudioLightSpec, build_stage_choreographer,
    build_stage_pose_table, camera_shot_to_world_pose, compute_stage_frame_state,
    compute_stage_rig, compute_stage_transition_frame, compute_studio_lights,
    sync_kinetic_menu_stage,
};
pub use modal_parity_panels::{
    DRAFT_PACK_COUNT, DRAFT_PICKS_PER_PACK, DRAFT_SEAT_COUNT, DesktopModalParityState,
    ModalParityAction, ModalParityHeaderMarker, ModalParityModesPanelMarker, ModalParityPlugin,
    ModalParityPoliticsPanelMarker, ModalParityRedactedBadgeMarker, ModalParityReplayPanelMarker,
    ModalParityRootMarker, ModalParitySpoilerBadgeMarker, ModalParityStarterProtectionBadgeMarker,
    ModalParityTab, ModesModalState, POLITICS_SEAT_COUNT, PoliticsDealRecord, PoliticsDealStatus,
    PoliticsModalState, REPLAY_MAX_TURN, REPLAY_MIN_TURN, ReplayModalState, ReplayPlaybackSpeed,
    SPEED_OF_SOUND_MPS, STORY_CHAPTER_COUNT, TcpPoliticsAction, WeatherWetnessTier,
    apply_modal_parity_actions, spawn_modal_parity_panel, spawn_open_modal_parity_panel,
    thunder_delay_ms_pure,
};
pub use odds_persona_hud::{
    BanterHistoryBadgeMarker, BanterStripToggleButtonMarker, BanterToastEntry,
    COMMERCIAL_NARRATOR_FALLBACK_UUID, DrawOddsHudSummary, MANA_CURVE_BUCKET_COUNT,
    MAX_BANTER_HISTORY_LEN, MAX_MANA_CURVE_PIP_COUNT, ManaCurvePipBucket, OddsManaCurveStripMarker,
    OddsOpponentSeatRowMarker, OddsPersonaHudResource, OddsRailBodyMarker, OddsSideRailRootMarker,
    OddsTabButtonMarker, OddsToggleButtonMarker, OddsWinconSummaryMarker, PersonaCycleButtonMarker,
    PersonaNarratorLineTextMarker, PersonaNarratorSpeakerTextMarker, PersonaNarratorTickerMarker,
    PersonaProfileToggleButtonMarker, SeatDecklistMeta, format_mana_curve_pips_ascii,
    open_decklist_cards_from_blueprint, open_decklist_cards_from_deck_list,
    spawn_banter_reopen_pill,
};
pub use plugin::{
    ArenaBevyGuiPlugin, ArenaBevyScreenState, ArenaClientUxResource, ArenaGuiLaunchConfig,
    ArenaGuiSessionResource, ArenaNativeRenderOptions, DedicatedLobbyCommand,
    build_headless_arena_app, build_headless_arena_app_with_deck, run_headless_pod_server,
};
#[cfg(feature = "native-window")]
pub use plugin::{
    run_native_arena_gui, run_native_arena_gui_visual_qa,
    run_native_arena_gui_visual_qa_with_options,
    run_native_arena_gui_visual_qa_with_options_and_setup, run_native_arena_gui_with_deck,
    run_native_arena_gui_with_options, run_native_arena_gui_with_options_and_setup,
};
pub use replicon_ecs_bridge::{
    RepliconEcsBridgePlugin, RepliconNetworkMode, RepliconNetworkStatus,
    build_replicon_authoritative_server_app, build_replicon_authoritative_server_app_with_config,
    connect_replicon_client_app, run_headless_replicon_pod_server,
    run_headless_replicon_pod_server_with_policy, sync_arena_snapshot_to_ecs_tabletop,
};
pub use ruleset_bridge::{
    DECKBUILDER_ARCHETYPE_PRESETS, DeckArchetypePreset, format_deck_archetype_readout,
};
pub use showcase::{
    ArenaBevyGuiShowcaseReport, run_arena_bevy_gui_showcase, run_arena_bevy_gui_showcase_json,
};
#[cfg(feature = "native-window")]
pub use tabletop_3d_bridge::{ArenaTabletop3dBridgePlugin, Tabletop3dSyncIndex};
pub use ui::{
    ActiveSeatZoneBadgeMarker, ActiveSeatZoneBadgesMarker, ArenaActionAuxParams, ArenaButtonAction,
    ArenaButtonStyle, ArenaScreenMarker, ArenaUiBridgeParams, ArenaUiRoot, AutoPassHudBadgeMarker,
    CardHoverSummaryReadoutMarker, DeckArchetypeButtonMarker, DeckArchetypeReadoutMarker,
    DeckArchetypeStripMarker, DeckbuilderClearKindButtonMarker, DeckbuilderFormatDeckPillMarker,
    DeckbuilderKindFilterChipMarker, DeckbuilderLegendBadgeMarker, DeckbuilderLegendStripMarker,
    DeckbuilderQuickKindFilter, DeckbuilderQuickStatusStripMarker,
    DeckbuilderQuickStatusTextMarker, DeckbuilderResetFiltersButtonMarker,
    G143CardHoverBannerMarker, G143DeckPipsBannerMarker, G143Rule0DiffBannerMarker,
    LoadStarterPreconButtonMarker, LobbyBanlistOverridesCaptionMarker, LobbyPrivacyCaptionMarker,
    LobbyReadinessBadgeMarker, LobbyReadinessReadoutMarker, LobbyReadinessStripMarker,
    LobbyVisibilityTogglePillMarker, MAIN_MENU_PLAY_MODES_SUMMARY, MULLIGAN_SHORTCUT_HINT,
    MainMenuPlayModesSummaryMarker, MulliganProbabilityReadoutMarker,
    MulliganProbabilityStripMarker, MulliganShortcutHintMarker, OpponentIdentityTaxBadgeMarker,
    Rule0BanSolRingPillMarker, Rule0BanlistPreset, Rule0BanlistPresetBarMarker,
    Rule0BanlistPresetButtonMarker, Rule0BanlistPresetReadoutMarker, TABLETOP_AUTO_PASS_HINT,
    TABLETOP_SHORTCUT_LEGEND, TabletopActivePhaseBadgeMarker, TabletopAutoPassHintBadgeMarker,
    TabletopQuickHelpReadoutMarker, TabletopQuickHelpToggleButtonMarker,
    TabletopQuickHelpTooltipMarker, TabletopShortcutReadoutMarker, TabletopShortcutStripMarker,
    TabletopStackCombatCountsPillMarker, WeatherCycleButtonMarker, WeatherHudReadoutMarker,
    arena_handle_button_interactions, arena_handle_keyboard_shortcuts, arena_sync_ui_tree,
    arena_update_button_hover_visuals, format_card_hover_summary_readout,
    format_deckbuilder_format_deck_pill, format_deckbuilder_quick_status_line,
    format_lobby_banlist_overrides_caption, format_lobby_privacy_caption,
    format_lobby_readiness_readout, format_mulligan_probability_breakdown,
    format_opponent_identity_tax_badge, format_rule0_banlist_preset_readout,
    format_tabletop_stack_combat_counts, phase_quick_help_tip, setup_arena_ui_root,
};
#[cfg(feature = "native-window")]
pub use visual_qa::{
    DesktopQaReport, DesktopQaScreenReport, DesktopVisualQaPlugin, VISUAL_QA_HEIGHT,
    VISUAL_QA_WIDTH,
};
