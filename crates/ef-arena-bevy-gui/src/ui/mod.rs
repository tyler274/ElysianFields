//! Dark-fantasy MTG Arena Bevy `0.20.1` UI layout, screens, and interaction systems.
//!
//! Renders all five top-level screens using `bevy::ui` flexbox/grid primitives:
//! 1. Main Menu (title, Play Solo vs 3 Bots, Host 4p Pod, Join Pod, 4-deck selector)
//! 2. Multiplayer Lobby (pod address, seat list `0..=3`, ready toggle, deck picker, bots, Start Match)
//! 3. Mulligan Modal (7-card preview, free first Commander mulligan badge, London bottom-N selection)
//! 4. Live Tabletop (3 opponent pods, LIFO stack, phase stop bar, combat banner, local battlefield,
//!    Command Zone with `+N Tax`, fanned hand with legality glow, Card Inspector, log, error toast,
//!    primary action button with `Space`, `Esc` cancel target, and `Concede`)
//! 5. Match Summary (winner banner, final standings, Rematch / Return to Menu)

mod constants_and_markers;
mod deckbuilder;
mod lobby;
mod main_menu;
mod modals_and_settings;
mod tabletop_hud;

mod imports {
    pub(super) use bevy::color::Color;
    pub(super) use bevy::ecs::component::Component;
    pub(super) use bevy::ecs::entity::Entity;
    pub(super) use bevy::ecs::hierarchy::ChildSpawnerCommands;
    pub(super) use bevy::ecs::query::{Added, Changed, With, Without};
    pub(super) use bevy::ecs::system::{Commands, Local, Query, Res, ResMut, SystemParam};
    pub(super) use bevy::input::ButtonInput;
    pub(super) use bevy::input::keyboard::KeyCode;
    pub(super) use bevy::text::{TextColor, TextFont};
    #[allow(deprecated)]
    pub(super) use bevy::ui::Interaction;
    pub(super) use bevy::ui::widget::Text;
    pub(super) use bevy::ui::{
        AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, JustifyContent, Node,
        Overflow, Pressed, UiRect, Val, ZIndex,
    };
    pub(super) use ef_arena_client_ux::{
        ArenaClientUxState, CardTypeTab, ClientUxAction, ClientUxInput, CommandZoneDecision,
        DrawerZoneKind, LobbyRoomFormat, PriorityControlKind, PriorityYieldMode, SpectatorPolicy,
        TurnOwnership, ZoneSortOrder,
    };
    pub(super) use ef_arena_deckbuilder_ui::{
        CollectionSort, DeckPaneSection, DeckbuilderInput, DecklistFormat, FormatId as DbFormatId,
        LegalityFilter,
    };
    pub(super) use ef_arena_gui_state::{
        ArenaScreen, ArenaUiInput, CardKindFlag, CombatStepMode, GuiCardView, GuiTableView,
        LegalityStatus, LobbySeatStatus, PhaseStop, SeatKind, TargetMode, ToastSeverity,
        TokenClusterView,
    };
    pub(super) use ef_commander_smart_bots::BotPersonality;
    pub(super) use ef_crossplatform_perf_hud::ColorblindPalette;
    pub(super) use ef_divergent_roguelike_session::NodeId;
    pub(super) use ef_interactive_tutorial_flow::TutorialChapterId;
    pub(super) use ef_mechanic_explainer::ExplainDepth;
    pub(super) use ef_mtg_rules::Color as ManaColor;
    pub(super) use ef_mulligan_keep_coach::{
        BottomRecommendation as CoachBottomRecommendation, CardRole as CoachCardRole,
        ColorMask as CoachColorMask, FormatKind as CoachFormatKind, HandCard as CoachHandCard,
        HandContext as CoachHandContext, HandEvaluation as CoachHandEvaluation,
        ManaColor as CoachManaColor, ManaPips as CoachManaPips, MulliganKeepCoach,
        MulliganVerdict as CoachMulliganVerdict, SeatRole as CoachSeatRole,
    };
    pub(super) use ef_pvpve_raccoon_mode::{BetrayalResponse, SeatId as RaidSeatId};
    pub(super) use ef_roguelike_bevy_screens::{ActiveScreen as RoguelikeScreen, ScreensAction};

    pub(super) use crate::arena_polish::{
        ArenaPolishResource, apply_replay_control, spawn_combat_choreography_panel,
        spawn_commander_politics_panel, spawn_deck_upgrade_advisor_panel,
        spawn_expansion_packs_panel, spawn_library_modal_panel, spawn_phase_rail_and_emote_bar,
        spawn_replay_theater_panel,
    };
    pub(super) use crate::desktop_hub::{
        DesktopHubTab, DesktopModeHubResource, spawn_all_modes_hub_bar,
        spawn_auto_tap_preview_banner, spawn_desktop_hub_overlay,
    };
    pub(super) use crate::g73_suite::{
        ArenaFullSuiteResource, spawn_scryfall_search_panel, spawn_smart_autopass_and_stack_panel,
        spawn_voice_quip_panel,
    };
    pub(super) use crate::g76_ux::{G76UxResource, spawn_g76_tabletop_strip};
    pub(super) use crate::g77_g78_ux::G77G78UxResource;
    pub(super) use crate::g126_live_settings_autopass_bridge::{
        G126LiveSettingsAutopassState, format_autopass_hud_badge,
    };
    pub(super) use crate::g143_analytics_hover_bridge::{
        G143AnalyticsHoverState, GuiCardHoverSummary,
    };
    pub(super) use crate::g144_weather_hud_bridge::{
        G144WeatherHudState, format_weather_hud_readout,
    };
    pub(super) use crate::kinetic_foreground::{
        KineticControlRole, KineticForegroundRootMarker, KineticForegroundState, KineticPanelRole,
        KineticSkewedPanel, KineticSpringControl, p5_menu_palette, spawn_kinetic_callout_rail,
        spawn_kinetic_cutout_backing, spawn_kinetic_ghost_layer, spawn_kinetic_slash_plate,
        spawn_kinetic_starburst_strip, spawn_kinetic_theme_controls, spawn_kinetic_wipe_overlay,
    };
    pub(super) use crate::kinetic_stage::{
        KineticStyleSelection, MenuStageCameraState, ReducedMotion,
    };
    pub(super) use crate::odds_persona_hud::{
        OddsPersonaHudResource, spawn_odds_side_rail, spawn_odds_toggle_pill,
        spawn_persona_narrator_ticker,
    };
    pub(super) use crate::plugin::{
        ArenaClientUxResource, ArenaGuiSessionResource, DedicatedLobbyCommand,
    };
    pub(super) use crate::ruleset_bridge::{QUICK_RULE0_CARDS, decklist_visibility_badge};
    pub(super) use crate::ux_overlays::{
        spawn_blocker_order_modal, spawn_command_zone_prompt_modal, spawn_dual_phase_stops_row,
        spawn_enhanced_card_inspector, spawn_lobby_browser_overlay, spawn_stack_and_priority_panel,
        spawn_zone_drawer_buttons, spawn_zone_drawer_overlay,
    };
}

#[cfg(feature = "native-window")]
pub(crate) use self::constants_and_markers::COLOR_BG_GLASS_MODAL;
pub use self::constants_and_markers::{
    ActiveSeatZoneBadgeMarker, ActiveSeatZoneBadgesMarker, ArenaButtonAction, ArenaButtonStyle,
    ArenaScreenMarker, ArenaUiRoot, BottomPriorityRowMarker, COLOR_ARENA_CTA_ORANGE,
    COLOR_ARENA_CTA_ORANGE_BORDER, COLOR_ARENA_KEEP_ORANGE, COLOR_ARENA_MULLIGAN_BLUE,
    COLOR_MULLIGAN_SCRIM, COMMANDER_MODE_BANNER_ASSET_PATH, DeckArchetypeButtonMarker,
    DeckArchetypeReadoutMarker, DeckArchetypeStripMarker, DeckbuilderCatalogColumnMarker,
    DeckbuilderClearKindButtonMarker, DeckbuilderCommanderFrameMarker,
    DeckbuilderDecklistColumnMarker, DeckbuilderFormatDeckPillMarker,
    DeckbuilderKindFilterChipMarker, DeckbuilderLegendBadgeMarker, DeckbuilderLegendStripMarker,
    DeckbuilderMiniCurveMarker, DeckbuilderQuickKindFilter, DeckbuilderQuickStatusStripMarker,
    DeckbuilderQuickStatusTextMarker, DeckbuilderResetFiltersButtonMarker, DeckbuilderRootMarker,
    G143CardHoverBannerMarker, G143DeckPipsBannerMarker, G143Rule0DiffBannerMarker,
    HUD_FRAME_EMBLEMS_ASSET_PATH, HomeNavActiveUnderlineMarker, HomeNavTab, HomePrimaryCtaMarker,
    HomeTopNavBarMarker, KEYART_ASSET_PATHS, LAPIDARY_SHOWCASE_ASSET_PATH,
    LoadStarterPreconButtonMarker, LobbyBanlistOverridesCaptionMarker, LobbyModeBannerMarker,
    LobbyPrivacyCaptionMarker, LobbyReadinessBadgeMarker, LobbyReadinessReadoutMarker,
    LobbyReadinessStripMarker, LobbyVisibilityTogglePillMarker, MAIN_MENU_PLAY_MODES_SUMMARY,
    MENU_HERO_KEYART_ASSET_PATH, MULLIGAN_SHORTCUT_HINT, MainMenuPlayModesSummaryMarker,
    MenuHeroKeyArtMarker, MulliganProbabilityReadoutMarker, MulliganProbabilityStripMarker,
    MulliganScrimMarker, MulliganShortcutHintMarker, OpponentIdentityTaxBadgeMarker,
    PassTurnToggleMarker, Rule0BanSolRingPillMarker, Rule0BanlistPreset,
    Rule0BanlistPresetBarMarker, Rule0BanlistPresetButtonMarker, Rule0BanlistPresetReadoutMarker,
    TABLETOP_AUTO_PASS_HINT, TABLETOP_SHORTCUT_LEGEND, TabletopActivePhaseBadgeMarker,
    TabletopAutoPassHintBadgeMarker, TabletopQuickHelpReadoutMarker,
    TabletopQuickHelpToggleButtonMarker, TabletopQuickHelpTooltipMarker,
    TabletopShortcutReadoutMarker, TabletopShortcutStripMarker,
    TabletopStackCombatCountsPillMarker, WeatherCycleButtonMarker, WeatherHudReadoutMarker,
    format_deckbuilder_format_deck_pill, format_deckbuilder_quick_status_line,
    format_lobby_banlist_overrides_caption, format_lobby_privacy_caption,
    format_lobby_readiness_readout, format_mulligan_probability_breakdown,
    format_opponent_identity_tax_badge, format_rule0_banlist_preset_readout,
    format_tabletop_stack_combat_counts, phase_quick_help_tip,
};
#[allow(unused_imports)]
pub(crate) use self::constants_and_markers::{
    COLOR_AMBER, COLOR_ARENA_CTA_ORANGE_HOVER, COLOR_ARENA_CTA_ORANGE_PRESSED,
    COLOR_ARENA_KEEP_ORANGE_HOVER, COLOR_ARENA_KEEP_ORANGE_PRESSED,
    COLOR_ARENA_MULLIGAN_BLUE_BORDER, COLOR_ARENA_MULLIGAN_BLUE_HOVER,
    COLOR_ARENA_MULLIGAN_BLUE_PRESSED, COLOR_ARENA_ORANGE, COLOR_ARENA_ORANGE_BORDER,
    COLOR_BANNED_TEXT, COLOR_BG, COLOR_BORDER_MUTED, COLOR_CARD, COLOR_CARD_TAPPED, COLOR_CRIMSON,
    COLOR_DECK_CMDR_BG, COLOR_EMERALD, COLOR_GLASS_BOTTOM, COLOR_GLASS_DRAWER, COLOR_GLASS_TOP,
    COLOR_GOLD, COLOR_HOME_NAV_BG, COLOR_PANEL, COLOR_PANEL_ALT, COLOR_PANEL_HOVER,
    COLOR_PANEL_PRESSED, COLOR_SAPPHIRE, COLOR_TEAL, COLOR_TEXT, COLOR_TEXT_MUTED, spawn_button,
    spawn_kinetic_button, spawn_label,
};
pub use self::modals_and_settings::{
    ArenaActionAuxParams, ArenaUiBridgeParams, MulliganCardSelectionState,
    arena_handle_button_interactions, arena_handle_keyboard_shortcuts, arena_sync_ui_tree,
    arena_update_button_hover_visuals, mulligan_card_frame_palette, mulligan_card_selection_state,
    setup_arena_ui_root,
};
pub(crate) use self::tabletop_hud::spawn_compact_pill_padded;
pub use self::tabletop_hud::{
    AutoPassHudBadgeMarker, BOTTOM_BAR_CHROME_PX, BOTTOM_LEFT_DOCK_MAX_WIDTH_PX,
    BottomHandRowMarker, BottomHudBarMarker, BottomLeftDockMarker, BottomRightDockMarker,
    CardHoverSummaryReadoutMarker, CompassOpponentPodMarker, HandCardArtThumbnailSlotMarker,
    HandCardArtWindow, HandCardFrameKind, HandCardFramePalette, HandCardLandTint, HandCardLayout,
    HandCardManaBadge, HandCardManaBadgeMarker, HandCardPlayState, HandCardPlayabilityGlowMarker,
    MAX_ASCII_MANA_BADGES, OpponentCompassSlot, TOP_BAR_CHROME_PX, TabletopLiveStackTrayMarker,
    TabletopPriorityBannerMarker, TopHudBarMarker, TopOpponentsStripMarker, TopToolbarMarker,
    format_card_hover_summary_readout, format_priority_banner_text, hand_card_frame_kind,
    hand_card_frame_palette, hand_card_layout, hand_card_play_state, hand_card_role_tag,
    hand_row_total_width_px, opponent_compass_slot, opponent_compass_slot_for,
    parse_ascii_mana_badges,
};
