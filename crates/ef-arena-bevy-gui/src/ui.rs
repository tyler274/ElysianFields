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

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::query::{Added, Changed, With, Without};
use bevy::ecs::system::{Commands, Local, Query, Res, ResMut, SystemParam};
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::text::{TextColor, TextFont};
#[allow(deprecated)]
use bevy::ui::Interaction;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, JustifyContent, Node,
    Overflow, Pressed, UiRect, Val, ZIndex,
};
use ef_arena_client_ux::{
    ArenaClientUxState, CardTypeTab, ClientUxAction, ClientUxInput, CommandZoneDecision,
    DrawerZoneKind, LobbyRoomFormat, PriorityControlKind, PriorityYieldMode, SpectatorPolicy,
    TurnOwnership, ZoneSortOrder,
};
use ef_arena_deckbuilder_ui::{
    CollectionSort, DeckPaneSection, DeckbuilderInput, DecklistFormat, FormatId as DbFormatId,
    LegalityFilter,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LobbySeatStatus, PhaseStop, SeatKind, TargetMode, ToastSeverity,
    TokenClusterView,
};
use ef_commander_smart_bots::BotPersonality;
use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_divergent_roguelike_session::NodeId;
use ef_interactive_tutorial_flow::TutorialChapterId;
use ef_mechanic_explainer::ExplainDepth;
use ef_mtg_rules::Color as ManaColor;
use ef_mulligan_keep_coach::{
    BottomRecommendation as CoachBottomRecommendation, CardRole as CoachCardRole,
    ColorMask as CoachColorMask, FormatKind as CoachFormatKind, HandCard as CoachHandCard,
    HandContext as CoachHandContext, HandEvaluation as CoachHandEvaluation,
    ManaColor as CoachManaColor, ManaPips as CoachManaPips, MulliganKeepCoach,
    MulliganVerdict as CoachMulliganVerdict, SeatRole as CoachSeatRole,
};
use ef_pvpve_raccoon_mode::{BetrayalResponse, SeatId as RaidSeatId};
use ef_roguelike_bevy_screens::{ActiveScreen as RoguelikeScreen, ScreensAction};

use crate::arena_polish::{
    ArenaPolishResource, apply_replay_control, spawn_combat_choreography_panel,
    spawn_commander_politics_panel, spawn_deck_upgrade_advisor_panel, spawn_expansion_packs_panel,
    spawn_library_modal_panel, spawn_phase_rail_and_emote_bar, spawn_replay_theater_panel,
};
use crate::desktop_hub::{
    DesktopHubTab, DesktopModeHubResource, spawn_all_modes_hub_bar, spawn_auto_tap_preview_banner,
    spawn_desktop_hub_overlay,
};
use crate::g73_suite::{
    ArenaFullSuiteResource, spawn_scryfall_search_panel, spawn_smart_autopass_and_stack_panel,
    spawn_voice_quip_panel,
};
use crate::g76_ux::{G76UxResource, spawn_g76_tabletop_strip};
use crate::g77_g78_ux::G77G78UxResource;
use crate::g126_live_settings_autopass_bridge::{
    G126LiveSettingsAutopassState, format_autopass_hud_badge,
};
use crate::g143_analytics_hover_bridge::{G143AnalyticsHoverState, GuiCardHoverSummary};
use crate::g144_weather_hud_bridge::{G144WeatherHudState, format_weather_hud_readout};
use crate::kinetic_foreground::{
    KineticControlRole, KineticForegroundRootMarker, KineticForegroundState, KineticPanelRole,
    KineticSkewedPanel, KineticSpringControl, p5_menu_palette, spawn_kinetic_callout_rail,
    spawn_kinetic_cutout_backing, spawn_kinetic_ghost_layer, spawn_kinetic_slash_plate,
    spawn_kinetic_starburst_strip, spawn_kinetic_theme_controls, spawn_kinetic_wipe_overlay,
};
use crate::kinetic_stage::{KineticStyleSelection, MenuStageCameraState, ReducedMotion};
use crate::odds_persona_hud::{
    OddsPersonaHudResource, spawn_odds_side_rail, spawn_odds_toggle_pill,
    spawn_persona_narrator_ticker,
};
use crate::plugin::{ArenaClientUxResource, ArenaGuiSessionResource, DedicatedLobbyCommand};
use crate::ruleset_bridge::{QUICK_RULE0_CARDS, decklist_visibility_badge};
use crate::ux_overlays::{
    spawn_blocker_order_modal, spawn_command_zone_prompt_modal, spawn_dual_phase_stops_row,
    spawn_enhanced_card_inspector, spawn_lobby_browser_overlay, spawn_stack_and_priority_panel,
    spawn_zone_drawer_buttons, spawn_zone_drawer_overlay,
};

// Dark-fantasy MTG Arena palette (sRGB).
pub(crate) const COLOR_BG: Color = Color::srgb(0.05, 0.07, 0.10);
pub(crate) const COLOR_PANEL: Color = Color::srgb(0.09, 0.12, 0.18);
pub(crate) const COLOR_PANEL_ALT: Color = Color::srgb(0.12, 0.16, 0.23);
pub(crate) const COLOR_CARD: Color = Color::srgb(0.14, 0.18, 0.26);
pub(crate) const COLOR_CARD_TAPPED: Color = Color::srgb(0.10, 0.12, 0.17);
pub(crate) const COLOR_PANEL_HOVER: Color = Color::srgb(0.18, 0.24, 0.34);
pub(crate) const COLOR_PANEL_PRESSED: Color = Color::srgb(0.24, 0.32, 0.44);
pub(crate) const COLOR_GOLD: Color = Color::srgb(0.79, 0.64, 0.30);
pub(crate) const COLOR_EMERALD: Color = Color::srgb(0.20, 0.83, 0.60);
pub(crate) const COLOR_AMBER: Color = Color::srgb(0.96, 0.62, 0.04);
pub(crate) const COLOR_TEAL: Color = Color::srgb(0.18, 0.83, 0.75);
pub(crate) const COLOR_SAPPHIRE: Color = Color::srgb(0.22, 0.74, 0.97);
pub(crate) const COLOR_CRIMSON: Color = Color::srgb(0.86, 0.15, 0.15);
pub(crate) const COLOR_BANNED_TEXT: Color = Color::srgb(0.98, 0.48, 0.48);
pub(crate) const COLOR_TEXT: Color = Color::srgb(0.93, 0.95, 0.98);
pub(crate) const COLOR_TEXT_MUTED: Color = Color::srgb(0.62, 0.68, 0.78);
pub(crate) const COLOR_BORDER_MUTED: Color = Color::srgb(0.24, 0.29, 0.38);
// Translucent glass & MTG Arena action accents for the 3D PBR tabletop overlay.
#[cfg(feature = "native-window")]
pub(crate) const COLOR_BG_GLASS_MODAL: Color = Color::srgba(0.03, 0.05, 0.09, 0.88);
pub(crate) const COLOR_GLASS_TOP: Color = Color::srgba(0.05, 0.08, 0.13, 0.78);
pub(crate) const COLOR_GLASS_BOTTOM: Color = Color::srgba(0.04, 0.07, 0.12, 0.80);
pub(crate) const COLOR_GLASS_DRAWER: Color = Color::srgba(0.05, 0.08, 0.14, 0.90);
pub(crate) const COLOR_ARENA_ORANGE: Color = Color::srgb(0.92, 0.48, 0.08);
pub(crate) const COLOR_ARENA_ORANGE_BORDER: Color = Color::srgb(1.0, 0.78, 0.32);
// G96.3 MTG Arena shell palette tokens (Home nav, over-board Mulligan, ember CTAs, Brawl slot).
pub(crate) const COLOR_HOME_NAV_BG: Color = Color::srgba(0.05, 0.07, 0.11, 0.96);
pub(crate) const COLOR_DECK_CMDR_BG: Color = Color::srgba(0.11, 0.09, 0.05, 0.94);
/// Translucent scrim over the live 3D battlefield for the London Mulligan modal (`rgba(10,12,18,0.78)`).
pub const COLOR_MULLIGAN_SCRIM: Color =
    Color::srgba(10.0 / 255.0, 12.0 / 255.0, 18.0 / 255.0, 0.78);
/// MTG Arena blue-violet Mulligan pill fill (`#3B52D9`).
pub const COLOR_ARENA_MULLIGAN_BLUE: Color = Color::srgb(59.0 / 255.0, 82.0 / 255.0, 217.0 / 255.0);
pub(crate) const COLOR_ARENA_MULLIGAN_BLUE_HOVER: Color =
    Color::srgb(78.0 / 255.0, 101.0 / 255.0, 234.0 / 255.0);
pub(crate) const COLOR_ARENA_MULLIGAN_BLUE_PRESSED: Color =
    Color::srgb(46.0 / 255.0, 65.0 / 255.0, 179.0 / 255.0);
pub(crate) const COLOR_ARENA_MULLIGAN_BLUE_BORDER: Color =
    Color::srgb(109.0 / 255.0, 130.0 / 255.0, 245.0 / 255.0);
/// MTG Arena ember-orange Keep Hand pill fill (`#D95B16`).
pub const COLOR_ARENA_KEEP_ORANGE: Color = Color::srgb(217.0 / 255.0, 91.0 / 255.0, 22.0 / 255.0);
pub(crate) const COLOR_ARENA_KEEP_ORANGE_HOVER: Color =
    Color::srgb(235.0 / 255.0, 111.0 / 255.0, 38.0 / 255.0);
pub(crate) const COLOR_ARENA_KEEP_ORANGE_PRESSED: Color =
    Color::srgb(181.0 / 255.0, 74.0 / 255.0, 16.0 / 255.0);
/// MTG Arena glowing ember-orange primary CTA fill (`#D96B16`) & bright rim (`#FF9B26`).
pub const COLOR_ARENA_CTA_ORANGE: Color = Color::srgb(217.0 / 255.0, 107.0 / 255.0, 22.0 / 255.0);
pub const COLOR_ARENA_CTA_ORANGE_BORDER: Color = Color::srgb(1.0, 155.0 / 255.0, 38.0 / 255.0);
pub(crate) const COLOR_ARENA_CTA_ORANGE_HOVER: Color =
    Color::srgb(236.0 / 255.0, 125.0 / 255.0, 36.0 / 255.0);
pub(crate) const COLOR_ARENA_CTA_ORANGE_PRESSED: Color =
    Color::srgb(184.0 / 255.0, 87.0 / 255.0, 16.0 / 255.0);

/// Top navigation strip tabs on the MTG Arena Home screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeNavTab {
    /// Default Home view (active amber underline).
    Home,
    /// Open the Deckbuilder screen.
    Decks,
    /// Focus all play modes on the Home screen.
    PlayModes,
    /// Open the Story Campaign overlay.
    Story,
    /// Open the Draft & Sealed overlay.
    Draft,
}

/// Marker component tagging the Home screen dark slate top navigation bar.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomeTopNavBarMarker;

/// Marker component tagging the active amber underline on the Home top nav tab.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomeNavActiveUnderlineMarker;

/// Marker component tagging the glowing ember-orange `Play Solo vs 3 Bots` primary CTA.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomePrimaryCtaMarker;

/// Marker component tagging the translucent over-board London Mulligan scrim.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MulliganScrimMarker;

/// Marker component tagging the two-tier bottom-right priority action row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottomPriorityRowMarker;

/// Marker component tagging the compact `>>` Pass Turn toggle badge.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassTurnToggleMarker;

/// Marker component tagging the viewport-bounded Deckbuilder outer shell.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderRootMarker;

/// Marker component tagging the vertically scrollable Deckbuilder catalog column.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderCatalogColumnMarker;

/// Marker component tagging the vertically scrollable Deckbuilder decklist column.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderDecklistColumnMarker;

/// Marker component tagging the gold-framed Brawl/Commander card slot in Deckbuilder.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderCommanderFrameMarker;

/// Marker component tagging the compact 6-bar mini mana curve in Deckbuilder.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderMiniCurveMarker;

/// Marker component tagging the live Deckbuilder pips & mana-curve banner.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct G143DeckPipsBannerMarker;

/// Marker component tagging the live Lobby Rule-0 instant diff banner.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct G143Rule0DiffBannerMarker;

/// Marker component tagging the live Tabletop card hover explainer badge.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct G143CardHoverBannerMarker;

/// Marker component tagging the Tabletop top-bar weather cycle pill button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherCycleButtonMarker;

/// Marker component tagging the Tabletop top-bar weather readout label (`Wx: ... | Thunder: ...ms`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherHudReadoutMarker;

/// Marker component tagging the 1-click Desktop Deckbuilder "Load Starter Precon" button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadStarterPreconButtonMarker;

/// Marker component tagging an opponent seat's compact WUBRG identity and command-tax badge.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpponentIdentityTaxBadgeMarker(pub u8);

/// Marker component tagging the Deckbuilder legality and foil tier legend strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderLegendStripMarker;

/// Marker component tagging an individual badge inside the Deckbuilder legend strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderLegendBadgeMarker;

/// Formats a compact pure-ASCII WUBRG identity + command-tax badge for an opponent seat.
#[must_use]
pub fn format_opponent_identity_tax_badge(opp: &ef_arena_gui_state::OpponentPanelView) -> String {
    let mut w = false;
    let mut u = false;
    let mut b = false;
    let mut r = false;
    let mut g = false;
    for cmdr in &opp.commanders {
        for ch in cmdr.color_identity.chars() {
            match ch.to_ascii_uppercase() {
                'W' => w = true,
                'U' => u = true,
                'B' => b = true,
                'R' => r = true,
                'G' => g = true,
                _ => {}
            }
        }
    }
    let mut id = String::with_capacity(5);
    if w {
        id.push('W');
    }
    if u {
        id.push('U');
    }
    if b {
        id.push('B');
    }
    if r {
        id.push('R');
    }
    if g {
        id.push('G');
    }
    if id.is_empty() {
        id.push('C');
    }
    format!("[{id}] Tax:+{}", opp.commander_tax)
}

/// Marker component tagging the Desktop Deckbuilder 3-archetype quick-load strip container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckArchetypeStripMarker;

/// Marker component tagging an individual Deckbuilder quick-load archetype button by preset slug.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckArchetypeButtonMarker(pub &'static str);

/// Marker component tagging the Desktop Deckbuilder 3-archetype live status readout label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckArchetypeReadoutMarker;

/// Marker component tagging the Desktop Lobby offline pod readiness strip container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyReadinessStripMarker;

/// Marker component tagging an individual badge pill inside the Desktop Lobby readiness strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyReadinessBadgeMarker;

/// Marker component tagging the Desktop Lobby readiness summary readout label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyReadinessReadoutMarker;

/// Marker component tagging the Desktop Lobby `Closed` vs `Open` anti-peek privacy caption line.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyPrivacyCaptionMarker;

/// Marker component tagging the Desktop Lobby banlist override count caption line.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyBanlistOverridesCaptionMarker;

/// Marker component tagging the Deckbuilder header `Format: <name> | Deck: <n>/<req>` pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderFormatDeckPillMarker;

/// Formats the pure-ASCII Lobby banlist override count caption line.
#[must_use]
pub fn format_lobby_banlist_overrides_caption(session: &ArenaGuiSessionResource) -> String {
    let draft = &session.rule0_draft;
    format!(
        "House Bans: {} | Unbans: {} | Starters: IMMUNE",
        draft.house_banned_cards.len(),
        draft.unbanned_cards.len(),
    )
}

/// Formats the pure-ASCII Deckbuilder header `Format: <name> | Deck: <n>/<req>` pill.
#[must_use]
pub fn format_deckbuilder_format_deck_pill(session: &ArenaGuiSessionResource) -> String {
    format!(
        "Format: {} | Deck: {}",
        session.deckbuilder.format.display_name(),
        session.deckbuilder.count_indicator().label,
    )
}

/// Marker component tagging the Tabletop live `Stack / Atk / Blk` count pill inside the phase bar.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopStackCombatCountsPillMarker;

/// Marker component tagging the Deckbuilder 1-click `Clear Kind` button (shown when kind filter is active).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderClearKindButtonMarker;

/// Marker component tagging the Deckbuilder `Reset Filters` button for QA visibility checks.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderResetFiltersButtonMarker;

/// Formats the pure-ASCII Lobby decklist privacy rule caption explaining the enforced anti-peek contract.
#[must_use]
pub const fn format_lobby_privacy_caption(vis_open: bool) -> &'static str {
    if vis_open {
        "Privacy: Open Decklists - submitted decklists are visible; hands and libraries stay hidden."
    } else {
        "Privacy: Host Validation Only - opponent decklists, hands, and libraries stay hidden."
    }
}

/// Formats the compact pure-ASCII Tabletop `Stack / Atk / Blk` count pill from live table state.
///
/// Prefers declared attacking/blocking permanents (`CardBadgeKind::Attacking` /
/// `CardBadgeKind::Blocking`) across all seats, falling back to legal candidate counts
/// before declarations are locked in.
#[must_use]
pub fn format_tabletop_stack_combat_counts(table: &GuiTableView) -> String {
    let mut declared_atk = 0usize;
    let mut declared_blk = 0usize;
    for card in table
        .local_player
        .battlefield
        .iter()
        .chain(table.opponents.iter().flat_map(|o| o.battlefield.iter()))
    {
        if card
            .badges
            .contains(&ef_arena_gui_state::CardBadgeKind::Attacking)
        {
            declared_atk += 1;
        }
        if card
            .badges
            .contains(&ef_arena_gui_state::CardBadgeKind::Blocking)
        {
            declared_blk += 1;
        }
    }
    let atk = if declared_atk > 0 {
        declared_atk
    } else {
        table.legal_attacker_ids.len()
    };
    let blk = if declared_blk > 0 {
        declared_blk
    } else {
        table.legal_blocker_ids.len()
    };
    format!("Stack: {} | Atk: {} | Blk: {}", table.stack.len(), atk, blk)
}

/// Marker component tagging the Desktop Tabletop keyboard shortcut legend footer strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopShortcutStripMarker;

/// Marker component tagging the Desktop Tabletop active phase badge inside the shortcut strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopActivePhaseBadgeMarker;

/// Marker component tagging the Desktop Tabletop keyboard shortcut legend readout label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopShortcutReadoutMarker;

/// Marker component tagging the compact `Auto-Pass [A]` hotkey hint badge inside the Tabletop controls strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopAutoPassHintBadgeMarker;

/// Marker component tagging the compact Main Menu single-line `Play Modes` summary badge strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainMenuPlayModesSummaryMarker;

/// Relative Bevy `AssetServer` path for the Main Menu hero key art PNG (`assets/ui/art/...`).
pub const MENU_HERO_KEYART_ASSET_PATH: &str = "ui/art/p5_main_menu_hero_keyart.png";

/// Relative Bevy `AssetServer` path for the Lobby Commander mode banner PNG (`assets/ui/art/...`).
pub const COMMANDER_MODE_BANNER_ASSET_PATH: &str = "ui/art/p5_commander_mode_banner.png";

/// Relative Bevy `AssetServer` path for the Lapidary/Intaglio showcase PNG (`assets/ui/art/...`).
pub const LAPIDARY_SHOWCASE_ASSET_PATH: &str = "ui/art/lapidary_intaglio_gem_showcase.png";

/// Relative Bevy `AssetServer` path for the HUD tabletop frame & emblems PNG (`assets/ui/art/...`).
pub const HUD_FRAME_EMBLEMS_ASSET_PATH: &str = "ui/art/hud_tabletop_frame_and_emblems.png";

/// Canonical list of all four shipped key art PNG paths relative to `assets/`.
pub const KEYART_ASSET_PATHS: [&str; 4] = [
    MENU_HERO_KEYART_ASSET_PATH,
    COMMANDER_MODE_BANNER_ASSET_PATH,
    LAPIDARY_SHOWCASE_ASSET_PATH,
    HUD_FRAME_EMBLEMS_ASSET_PATH,
];

/// Marker component tagging the Main Menu hero key art banner node.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuHeroKeyArtMarker;

/// Marker component tagging the Lobby Commander mode banner node.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyModeBannerMarker;

fn spawn_keyart_banner_if_available<M: bevy::ecs::component::Component>(
    parent: &mut ChildSpawnerCommands,
    asset_server: Option<&bevy::asset::AssetServer>,
    rel_path: &'static str,
    height_px: f32,
    border_color: Color,
    marker: M,
) {
    #[cfg(feature = "native-window")]
    {
        let Some(server) = asset_server else {
            return;
        };
        let disk_path = crate::plugin::resolve_assets_root_path().join(rel_path);
        if !disk_path.is_file() {
            return;
        }
        // Match the 1344x756 (16:9) key art aspect ratio with zero empty side bars.
        let banner_width_px = (height_px * (16.0 / 9.0)).round();
        parent.spawn((
            marker,
            bevy::ui::widget::ImageNode::new(server.load(rel_path)),
            Node {
                width: Val::Px(banner_width_px),
                max_width: Val::Percent(100.0),
                height: Val::Px(height_px),
                flex_shrink: 0.0,
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BorderColor::all(border_color),
        ));
    }
    #[cfg(not(feature = "native-window"))]
    {
        let _ = (
            parent,
            asset_server,
            rel_path,
            height_px,
            border_color,
            marker,
        );
    }
}

/// Canonical pure-ASCII single-line Main Menu `Play Modes` summary badge text.
pub const MAIN_MENU_PLAY_MODES_SUMMARY: &str =
    "Play Modes: 1v1 | 4p Commander | Draft | Story | Roguelike | Stage3D";

/// Compact pure-ASCII Tabletop Auto-Pass hotkey hint badge text.
pub const TABLETOP_AUTO_PASS_HINT: &str = "Auto-Pass [A]";

/// Marker component tagging the Desktop Tabletop quick-help tooltip toggle button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopQuickHelpToggleButtonMarker;

/// Marker component tagging the Desktop Tabletop phase/hover quick-help tooltip container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopQuickHelpTooltipMarker;

/// Marker component tagging the Desktop Tabletop phase/hover quick-help readout label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopQuickHelpReadoutMarker;

/// Returns a concise pure-ASCII tactical tip for the active tabletop [`PhaseStop`].
#[must_use]
pub const fn phase_quick_help_tip(phase: PhaseStop) -> &'static str {
    match phase {
        PhaseStop::Upkeep => "Upkeep: resolve beginning-of-turn triggers and instants.",
        PhaseStop::Draw => "Draw: draw for turn; instants remain playable before Main 1.",
        PhaseStop::Main1 => "Main 1: play a land, cast sorceries or permanents before combat.",
        PhaseStop::Combat => "Begin Combat: last chance to tap threats before attackers.",
        PhaseStop::Attackers => "Attackers: choose attacks; hold Ctrl for combat tricks.",
        PhaseStop::Blockers => "Blockers: assign blocks and order damage before resolution.",
        PhaseStop::Damage => "Damage: combat damage resolves; triggers stack immediately.",
        PhaseStop::Main2 => "Main 2: deploy post-combat permanents or hold up interaction.",
        PhaseStop::End => "End Step: fire end-of-turn instants and resolve cleanup.",
    }
}

/// Canonical pure-ASCII legend matching actual bound Desktop Tabletop keyboard shortcuts.
pub const TABLETOP_SHORTCUT_LEGEND: &str = "Space Pass | F2 Stack | F6 Turn | Ctrl Full Ctrl | F7 Modes | F8 Politics | F9 Replay | Esc Close";

/// Formats the pure-ASCII summary readout for the Desktop Lobby readiness strip.
#[must_use]
pub fn format_lobby_readiness_readout(session: &ArenaGuiSessionResource) -> String {
    let lobby = &session.gui.lobby;
    let total_seats = lobby.seats.len();
    let filled_seats = lobby
        .seats
        .iter()
        .filter(|s| s.kind != SeatKind::Empty)
        .count();
    let ready_seats = lobby
        .seats
        .iter()
        .filter(|s| s.kind != SeatKind::Empty && s.status == LobbySeatStatus::Ready)
        .count();
    let human_seats = lobby
        .seats
        .iter()
        .filter(|s| s.kind == SeatKind::Human)
        .count();
    let bot_seats = lobby
        .seats
        .iter()
        .filter(|s| s.kind == SeatKind::Bot)
        .count();
    let vis_label = if session.active_ruleset.decklist_visibility
        == ef_format_ruleset_engine::DecklistVisibility::Open
    {
        "OPEN"
    } else {
        "CLOSED"
    };
    format!(
        "Seats: {ready_seats}/{filled_seats} Ready ({human_seats} Human + {bot_seats} AI, {total_seats} Pod) | Format: {} | Decklists: {vis_label} | Rule-0 Diffs: {}",
        session.active_ruleset.ruleset.display_name,
        session.active_ruleset.rule0_diffs.len(),
    )
}

/// Marker component tagging the Desktop Lobby Decklist Visibility `[OPEN / CLOSED]` toggle pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LobbyVisibilityTogglePillMarker;

/// Marker component tagging the Desktop Lobby 1-click Rule-0 "Ban Sol Ring" preview toggle pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule0BanSolRingPillMarker;

/// Canonical Desktop Lobby Rule-0 banlist preset picker options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule0BanlistPreset {
    /// Standard Commander banlist, closed decklists, zero house bans.
    OfficialCommander,
    /// Standard Commander banlist plus house bans on common fast-mana staples.
    CasualNoFastMana,
    /// Disabled banlist with open decklists for Rule-0 kitchen-table testing.
    KitchenUnbanned,
}

impl Rule0BanlistPreset {
    /// All three Lobby Rule-0 banlist picker presets in display order.
    pub const ALL: [Self; 3] = [
        Self::OfficialCommander,
        Self::CasualNoFastMana,
        Self::KitchenUnbanned,
    ];

    /// Pure-ASCII display label shown on the preset button and readout.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OfficialCommander => "Official Commander",
            Self::CasualNoFastMana => "Casual No-Fast-Mana",
            Self::KitchenUnbanned => "Kitchen Unbanned",
        }
    }

    /// Whether this preset disables the base format banlist.
    #[must_use]
    pub const fn disable_banlist(self) -> bool {
        matches!(self, Self::KitchenUnbanned)
    }

    /// Additional house-banned staples applied by this preset.
    #[must_use]
    pub const fn extra_house_bans(self) -> &'static [&'static str] {
        match self {
            Self::CasualNoFastMana => &[
                "Sol Ring",
                "Mana Crypt",
                "Jeweled Lotus",
                "Dockside Extortionist",
            ],
            Self::OfficialCommander | Self::KitchenUnbanned => &[],
        }
    }

    /// Default decklist visibility paired with this preset.
    #[must_use]
    pub const fn visibility(self) -> ef_format_ruleset_engine::DecklistVisibility {
        match self {
            Self::KitchenUnbanned => ef_format_ruleset_engine::DecklistVisibility::Open,
            Self::OfficialCommander | Self::CasualNoFastMana => {
                ef_format_ruleset_engine::DecklistVisibility::Closed
            }
        }
    }
}

/// Marker component tagging the Desktop Lobby Rule-0 banlist preset picker row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule0BanlistPresetBarMarker;

/// Marker component tagging an individual Lobby Rule-0 banlist preset button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule0BanlistPresetButtonMarker(pub Rule0BanlistPreset);

/// Marker component tagging the Desktop Lobby Rule-0 banlist preset summary readout.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule0BanlistPresetReadoutMarker;

/// Quick-toggle catalog filter separating lands from nonland spells inside Desktop Deckbuilder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeckbuilderQuickKindFilter {
    /// Show all catalog entries matching the base filter.
    #[default]
    All,
    /// Show only entries whose type line includes `Land`.
    Lands,
    /// Show only entries whose type line does not include `Land`.
    Nonlands,
}

/// Marker component tagging the Deckbuilder `Lands` / `Nonlands` quick-toggle filter chip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderKindFilterChipMarker(pub DeckbuilderQuickKindFilter);

/// Marker component tagging the Mulligan modal footer shortcut hint strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MulliganShortcutHintMarker;

/// Canonical pure-ASCII shortcut hint rendered inside the Mulligan modal footer.
pub const MULLIGAN_SHORTCUT_HINT: &str = "[K] Keep Hand | [M] Mulligan | [Esc] Close";

/// Marker component tagging the Deckbuilder live legality/mana-curve quick-status strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderQuickStatusStripMarker;

/// Marker component tagging the Deckbuilder live legality/mana-curve quick-status text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckbuilderQuickStatusTextMarker;

/// Marker component tagging the active player seat's compact `LIB / GY / EX` badge row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveSeatZoneBadgesMarker;

/// Marker component tagging an individual active-seat zone count badge (`LIB`, `GY`, or `EX`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveSeatZoneBadgeMarker;

/// Formats a concise pure-ASCII Deckbuilder live legality/mana-curve status line
/// directly from existing `DeckbuilderViewModel` and `G143AnalyticsHoverState` outputs.
#[must_use]
pub fn format_deckbuilder_quick_status_line(
    session: &ArenaGuiSessionResource,
    g143: Option<&G143AnalyticsHoverState>,
) -> String {
    let db = &session.deckbuilder;
    let status = if db.legality.is_legal {
        "LEGAL".to_owned()
    } else {
        format!("{} ERR", db.legality.error_count)
    };
    let a = &db.analytics;
    let avg_whole = a.avg_mv_x100 / 100;
    let avg_frac = a.avg_mv_x100 % 100;
    let curve = g143
        .map(|s| s.mana_curve_summary.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("empty");
    format!(
        "Status: {status} | {} Cards ({}L/{}NL) | Avg MV: {avg_whole}.{avg_frac:02} | Curve: {curve}",
        a.total_cards, a.land_cards, a.nonland_cards,
    )
}

/// Marker component tagging the Mulligan Coach probability breakdown strip container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MulliganProbabilityStripMarker;

/// Marker component tagging the Mulligan Coach probability breakdown text label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MulliganProbabilityReadoutMarker;

/// Formats the pure-ASCII Lobby Rule-0 banlist preset summary line.
#[must_use]
pub fn format_rule0_banlist_preset_readout(session: &ArenaGuiSessionResource) -> String {
    let draft = &session.rule0_draft;
    let preset_label = if draft.disable_banlist {
        Rule0BanlistPreset::KitchenUnbanned.label()
    } else if !draft.house_banned_cards.is_empty() {
        Rule0BanlistPreset::CasualNoFastMana.label()
    } else {
        Rule0BanlistPreset::OfficialCommander.label()
    };
    let banlist_state = if draft.disable_banlist { "OFF" } else { "ON" };
    let vis_state = if session.rule0_draft_decklist_visibility
        == ef_format_ruleset_engine::DecklistVisibility::Open
    {
        "OPEN"
    } else {
        "CLOSED"
    };
    format!(
        "Preset: {preset_label} | Banlist: {banlist_state} | House Bans: {} | Visibility: {vis_state} | Starters: IMMUNE",
        draft.house_banned_cards.len(),
    )
}

/// Formats the pure-ASCII Mulligan Coach keep/ship probability breakdown using
/// `ef_mulligan_keep_coach::hypergeom_at_least_bps` on a 99-card / 37-land Commander baseline.
#[must_use]
pub fn format_mulligan_probability_breakdown(
    eval: &CoachHandEvaluation,
    mull: &ef_arena_gui_state::MulliganView,
) -> String {
    const BASELINE_DECK_SIZE: u16 = 99;
    const BASELINE_LANDS: u16 = 37;
    let hand_sz = (eval.hand_size as u16).min(BASELINE_DECK_SIZE);
    let hand_lands = (eval.land_count as u16).min(BASELINE_LANDS);
    let remaining_deck = BASELINE_DECK_SIZE.saturating_sub(hand_sz);
    let remaining_lands = BASELINE_LANDS.saturating_sub(hand_lands);
    let next2_bps =
        ef_mulligan_keep_coach::hypergeom_at_least_bps(remaining_deck, remaining_lands, 2, 1);
    let needed_t3 = 3u16.saturating_sub(hand_lands);
    let land_t3_bps = if needed_t3 == 0 {
        10_000
    } else {
        ef_mulligan_keep_coach::hypergeom_at_least_bps(
            remaining_deck,
            remaining_lands,
            3,
            needed_t3,
        )
    };
    let keep_pct = (eval.score_bps.min(10_000) as f32) / 100.0;
    let t3_pct = (land_t3_bps.min(10_000) as f32) / 100.0;
    let next2_pct = (next2_bps.min(10_000) as f32) / 100.0;
    let bits = eval.early_curve.bits;
    let mut curve_parts = Vec::new();
    if bits & ef_mulligan_keep_coach::EarlyCurveFlags::TURN_1 != 0 {
        curve_parts.push("T1");
    }
    if bits & ef_mulligan_keep_coach::EarlyCurveFlags::TURN_2 != 0 {
        curve_parts.push("T2");
    }
    if bits & ef_mulligan_keep_coach::EarlyCurveFlags::TURN_3 != 0 {
        curve_parts.push("T3");
    }
    let curve_label = if curve_parts.is_empty() {
        "None".to_owned()
    } else {
        curve_parts.join("/")
    };
    let next_bottom = if mull.free_first_mulligan_available {
        0u32
    } else {
        mull.mulligan_count.saturating_add(1).min(7)
    };
    format!(
        "Keep Score: {keep_pct:.1}% ({}) | Land T3+: {t3_pct:.1}% | Next2 Land: {next2_pct:.1}% | Curve: {curve_label} | Ramp: {} | Int: {} | Bottom Now: {} (Next Mull: {next_bottom})",
        eval.verdict.badge(),
        eval.ramp_count,
        eval.interaction_count,
        mull.bottom_required,
    )
}

/// Root marker entity owning the dynamically rebuilt Arena UI screen tree.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaUiRoot;

/// Marker component tagging the active screen container entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaScreenMarker(pub ArenaScreen);

/// Stores base and hover/pressed background colors for native mouse interaction feedback.
#[derive(Component, Debug, Clone, Copy)]
pub struct ArenaButtonStyle {
    /// Resting background color.
    pub normal: Color,
    /// Hover background color.
    pub hover: Color,
    /// Pressed background color.
    pub pressed: Color,
}

impl ArenaButtonStyle {
    pub(crate) const fn from_base(normal: Color) -> Self {
        Self {
            normal,
            hover: COLOR_PANEL_HOVER,
            pressed: COLOR_PANEL_PRESSED,
        }
    }
}

/// Typed interactive button action mapped directly to [`ArenaUiInput`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub enum ArenaButtonAction {
    /// Launch a solo match vs 3 bots.
    PlaySoloVsBots,
    /// Host a 4-player TCP pod.
    HostPod,
    /// Join a remote TCP pod.
    JoinPod,
    /// Select a starter Commander deck slug.
    SelectDeck(String),
    /// Toggle local lobby ready state.
    ToggleReady,
    /// Host adds a bot to the lobby.
    AddBot,
    /// Host removes a bot at `seat`.
    RemoveBot(u8),
    /// Host starts the match from the lobby.
    StartMatch,
    /// Toggle a London Mulligan bottom-N card.
    ToggleMulliganBottom(u64),
    /// Confirm keeping the opening hand.
    KeepHand,
    /// Request a London Mulligan.
    Mulligan,
    /// Click a hand card (plays land or casts spell).
    ClickHandCard {
        /// Object ID of the card in hand.
        card_id: u64,
        /// True when the card is a land.
        is_land: bool,
    },
    /// Click a Command Zone commander cast button.
    CastCommander(u64),
    /// Inspect/pin a card in the Card Inspector sidebar.
    InspectCard(u64),
    /// Select a legal target while in [`TargetMode::Selecting`].
    SelectTarget(u64),
    /// Stage an attacker assignment against an opponent seat during Declare Attackers.
    AssignAttacker {
        /// Object ID of the attacking creature.
        attacker_id: u64,
        /// Zero-based defending opponent seat.
        defender_seat: u8,
    },
    /// Clear a staged attacker assignment.
    ClearAttacker(u64),
    /// Stage a blocker assignment against an incoming attacker during Declare Blockers.
    AssignBlocker {
        /// Object ID of the blocking creature.
        blocker_id: u64,
        /// Object ID of the incoming attacking creature.
        attacker_id: u64,
    },
    /// Clear a staged blocker assignment.
    ClearBlocker(u64),
    /// Stage all legal attackers against the specified defending opponent seat.
    AttackAllTarget(u8),
    /// Expand or collapse a grouped token cluster badge.
    ToggleTokenCluster(String),
    /// Toggle a phase stop pill (`UPK`..`END`).
    TogglePhaseStop(PhaseStop),
    /// Trigger the contextual primary action button (`Space`).
    PrimaryAction,
    /// Cancel active targeting mode (`Esc`).
    CancelTarget,
    /// Concede the active match.
    Concede,
    /// Dismiss a toast notification by ID.
    DismissToast(u64),
    /// Start a rematch from the summary screen.
    Rematch,
    /// Return to the main menu.
    ReturnToMenu,
    /// Open the MTG Arena Deckbuilder screen.
    OpenDeckbuilder,
    /// Close the Deckbuilder screen and return to Main Menu or Lobby.
    CloseDeckbuilder,
    /// Toggle the Lobby Admin Rule-0 Editor panel.
    ToggleRule0Panel,
    /// Select a format preset inside the Rule-0 Editor draft (admin only).
    Rule0SelectFormat(String),
    /// Toggle a boolean Rule-0 policy knob in the draft (admin only).
    Rule0TogglePolicy(String),
    /// Toggle a card between unbanned / default inside the Rule-0 draft.
    Rule0ToggleUnbanCard(String),
    /// Toggle a card between house-banned / default inside the Rule-0 draft.
    Rule0ToggleHouseBanCard(String),
    /// Set draft copy limit (`None` = unlimited, `Some(1)` = singleton, `Some(4)` = playset).
    Rule0SetCopyLimit(Option<u32>),
    /// Set draft deck size (`min`, `max`).
    Rule0SetDeckSize { min: u32, max: Option<u32> },
    /// Set draft starting life total.
    Rule0SetStartingLife(i32),
    /// Set draft max mana value cap (`None` = uncapped).
    Rule0SetMaxMv(Option<u32>),
    /// Apply the current Rule-0 draft to the lobby (server enforces admin seat).
    Rule0Apply,
    /// Apply one of the 3 Lobby Rule-0 banlist picker presets to the draft.
    Rule0ApplyBanlistPreset(Rule0BanlistPreset),
    /// Dispatch a typed input directly into the Deckbuilder ViewModel.
    DeckbuilderAction(DeckbuilderInput),
    /// Toggle the Desktop Deckbuilder quick `Lands` / `Nonlands` filter chip.
    DeckbuilderToggleKindFilter(DeckbuilderQuickKindFilter),
    /// Toggle visibility of the MTGA Import/Export text box panel.
    ToggleMtgaBox,
    /// Import the current MTGA import text buffer into the active deck.
    ImportMtgaBuffer,
    /// Load the built-in sample Commander MTGA decklist into the import buffer.
    LoadSampleMtgaBuffer,
    /// Immediately import the built-in sample Commander starter precon into the active deck.
    LoadStarterPrecon,
    /// Immediately import one of the 3 Desktop Deckbuilder archetype presets by stable slug.
    LoadDeckArchetype(&'static str),
    /// Export the active decklist and submit it for use in the lobby/solo game.
    UseDeckInLobby,
    /// Change collection browser page by `delta` (`-1` or `+1`).
    DeckbuilderPage(i32),
    // --- Dedicated Server Lobby Browser ---
    /// Open the Dedicated Server Lobby Browser overlay from the Main Menu.
    OpenLobbyBrowser,
    /// Close the Dedicated Server Lobby Browser overlay.
    CloseLobbyBrowser,
    /// Connect to `session.dedicated_server_addr`.
    LobbyConnectServer,
    /// Disconnect from the active dedicated server.
    LobbyDisconnectServer,
    /// Request a fresh room listing from the dedicated server.
    LobbyRefreshRooms,
    /// Filter lobby rooms by format (`None` = all formats).
    LobbyFilterFormat(Option<LobbyRoomFormat>),
    /// Toggle open-seats-only room filter.
    LobbyToggleFilterOpenSeats,
    /// Toggle spectatable-only room filter.
    LobbyToggleFilterSpectatable,
    /// Toggle public-only room filter.
    LobbyToggleFilterPublic,
    /// Reset all lobby browser filters.
    LobbyClearFilters,
    /// Toggle the Create Room modal inside the Lobby Browser.
    LobbyToggleCreateModal,
    /// Set format inside the Create Room form.
    LobbyCreateSetFormat(LobbyRoomFormat),
    /// Toggle spectator policy inside the Create Room form.
    LobbyCreateToggleSpectators,
    /// Submit the Create Room form to the connected dedicated server.
    LobbySubmitCreateRoom,
    /// Join a dedicated server room by ID.
    LobbyJoinRoom(String),
    /// Spectate a dedicated server room by ID.
    LobbySpectateRoom(String),
    /// Submit the open password prompt modal.
    LobbySubmitPassword,
    /// Cancel the open password prompt modal.
    LobbyCancelPassword,
    /// Toggle ready state inside an active dedicated room lobby.
    LobbyToggleReady,
    /// Fill the first open seat with a bot inside an active dedicated room lobby.
    LobbyAddBot,
    /// Start the match inside an active dedicated room lobby (admin).
    LobbyStartMatch,
    /// Leave the active dedicated room lobby.
    LobbyLeaveRoom,
    // --- MTG Arena Client UX Overlays ---
    /// Trigger a stack priority control (`Respond`, `Resolve Top`, `F2`, `F6`, `Full Control`).
    UxPriorityControl(PriorityControlKind),
    /// Toggle a dual-track phase stop (Own or Opponent turn).
    UxTogglePhaseStop {
        /// Which turn track this stop toggles.
        owner: TurnOwnership,
        /// Phase step pill.
        stop: PhaseStop,
    },
    /// Unpin the active card inside the Card Zoom Inspector.
    UxInspectorUnpin,
    /// Adjust inspector zoom level by delta percent.
    UxInspectorZoomDelta(i16),
    /// Toggle rulings notes inside the Card Inspector.
    UxInspectorToggleRulings,
    /// Flip between front and back faces for a DFC in the Card Inspector.
    UxInspectorFlipFace,
    /// Open the Zone Drawer overlay on `(target_seat, zone)`.
    UxOpenZoneDrawer {
        /// Seat whose zone to inspect.
        target_seat: u8,
        /// Zone kind (`Graveyard`, `Exile`, `CommandZone`).
        zone: DrawerZoneKind,
    },
    /// Close the Zone Drawer overlay.
    UxCloseZoneDrawer,
    /// Select a card-type filter tab inside the Zone Drawer.
    UxZoneSetTab(CardTypeTab),
    /// Select sort order inside the Zone Drawer.
    UxZoneSetSort(ZoneSortOrder),
    /// Click a card entry inside the Zone Drawer.
    UxZoneClickCard(u64),
    /// Move a blocker up in combat damage assignment order.
    UxBlockerMoveUp(u64),
    /// Move a blocker down in combat damage assignment order.
    UxBlockerMoveDown(u64),
    /// Reset manual combat damage overrides to auto lethal split.
    UxBlockerResetAuto,
    /// Confirm the active blocker order & damage split modal.
    UxBlockerConfirm,
    /// Resolve the active CR 903.9a Command-Zone replacement prompt.
    UxCommandZoneChoose(CommandZoneDecision),
    // --- Desktop All-Modes Hub, Rich Card Explainer & Auto-Tap ---
    /// Open or close a Desktop Mode Hub overlay panel.
    HubOpenTab(DesktopHubTab),
    /// Select the HSR AI bot personality for solo pods.
    HubSelectBotPersonality(BotPersonality),
    /// Select a Story Campaign chapter (`1..=6`).
    HubStorySelectChapter(u8),
    /// Start a Story Campaign node by ID.
    HubStoryStartNode(String),
    /// Deal deterministic damage to the active Story Campaign boss.
    HubStoryDealBossDamage(u32),
    /// Complete the active non-boss Story Campaign node.
    HubStoryCompleteNode,
    /// Switch active sub-screen inside Divergent Universe Roguelike & Betrayal.
    HubRoguelikeSwitchScreen(RoguelikeScreen),
    /// Travel to a reachable Star-Map node.
    HubRoguelikeTravelNode(NodeId),
    /// Pick a 3-Card Blessing Draft option (`0..3`).
    HubRoguelikePickBlessing(usize),
    /// Leave the Currency Wars Shop/Respite screen.
    HubRoguelikeLeaveShop,
    /// Advance the Co-op Raccoon Raid turn counter.
    HubRaidAdvanceTurn,
    /// Deal damage to the shared Raccoon Raid boss.
    HubRaidAttackBoss(u32),
    /// Open the "Flip the Table (Betray!)" confirmation modal.
    HubRaidOpenBetrayalConfirm,
    /// Confirm betrayal and trigger the Betrayal Alert Banner.
    HubRaidConfirmBetrayal,
    /// Cancel the open betrayal confirmation modal.
    HubRaidCancelBetrayal,
    /// Submit a loyalist Rally response during the betrayal warning window.
    HubRaidRespondLoyalist,
    /// Start or replay a 5-chapter guided tutorial chapter.
    HubTutorialStartChapter(TutorialChapterId),
    /// Execute the active tutorial chapter's guided step command.
    HubTutorialCompleteStep,
    /// Request an escalating 3-tier tutorial hint (`Nudge -> Specific -> ShowExactClick`).
    HubTutorialRequestHint,
    /// Execute zero-penalty `UndoLastStep` recovery in the tutorial engine.
    HubTutorialUndo,
    /// Set the active explanation depth across inspector tooltips & glossary.
    HubSetExplainDepth(ExplainDepth),
    /// Set the offline 99-mechanic glossary search filter query.
    HubGlossarySetQuery(String),
    /// Filter the offline Glossary by canonical `MechanicCategory` (`None` = All).
    HubGlossarySetCategory(Option<ef_mechanic_explainer::MechanicCategory>),
    /// Reset live accessibility, colorblind palette, and kinetic theme settings to canonical defaults.
    HubResetSettingsDefaults,
    /// Select one of the 5 WCAG AAA colorblind mana-pip palettes.
    HubSetColorblindPalette(ColorblindPalette),
    /// Toggle reduced-motion mode (`0 ms` summon animation skip).
    HubToggleReducedMotion,
    /// Select zero-restart local card-art rendering/lookup style.
    HubSetCardArtStyle(ef_live_settings::CardArtStylePreference),
    /// Select zero-restart preferred cached card-art resolution.
    HubSetCardArtResolution(ef_live_settings::CardArtResolution),
    /// Toggle automatic procedural fallback for missing cached card art.
    HubToggleCardArtFallback,
    /// Preview/hover a hand card for Arc Hand-Fan lift & Pre-Cast Auto-Tap highlighting.
    HubPreviewHandCard(u64),
    // --- G68 Desktop Arena-Polish, Politics, Replay, Draft, Advisor & 7-Pack EFX ---
    /// Toggle a stop pin on the 11-step interactive phase rail.
    PolishTogglePhasePin(ef_turn_phase_cinema_ux::PhaseRailStep),
    /// Cycle the F2/F6 auto-pass mode on the 11-step phase rail.
    PolishCycleAutoPass,
    /// Toggle visibility of the 10-emote HSR wheel.
    PolishToggleEmoteWheel,
    /// Send an HSR emote bubble (and dispatch foley audio cue).
    PolishSendEmote(ef_turn_phase_cinema_ux::EmoteKind),
    /// Toggle visibility of the Commander politics drawer.
    PolishTogglePoliticsPanel,
    /// Propose and accept a demo non-aggression truce between P1 and P2.
    PolishProposeDemoTruce,
    /// Toggle mute on the deterministic tabletop audio/haptics director.
    PolishToggleAudioMute,
    /// Attack all legal creatures in the combat choreography controller.
    PolishCombatAttackAll,
    /// Run greedy optimal auto-block in the combat choreography controller.
    PolishCombatAutoBlock,
    /// Clear combat attacker/blocker choreography assignments.
    PolishCombatClear,
    /// Open a Scry 2 picker modal.
    PolishOpenScry,
    /// Open a Surveil 2 picker modal.
    PolishOpenSurveil,
    /// Open a searchable Tutor picker modal (with CR 701.19b FailToFind).
    PolishOpenTutor,
    /// Open a Cascade reveal strip modal.
    PolishOpenCascade,
    /// Confirm the active Scry/Surveil modal.
    PolishConfirmLibraryModal,
    /// Choose CR 701.19b Fail-to-Find in an active Tutor modal.
    PolishTutorFailToFind,
    /// Cancel/close the active library picker modal.
    PolishCancelLibraryModal,
    /// Replay theater: step backward one frame.
    PolishReplayStepBack,
    /// Replay theater: start/resume playback.
    PolishReplayPlay,
    /// Replay theater: pause playback.
    PolishReplayPause,
    /// Replay theater: step forward one frame.
    PolishReplayStepForward,
    /// Replay theater: switch Fog-of-War perspective.
    PolishReplaySetPerspective(ef_replay_match_theater::PerspectiveMode),
    /// Post-match screen: toggle inline Replay Theater panel.
    PolishToggleSummaryReplay,
    /// Limited Arena: switch between 8p Booster Draft and 6-pack Sealed.
    PolishLimitedSwitchMode(ef_draft_sealed_gui_ux::LimitedMode),
    /// Limited Arena: draft/lock pick a card by UID.
    PolishDraftPickCard(u64),
    /// Limited Arena: auto-draft remaining picks for all 8 seats.
    PolishDraftAutoFinish,
    /// Limited Arena: auto-suggest proportional basic lands for 40-card Sealed deck.
    PolishSealedSuggestLands,
    /// Deckbuilder: toggle the Deck Upgrade Advisor panel.
    PolishToggleAdvisorPanel,
    /// Deckbuilder: run pillar-ratio & mana-base upgrade audit on the active deck.
    PolishAdvisorRunAudit,
    /// Deckbuilder: snapshot the active deck as the revision diff baseline.
    PolishAdvisorSnapshotBaseline,
    /// Expansion catalog: filter by set code (`None` = all 7 packs).
    PolishSelectPackFilter(Option<String>),
    /// Expansion catalog: select one of the 8 precons (incl. EFX) and import into Deckbuilder.
    PolishSelectExpansionPrecon(String),
    // --- G73 Full Arena Suite & Smart Auto-Pass ---
    /// Toggle Smart Auto-Pass When No Legal Moves for a single seat (default ON).
    G73ToggleAutoPass(ef_stack_trigger_ux::SeatId),
    /// Toggle Full Control hold mode for a single seat.
    G73ToggleFullControl(ef_stack_trigger_ux::SeatId),
    /// Push a demo instant spell onto the LIFO stack tower.
    G73StackPushDemo,
    /// Resolve the top item on the LIFO stack tower.
    G73StackResolveTop,
    /// Enqueue simultaneous CR 603.3b triggers.
    G73TriggersEnqueueDemo,
    /// Flush pending CR 603.3b triggers onto the stack in APNAP order.
    G73TriggersFlush,
    /// Trigger an HSR character or `aha_narrator` voice quip.
    G73TriggerVoice(ef_voice_emote_director::VoiceEventKind),
    /// Toggle commercial fail-closed fallback on the voice director.
    G73ToggleVoiceCommercial,
    /// Apply a Scryfall-syntax filter query in the Deckbuilder.
    G73ApplySearchQuery(String),
    /// Equip a sleeve from the 12-sleeve SVG catalog.
    G73SelectSleeve(String),
    /// Equip a planetary playmat from the 7-playmat catalog.
    G73SelectPlaymat(String),
    /// Trigger the interactive board-pet fidget state machine.
    G73FidgetBoardPet,
    /// Toggle commercial compliance gating on cosmetics.
    G73ToggleCosmeticsCommercial,
    /// Select Commander Bracket (1..=5) for the pod matchmaker queue.
    G73SelectQueueBracket(u8),
    /// Enqueue a demo 4-player pod and run matchmaking.
    G73EnqueueAndFormPod,
    /// Advance the tournament bracket round and update Season Elo ratings.
    G73AdvanceTournamentRound,
    /// Save a new demo deck in the Deck Vault.
    G73VaultCreateDemoDeck,
    /// Delete the selected deck from the Deck Vault.
    G73VaultDeleteSelected,
    /// Run a 25-trial seeded London Mulligan Goldfish sim & ownership gap check.
    G73VaultRunGoldfish,
    /// Record demo match progress against quests, 50-level mastery & achievements.
    G73RecordDemoProgression,
    /// Claim all ready quest and free mastery track rewards.
    G73ClaimReadyRewards,
    /// Swap a demo pair in the Bo3 sideboard controller.
    G73SideboardSwapDemo,
    /// Undo the last Bo3 sideboard swap.
    G73SideboardUndo,
    /// Reset Bo3 deck to registered Game-1 list.
    G73SideboardReset,
    /// Advance the 120s Bo3 sideboard countdown timer.
    G73SideboardTickTimer(u64),
    /// Choose Play or Draw for Game 2/3.
    G73SideboardPlayDraw(ef_sideboard_bo3_ux::PlayDrawChoice),
    /// Switch the active Arena board/camera preset (1 of 5).
    G73SetBoardPreset(ef_arena_board_presets::CameraPreset),
    /// Switch the active seat-redacted Zone Browser zone.
    G73SetZoneBrowser(ef_arena_board_presets::BrowsableZone),
    /// Set the anti-snipe delay window in ticks.
    G73SetSpectatorDelay(u64),
    /// Toggle authorized caster live bypass on the spectator HUD.
    G73ToggleSpectatorCasterLive,
    /// Pin a highlight bookmark on the spectator timeline.
    G73AddSpectatorBookmark,
    /// Toggle Full Control override on the G76 Auto-Tapper preview badge.
    G76ToggleFullControl,
    /// Toggle scoped SVG targeting arrows & legality tooltip strip.
    G76ToggleTargetingArrows,
    /// Complete a 5-Color Challenge onboarding lesson.
    G76CompleteOnboardingLesson(String),
    /// Toggle the veteran `0 ms` onboarding skip state.
    G76ToggleOnboardingSkip,
    /// Cycle the active mode filter on the G77 Profile & Replays panel.
    G77CycleProfileMode,
    /// Cycle the active colorblind palette preset on the G77 Shortcuts & A11y panel.
    G77CycleColorblindMode,
    /// Re-verify active `EFDECK1:` share codes using CRC-32 decoding.
    G78VerifyShareCodes,
    /// Switch the redacted Table Chat viewer seat (`None` = Spectator).
    G78SetChatViewer(Option<u8>),
    /// Toggle whisper privacy mode between `StrictHidden` and `RedactedStub`.
    G78ToggleChatPrivacy,
    /// Post a political quick callout from Seat 0.
    G78SendCallout(ef_table_chat_whispers::QuickCallout),
    /// Toggle `Commercial` vs `NonCommercial` licensing profile on the Stem Mixer.
    G78ToggleMixerProfile,
    /// Toggle instant `0 ms` accessibility fade skip on the Stem Mixer.
    G78ToggleMixerSkip,
    /// Apply a built-in Stem Mixer preset.
    G78SetMixerPreset(ef_stem_mixer_hud::MixerPreset),
    /// Transition the Stem Mixer scene phase.
    G78SetMixerPhase(ef_stem_mixer_hud::ScenePhase),
    /// Toggle mute on a single Stem Mixer channel.
    G78ToggleStemMute(ef_stem_mixer_hud::StemChannel),
    /// Toggle the collapsible Live Tabletop Tools/Debug drawer.
    ToggleTabletopDrawer,
    /// Toggle the floating Live Tabletop Card Inspector drawer.
    ToggleTabletopInspector,
    /// Toggle the floating Live Tabletop Action Log drawer.
    ToggleTabletopLog,
    /// Click a tab inside the Home screen top navigation bar.
    HomeNavTab(HomeNavTab),
    /// Toggle the compact `>>` Pass Turn (F6 Auto-Pass Until End Step) badge.
    TogglePassTurn,
    /// Toggle the collapsible Untapped.gg-style Odds & Opponent Tracker side-rail.
    ToggleOddsRail,
    /// Switch the Odds & Opponent Tracker side-rail display mode.
    OddsSetMode(ef_tabletop_hud_ux::OverlayMode),
    /// Cycle through all 10 canonical HSR character personas in the ticker strip.
    PersonaCycleNext,
    /// Toggle Commercial / NonCommercial voice routing profile in the ticker strip.
    PersonaToggleProfile,
    /// Toggle visibility of the character banter / narrator toast strip.
    ToggleBanterTicker,
    /// Toggle `DecklistVisibility` (`Closed` <-> `Open`) in Singleplayer setup / HUD.
    ToggleDecklistVisibility,
    /// Dedicated Server Lobby Admin: toggle `DecklistVisibility` (`Closed` <-> `Open`).
    LobbyToggleDecklistVisibility,
    /// Request per-viewer projected seat decklists from the active dedicated server.
    LobbyRequestSeatDecklists,
    /// Select a kinetic foreground theme preset (`PunkCutout`, `PainterlySerif`, `StickerOrbit`).
    KineticSelectStyle(bevy_kinetic_ui::KineticThemeStyle),
    /// Toggle global reduced-motion mode across kinetic stage, foreground, and Perf HUD.
    KineticToggleReducedMotion,
    /// Trigger an instant `0 ms` skip of active wipe, slash, flash, and spring transitions.
    KineticSkipTransition,
    /// Cycle through all 8 live `WeatherDirector` presets (`Clear` .. `AshStorm`).
    CycleWeather,
    /// Snap directly to a specific `WeatherPreset` across HUD and `WeatherDirector`.
    SetWeatherPreset(bevy_weather_core::WeatherPreset),
    /// Select a preview thunder distance in meters (`0`, `343`, `1029`, `3430`).
    SetThunderDistanceMeters(u32),
    /// Toggle the Tabletop phase/hover quick-help tooltip strip.
    ToggleTabletopQuickHelp,
    /// Apply a canonical Desktop Lapidary quick preset by index into `LAPIDARY_QUICK_PRESETS`.
    ApplyLapidaryQuickPreset(usize),
}

/// Startup system spawning the root `bevy::ui` container.
pub fn setup_arena_ui_root(mut commands: Commands) {
    commands.spawn((
        ArenaUiRoot,
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..Default::default()
        },
        BackgroundColor(COLOR_BG),
    ));
}

/// Handles `Space`, `A`, `Esc`, `F2`, `F6`, and `Ctrl` hotkeys cleanly.
pub fn arena_handle_keyboard_shortcuts(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut session: ResMut<ArenaGuiSessionResource>,
    mut ux: ResMut<ArenaClientUxResource>,
    mut suite: Option<ResMut<ArenaFullSuiteResource>>,
    mut g126: Option<ResMut<G126LiveSettingsAutopassState>>,
) {
    let Some(keys) = keys else {
        return;
    };
    if keys.just_pressed(KeyCode::Space) {
        session.queue_input(ArenaUiInput::PressSpace);
    }
    if keys.just_pressed(KeyCode::KeyA)
        && session.gui.screen == ArenaScreen::LiveTabletop
        && !session.lobby_browser_open
        && !ux.blocker_order.open
        && !ux.zone_drawer.open
        && !ux.lobby_browser.create_modal_open
        && ux.lobby_browser.password_prompt.is_none()
        && let Some(suite) = suite.as_deref_mut()
    {
        let next_on = suite.toggle_auto_pass_when_no_legal_moves(session.local_seat);
        if let Some(g126) = g126.as_deref_mut() {
            g126.flags.autopass_enabled = next_on;
            g126.evaluate_all_seats();
            let _ = g126.recompute_digest();
        }
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    if keys.just_pressed(KeyCode::F2) {
        let actions = ux.apply(ClientUxInput::PressF2AutoPassStack);
        dispatch_ux_actions(actions, &mut session, &mut ux.0);
    }
    if keys.just_pressed(KeyCode::F6) {
        let actions = ux.apply(ClientUxInput::PressF6AutoPassEndStep);
        dispatch_ux_actions(actions, &mut session, &mut ux.0);
    }
    if keys.just_pressed(KeyCode::ControlLeft) || keys.just_pressed(KeyCode::ControlRight) {
        let actions = ux.apply(ClientUxInput::PressCtrlFullControl);
        dispatch_ux_actions(actions, &mut session, &mut ux.0);
    }
    if keys.just_pressed(KeyCode::Escape) {
        if ux.blocker_order.open
            || ux.zone_drawer.open
            || ux.lobby_browser.create_modal_open
            || ux.lobby_browser.password_prompt.is_some()
            || ux.card_inspector.pinned_card.is_some()
        {
            let actions = ux.apply(ClientUxInput::PressEscape);
            dispatch_ux_actions(actions, &mut session, &mut ux.0);
        } else if session.lobby_browser_open {
            session.lobby_browser_open = false;
            session.ui_revision = session.ui_revision.saturating_add(1);
        } else {
            session.queue_input(ArenaUiInput::PressEscape);
        }
    }
}

fn dispatch_ux_actions(
    actions: Vec<ClientUxAction>,
    session: &mut ArenaGuiSessionResource,
    ux: &mut ArenaClientUxState,
) {
    for action in actions {
        match action {
            ClientUxAction::RequestRoomList => session.refresh_dedicated_rooms(),
            ClientUxAction::JoinRoom { room_id, password } => {
                session.send_dedicated_join_room(&room_id, password);
            }
            ClientUxAction::SpectateRoom { room_id } => {
                session.send_dedicated_spectate_room(&room_id);
            }
            ClientUxAction::CreateRoom(req) => session.send_dedicated_create_room(&req),
            ClientUxAction::RespondToStack => {
                session.push_toast_notice(
                    "HOLD_PRIORITY",
                    "Holding priority to respond to the stack.".to_owned(),
                    ToastSeverity::Info,
                );
            }
            ClientUxAction::ResolveTopOfStack => {
                session.queue_input(ArenaUiInput::ClickPrimaryAction);
            }
            ClientUxAction::SetPriorityYieldMode(mode) => {
                session.send_dedicated_set_auto_yield(mode);
                session.push_toast_notice(
                    "PRIORITY_MODE",
                    format!("Priority mode: {}", mode.badge_label()),
                    ToastSeverity::Info,
                );
            }
            ClientUxAction::SetFullControl(hold) => {
                session.push_toast_notice(
                    "FULL_CONTROL",
                    hold.badge_label().to_owned(),
                    ToastSeverity::Info,
                );
            }
            ClientUxAction::InspectObjectId { object_id } => {
                session.queue_input(ArenaUiInput::TogglePinCard(object_id));
            }
            ClientUxAction::ConfirmBlockerOrder(order) => {
                session.push_toast_notice(
                    "BLOCKER_ORDER",
                    format!(
                        "Confirmed blocker order for attacker #{} (trample spillover: {}).",
                        order.attacker_id, order.trample_spillover
                    ),
                    ToastSeverity::Info,
                );
            }
            ClientUxAction::ResolveCommandZoneChoice {
                commander_id,
                decision,
                ..
            } => {
                let label = match decision {
                    CommandZoneDecision::ReturnToCommandZone => {
                        "returning commander to Command Zone"
                    }
                    CommandZoneDecision::LeaveInDestination => {
                        "leaving commander in destination zone"
                    }
                };
                session.push_toast_notice(
                    "COMMAND_ZONE_CHOICE",
                    format!("CR 903.9a choice for #{commander_id}: {label}."),
                    ToastSeverity::Info,
                );
            }
            ClientUxAction::PhaseStopChanged {
                owner,
                stop,
                enabled,
            } => {
                if owner == TurnOwnership::OwnTurn {
                    let is_set = session.gui.is_stop_enabled(stop);
                    if is_set != enabled {
                        session.queue_input(ArenaUiInput::TogglePhaseStop(stop));
                    }
                }
            }
            ClientUxAction::ShowToast(toast) => {
                session.push_toast_notice(&toast.code, toast.message, toast.severity);
            }
            ClientUxAction::ConfirmTargets(_)
            | ClientUxAction::PickTutorCard { .. }
            | ClientUxAction::PlaySfxCue(_) => {}
        }
    }
    let _ = ux;
    session.ui_revision = session.ui_revision.saturating_add(1);
}

#[allow(deprecated)]
type InteractedButtonFilter = (Changed<Interaction>, Without<Pressed>);

/// Grouped optional mutable resources for [`arena_handle_button_interactions`],
/// keeping the system well under Bevy's 16-parameter trait limit.
#[derive(SystemParam)]
pub struct ArenaActionAuxParams<'w> {
    weather_director: Option<ResMut<'w, bevy_weather_core::WeatherDirector>>,
    g144_weather: Option<ResMut<'w, G144WeatherHudState>>,
    g126: Option<ResMut<'w, G126LiveSettingsAutopassState>>,
    lapidary_bench: Option<ResMut<'w, ef_lapidary_bevy_ui::LapidaryBenchState>>,
}

/// Grouped optional read-only bridge resources for [`arena_sync_ui_tree`],
/// keeping the system well under Bevy's 16-parameter trait limit.
#[derive(SystemParam)]
pub struct ArenaUiBridgeParams<'w, 's> {
    g126: Option<Res<'w, G126LiveSettingsAutopassState>>,
    g143: Option<Res<'w, G143AnalyticsHoverState>>,
    g144: Option<Res<'w, G144WeatherHudState>>,
    lapidary_bench: Option<Res<'w, ef_lapidary_bevy_ui::LapidaryBenchState>>,
    asset_server: Option<Res<'w, bevy::asset::AssetServer>>,
    last_digests: Local<'s, (Option<u64>, Option<u64>)>,
}

/// Reads pressed Bevy UI buttons (both headless `Added<Pressed>` and native `Interaction::Pressed`)
/// and routes them into [`ArenaGuiSessionResource`] and [`ArenaClientUxResource`].
#[allow(deprecated, clippy::too_many_arguments)]
pub fn arena_handle_button_interactions(
    pressed: Query<&ArenaButtonAction, Added<Pressed>>,
    interacted: Query<(&ArenaButtonAction, &Interaction), InteractedButtonFilter>,
    mut session: ResMut<ArenaGuiSessionResource>,
    mut ux: ResMut<ArenaClientUxResource>,
    mut hub: ResMut<DesktopModeHubResource>,
    mut polish: ResMut<ArenaPolishResource>,
    mut suite: ResMut<ArenaFullSuiteResource>,
    mut g76: ResMut<G76UxResource>,
    mut g77: ResMut<G77G78UxResource>,
    mut odds_persona: ResMut<OddsPersonaHudResource>,
    mut kinetic_style: ResMut<KineticStyleSelection>,
    mut reduced_motion: ResMut<ReducedMotion>,
    mut kinetic_fg: ResMut<KineticForegroundState>,
    mut kinetic_stage: ResMut<MenuStageCameraState>,
    mut aux: ArenaActionAuxParams<'_>,
) {
    let mut actions: Vec<ArenaButtonAction> = pressed.iter().cloned().collect();
    for (action, interaction) in &interacted {
        if matches!(*interaction, Interaction::Pressed) {
            actions.push(action.clone());
        }
    }

    for action in &actions {
        let input = match action {
            ArenaButtonAction::PlaySoloVsBots => {
                kinetic_fg.trigger_confirm_sfx(0.0);
                ArenaUiInput::ClickPlaySoloVsBots
            }
            ArenaButtonAction::HostPod => {
                kinetic_fg.trigger_confirm_sfx(-0.2);
                ArenaUiInput::ClickHostMultiplayerPod
            }
            ArenaButtonAction::JoinPod => {
                kinetic_fg.trigger_confirm_sfx(0.2);
                ArenaUiInput::ClickJoinPod
            }
            ArenaButtonAction::SelectDeck(deck_id) => ArenaUiInput::SelectDeck(deck_id.clone()),
            ArenaButtonAction::ToggleReady => ArenaUiInput::ToggleLobbyReady,
            ArenaButtonAction::AddBot => ArenaUiInput::AddBotSeat,
            ArenaButtonAction::RemoveBot(seat) => ArenaUiInput::RemoveBotSeat { seat: *seat },
            ArenaButtonAction::StartMatch => ArenaUiInput::ClickStartMatch,
            ArenaButtonAction::ToggleMulliganBottom(card_id) => {
                ArenaUiInput::ToggleMulliganBottomCard { card_id: *card_id }
            }
            ArenaButtonAction::KeepHand => ArenaUiInput::ClickKeepHand,
            ArenaButtonAction::Mulligan => ArenaUiInput::ClickMulligan,
            ArenaButtonAction::ClickHandCard { card_id, is_land } => {
                if *is_land {
                    polish.cue_land_drop(ef_tabletop_audio_haptics::ManaColor::Colorless);
                    ArenaUiInput::PlayLandFromHand { card_id: *card_id }
                } else {
                    polish.cue_card_cast(3, false);
                    let (required_targets, valid_target_ids) = session
                        .target_prompt_for(*card_id)
                        .unwrap_or((0, Vec::new()));
                    ArenaUiInput::PlayHandSpell {
                        card_id: *card_id,
                        required_targets,
                        valid_target_ids,
                    }
                }
            }
            ArenaButtonAction::CastCommander(card_id) => {
                polish.cue_card_cast(4, false);
                let (required_targets, valid_target_ids) = session
                    .target_prompt_for(*card_id)
                    .unwrap_or((0, Vec::new()));
                ArenaUiInput::CastCommander {
                    card_id: *card_id,
                    required_targets,
                    valid_target_ids,
                }
            }
            ArenaButtonAction::InspectCard(card_id) => ArenaUiInput::TogglePinCard(*card_id),
            ArenaButtonAction::SelectTarget(target_id) => ArenaUiInput::SelectTarget {
                target_id: *target_id,
            },
            ArenaButtonAction::AssignAttacker {
                attacker_id,
                defender_seat,
            } => ArenaUiInput::AssignAttacker {
                attacker_id: *attacker_id,
                defender_seat: *defender_seat,
            },
            ArenaButtonAction::ClearAttacker(attacker_id) => ArenaUiInput::UnassignAttacker {
                attacker_id: *attacker_id,
            },
            ArenaButtonAction::AssignBlocker {
                blocker_id,
                attacker_id,
            } => ArenaUiInput::AssignBlocker {
                blocker_id: *blocker_id,
                attacker_id: *attacker_id,
            },
            ArenaButtonAction::ClearBlocker(blocker_id) => ArenaUiInput::UnassignBlocker {
                blocker_id: *blocker_id,
            },
            ArenaButtonAction::AttackAllTarget(defender_seat) => {
                if let Some(table) = session.gui.table.as_ref()
                    && table.combat_mode == CombatStepMode::DeclareAttackers
                {
                    let attacker_ids = table.legal_attacker_ids.clone();
                    let count = attacker_ids.len() as u32;
                    for attacker_id in attacker_ids {
                        session.queue_input(ArenaUiInput::AssignAttacker {
                            attacker_id,
                            defender_seat: *defender_seat,
                        });
                    }
                    polish.cue_attack(count * 4, false);
                    session.ui_revision = session.ui_revision.saturating_add(1);
                }
                continue;
            }
            ArenaButtonAction::ToggleTokenCluster(cluster_id) => ArenaUiInput::ToggleTokenCluster {
                cluster_id: cluster_id.clone(),
            },
            ArenaButtonAction::TogglePhaseStop(stop) => ArenaUiInput::TogglePhaseStop(*stop),
            ArenaButtonAction::PrimaryAction => {
                if session.is_awaiting_primary_ack() {
                    session.primary_ack_suppressed_count =
                        session.primary_ack_suppressed_count.saturating_add(1);
                    continue;
                }
                ArenaUiInput::ClickPrimaryAction
            }
            ArenaButtonAction::CancelTarget => ArenaUiInput::CancelTargetMode,
            ArenaButtonAction::Concede => ArenaUiInput::ClickConcede,
            ArenaButtonAction::DismissToast(id) => ArenaUiInput::DismissToast { toast_id: *id },
            ArenaButtonAction::Rematch => ArenaUiInput::ClickRematch,
            ArenaButtonAction::ReturnToMenu => {
                kinetic_fg.trigger_back_sfx(-0.35);
                ArenaUiInput::ClickReturnToMenu
            }
            ArenaButtonAction::OpenDeckbuilder => {
                kinetic_fg.trigger_navigation_wipe(
                    ArenaScreen::Deckbuilder,
                    hub.active_tab,
                    bevy_kinetic_ui::UiSfxKind::TabWhip,
                    0.35,
                );
                ArenaUiInput::OpenDeckbuilder
            }
            ArenaButtonAction::CloseDeckbuilder => {
                kinetic_fg.trigger_back_sfx(-0.35);
                ArenaUiInput::CloseDeckbuilder
            }
            ArenaButtonAction::ToggleRule0Panel => {
                session.rule0_panel_open = !session.rule0_panel_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                ArenaUiInput::ToggleRule0Panel
            }
            ArenaButtonAction::Rule0SelectFormat(slug) => {
                session.set_rule0_draft_format(slug);
                continue;
            }
            ArenaButtonAction::Rule0TogglePolicy(key) => {
                match key.as_str() {
                    "disable_banlist" => {
                        session.rule0_draft.disable_banlist = !session.rule0_draft.disable_banlist;
                    }
                    "enforce_color_identity" => {
                        session.rule0_draft.enforce_color_identity =
                            !session.rule0_draft.enforce_color_identity;
                    }
                    "hybrid_either" => {
                        session.rule0_draft.hybrid_counts_as_either_color =
                            !session.rule0_draft.hybrid_counts_as_either_color;
                    }
                    "planeswalker_cmdr" => {
                        session.rule0_draft.allow_planeswalker_commander =
                            !session.rule0_draft.allow_planeswalker_commander;
                    }
                    "any_creature_cmdr" => {
                        session.rule0_draft.allow_any_creature_commander =
                            !session.rule0_draft.allow_any_creature_commander;
                    }
                    "free_tax" => {
                        session.rule0_draft.free_commander_tax =
                            !session.rule0_draft.free_commander_tax;
                    }
                    "decklist_visibility" => {
                        session.toggle_rule0_draft_decklist_visibility();
                    }
                    _ => {}
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0ToggleUnbanCard(card_name) => {
                let target_lower = card_name.trim().to_ascii_lowercase();
                let existed = session
                    .rule0_draft
                    .unbanned_cards
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&target_lower));
                session
                    .rule0_draft
                    .unbanned_cards
                    .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                if !existed {
                    session
                        .rule0_draft
                        .house_banned_cards
                        .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                    session
                        .rule0_draft
                        .unbanned_cards
                        .insert(card_name.trim().to_owned());
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0ToggleHouseBanCard(card_name) => {
                let target_lower = card_name.trim().to_ascii_lowercase();
                let existed = session
                    .rule0_draft
                    .house_banned_cards
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&target_lower));
                session
                    .rule0_draft
                    .house_banned_cards
                    .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                if !existed {
                    session
                        .rule0_draft
                        .unbanned_cards
                        .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                    session
                        .rule0_draft
                        .house_banned_cards
                        .insert(card_name.trim().to_owned());
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetCopyLimit(limit) => {
                session.rule0_draft.copy_limit_override = *limit;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetDeckSize { min, max } => {
                session.rule0_draft.min_deck_size = *min;
                session.rule0_draft.max_deck_size = *max;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetStartingLife(life) => {
                session.rule0_draft.starting_life = *life;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetMaxMv(max_mv) => {
                session.rule0_draft.max_mana_value = *max_mv;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0Apply => {
                session.apply_rule0_draft();
                continue;
            }
            ArenaButtonAction::Rule0ApplyBanlistPreset(preset) => {
                session.rule0_draft.disable_banlist = preset.disable_banlist();
                session.rule0_draft.house_banned_cards.clear();
                session.rule0_draft.unbanned_cards.clear();
                for card_name in preset.extra_house_bans() {
                    session
                        .rule0_draft
                        .house_banned_cards
                        .insert((*card_name).to_owned());
                }
                session.rule0_draft_decklist_visibility = preset.visibility();
                session.rule0_draft.decklist_visibility_open =
                    preset.visibility() == ef_format_ruleset_engine::DecklistVisibility::Open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::DeckbuilderAction(db_input) => {
                if matches!(db_input, DeckbuilderInput::ResetFilters) {
                    session.deckbuilder_kind_filter = DeckbuilderQuickKindFilter::All;
                }
                session.apply_deckbuilder_input(db_input.clone());
                continue;
            }
            ArenaButtonAction::DeckbuilderToggleKindFilter(target) => {
                session.deckbuilder_kind_filter = if session.deckbuilder_kind_filter == *target {
                    DeckbuilderQuickKindFilter::All
                } else {
                    *target
                };
                session.collection_page = 0;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ToggleMtgaBox => {
                session.show_mtga_box = !session.show_mtga_box;
                session.mtga_export_preview = session.deckbuilder.export_current_format();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ImportMtgaBuffer => {
                let text = session.mtga_import_buffer.clone();
                session.apply_deckbuilder_input(DeckbuilderInput::ImportUniversalDecklist {
                    text,
                    format_hint: None,
                });
                continue;
            }
            ArenaButtonAction::LoadSampleMtgaBuffer => {
                session.mtga_import_buffer =
                    crate::ruleset_bridge::SAMPLE_MTGA_COMMANDER_IMPORT.to_owned();
                session.show_mtga_box = true;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::LoadStarterPrecon => {
                let text = crate::ruleset_bridge::SAMPLE_MTGA_COMMANDER_IMPORT.to_owned();
                session.active_deck_archetype = None;
                session.mtga_import_buffer.clone_from(&text);
                session.apply_deckbuilder_input(DeckbuilderInput::ImportUniversalDecklist {
                    text,
                    format_hint: None,
                });
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::LoadDeckArchetype(preset_id) => {
                if let Some(preset) = crate::ruleset_bridge::DECKBUILDER_ARCHETYPE_PRESETS
                    .iter()
                    .find(|p| p.id == *preset_id)
                {
                    let text = preset.decklist_mtga.to_owned();
                    session.active_deck_archetype = Some(preset.id);
                    session.mtga_import_buffer.clone_from(&text);
                    session.apply_deckbuilder_input(DeckbuilderInput::ImportUniversalDecklist {
                        text,
                        format_hint: None,
                    });
                    session.ui_revision = session.ui_revision.saturating_add(1);
                }
                continue;
            }
            ArenaButtonAction::UseDeckInLobby => {
                let mtga_text = session.deckbuilder.export_mtga_text();
                let deck_name = session.deckbuilder.deck_name.clone();
                let deck_id = session.active_custom_deck_slug();
                ArenaUiInput::UseDeckInLobby {
                    deck_id,
                    deck_name,
                    mtga_text,
                }
            }
            ArenaButtonAction::DeckbuilderPage(delta) => {
                if *delta < 0 {
                    session.collection_page = session
                        .collection_page
                        .saturating_sub(delta.unsigned_abs() as usize);
                } else {
                    session.collection_page =
                        session.collection_page.saturating_add(*delta as usize);
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::OpenLobbyBrowser => {
                session.lobby_browser_open = true;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::CloseLobbyBrowser => {
                session.lobby_browser_open = false;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::LobbyConnectServer => {
                let addr = session.dedicated_server_addr.clone();
                if let Err(err) = session.connect_dedicated_server(&addr) {
                    session.push_rules_error("CONNECT_SERVER_FAILED", err.to_string());
                } else {
                    session.push_toast_notice(
                        "SERVER_CONNECTED",
                        format!("Connected to dedicated server at {addr}."),
                        ToastSeverity::Info,
                    );
                }
                continue;
            }
            ArenaButtonAction::LobbyDisconnectServer => {
                session.disconnect_dedicated_server();
                continue;
            }
            ArenaButtonAction::LobbyRefreshRooms => {
                let actions = ux.apply(ClientUxInput::RefreshLobbyRooms);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyFilterFormat(fmt) => {
                let actions = ux.apply(ClientUxInput::SetLobbyFormatFilter(*fmt));
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyToggleFilterOpenSeats => {
                let actions = ux.apply(ClientUxInput::ToggleLobbyOpenSeatsOnly);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyToggleFilterSpectatable => {
                let actions = ux.apply(ClientUxInput::ToggleLobbySpectatableOnly);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyToggleFilterPublic => {
                let actions = ux.apply(ClientUxInput::ToggleLobbyPublicOnly);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyClearFilters => {
                let actions = ux.apply(ClientUxInput::ClearLobbyFilters);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyToggleCreateModal => {
                let next_open = !ux.lobby_browser.create_modal_open;
                let actions = ux.apply(ClientUxInput::SetCreateRoomModalOpen(next_open));
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyCreateSetFormat(fmt) => {
                let form = ux.lobby_browser.create_form.clone();
                let actions = ux.apply(ClientUxInput::UpdateCreateRoomForm {
                    name: form.name,
                    format: *fmt,
                    rule_zero_preset: form.rule_zero_preset,
                    chess_clock_secs: form.chess_clock_secs,
                    max_seats: fmt.default_max_seats().clamp(2, 4),
                    spectator_policy: form.spectator_policy,
                    password: form.password,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyCreateToggleSpectators => {
                let form = ux.lobby_browser.create_form.clone();
                let next_policy = match form.spectator_policy {
                    SpectatorPolicy::Allowed => SpectatorPolicy::Disabled,
                    SpectatorPolicy::Disabled => SpectatorPolicy::Allowed,
                };
                let actions = ux.apply(ClientUxInput::UpdateCreateRoomForm {
                    name: form.name,
                    format: form.format,
                    rule_zero_preset: form.rule_zero_preset,
                    chess_clock_secs: form.chess_clock_secs,
                    max_seats: form.max_seats,
                    spectator_policy: next_policy,
                    password: form.password,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbySubmitCreateRoom => {
                if ux.lobby_browser.create_form.name.trim().len() < 3 {
                    let form = ux.lobby_browser.create_form.clone();
                    let _ = ux.apply(ClientUxInput::UpdateCreateRoomForm {
                        name: format!("{}'s Commander Pod", session.gui.join_form.player_name),
                        format: form.format,
                        rule_zero_preset: form.rule_zero_preset,
                        chess_clock_secs: form.chess_clock_secs,
                        max_seats: form.max_seats.clamp(2, 4),
                        spectator_policy: form.spectator_policy,
                        password: form.password,
                    });
                }
                let actions = ux.apply(ClientUxInput::SubmitCreateRoom);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyJoinRoom(room_id) => {
                let actions = ux.apply(ClientUxInput::ClickJoinRoom {
                    room_id: room_id.clone(),
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbySpectateRoom(room_id) => {
                let actions = ux.apply(ClientUxInput::ClickSpectateRoom {
                    room_id: room_id.clone(),
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbySubmitPassword => {
                let actions = ux.apply(ClientUxInput::SubmitRoomPassword);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::LobbyCancelPassword => {
                ux.lobby_browser.password_prompt = None;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::LobbyToggleReady => {
                session.send_dedicated_lobby_action(DedicatedLobbyCommand::ToggleReady);
                continue;
            }
            ArenaButtonAction::LobbyAddBot => {
                session.send_dedicated_lobby_action(DedicatedLobbyCommand::AddBot);
                continue;
            }
            ArenaButtonAction::LobbyStartMatch => {
                session.send_dedicated_lobby_action(DedicatedLobbyCommand::StartMatch);
                continue;
            }
            ArenaButtonAction::LobbyLeaveRoom => {
                session.send_dedicated_lobby_action(DedicatedLobbyCommand::LeaveRoom);
                continue;
            }
            ArenaButtonAction::LobbyToggleDecklistVisibility => {
                session
                    .send_dedicated_lobby_action(DedicatedLobbyCommand::ToggleDecklistVisibility);
                continue;
            }
            ArenaButtonAction::LobbyRequestSeatDecklists => {
                session.send_dedicated_lobby_action(DedicatedLobbyCommand::RequestSeatDecklists);
                continue;
            }
            ArenaButtonAction::UxPriorityControl(kind) => {
                let input = match kind {
                    PriorityControlKind::Respond => ClientUxInput::ClickRespondToStack,
                    PriorityControlKind::ResolveTop => ClientUxInput::ClickResolveTop,
                    PriorityControlKind::AutoPassStackF2 => ClientUxInput::PressF2AutoPassStack,
                    PriorityControlKind::AutoPassUntilEndStepF6 => {
                        ClientUxInput::PressF6AutoPassEndStep
                    }
                    PriorityControlKind::HoldFullControl => ClientUxInput::PressCtrlFullControl,
                };
                let actions = ux.apply(input);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxTogglePhaseStop { owner, stop } => {
                let actions = ux.apply(ClientUxInput::TogglePhaseStop {
                    owner: *owner,
                    stop: *stop,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxInspectorUnpin => {
                let actions = ux.apply(ClientUxInput::UnpinInspectCard);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxInspectorZoomDelta(delta) => {
                let next = (ux.card_inspector.zoom_percent as i16 + *delta).clamp(100, 250) as u16;
                let actions = ux.apply(ClientUxInput::SetInspectorZoom(next));
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxInspectorToggleRulings => {
                let actions = ux.apply(ClientUxInput::ToggleInspectorRulings);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxInspectorFlipFace => {
                let actions = ux.apply(ClientUxInput::ToggleInspectorFlipFace);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxOpenZoneDrawer { target_seat, zone } => {
                let actions = ux.apply(ClientUxInput::OpenZoneDrawer {
                    target_seat: *target_seat,
                    zone: *zone,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxCloseZoneDrawer => {
                let actions = ux.apply(ClientUxInput::CloseZoneDrawer);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxZoneSetTab(tab) => {
                let actions = ux.apply(ClientUxInput::SetZoneTypeTab(*tab));
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxZoneSetSort(order) => {
                let actions = ux.apply(ClientUxInput::SetZoneSortOrder(*order));
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxZoneClickCard(object_id) => {
                let actions = ux.apply(ClientUxInput::ClickZoneCard {
                    object_id: *object_id,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxBlockerMoveUp(blocker_id) => {
                let actions = ux.apply(ClientUxInput::MoveBlockerUp {
                    blocker_id: *blocker_id,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxBlockerMoveDown(blocker_id) => {
                let actions = ux.apply(ClientUxInput::MoveBlockerDown {
                    blocker_id: *blocker_id,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxBlockerResetAuto => {
                let actions = ux.apply(ClientUxInput::ResetBlockerDamageAuto);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxBlockerConfirm => {
                let actions = ux.apply(ClientUxInput::ConfirmBlockerOrder);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::UxCommandZoneChoose(decision) => {
                let actions = ux.apply(ClientUxInput::ChooseCommandZoneAction {
                    decision: *decision,
                });
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::HubOpenTab(tab) => {
                hub.active_tab = *tab;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubSelectBotPersonality(personality) => {
                hub.selected_bot_personality = *personality;
                hub.hub_status_message = Some(format!(
                    "Bot AI personality selected: {}",
                    personality.display_name()
                ));
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubStorySelectChapter(ch) => {
                hub.selected_story_chapter = *ch;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubStoryStartNode(node_id) => {
                hub.start_story_node(node_id);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubStoryDealBossDamage(dmg) => {
                hub.deal_story_boss_damage(*dmg);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubStoryCompleteNode => {
                hub.complete_story_non_boss_node();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRoguelikeSwitchScreen(screen) => {
                hub.apply_roguelike_action(ScreensAction::SwitchScreen { screen: *screen });
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRoguelikeTravelNode(node) => {
                hub.apply_roguelike_action(ScreensAction::TravelToNode { node: *node });
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRoguelikePickBlessing(option_index) => {
                hub.apply_roguelike_action(ScreensAction::PickBlessing {
                    option_index: *option_index,
                });
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRoguelikeLeaveShop => {
                hub.apply_roguelike_action(ScreensAction::LeaveShop);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRaidAdvanceTurn => {
                hub.apply_roguelike_action(ScreensAction::RaidAdvanceTurn);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRaidAttackBoss(damage) => {
                hub.apply_roguelike_action(ScreensAction::RaidAttackBoss {
                    attacker: RaidSeatId(0),
                    damage: *damage,
                });
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRaidOpenBetrayalConfirm => {
                hub.apply_roguelike_action(ScreensAction::OpenBetrayalConfirm);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRaidConfirmBetrayal => {
                hub.apply_roguelike_action(ScreensAction::ConfirmBetrayal);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRaidCancelBetrayal => {
                hub.apply_roguelike_action(ScreensAction::CancelBetrayalConfirm);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubRaidRespondLoyalist => {
                hub.apply_roguelike_action(ScreensAction::RespondToBetrayal {
                    seat: RaidSeatId(1),
                    response: BetrayalResponse::BraceForCounterattack,
                });
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubTutorialStartChapter(ch) => {
                if let Err(err) = hub.tutorial.start_chapter(*ch) {
                    hub.hub_status_message = Some(format!("Tutorial notice: {err}"));
                } else {
                    hub.last_tutorial_hint = None;
                    hub.hub_status_message =
                        Some(format!("Started Tutorial Chapter {}", ch.number()));
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubTutorialCompleteStep => {
                hub.tutorial_auto_advance_demo_step();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubTutorialRequestHint => {
                hub.tutorial_request_hint();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubTutorialUndo => {
                hub.tutorial_undo();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubSetExplainDepth(depth) => {
                hub.explain_depth = *depth;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubGlossarySetQuery(query) => {
                hub.glossary_query.clone_from(query);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubGlossarySetCategory(category) => {
                hub.glossary_category = *category;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubResetSettingsDefaults => {
                let default_style = KineticStyleSelection::default().active();
                hub.set_colorblind_palette(ColorblindPalette::Normal);
                if hub.perf_hud.accessibility().reduced_motion {
                    hub.toggle_reduced_motion();
                }
                reduced_motion.enabled = false;
                kinetic_style.set(default_style);
                kinetic_fg.set_style(default_style);
                kinetic_fg.set_reduced_motion(false);
                kinetic_stage.apply_preferences(default_style, false);
                odds_persona.set_reduced_motion(false);
                hub.card_art_settings = ef_live_settings::CardArtSettings::default();
                hub.hub_status_message =
                    Some("Settings reset to canonical defaults (0 restarts).".to_owned());
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubSetCardArtStyle(style) => {
                hub.card_art_settings.art_style = *style;
                hub.hub_status_message = Some(format!(
                    "Card art style switched to {} (0 restarts).",
                    style.label()
                ));
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubSetCardArtResolution(res) => {
                hub.card_art_settings.preferred_resolution = *res;
                hub.hub_status_message = Some(format!(
                    "Card art resolution set to {} (0 restarts).",
                    res.label()
                ));
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubToggleCardArtFallback => {
                hub.card_art_settings.auto_fallback_procedural =
                    !hub.card_art_settings.auto_fallback_procedural;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubSetColorblindPalette(palette) => {
                hub.set_colorblind_palette(*palette);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubToggleReducedMotion => {
                hub.toggle_reduced_motion();
                let rm_on = hub.perf_hud.accessibility().reduced_motion;
                reduced_motion.enabled = rm_on;
                kinetic_fg.set_reduced_motion(rm_on);
                kinetic_stage.apply_preferences(kinetic_style.active(), rm_on);
                odds_persona.set_reduced_motion(rm_on);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HubPreviewHandCard(card_id) => {
                hub.hovered_hand_card_id = Some(*card_id);
                polish.cue_draw();
                if let Some(table) = session.gui.table.as_ref() {
                    hub.update_hand_fan_and_auto_tap(table);
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishTogglePhasePin(step) => {
                polish.toggle_phase_rail_pin(session.local_seat, *step);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishCycleAutoPass => {
                polish.cycle_auto_pass(session.local_seat);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishToggleEmoteWheel => {
                polish.emote_wheel_open = !polish.emote_wheel_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishSendEmote(kind) => {
                polish.cue_emote(session.local_seat, *kind);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishTogglePoliticsPanel => {
                polish.politics_panel_open = !polish.politics_panel_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishProposeDemoTruce => {
                polish.propose_and_accept_demo_truce(0, 1);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishToggleAudioMute => {
                let muted = polish.audio.config().accessibility.muted;
                polish.audio.set_muted(!muted);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishCombatAttackAll => {
                if let Some(table) = session.gui.table.as_ref()
                    && table.combat_mode == CombatStepMode::DeclareAttackers
                    && let Some(defender) = table
                        .opponents
                        .iter()
                        .find(|o| o.life > 0 && !o.turn_state.is_eliminated())
                        .map(|o| o.seat)
                {
                    let attacker_ids = table.legal_attacker_ids.clone();
                    let count = attacker_ids.len();
                    for attacker_id in attacker_ids {
                        session.queue_input(ArenaUiInput::AssignAttacker {
                            attacker_id,
                            defender_seat: defender,
                        });
                    }
                    polish.cue_attack(count as u32 * 4, false);
                    polish.polish_status_message = Some(format!(
                        "Staged {count} attackers at P{}",
                        u16::from(defender) + 1
                    ));
                    session.ui_revision = session.ui_revision.saturating_add(1);
                    continue;
                }
                let attacked = polish.combat.attack_all_legal(session.local_seat, 1);
                polish.cue_attack(attacked.len() as u32 * 4, false);
                polish.polish_status_message =
                    Some(format!("Declared {} attackers", attacked.len()));
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishCombatAutoBlock => {
                if let Some(table) = session.gui.table.as_ref()
                    && table.combat_mode == CombatStepMode::DeclareBlockers
                {
                    let incoming: Vec<u64> = session
                        .last_snapshot
                        .as_ref()
                        .map(|snap| {
                            snap.combat
                                .attackers
                                .iter()
                                .filter(|a| {
                                    crate::adapter::seat_u8(a.defender) == session.local_seat
                                })
                                .map(|a| a.attacker.0)
                                .collect()
                        })
                        .unwrap_or_default();
                    if !incoming.is_empty() {
                        let blocker_ids = table.legal_blocker_ids.clone();
                        let mut assigned = 0_usize;
                        for (idx, blocker_id) in blocker_ids.into_iter().enumerate() {
                            if let Some(&attacker_id) = incoming.get(idx) {
                                session.queue_input(ArenaUiInput::AssignBlocker {
                                    blocker_id,
                                    attacker_id,
                                });
                                assigned += 1;
                            }
                        }
                        polish.cue_attack(2, false);
                        polish.polish_status_message =
                            Some(format!("Auto-assigned {assigned} blockers"));
                        session.ui_revision = session.ui_revision.saturating_add(1);
                        continue;
                    }
                }
                let blocks = polish.combat.auto_block_optimal(1);
                polish.cue_attack(2, false);
                polish.polish_status_message =
                    Some(format!("Auto-assigned {} blockers", blocks.len()));
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishCombatClear => {
                let staged_attackers: Vec<u64> =
                    session.gui.attacker_assignments.keys().copied().collect();
                let staged_blockers: Vec<u64> =
                    session.gui.blocker_assignments.keys().copied().collect();
                for attacker_id in staged_attackers {
                    session.queue_input(ArenaUiInput::UnassignAttacker { attacker_id });
                }
                for blocker_id in staged_blockers {
                    session.queue_input(ArenaUiInput::UnassignBlocker { blocker_id });
                }
                polish.combat.clear_all_assignments();
                polish.polish_status_message = Some("Cleared combat assignments".to_owned());
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishOpenScry => {
                polish.open_demo_scry(session.local_seat);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishOpenSurveil => {
                polish.open_demo_surveil(session.local_seat);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishOpenTutor => {
                polish.open_demo_tutor(session.local_seat);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishOpenCascade => {
                polish.open_demo_cascade(session.local_seat);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishConfirmLibraryModal => {
                let _ = polish.library_modal.commit_scry_surveil();
                polish.cue_draw();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishTutorFailToFind => {
                let _ = polish.library_modal.commit_tutor_fail_to_find();
                polish.polish_status_message =
                    Some("Tutor resolved: Fail To Find (CR 701.19b)".to_owned());
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishCancelLibraryModal => {
                polish.library_modal.clear();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishReplayStepBack => {
                apply_replay_control(
                    &mut polish,
                    ef_replay_match_theater::PlaybackControl::StepBackward,
                );
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishReplayPlay => {
                apply_replay_control(&mut polish, ef_replay_match_theater::PlaybackControl::Play);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishReplayPause => {
                apply_replay_control(&mut polish, ef_replay_match_theater::PlaybackControl::Pause);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishReplayStepForward => {
                apply_replay_control(
                    &mut polish,
                    ef_replay_match_theater::PlaybackControl::StepForward,
                );
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishReplaySetPerspective(mode) => {
                polish.replay.set_perspective(*mode);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishToggleSummaryReplay => {
                polish.summary_replay_open = !polish.summary_replay_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishLimitedSwitchMode(mode) => {
                polish.switch_limited_mode(*mode);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishDraftPickCard(card_uid) => {
                if let Err(err) = polish.limited.lock_pick(0, *card_uid) {
                    polish.polish_status_message = Some(format!("Draft pick notice: {err}"));
                } else {
                    polish.cue_draw();
                    polish.polish_status_message = Some(format!("Drafted card uid={card_uid}"));
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishDraftAutoFinish => {
                match polish.limited.auto_draft_remaining() {
                    Ok(summary) => {
                        polish.polish_status_message = Some(format!(
                            "Auto-draft completed ({} cards drafted)",
                            summary.total_cards_drafted
                        ));
                    }
                    Err(err) => {
                        polish.polish_status_message = Some(format!("Auto-draft notice: {err}"));
                    }
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishSealedSuggestLands => {
                if let Some(db) = polish.limited.deckbuilder_mut() {
                    let sug = db.apply_suggested_basic_lands(40);
                    polish.polish_status_message = Some(format!(
                        "Suggested basic lands: W{} U{} B{} R{} G{}",
                        sug.plains, sug.island, sug.swamp, sug.mountain, sug.forest
                    ));
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishToggleAdvisorPanel => {
                polish.advisor_panel_open = !polish.advisor_panel_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishAdvisorRunAudit => {
                let raw = session.mtga_import_buffer.clone();
                polish.run_advisor_on_mtga(&raw);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishAdvisorSnapshotBaseline => {
                let raw = session.mtga_import_buffer.clone();
                polish.snapshot_advisor_baseline(&raw);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishSelectPackFilter(filter) => {
                polish.selected_pack_filter.clone_from(filter);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PolishSelectExpansionPrecon(precon_id) => {
                polish.selected_precon_id = Some(precon_id.clone());
                if let Some(entry) = polish.selected_precon().cloned() {
                    let mtga = entry.mtga_export.clone();
                    session.mtga_import_buffer.clone_from(&mtga);
                    polish.advisor_baseline_decklist = Some(mtga.clone());
                    polish.run_advisor_on_mtga(&mtga);
                    session.load_imported_decklist(
                        mtga,
                        Some(ef_decklist_import::DecklistFormat::MtgaText),
                    );
                    polish.polish_status_message = Some(format!(
                        "Loaded [{}] {} into Deckbuilder & Advisor",
                        entry.set_code, entry.title
                    ));
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73ToggleAutoPass(seat) => {
                let next_on = suite.toggle_auto_pass_when_no_legal_moves(seat.0);
                if let Some(g126) = aux.g126.as_deref_mut() {
                    g126.flags.autopass_enabled = next_on;
                    g126.evaluate_all_seats();
                    let _ = g126.recompute_digest();
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73ToggleFullControl(seat) => {
                suite.toggle_full_control(seat.0);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73StackPushDemo => {
                suite.demo_push_stack_spell();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73StackResolveTop => {
                suite.demo_resolve_top_stack();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73TriggersEnqueueDemo => {
                suite.demo_enqueue_triggers();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73TriggersFlush => {
                suite.demo_flush_triggers();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73TriggerVoice(ev) => {
                suite.trigger_voice_event(*ev);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73ToggleVoiceCommercial => {
                suite.toggle_voice_commercial_fallback();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73ApplySearchQuery(q) => {
                suite.apply_search_query(q.clone());
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SelectSleeve(id) => {
                suite.select_sleeve(id);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SelectPlaymat(id) => {
                suite.select_playmat(id);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73FidgetBoardPet => {
                suite.fidget_board_pet();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73ToggleCosmeticsCommercial => {
                suite.toggle_cosmetics_commercial_profile();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SelectQueueBracket(b) => {
                suite.select_queue_bracket(*b);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73EnqueueAndFormPod => {
                suite.enqueue_demo_pod_and_match();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73AdvanceTournamentRound => {
                suite.advance_demo_tournament();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73VaultCreateDemoDeck => {
                suite.create_demo_vault_deck();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73VaultDeleteSelected => {
                suite.delete_selected_vault_deck();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73VaultRunGoldfish => {
                suite.run_goldfish_and_gap_check(0x0073_CAFE_u64);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73RecordDemoProgression => {
                suite.record_demo_progression();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73ClaimReadyRewards => {
                suite.claim_ready_quests_and_mastery();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SideboardSwapDemo => {
                suite.sideboard_demo_swap();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SideboardUndo => {
                suite.sideboard_undo();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SideboardReset => {
                suite.sideboard_reset();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SideboardTickTimer(ms) => {
                suite.sideboard_tick_timer(*ms);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SideboardPlayDraw(choice) => {
                suite.sideboard_choose_play_draw(*choice);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SetBoardPreset(preset) => {
                suite.set_board_preset(*preset);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SetZoneBrowser(zone) => {
                suite.set_zone_browser_zone(*zone);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73SetSpectatorDelay(ticks) => {
                suite.adjust_spectator_delay(*ticks);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73ToggleSpectatorCasterLive => {
                suite.toggle_spectator_caster_live();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G73AddSpectatorBookmark => {
                suite.add_demo_spectator_bookmark();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G76ToggleFullControl => {
                g76.toggle_full_control();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G76ToggleTargetingArrows => {
                if session.gui.screen == ArenaScreen::LiveTabletop {
                    g76.arrow_mode = crate::g76_ux::TargetingArrowMode::LiveTabletop;
                }
                g76.toggle_targeting_arrows();
                if session.gui.screen == ArenaScreen::LiveTabletop {
                    if let Some(snap) = session.last_snapshot.as_ref() {
                        g76.sync_live_targeting_overlay(
                            snap,
                            &session.gui.target_mode,
                            session.gui.inspector.hovered_card_id,
                        );
                    } else {
                        g76.clear_live_targeting_overlay();
                    }
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G76CompleteOnboardingLesson(lesson_id) => {
                g76.complete_lesson(lesson_id);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G76ToggleOnboardingSkip => {
                g76.toggle_veteran_skip();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G77CycleProfileMode => {
                g77.cycle_profile_mode_filter();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G77CycleColorblindMode => {
                g77.cycle_colorblind_mode();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78VerifyShareCodes => {
                g77.verify_active_share_codes();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78SetChatViewer(seat_opt) => {
                let viewer = seat_opt.and_then(|s| ef_table_chat_whispers::SeatId::new(s).ok());
                g77.set_chat_viewer(viewer);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78ToggleChatPrivacy => {
                g77.toggle_chat_privacy_mode();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78SendCallout(callout) => {
                g77.send_chat_callout(*callout);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78ToggleMixerProfile => {
                g77.toggle_mixer_distribution_profile();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78ToggleMixerSkip => {
                g77.toggle_mixer_instant_skip();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78SetMixerPreset(preset) => {
                g77.apply_mixer_preset(*preset);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78SetMixerPhase(phase) => {
                g77.set_mixer_phase(*phase);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::G78ToggleStemMute(channel) => {
                g77.toggle_stem_mute(*channel);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ToggleTabletopDrawer => {
                hub.tabletop_drawer_open = !hub.tabletop_drawer_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ToggleTabletopInspector => {
                hub.tabletop_inspector_open = !hub.tabletop_inspector_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ToggleTabletopLog => {
                hub.tabletop_log_open = !hub.tabletop_log_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::HomeNavTab(tab) => {
                match tab {
                    HomeNavTab::Home | HomeNavTab::PlayModes => {
                        hub.active_tab = DesktopHubTab::None;
                        session.lobby_browser_open = false;
                        kinetic_fg.trigger_navigation_wipe(
                            ArenaScreen::MainMenu,
                            DesktopHubTab::None,
                            bevy_kinetic_ui::UiSfxKind::TabWhip,
                            -0.25,
                        );
                    }
                    HomeNavTab::Decks => {
                        kinetic_fg.trigger_navigation_wipe(
                            ArenaScreen::Deckbuilder,
                            hub.active_tab,
                            bevy_kinetic_ui::UiSfxKind::TabWhip,
                            0.35,
                        );
                        session.queue_input(ArenaUiInput::OpenDeckbuilder);
                    }
                    HomeNavTab::Story => {
                        hub.active_tab = DesktopHubTab::StoryCampaign;
                        kinetic_fg.trigger_navigation_wipe(
                            session.gui.screen,
                            DesktopHubTab::StoryCampaign,
                            bevy_kinetic_ui::UiSfxKind::TabWhip,
                            0.20,
                        );
                    }
                    HomeNavTab::Draft => {
                        hub.active_tab = DesktopHubTab::DraftSealed;
                        kinetic_fg.trigger_navigation_wipe(
                            session.gui.screen,
                            DesktopHubTab::DraftSealed,
                            bevy_kinetic_ui::UiSfxKind::TabWhip,
                            0.45,
                        );
                    }
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::TogglePassTurn => {
                let actions = ux.apply(ClientUxInput::PressF6AutoPassEndStep);
                dispatch_ux_actions(actions, &mut session, &mut ux.0);
                continue;
            }
            ArenaButtonAction::ToggleOddsRail => {
                odds_persona.toggle_odds_rail();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::OddsSetMode(mode) => {
                odds_persona.set_overlay_mode(*mode);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PersonaCycleNext => {
                odds_persona.cycle_persona();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::PersonaToggleProfile => {
                odds_persona.toggle_distribution_profile();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ToggleBanterTicker => {
                odds_persona.toggle_banter_ticker();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ToggleDecklistVisibility => {
                if session.tcp_client.is_some()
                    && session.gui.screen == ArenaScreen::MultiplayerLobby
                    && !session.gui.lobby.local_is_host()
                {
                    session.push_toast_notice(
                        "DECKLIST_VIS_ADMIN_ONLY",
                        "Only the lobby host may change decklist visibility.".to_owned(),
                        ToastSeverity::Warning,
                    );
                    continue;
                }
                let next = session.toggle_decklist_visibility();
                session.rule0_draft_decklist_visibility = next;
                odds_persona.set_decklist_visibility(next);
                session.sync_decklist_visibility_to_odds(&mut odds_persona);
                if session.tcp_client.is_some()
                    && session.gui.screen == ArenaScreen::MultiplayerLobby
                    && session.gui.lobby.local_is_host()
                {
                    session.apply_rule0_draft();
                }
                continue;
            }
            ArenaButtonAction::KineticSelectStyle(style) => {
                kinetic_style.set(*style);
                kinetic_fg.set_style(*style);
                kinetic_stage.apply_preferences(*style, reduced_motion.enabled);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::KineticToggleReducedMotion => {
                let next = reduced_motion.toggle();
                if hub.perf_hud.accessibility().reduced_motion != next {
                    hub.toggle_reduced_motion();
                }
                kinetic_fg.set_reduced_motion(next);
                kinetic_stage.apply_preferences(kinetic_style.active(), next);
                odds_persona.set_reduced_motion(next);
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::KineticSkipTransition => {
                kinetic_fg.skip_transition();
                let target_shot = kinetic_stage
                    .choreographer
                    .pose_table
                    .landing_shot(kinetic_stage.active_screen.to_menu_tab());
                kinetic_stage.choreographer.snap_to_shot(target_shot);
                kinetic_stage.choreographer.wipe_progress = 1.0;
                kinetic_stage.choreographer.flash_frames_remaining = 0;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::CycleWeather => {
                if let Some(hud) = aux.g144_weather.as_deref_mut() {
                    let _ = hud.cycle_next_preset(aux.weather_director.as_deref_mut());
                } else if let Some(director) = aux.weather_director.as_deref_mut() {
                    let next =
                        crate::g144_weather_hud_bridge::next_weather_preset(director.active_preset);
                    director.snap_to_preset(next);
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::SetWeatherPreset(preset) => {
                if let Some(hud) = aux.g144_weather.as_deref_mut() {
                    hud.set_preset(*preset, aux.weather_director.as_deref_mut());
                } else if let Some(director) = aux.weather_director.as_deref_mut() {
                    director.snap_to_preset(*preset);
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::SetThunderDistanceMeters(dist_m) => {
                if let Some(hud) = aux.g144_weather.as_deref_mut() {
                    hud.set_preview_thunder_distance_m(Some(*dist_m));
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ToggleTabletopQuickHelp => {
                hub.tabletop_quick_help_open = !hub.tabletop_quick_help_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ApplyLapidaryQuickPreset(idx) => {
                if let Some(bench) = aux.lapidary_bench.as_deref_mut() {
                    let _ = crate::desktop_hub::apply_lapidary_quick_preset(bench, *idx);
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
        };
        session.queue_input(input);
    }
}

/// Applies hover and press background color feedback for native mouse interaction.
#[allow(deprecated)]
pub fn arena_update_button_hover_visuals(
    mut query: Query<(&Interaction, &ArenaButtonStyle, &mut BackgroundColor), Changed<Interaction>>,
) {
    for (interaction, style, mut bg) in &mut query {
        bg.0 = match *interaction {
            Interaction::Pressed => style.pressed,
            Interaction::Hovered => style.hover,
            Interaction::None => style.normal,
        };
    }
}

/// Rebuilds the active screen's Bevy UI hierarchy whenever `ui_revision` advances
/// or the live analytics / Rule-0 diff / hover snapshot changes on a screen that renders it.
#[allow(clippy::too_many_arguments)]
pub fn arena_sync_ui_tree(
    mut commands: Commands,
    root_q: Query<Entity, With<ArenaUiRoot>>,
    old_screens: Query<Entity, With<ArenaScreenMarker>>,
    mut session: ResMut<ArenaGuiSessionResource>,
    ux: Res<ArenaClientUxResource>,
    hub: Res<DesktopModeHubResource>,
    polish: Res<ArenaPolishResource>,
    suite: Res<ArenaFullSuiteResource>,
    g76: Res<G76UxResource>,
    g77: Res<G77G78UxResource>,
    odds_persona: Res<OddsPersonaHudResource>,
    fg: Res<KineticForegroundState>,
    mut bridges: ArenaUiBridgeParams<'_, '_>,
) {
    let screen = session.gui.screen;
    let g143_digest = bridges.g143.as_deref().map(|s| s.snapshot_digest);
    let g144_digest = bridges.g144.as_deref().map(|s| s.snapshot_digest);
    let screen_uses_g143 = matches!(
        screen,
        ArenaScreen::Deckbuilder | ArenaScreen::MultiplayerLobby | ArenaScreen::LiveTabletop
    );
    let g143_changed = screen_uses_g143 && bridges.last_digests.0 != g143_digest;
    let g144_changed = screen == ArenaScreen::LiveTabletop && bridges.last_digests.1 != g144_digest;
    if session.rendered_revision == session.ui_revision && !g143_changed && !g144_changed {
        return;
    }
    let Ok(root_entity) = root_q.single() else {
        return;
    };

    for entity in &old_screens {
        commands.entity(entity).despawn();
    }

    session.rendered_revision = session.ui_revision;
    bridges.last_digests.0 = g143_digest;
    bridges.last_digests.1 = g144_digest;

    let is_live_tabletop = screen == ArenaScreen::LiveTabletop;
    let is_full_bleed = matches!(
        screen,
        ArenaScreen::LiveTabletop | ArenaScreen::MulliganModal
    );
    commands.entity(root_entity).with_children(|root| {
        root.spawn((
            ArenaScreenMarker(screen),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                max_height: Val::Percent(100.0),
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                padding: if is_full_bleed {
                    UiRect::all(Val::Px(0.0))
                } else {
                    UiRect::all(Val::Px(10.0))
                },
                row_gap: Val::Px(if is_full_bleed { 0.0 } else { 4.0 }),
                justify_content: if is_live_tabletop {
                    JustifyContent::SpaceBetween
                } else {
                    JustifyContent::FlexStart
                },
                overflow: Overflow::clip(),
                ..Default::default()
            },
        ))
        .with_children(|parent| {
            spawn_toast_overlay(parent, &session);
            match screen {
                ArenaScreen::MainMenu => spawn_main_menu(
                    parent,
                    &session,
                    &ux.0,
                    &hub,
                    &polish,
                    &suite,
                    &g76,
                    &g77,
                    &fg,
                    bridges.asset_server.as_deref(),
                ),
                ArenaScreen::MultiplayerLobby => spawn_lobby(
                    parent,
                    &session,
                    &fg,
                    bridges.g143.as_deref(),
                    bridges.asset_server.as_deref(),
                ),
                ArenaScreen::MulliganModal => spawn_mulligan_modal(parent, &session),
                ArenaScreen::LiveTabletop => spawn_live_tabletop(
                    parent,
                    &session,
                    &ux.0,
                    &hub,
                    &polish,
                    &suite,
                    &g76,
                    &g77,
                    &odds_persona,
                    bridges.g126.as_deref(),
                    bridges.g143.as_deref(),
                    bridges.g144.as_deref(),
                ),
                ArenaScreen::MatchSummary => spawn_match_summary(parent, &session, &polish),
                ArenaScreen::Deckbuilder => spawn_deckbuilder(
                    parent,
                    &session,
                    &polish,
                    &suite,
                    &fg,
                    bridges.g143.as_deref(),
                ),
            }
            if !is_full_bleed {
                spawn_kinetic_wipe_overlay(parent, &fg);
            }
            if hub.active_tab != DesktopHubTab::None {
                spawn_desktop_hub_overlay(
                    parent,
                    &hub,
                    &polish,
                    &suite,
                    &g76,
                    &g77,
                    &fg,
                    bridges.lapidary_bench.as_deref(),
                    bridges.g144.as_deref(),
                );
            }
        });
    });
}

#[cfg(feature = "native-window")]
fn sanitize_default_font_text(text: String) -> String {
    if text.is_ascii() {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\u{2014}' | '\u{2013}' => out.push('-'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{00B7}' => out.push('|'),
            '\u{2022}' => out.push('*'),
            '\u{2605}' | '\u{2606}' => out.push('*'),
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{00D7}' => out.push('x'),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn spawn_label(
    parent: &mut ChildSpawnerCommands,
    text: impl Into<String>,
    size: f32,
    color: Color,
) {
    let content = {
        #[cfg(feature = "native-window")]
        {
            sanitize_default_font_text(text.into())
        }
        #[cfg(not(feature = "native-window"))]
        {
            text.into()
        }
    };
    parent.spawn((
        Text::new(content),
        TextFont {
            font_size: bevy::text::FontSize::Px(size),
            ..Default::default()
        },
        TextColor(color),
    ));
}

fn spawn_toast_overlay(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let Some(toast) = session.gui.toasts.last() else {
        return;
    };
    let color = match toast.severity {
        ToastSeverity::RulesViolation => COLOR_CRIMSON,
        ToastSeverity::Warning => COLOR_AMBER,
        ToastSeverity::Info => COLOR_SAPPHIRE,
    };
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(color),
        ))
        .with_children(|bar| {
            spawn_label(
                bar,
                format!("[{}] {}", toast.code, toast.message),
                12.0,
                color,
            );
            spawn_button(
                bar,
                "Dismiss",
                ArenaButtonAction::DismissToast(toast.id),
                color,
                COLOR_PANEL,
            );
        });
}

#[allow(deprecated)]
pub(crate) fn spawn_button(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: ArenaButtonAction,
    border: Color,
    bg: Color,
) {
    parent
        .spawn((
            action,
            Interaction::default(),
            ArenaButtonStyle::from_base(bg),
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
            spawn_label(b, label, 13.0, COLOR_TEXT);
        });
}

#[allow(deprecated, clippy::too_many_arguments)]
fn spawn_styled_button(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: ArenaButtonAction,
    style: ArenaButtonStyle,
    border: Color,
    border_px: f32,
    min_width_px: f32,
    pad_x: f32,
    pad_y: f32,
    font_size: f32,
) -> Entity {
    parent
        .spawn((
            action,
            Interaction::default(),
            style,
            Node {
                min_width: Val::Px(min_width_px),
                padding: UiRect::axes(Val::Px(pad_x), Val::Px(pad_y)),
                border: UiRect::all(Val::Px(border_px)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..Default::default()
            },
            BackgroundColor(style.normal),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            spawn_label(b, label, font_size, COLOR_TEXT);
        })
        .id()
}

#[allow(deprecated, clippy::too_many_arguments)]
pub(crate) fn spawn_kinetic_button(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: ArenaButtonAction,
    border: Color,
    bg: Color,
    fg: &KineticForegroundState,
    role: KineticControlRole,
    active: bool,
    pan: f32,
) {
    let preset = fg.preset();
    let ctrl = KineticSpringControl::for_preset(role, &preset, active, pan);
    let tf = ctrl.to_ui_transform(fg.motion_mode());
    parent
        .spawn((
            action,
            Interaction::default(),
            ArenaButtonStyle::from_base(bg),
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
            spawn_label(b, label, 13.0, COLOR_TEXT);
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_main_menu(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    ux: &ArenaClientUxState,
    hub: &DesktopModeHubResource,
    polish: &ArenaPolishResource,
    _suite: &ArenaFullSuiteResource,
    _g76: &G76UxResource,
    _g77: &G77G78UxResource,
    fg: &KineticForegroundState,
    asset_server: Option<&bevy::asset::AssetServer>,
) {
    let preset = fg.preset();
    let fg_colors = p5_menu_palette(fg.style);
    let motion_mode = fg.motion_mode();
    parent
        .spawn((
            KineticForegroundRootMarker,
            KineticSkewedPanel::from_preset(KineticPanelRole::MainMenuShell, &preset),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                max_height: Val::Percent(100.0),
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(fg_colors.panel_base),
            BorderColor::all(fg_colors.accent),
        ))
        .with_children(|shell| {
            spawn_kinetic_cutout_backing(shell, fg);
            // MTG Arena dark slate top navigation strip
            shell
                .spawn((
                    HomeTopNavBarMarker,
                    KineticSkewedPanel::from_preset(KineticPanelRole::TopNavBar, &preset),
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(16.0), Val::Px(6.0)),
                        column_gap: Val::Px(10.0),
                        row_gap: Val::Px(4.0),
                        border: UiRect::bottom(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_HOME_NAV_BG),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|nav| {
                    spawn_kinetic_slash_plate(nav, KineticPanelRole::TopNavBar, fg, true);
                    nav.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(14.0),
                        flex_shrink: 0.0,
                        ..Default::default()
                    })
                    .with_children(|left| {
                        spawn_label(left, "ELYSIAN FIELDS", 13.0, COLOR_GOLD);
                        for (idx, (label, tab, is_active)) in [
                            ("Home", HomeNavTab::Home, true),
                            ("Decks", HomeNavTab::Decks, false),
                            ("Play Modes", HomeNavTab::PlayModes, false),
                            ("Story", HomeNavTab::Story, false),
                            ("Draft", HomeNavTab::Draft, false),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let ctrl = KineticSpringControl::for_preset(
                                KineticControlRole::NavTab,
                                &preset,
                                is_active,
                                (idx as f32 - 2.0) * 0.25,
                            );
                            let tf = ctrl.to_ui_transform(motion_mode);
                            #[allow(deprecated)]
                            left.spawn((
                                ArenaButtonAction::HomeNavTab(tab),
                                Interaction::default(),
                                ArenaButtonStyle {
                                    normal: Color::NONE,
                                    hover: COLOR_PANEL_ALT,
                                    pressed: COLOR_PANEL_HOVER,
                                },
                                ctrl,
                                tf,
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                                    row_gap: Val::Px(2.0),
                                    flex_shrink: 0.0,
                                    ..Default::default()
                                },
                                BackgroundColor(Color::NONE),
                            ))
                            .with_children(|item| {
                                spawn_label(
                                    item,
                                    label,
                                    12.5,
                                    if is_active { COLOR_AMBER } else { COLOR_TEXT },
                                );
                                if is_active {
                                    item.spawn((
                                        HomeNavActiveUnderlineMarker,
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Px(2.5),
                                            ..Default::default()
                                        },
                                        BackgroundColor(COLOR_AMBER),
                                    ));
                                }
                            });
                        }
                    });

                    nav.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        row_gap: Val::Px(3.0),
                        flex_shrink: 1.0,
                        ..Default::default()
                    })
                    .with_children(|right| {
                        spawn_kinetic_theme_controls(right, fg);
                        spawn_label(
                            right,
                            format!(
                                "Pilot: {}  |  {}",
                                session.gui.join_form.player_name,
                                session.gui.join_form.server_address
                            ),
                            11.0,
                            COLOR_TEXT_MUTED,
                        );
                    });
                });

            // Viewport-bounded scrollable body (fits 1280x720 and 1920x1080 with zero overflow)
            shell
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_shrink: 1.0,
                    flex_basis: Val::Px(0.0),
                    min_height: Val::Px(0.0),
                    min_width: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexStart,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(4.0),
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(4.0)),
                    overflow: Overflow::scroll_y(),
                    ..Default::default()
                })
                .with_children(|box_node| {
                    box_node
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(2.0)),
                            overflow: Overflow::clip(),
                            flex_shrink: 0.0,
                            ..Default::default()
                        })
                        .with_children(|hero| {
                            spawn_kinetic_ghost_layer(
                                hero,
                                KineticPanelRole::MainMenuShell,
                                "ELYSIAN FIELDS",
                                fg,
                            );
                            spawn_kinetic_slash_plate(
                                hero,
                                KineticPanelRole::MainMenuShell,
                                fg,
                                true,
                            );
                            spawn_label(
                                hero,
                                "Elysian Fields - MTG Arena Commander",
                                21.0,
                                fg_colors.ink,
                            );
                        });
                    spawn_kinetic_starburst_strip(box_node, fg);
                    spawn_keyart_banner_if_available(
                        box_node,
                        asset_server,
                        MENU_HERO_KEYART_ASSET_PATH,
                        56.0,
                        fg_colors.accent,
                        MenuHeroKeyArtMarker,
                    );
                    spawn_kinetic_callout_rail(box_node, fg);

                    // Primary Launch Buttons (ember-orange primary CTA)
                    box_node
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(10.0),
                            row_gap: Val::Px(6.0),
                            flex_shrink: 0.0,
                            ..Default::default()
                        })
                        .with_children(|row| {
                            let cta_ctrl = KineticSpringControl::for_preset(
                                KineticControlRole::PrimaryCta,
                                &preset,
                                true,
                                -0.35,
                            );
                            let cta_tf = cta_ctrl.to_ui_transform(motion_mode);
                            #[allow(deprecated)]
                            row.spawn((
                                HomePrimaryCtaMarker,
                                ArenaButtonAction::PlaySoloVsBots,
                                Interaction::default(),
                                ArenaButtonStyle {
                                    normal: COLOR_ARENA_CTA_ORANGE,
                                    hover: COLOR_ARENA_CTA_ORANGE_HOVER,
                                    pressed: COLOR_ARENA_CTA_ORANGE_PRESSED,
                                },
                                cta_ctrl,
                                cta_tf,
                                Node {
                                    padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                                    border: UiRect::all(Val::Px(2.0)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    flex_shrink: 0.0,
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_ARENA_CTA_ORANGE),
                                BorderColor::all(COLOR_ARENA_CTA_ORANGE_BORDER),
                            ))
                            .with_children(|b| {
                                spawn_label(b, "Play Solo vs 3 Bots", 13.5, COLOR_TEXT);
                            });

                            spawn_kinetic_button(
                                row,
                                "Host 4p Pod",
                                ArenaButtonAction::HostPod,
                                COLOR_GOLD,
                                COLOR_PANEL_ALT,
                                fg,
                                KineticControlRole::ActionButton,
                                false,
                                -0.15,
                            );
                            spawn_kinetic_button(
                                row,
                                "Join Pod",
                                ArenaButtonAction::JoinPod,
                                COLOR_SAPPHIRE,
                                COLOR_PANEL_ALT,
                                fg,
                                KineticControlRole::ActionButton,
                                false,
                                0.05,
                            );
                            spawn_kinetic_button(
                                row,
                                "Server Browser",
                                ArenaButtonAction::OpenLobbyBrowser,
                                COLOR_SAPPHIRE,
                                COLOR_PANEL_ALT,
                                fg,
                                KineticControlRole::ActionButton,
                                session.lobby_browser_open,
                                0.25,
                            );
                            spawn_kinetic_button(
                                row,
                                "Deckbuilder",
                                ArenaButtonAction::OpenDeckbuilder,
                                COLOR_TEAL,
                                COLOR_PANEL_ALT,
                                fg,
                                KineticControlRole::ActionButton,
                                false,
                                0.45,
                            );
                            let solo_vis_open = session.decklist_visibility
                                == ef_format_ruleset_engine::DecklistVisibility::Open;
                            spawn_kinetic_button(
                                row,
                                format!(
                                    "Solo {}",
                                    decklist_visibility_badge(session.decklist_visibility)
                                ),
                                ArenaButtonAction::ToggleDecklistVisibility,
                                if solo_vis_open {
                                    COLOR_TEAL
                                } else {
                                    COLOR_BORDER_MUTED
                                },
                                COLOR_PANEL_ALT,
                                fg,
                                KineticControlRole::ActionButton,
                                solo_vis_open,
                                0.65,
                            );
                        });

                    // Compact single-line Play Modes summary badge line (fits 1440x900)
                    box_node
                        .spawn((
                            MainMenuPlayModesSummaryMarker,
                            Node {
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::NoWrap,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(2.5)),
                                border: UiRect::all(Val::Px(1.0)),
                                flex_shrink: 0.0,
                                overflow: Overflow::clip(),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(COLOR_BORDER_MUTED),
                        ))
                        .with_children(|strip| {
                            strip.spawn((
                                Text::new(MAIN_MENU_PLAY_MODES_SUMMARY),
                                TextFont {
                                    font_size: bevy::text::FontSize::Px(10.0),
                                    ..Default::default()
                                },
                                bevy::text::TextLayout::no_wrap(),
                                TextColor(COLOR_TEAL),
                            ));
                        });

                    if session.lobby_browser_open {
                        spawn_lobby_browser_overlay(box_node, session, ux);
                    }

                    // First-Class Desktop All-Modes Hub + Smart HSR Bot Selector
                    spawn_all_modes_hub_bar(box_node, hub, fg);

                    // 7 HSR Planetary Packs / 8 Commander Precons summary (4x2 balanced grid)
                    spawn_expansion_packs_panel(box_node, polish);

                    // 4 HSR Commander Deck Selector
                    spawn_label(box_node, "Select Commander Deck", 13.5, COLOR_TEXT);
                    box_node
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::Center,
                            column_gap: Val::Px(8.0),
                            row_gap: Val::Px(6.0),
                            flex_shrink: 0.0,
                            ..Default::default()
                        })
                        .with_children(|row| {
                            for (idx, deck) in session.gui.deck_catalog.iter().enumerate() {
                                let selected = session.gui.join_form.selected_deck_id == deck.id;
                                let border = if selected {
                                    COLOR_EMERALD
                                } else {
                                    COLOR_BORDER_MUTED
                                };
                                let ctrl = KineticSpringControl::for_preset(
                                    KineticControlRole::DeckCard,
                                    &preset,
                                    selected,
                                    (idx as f32 - 1.5) * 0.30,
                                );
                                let tf = ctrl.to_ui_transform(motion_mode);
                                #[allow(deprecated)]
                                row.spawn((
                                    ArenaButtonAction::SelectDeck(deck.id.clone()),
                                    Interaction::default(),
                                    ArenaButtonStyle::from_base(COLOR_CARD),
                                    ctrl,
                                    tf,
                                    Node {
                                        width: Val::Px(236.0),
                                        flex_direction: FlexDirection::Column,
                                        padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                                        row_gap: Val::Px(1.0),
                                        border: UiRect::all(Val::Px(2.0)),
                                        flex_shrink: 0.0,
                                        overflow: Overflow::clip(),
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_CARD),
                                    BorderColor::all(border),
                                ))
                                .with_children(|card| {
                                    if selected {
                                        spawn_kinetic_slash_plate(
                                            card,
                                            KineticPanelRole::MainMenuShell,
                                            fg,
                                            true,
                                        );
                                    }
                                    spawn_label(card, deck.name.clone(), 13.0, COLOR_GOLD);
                                    spawn_label(
                                        card,
                                        deck.commander_name.clone(),
                                        11.5,
                                        COLOR_TEXT,
                                    );
                                    spawn_label(
                                        card,
                                        format!("{} - {}", deck.color_identity, deck.archetype),
                                        10.5,
                                        if selected {
                                            fg_colors.accent
                                        } else {
                                            COLOR_TEXT_MUTED
                                        },
                                    );
                                });
                            }
                        });
                });
        });
}

fn spawn_lobby(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    fg: &KineticForegroundState,
    g143: Option<&G143AnalyticsHoverState>,
    asset_server: Option<&bevy::asset::AssetServer>,
) {
    let lobby = &session.gui.lobby;
    let preset = fg.preset();
    parent
        .spawn((
            KineticForegroundRootMarker,
            KineticSkewedPanel::from_preset(KineticPanelRole::LobbyShell, &preset),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|node| {
            spawn_kinetic_cutout_backing(node, fg);
            spawn_kinetic_ghost_layer(node, KineticPanelRole::LobbyShell, "POD LOBBY", fg);
            node.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                row_gap: Val::Px(4.0),
                padding: UiRect::bottom(Val::Px(2.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            })
            .with_children(|header| {
                spawn_label(
                    header,
                    format!(
                        "Multiplayer Pod Lobby - {}  (Host Seat {}, You: Seat {})",
                        lobby.room_address, lobby.host_seat, lobby.local_seat
                    ),
                    20.0,
                    COLOR_GOLD,
                );
                spawn_kinetic_theme_controls(header, fg);
            });
            // Non-overlapping accent rule positioned cleanly below the header row.
            node.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(2.0),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                BackgroundColor(COLOR_GOLD),
            ));

            spawn_keyart_banner_if_available(
                node,
                asset_server,
                COMMANDER_MODE_BANNER_ASSET_PATH,
                52.0,
                COLOR_GOLD,
                LobbyModeBannerMarker,
            );

            // Lobby Offline Pod Readiness Strip (Desktop parity with Browser WASM G144.64)
            let vis_open = session.active_ruleset.decklist_visibility
                == ef_format_ruleset_engine::DecklistVisibility::Open;
            let readiness_text = format_lobby_readiness_readout(session);
            node.spawn((
                LobbyReadinessStripMarker,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    row_gap: Val::Px(2.0),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
                BorderColor::all(COLOR_BORDER_MUTED),
            ))
            .with_children(|strip| {
                strip
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(4.0),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    })
                    .with_children(|badges| {
                        let vis_badge = if vis_open {
                            "[OPEN DECKLISTS]"
                        } else {
                            "[CLOSED DECKLISTS]"
                        };
                        let vis_color = if vis_open { COLOR_EMERALD } else { COLOR_TEAL };
                        for (label, color) in [
                            ("[LOCAL POD READY]", COLOR_EMERALD),
                            (vis_badge, vis_color),
                            ("[STARTERS SAFE]", COLOR_GOLD),
                        ] {
                            badges
                                .spawn((
                                    LobbyReadinessBadgeMarker,
                                    Node {
                                        padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        flex_shrink: 0.0,
                                        overflow: Overflow::clip(),
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_CARD),
                                    BorderColor::all(color),
                                ))
                                .with_children(|pill| {
                                    spawn_label(pill, label, 10.0, color);
                                });
                        }
                    });
                strip.spawn((
                    LobbyReadinessReadoutMarker,
                    Text::new(readiness_text),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.5),
                        ..Default::default()
                    },
                    TextColor(COLOR_TEXT_MUTED),
                ));
                strip.spawn((
                    LobbyPrivacyCaptionMarker,
                    Text::new(format_lobby_privacy_caption(vis_open)),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.0),
                        ..Default::default()
                    },
                    TextColor(if vis_open { COLOR_EMERALD } else { COLOR_TEAL }),
                ));
                strip.spawn((
                    LobbyBanlistOverridesCaptionMarker,
                    Text::new(format_lobby_banlist_overrides_caption(session)),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.0),
                        ..Default::default()
                    },
                    TextColor(COLOR_AMBER),
                ));
            });

            // 4 Seat Cards
            node.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                ..Default::default()
            })
            .with_children(|row| {
                for seat in &lobby.seats {
                    let status_label = match seat.status {
                        LobbySeatStatus::Open => "Open",
                        LobbySeatStatus::NotReady => "Not Ready",
                        LobbySeatStatus::Ready => "Ready",
                        LobbySeatStatus::Disconnected => "Disconnected",
                    };
                    let border = match seat.status {
                        LobbySeatStatus::Ready => COLOR_EMERALD,
                        LobbySeatStatus::Disconnected => COLOR_CRIMSON,
                        LobbySeatStatus::NotReady => COLOR_AMBER,
                        LobbySeatStatus::Open => COLOR_BORDER_MUTED,
                    };
                    row.spawn((
                        Node {
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                            row_gap: Val::Px(2.0),
                            border: UiRect::all(Val::Px(1.5)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(border),
                    ))
                    .with_children(|card| {
                        let role = match seat.kind {
                            SeatKind::Empty => "EMPTY",
                            SeatKind::Human => "HUMAN",
                            SeatKind::Bot => "AI BOT",
                        };
                        spawn_label(
                            card,
                            format!(
                                "Seat {} [{}]{}",
                                seat.seat,
                                role,
                                if seat.is_host { " *" } else { "" }
                            ),
                            13.0,
                            COLOR_GOLD,
                        );
                        spawn_label(card, seat.player_name.clone(), 14.0, COLOR_TEXT);
                        spawn_label(
                            card,
                            format!("Deck: {}", seat.deck_id),
                            11.0,
                            COLOR_TEXT_MUTED,
                        );
                        spawn_label(card, status_label, 12.0, border);
                        if seat.kind == SeatKind::Bot && lobby.local_is_host() {
                            spawn_button(
                                card,
                                "Remove Bot",
                                ArenaButtonAction::RemoveBot(seat.seat),
                                COLOR_CRIMSON,
                                COLOR_PANEL_ALT,
                            );
                        }
                    });
                }
            });

            // Lobby controls
            node.spawn((
                KineticSkewedPanel::from_preset(KineticPanelRole::LobbyControlsBar, &preset),
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(10.0),
                    row_gap: Val::Px(6.0),
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
            ))
            .with_children(|row| {
                spawn_kinetic_button(
                    row,
                    "Toggle Ready",
                    ArenaButtonAction::ToggleReady,
                    COLOR_SAPPHIRE,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::LobbyControl,
                    false,
                    -0.45,
                );
                if lobby.local_is_host() {
                    spawn_kinetic_button(
                        row,
                        "Add Bot",
                        ArenaButtonAction::AddBot,
                        COLOR_AMBER,
                        COLOR_PANEL_ALT,
                        fg,
                        KineticControlRole::LobbyControl,
                        false,
                        -0.20,
                    );
                    spawn_kinetic_button(
                        row,
                        "Start Match",
                        ArenaButtonAction::StartMatch,
                        COLOR_EMERALD,
                        COLOR_PANEL_ALT,
                        fg,
                        KineticControlRole::PrimaryCta,
                        true,
                        0.0,
                    );
                }
                spawn_kinetic_button(
                    row,
                    "Deckbuilder",
                    ArenaButtonAction::OpenDeckbuilder,
                    COLOR_TEAL,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::LobbyControl,
                    false,
                    0.20,
                );
                spawn_kinetic_button(
                    row,
                    if session.rule0_panel_open {
                        "Hide Rule-0 Panel"
                    } else {
                        "Rule-0 Ruleset"
                    },
                    ArenaButtonAction::ToggleRule0Panel,
                    COLOR_GOLD,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::LobbyControl,
                    session.rule0_panel_open,
                    0.40,
                );
                spawn_kinetic_button(
                    row,
                    "Return to Menu",
                    ArenaButtonAction::ReturnToMenu,
                    COLOR_BORDER_MUTED,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::LobbyControl,
                    false,
                    0.60,
                );
            });

            spawn_lobby_rule0_panel(node, session, g143);
        });
}

fn parse_mana_pips_from_cost(cost: &str) -> CoachManaPips {
    let mut pips = CoachManaPips::default();
    let mut rest = cost;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            break;
        };
        let sym = &after[..end];
        if sym.contains('W') {
            pips.white = pips.white.saturating_add(1);
        }
        if sym.contains('U') {
            pips.blue = pips.blue.saturating_add(1);
        }
        if sym.contains('B') {
            pips.black = pips.black.saturating_add(1);
        }
        if sym.contains('R') {
            pips.red = pips.red.saturating_add(1);
        }
        if sym.contains('G') {
            pips.green = pips.green.saturating_add(1);
        }
        rest = &after[end + 1..];
    }
    pips
}

fn infer_land_colors_from_gui_card(card: &GuiCardView) -> CoachColorMask {
    let name = card.name.to_ascii_lowercase();
    let oracle = card.oracle_text.to_ascii_lowercase();
    if name.contains("command tower") || oracle.contains("any color") {
        return CoachColorMask::ALL;
    }
    let mut mask = CoachColorMask::NONE;
    if name.contains("plains") || card.oracle_text.contains("{W}") {
        mask = mask.with(CoachManaColor::White);
    }
    if name.contains("island") || card.oracle_text.contains("{U}") {
        mask = mask.with(CoachManaColor::Blue);
    }
    if name.contains("swamp") || card.oracle_text.contains("{B}") {
        mask = mask.with(CoachManaColor::Black);
    }
    if name.contains("mountain") || card.oracle_text.contains("{R}") {
        mask = mask.with(CoachManaColor::Red);
    }
    if name.contains("forest") || card.oracle_text.contains("{G}") {
        mask = mask.with(CoachManaColor::Green);
    }
    mask
}

fn gui_card_to_coach_card(id: u32, card: &GuiCardView) -> CoachHandCard {
    let type_lower = card.type_line.to_ascii_lowercase();
    if type_lower.contains("land") {
        return CoachHandCard::land(id, card.name.clone(), infer_land_colors_from_gui_card(card));
    }
    let oracle_lower = card.oracle_text.to_ascii_lowercase();
    let role = if oracle_lower.contains("counter target") {
        CoachCardRole::Counter
    } else if oracle_lower.contains("destroy all") || oracle_lower.contains("exile all") {
        CoachCardRole::BoardWipe
    } else if oracle_lower.contains("destroy target")
        || oracle_lower.contains("exile target")
        || oracle_lower.contains("deals ")
    {
        CoachCardRole::Removal
    } else if oracle_lower.contains("add {") || oracle_lower.contains("search your library for a") {
        CoachCardRole::Ramp
    } else if oracle_lower.contains("draw ") {
        CoachCardRole::Draw
    } else if type_lower.contains("creature") {
        CoachCardRole::Creature
    } else {
        CoachCardRole::Utility
    };
    let mut hc = CoachHandCard::spell(
        id,
        card.name.clone(),
        card.mana_value,
        role,
        parse_mana_pips_from_cost(&card.mana_cost),
    );
    if role.is_ramp() {
        hc = hc.with_mana_production(infer_land_colors_from_gui_card(card), 1);
    }
    hc
}

fn evaluate_mulligan_view_with_coach(
    mull: &ef_arena_gui_state::MulliganView,
) -> Option<(CoachHandEvaluation, Option<CoachBottomRecommendation>)> {
    let hand: Vec<CoachHandCard> = mull
        .hand
        .iter()
        .enumerate()
        .map(|(idx, card)| gui_card_to_coach_card(idx as u32 + 1, card))
        .collect();
    let ctx = CoachHandContext {
        format: CoachFormatKind::Commander,
        seat: CoachSeatRole::OnThePlay,
        mulligan_count: mull.mulligan_count.min(u8::MAX as u32) as u8,
        deck_colors: CoachColorMask::NONE,
    };
    let coach = MulliganKeepCoach::new();
    let eval = coach.evaluate_hand(&hand, &ctx).ok()?;
    let bottom = if mull.bottom_required > 0 {
        let count = (mull.bottom_required as usize).min(hand.len());
        coach.recommend_bottom_cards(&hand, count, &ctx).ok()
    } else {
        None
    };
    Some((eval, bottom))
}

fn spawn_mulligan_modal(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let mull = &session.gui.mulligan;
    let coach_result = evaluate_mulligan_view_with_coach(mull);
    let recommended_bottom_ids: std::collections::BTreeSet<u32> = coach_result
        .as_ref()
        .and_then(|(_, b)| b.as_ref())
        .map(|rec| rec.bottomed.iter().map(|c| c.card_id).collect())
        .unwrap_or_default();

    parent
        .spawn((
            MulliganScrimMarker,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                max_height: Val::Percent(100.0),
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(18.0)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_MULLIGAN_SCRIM),
        ))
        .with_children(|modal| {
            // Over-board turn order & mulligan header
            modal
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(3.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_HOME_NAV_BG),
                        BorderColor::all(COLOR_ARENA_CTA_ORANGE_BORDER),
                    ))
                    .with_children(|pill| {
                        spawn_label(pill, "You Go First", 13.0, COLOR_GOLD);
                    });
                    spawn_label(hdr, "London Mulligan", 24.0, COLOR_GOLD);
                });
            let badge = if mull.free_first_mulligan_available {
                "FREE First Commander Mulligan Available"
            } else {
                "Paid Mulligan Active"
            };
            spawn_label(
                modal,
                format!(
                    "{badge}  |  Mulligans Taken: {}  |  Bottom Required: {} ({} selected)",
                    mull.mulligan_count,
                    mull.bottom_required,
                    mull.selected_bottom_ids.len()
                ),
                13.0,
                if mull.free_first_mulligan_available {
                    COLOR_EMERALD
                } else {
                    COLOR_AMBER
                },
            );

            if let Some((eval, bottom_rec)) = &coach_result {
                let verdict_color = match eval.verdict {
                    CoachMulliganVerdict::StrongKeep | CoachMulliganVerdict::Keep => COLOR_EMERALD,
                    CoachMulliganVerdict::Borderline => COLOR_AMBER,
                    CoachMulliganVerdict::Mulligan => COLOR_CRIMSON,
                };
                modal
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: Val::Px(4.0),
                            padding: UiRect::all(Val::Px(10.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            max_width: Val::Px(1_180.0),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_GLASS_DRAWER),
                        BorderColor::all(verdict_color),
                    ))
                    .with_children(|box_node| {
                        spawn_label(
                            box_node,
                            format!(
                                "Mulligan Coach: {} ({} bps)  |  Lands: {}",
                                eval.verdict.badge(),
                                eval.score_bps,
                                eval.land_count
                            ),
                            13.0,
                            verdict_color,
                        );
                        spawn_label(box_node, eval.coaching_tip.clone(), 12.0, COLOR_TEXT);
                        box_node
                            .spawn((
                                MulliganProbabilityStripMarker,
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    flex_wrap: FlexWrap::NoWrap,
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(3.5)),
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
                                    MulliganProbabilityReadoutMarker,
                                    Text::new(format_mulligan_probability_breakdown(eval, mull)),
                                    TextFont {
                                        font_size: bevy::text::FontSize::Px(9.5),
                                        ..Default::default()
                                    },
                                    bevy::text::TextLayout::no_wrap(),
                                    TextColor(COLOR_TEAL),
                                ));
                            });
                        if let Some(rec) = bottom_rec
                            && !rec.bottomed.is_empty()
                        {
                            spawn_label(
                                box_node,
                                format!("Coach Bottom Recommendation: {}", rec.summary),
                                11.0,
                                COLOR_GOLD,
                            );
                        }
                    });
            }

            // 7-card opening hand preview with MTG Arena card frames
            modal
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(8.0),
                    max_width: Val::Percent(100.0),
                    min_width: Val::Px(0.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for (idx, card) in mull.hand.iter().enumerate() {
                        let is_selected = mull.selected_bottom_ids.contains(&card.object_id);
                        let is_coach_bottom = recommended_bottom_ids.contains(&(idx as u32 + 1));
                        spawn_mulligan_card(row, card, is_selected, is_coach_bottom);
                    }
                });

            // Twin MTG Arena pills: blue-violet Mulligan + ember-orange Keep Hand (+ Concede)
            modal
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(14.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_styled_button(
                        row,
                        "Mulligan",
                        ArenaButtonAction::Mulligan,
                        ArenaButtonStyle {
                            normal: COLOR_ARENA_MULLIGAN_BLUE,
                            hover: COLOR_ARENA_MULLIGAN_BLUE_HOVER,
                            pressed: COLOR_ARENA_MULLIGAN_BLUE_PRESSED,
                        },
                        COLOR_ARENA_MULLIGAN_BLUE_BORDER,
                        2.0,
                        152.0,
                        22.0,
                        9.0,
                        14.0,
                    );
                    spawn_styled_button(
                        row,
                        "Keep Hand",
                        ArenaButtonAction::KeepHand,
                        ArenaButtonStyle {
                            normal: COLOR_ARENA_KEEP_ORANGE,
                            hover: COLOR_ARENA_KEEP_ORANGE_HOVER,
                            pressed: COLOR_ARENA_KEEP_ORANGE_PRESSED,
                        },
                        COLOR_ARENA_CTA_ORANGE_BORDER,
                        2.0,
                        152.0,
                        22.0,
                        9.0,
                        14.0,
                    );
                    spawn_styled_button(
                        row,
                        "Concede",
                        ArenaButtonAction::Concede,
                        ArenaButtonStyle::from_base(COLOR_PANEL_ALT),
                        COLOR_CRIMSON,
                        1.5,
                        104.0,
                        14.0,
                        8.0,
                        12.0,
                    );
                });

            modal
                .spawn((
                    MulliganShortcutHintMarker,
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::NoWrap,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|hint| {
                    hint.spawn((
                        Text::new(MULLIGAN_SHORTCUT_HINT),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(10.0),
                            ..Default::default()
                        },
                        bevy::text::TextLayout::no_wrap(),
                        TextColor(COLOR_TEXT_MUTED),
                    ));
                });
        });
}

/// Marker component tagging the live tabletop top HUD bar container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopHudBarMarker;

/// Marker component tagging the top HUD opponent medallions strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopOpponentsStripMarker;

/// Marker component tagging the top HUD right action toolbar (`Tools..Concede`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopToolbarMarker;

/// Marker component tagging the live Auto-Pass / Full Control status badge on `LiveTabletop`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoPassHudBadgeMarker;

/// Marker component tagging the live tabletop bottom HUD bar container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottomHudBarMarker;

/// Marker component tagging the slim bottom-left Life / Mana / Command Zone / GY / Exile dock.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottomLeftDockMarker;

/// Marker component tagging the responsive bottom-center fanned hand row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottomHandRowMarker;

/// Marker component tagging the bottom-right phase-stop pips and primary action dock.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottomRightDockMarker;

/// Maximum width of the slim bottom-left Life / Mana / Command Zone / GY / Exile dock (px).
pub const BOTTOM_LEFT_DOCK_MAX_WIDTH_PX: f32 = 240.0;
/// Outer horizontal padding and two inter-column gaps on the live tabletop bottom bar (px).
pub const BOTTOM_BAR_CHROME_PX: f32 = 28.0;
/// Outer horizontal padding and inter-column gap on the live tabletop top bar (px).
pub const TOP_BAR_CHROME_PX: f32 = 22.0;

/// Responsive layout geometry for the live tabletop hand-card fan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandCardLayout {
    /// Preferred card width in pixels (`122px` for `<= 6` cards, compacting for `7..=10+`).
    pub card_width_px: f32,
    /// Horizontal spacing between adjacent cards in pixels (negative = MTG Arena overlap/fan).
    pub card_gap_px: f32,
    /// Resting card height in pixels.
    pub base_height_px: f32,
    /// Hovered card height in pixels.
    pub hovered_height_px: f32,
    /// Card title font size in pixels.
    pub title_font_px: f32,
    /// Horizontal ASCII mana-badge font size in pixels.
    pub mana_font_px: f32,
}

/// Computes responsive hand-card geometry so 1-10 cards fit cleanly inside `1280px` and `1318px`
/// alongside the slim left dock (`240px`) and right phase/action dock (`~217px`).
#[must_use]
pub const fn hand_card_layout(hand_len: usize) -> HandCardLayout {
    match hand_len {
        0..=6 => HandCardLayout {
            card_width_px: 122.0,
            card_gap_px: 3.0,
            base_height_px: 110.0,
            hovered_height_px: 118.0,
            title_font_px: 7.5,
            mana_font_px: 6.5,
        },
        7 => HandCardLayout {
            card_width_px: 112.0,
            card_gap_px: -4.0,
            base_height_px: 110.0,
            hovered_height_px: 118.0,
            title_font_px: 7.2,
            mana_font_px: 6.2,
        },
        8 => HandCardLayout {
            card_width_px: 104.0,
            card_gap_px: -8.0,
            base_height_px: 108.0,
            hovered_height_px: 116.0,
            title_font_px: 7.0,
            mana_font_px: 6.0,
        },
        9 => HandCardLayout {
            card_width_px: 98.0,
            card_gap_px: -12.0,
            base_height_px: 106.0,
            hovered_height_px: 114.0,
            title_font_px: 6.8,
            mana_font_px: 5.8,
        },
        _ => HandCardLayout {
            card_width_px: 92.0,
            card_gap_px: -16.0,
            base_height_px: 104.0,
            hovered_height_px: 112.0,
            title_font_px: 6.5,
            mana_font_px: 5.6,
        },
    }
}

/// Computes the rendered width of up to 10 visible hand cards using [`hand_card_layout`].
#[must_use]
pub fn hand_row_total_width_px(hand_len: usize) -> f32 {
    let visible = hand_len.min(10);
    if visible == 0 {
        return 0.0;
    }
    let layout = hand_card_layout(hand_len);
    let cards_w = visible as f32 * layout.card_width_px + (visible - 1) as f32 * layout.card_gap_px;
    let overflow_badge_w = if hand_len > 10 { 18.0 } else { 0.0 };
    cards_w + overflow_badge_w
}

#[allow(deprecated)]
pub(crate) fn spawn_compact_pill_padded(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: ArenaButtonAction,
    border: Color,
    bg: Color,
    font_size: f32,
    pad: (f32, f32),
) {
    parent
        .spawn((
            action,
            Interaction::default(),
            ArenaButtonStyle::from_base(bg),
            Node {
                padding: UiRect::axes(Val::Px(pad.0), Val::Px(pad.1)),
                border: UiRect::all(Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..Default::default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            spawn_label(b, label, font_size, COLOR_TEXT);
        });
}

#[allow(deprecated)]
fn spawn_compact_pill(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: ArenaButtonAction,
    border: Color,
    bg: Color,
    font_size: f32,
) {
    spawn_compact_pill_padded(parent, label, action, border, bg, font_size, (7.0, 4.0));
}

#[allow(deprecated, clippy::too_many_arguments)]
fn spawn_live_tabletop(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    ux: &ArenaClientUxState,
    hub: &DesktopModeHubResource,
    polish: &ArenaPolishResource,
    suite: &ArenaFullSuiteResource,
    g76: &G76UxResource,
    _g77: &G77G78UxResource,
    odds_persona: &OddsPersonaHudResource,
    g126: Option<&G126LiveSettingsAutopassState>,
    g143: Option<&G143AnalyticsHoverState>,
    g144: Option<&G144WeatherHudState>,
) {
    let Some(table) = &session.gui.table else {
        spawn_label(
            parent,
            "Waiting for table snapshot...",
            16.0,
            COLOR_TEXT_MUTED,
        );
        return;
    };

    let targeting_ctx = match &session.gui.target_mode {
        TargetMode::Selecting(ctx) => Some(ctx),
        TargetMode::Inactive => None,
    };

    // === TOP EDGE: 3 Compact Semi-Transparent Opponent Medallions + Minimal Toolbar ===
    parent
        .spawn((
            TopHudBarMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                column_gap: Val::Px(6.0),
                border: UiRect::bottom(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_TOP),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|top| {
            // 3 compact Opponent Medallions (leaving 3D opponent cards unobstructed below!)
            top.spawn((
                TopOpponentsStripMarker,
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    flex_shrink: 1.0,
                    min_width: Val::Px(0.0),
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
            ))
            .with_children(|opps| {
                for opp in &table.opponents {
                    let (compass_label, seat_accent) = match opp.seat % 4 {
                        1 => ("WEST", COLOR_EMERALD),
                        2 => ("NORTH", COLOR_GOLD),
                        3 => ("EAST", Color::srgb(0.82, 0.38, 0.62)),
                        _ => ("SOUTH", COLOR_SAPPHIRE),
                    };
                    let ring_color = if opp.turn_state.has_priority() {
                        COLOR_SAPPHIRE
                    } else if opp.turn_state.is_active() {
                        COLOR_GOLD
                    } else if opp.turn_state.is_eliminated() {
                        COLOR_CRIMSON
                    } else {
                        seat_accent
                    };
                    let cmd_dmg_total: u16 = opp.commander_damage_taken.values().copied().sum();
                    opps.spawn((
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(5.0), Val::Px(3.0)),
                            column_gap: Val::Px(5.0),
                            border: UiRect::all(Val::Px(1.5)),
                            flex_shrink: 1.0,
                            min_width: Val::Px(0.0),
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_PANEL_ALT),
                        BorderColor::all(ring_color),
                    ))
                    .with_children(|med| {
                        // Bold Life Orb badge
                        med.spawn((
                            Node {
                                width: Val::Px(28.0),
                                height: Val::Px(28.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(ring_color),
                        ))
                        .with_children(|orb| {
                            spawn_label(orb, opp.life.to_string(), 13.0, COLOR_GOLD);
                        });
                        // Compact opponent nameplate + compass seat badge + zone counts
                        med.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(1.0),
                            flex_shrink: 1.0,
                            min_width: Val::Px(0.0),
                            overflow: Overflow::clip(),
                            ..Default::default()
                        })
                        .with_children(|info| {
                            spawn_label(
                                info,
                                format!(
                                    "[{} - P{}] {}",
                                    compass_label,
                                    u16::from(opp.seat) + 1,
                                    opp.player_name,
                                ),
                                10.5,
                                seat_accent,
                            );
                            info.spawn((
                                OpponentIdentityTaxBadgeMarker(opp.seat),
                                Text::new(format_opponent_identity_tax_badge(opp)),
                                TextFont {
                                    font_size: bevy::text::FontSize::Px(8.5),
                                    ..Default::default()
                                },
                                TextColor(COLOR_GOLD),
                            ));
                            spawn_label(
                                info,
                                format!(
                                    "H:{} L:{} GY:{} Cmd:{}",
                                    opp.hand_count,
                                    opp.library_count,
                                    opp.graveyard_count,
                                    cmd_dmg_total
                                ),
                                9.5,
                                COLOR_TEXT_MUTED,
                            );
                        });
                    });
                }
            });

            // Turn/Priority pill + Minimal Top-Right Toolbar (tight padding so Concede never clips at 1280px).
            top.spawn((
                TopToolbarMarker,
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(3.0),
                    flex_shrink: 1.0,
                    min_width: Val::Px(0.0),
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
            ))
            .with_children(|toolbar| {
                spawn_label(
                    toolbar,
                    format!(
                        "T{} P{}",
                        table.turn_number,
                        u16::from(table.priority_seat) + 1
                    ),
                    10.5,
                    COLOR_GOLD,
                );
                let g126_autopass_on = g126.is_none_or(|s| s.flags.autopass_enabled);
                let g126_full_ctrl = g126.is_some_and(|s| s.flags.full_control_hold);
                let auto_pass_on =
                    suite.auto_pass_when_no_legal_moves(session.local_seat) && g126_autopass_on;
                let full_ctrl_on = g76.full_control
                    || g126_full_ctrl
                    || suite.seat_prefs[usize::from(session.local_seat.min(3))].mode()
                        == ef_stack_trigger_ux::PriorityHoldMode::HoldFullControl;
                let badge_label = format_autopass_hud_badge(auto_pass_on, full_ctrl_on);
                let badge_border = if full_ctrl_on {
                    COLOR_AMBER
                } else if auto_pass_on {
                    COLOR_EMERALD
                } else {
                    COLOR_BORDER_MUTED
                };
                spawn_compact_pill_padded(
                    toolbar,
                    if hub.tabletop_drawer_open {
                        "Tools v"
                    } else {
                        "Tools"
                    },
                    ArenaButtonAction::ToggleTabletopDrawer,
                    if hub.tabletop_drawer_open {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                    10.0,
                    (5.0, 3.0),
                );
                spawn_compact_pill_padded(
                    toolbar,
                    "Hub",
                    ArenaButtonAction::HubOpenTab(DesktopHubTab::StoryCampaign),
                    COLOR_SAPPHIRE,
                    COLOR_CARD,
                    10.0,
                    (5.0, 3.0),
                );
                spawn_compact_pill_padded(
                    toolbar,
                    if g76.arrows_enabled {
                        "Arrows: ON"
                    } else {
                        "Arrows"
                    },
                    ArenaButtonAction::G76ToggleTargetingArrows,
                    if g76.arrows_enabled {
                        COLOR_EMERALD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                    10.0,
                    (5.0, 3.0),
                );
                toolbar
                    .spawn((
                        AutoPassHudBadgeMarker,
                        ArenaButtonAction::G73ToggleAutoPass(ef_stack_trigger_ux::SeatId(
                            session.local_seat,
                        )),
                        Interaction::default(),
                        ArenaButtonStyle::from_base(COLOR_CARD),
                        Node {
                            padding: UiRect::axes(Val::Px(5.0), Val::Px(3.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            flex_shrink: 1.0,
                            min_width: Val::Px(0.0),
                            max_width: Val::Px(148.0),
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(badge_border),
                    ))
                    .with_children(|b| {
                        spawn_label(b, badge_label, 10.0, COLOR_TEXT);
                    });
                spawn_compact_pill_padded(
                    toolbar,
                    if full_ctrl_on { "FC: ON" } else { "FC" },
                    ArenaButtonAction::G76ToggleFullControl,
                    if full_ctrl_on {
                        COLOR_AMBER
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                    10.0,
                    (5.0, 3.0),
                );
                spawn_compact_pill_padded(
                    toolbar,
                    "Inspector",
                    ArenaButtonAction::ToggleTabletopInspector,
                    if hub.tabletop_inspector_open {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                    10.0,
                    (5.0, 3.0),
                );
                spawn_compact_pill_padded(
                    toolbar,
                    "Log",
                    ArenaButtonAction::ToggleTabletopLog,
                    if hub.tabletop_log_open {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                    10.0,
                    (5.0, 3.0),
                );
                spawn_odds_toggle_pill(toolbar, odds_persona.is_rail_expanded());
                let weather_readout = g144.map_or_else(
                    || format_weather_hud_readout(bevy_weather_core::WeatherPreset::Clear, 0),
                    |w| w.hud_readout_ascii.clone(),
                );
                let weather_border = match g144.map(|w| w.active_preset) {
                    Some(bevy_weather_core::WeatherPreset::Thunderstorm) => COLOR_AMBER,
                    Some(
                        bevy_weather_core::WeatherPreset::Drizzle
                        | bevy_weather_core::WeatherPreset::Downpour
                        | bevy_weather_core::WeatherPreset::Blizzard,
                    ) => COLOR_SAPPHIRE,
                    Some(bevy_weather_core::WeatherPreset::AshStorm) => COLOR_CRIMSON,
                    _ => COLOR_BORDER_MUTED,
                };
                toolbar
                    .spawn((
                        WeatherCycleButtonMarker,
                        ArenaButtonAction::CycleWeather,
                        Interaction::default(),
                        ArenaButtonStyle::from_base(COLOR_CARD),
                        Node {
                            padding: UiRect::axes(Val::Px(5.0), Val::Px(3.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            flex_shrink: 1.0,
                            min_width: Val::Px(0.0),
                            max_width: Val::Px(195.0),
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(weather_border),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            WeatherHudReadoutMarker,
                            Text::new(weather_readout),
                            TextFont {
                                font_size: bevy::text::FontSize::Px(9.5),
                                ..Default::default()
                            },
                            TextColor(COLOR_TEXT),
                        ));
                    });
                spawn_compact_pill_padded(
                    toolbar,
                    "Concede",
                    ArenaButtonAction::Concede,
                    COLOR_CRIMSON,
                    COLOR_PANEL_ALT,
                    10.0,
                    (5.0, 3.0),
                );
            });
        });

    // === CENTER: Wide-Open Transparent Live 3D PBR Battlefield ===
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            min_height: Val::Px(0.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::FlexStart,
            padding: UiRect::all(Val::Px(10.0)),
            column_gap: Val::Px(10.0),
            overflow: Overflow::clip(),
            ..Default::default()
        })
        .with_children(|center_row| {
            // Left/Main floating area: ONLY shows active banners or user-opened drawers!
            center_row
                .spawn(Node {
                    flex_grow: 1.0,
                    min_width: Val::Px(0.0),
                    max_height: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    overflow: Overflow::scroll_y(),
                    ..Default::default()
                })
                .with_children(|float_area| {
                    spawn_persona_narrator_ticker(float_area, odds_persona);
                    if let Some(hover) = g143.and_then(|s| s.active_hover.as_ref()) {
                        spawn_g143_card_hover_banner(float_area, hover);
                    }
                    if table.combat_mode != CombatStepMode::None {
                        float_area
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::Center,
                                ..Default::default()
                            })
                            .with_children(|wrap| {
                                wrap.spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(14.0), Val::Px(4.0)),
                                        border: UiRect::all(Val::Px(1.5)),
                                        align_items: AlignItems::Center,
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_GLASS_DRAWER),
                                    BorderColor::all(COLOR_AMBER),
                                ))
                                .with_children(|cb| {
                                    spawn_label(
                                        cb,
                                        format!("COMBAT: {:?}", table.combat_mode),
                                        12.0,
                                        COLOR_AMBER,
                                    );
                                });
                            });
                    }

                    // Compact Combat Attacker Strip (DeclareAttackers)
                    if table.combat_mode == CombatStepMode::DeclareAttackers
                        && !table.legal_attacker_ids.is_empty()
                    {
                        let living_opps: Vec<(u8, &str)> = table
                            .opponents
                            .iter()
                            .filter(|o| o.life > 0 && !o.turn_state.is_eliminated())
                            .map(|o| {
                                let compass = match o.seat % 4 {
                                    1 => "W",
                                    2 => "N",
                                    3 => "E",
                                    _ => "S",
                                };
                                (o.seat, compass)
                            })
                            .collect();
                        float_area
                            .spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                                    row_gap: Val::Px(4.0),
                                    border: UiRect::all(Val::Px(1.5)),
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_GLASS_DRAWER),
                                BorderColor::all(COLOR_AMBER),
                            ))
                            .with_children(|strip| {
                                strip
                                    .spawn(Node {
                                        flex_direction: FlexDirection::Row,
                                        flex_wrap: FlexWrap::Wrap,
                                        align_items: AlignItems::Center,
                                        column_gap: Val::Px(6.0),
                                        row_gap: Val::Px(3.0),
                                        ..Default::default()
                                    })
                                    .with_children(|hdr| {
                                        spawn_label(hdr, "COMBAT ATTACKERS", 10.5, COLOR_AMBER);
                                        for &(seat, _compass) in &living_opps {
                                            spawn_button(
                                                hdr,
                                                format!("Attack All -> P{}", u16::from(seat) + 1),
                                                ArenaButtonAction::AttackAllTarget(seat),
                                                COLOR_AMBER,
                                                COLOR_PANEL_ALT,
                                            );
                                        }
                                        spawn_button(
                                            hdr,
                                            "CLR ALL",
                                            ArenaButtonAction::PolishCombatClear,
                                            COLOR_BORDER_MUTED,
                                            COLOR_PANEL_ALT,
                                        );
                                    });
                                for &attacker_id in &table.legal_attacker_ids {
                                    let atk_name = table
                                        .local_player
                                        .battlefield
                                        .iter()
                                        .find(|c| c.object_id == attacker_id)
                                        .map_or_else(
                                            || format!("Creature #{attacker_id}"),
                                            |c| c.name.clone(),
                                        );
                                    let assigned =
                                        session.gui.attacker_assignments.get(&attacker_id).copied();
                                    let status = assigned.map_or_else(String::new, |seat| {
                                        format!(" [-> P{}]", u16::from(seat) + 1)
                                    });
                                    strip
                                        .spawn(Node {
                                            flex_direction: FlexDirection::Row,
                                            flex_wrap: FlexWrap::Wrap,
                                            align_items: AlignItems::Center,
                                            column_gap: Val::Px(4.0),
                                            row_gap: Val::Px(2.0),
                                            ..Default::default()
                                        })
                                        .with_children(|row| {
                                            spawn_label(
                                                row,
                                                format!("{atk_name}{status}"),
                                                10.0,
                                                COLOR_TEXT,
                                            );
                                            for &(seat, compass) in &living_opps {
                                                let active = assigned == Some(seat);
                                                spawn_button(
                                                    row,
                                                    format!(
                                                        "ATK {compass}-P{}",
                                                        u16::from(seat) + 1
                                                    ),
                                                    ArenaButtonAction::AssignAttacker {
                                                        attacker_id,
                                                        defender_seat: seat,
                                                    },
                                                    if active {
                                                        COLOR_EMERALD
                                                    } else {
                                                        COLOR_AMBER
                                                    },
                                                    COLOR_CARD,
                                                );
                                            }
                                            spawn_button(
                                                row,
                                                "CLR",
                                                ArenaButtonAction::ClearAttacker(attacker_id),
                                                COLOR_BORDER_MUTED,
                                                COLOR_CARD,
                                            );
                                        });
                                }
                            });
                    }

                    // Compact Combat Blocker Strip (DeclareBlockers)
                    if table.combat_mode == CombatStepMode::DeclareBlockers
                        && !table.legal_blocker_ids.is_empty()
                    {
                        let incoming: Vec<(u64, String)> = session
                            .last_snapshot
                            .as_ref()
                            .map(|snap| {
                                snap.combat
                                    .attackers
                                    .iter()
                                    .filter(|a| {
                                        crate::adapter::seat_u8(a.defender) == session.local_seat
                                    })
                                    .map(|a| {
                                        let id = a.attacker.0;
                                        let name = table
                                            .opponents
                                            .iter()
                                            .flat_map(|o| o.battlefield.iter())
                                            .find(|c| c.object_id == id)
                                            .map_or_else(
                                                || format!("Atk#{id}"),
                                                |c| c.name.chars().take(16).collect(),
                                            );
                                        (id, name)
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        if !incoming.is_empty() {
                            float_area
                                .spawn((
                                    Node {
                                        width: Val::Percent(100.0),
                                        flex_direction: FlexDirection::Column,
                                        padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                                        row_gap: Val::Px(4.0),
                                        border: UiRect::all(Val::Px(1.5)),
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_GLASS_DRAWER),
                                    BorderColor::all(COLOR_SAPPHIRE),
                                ))
                                .with_children(|strip| {
                                    strip
                                        .spawn(Node {
                                            flex_direction: FlexDirection::Row,
                                            flex_wrap: FlexWrap::Wrap,
                                            align_items: AlignItems::Center,
                                            column_gap: Val::Px(6.0),
                                            row_gap: Val::Px(3.0),
                                            ..Default::default()
                                        })
                                        .with_children(|hdr| {
                                            spawn_label(
                                                hdr,
                                                "COMBAT BLOCKERS",
                                                10.5,
                                                COLOR_SAPPHIRE,
                                            );
                                            spawn_button(
                                                hdr,
                                                "Auto-Block",
                                                ArenaButtonAction::PolishCombatAutoBlock,
                                                COLOR_SAPPHIRE,
                                                COLOR_PANEL_ALT,
                                            );
                                            spawn_button(
                                                hdr,
                                                "CLR ALL",
                                                ArenaButtonAction::PolishCombatClear,
                                                COLOR_BORDER_MUTED,
                                                COLOR_PANEL_ALT,
                                            );
                                        });
                                    for &blocker_id in &table.legal_blocker_ids {
                                        let blk_name = table
                                            .local_player
                                            .battlefield
                                            .iter()
                                            .find(|c| c.object_id == blocker_id)
                                            .map_or_else(
                                                || format!("Blocker #{blocker_id}"),
                                                |c| c.name.clone(),
                                            );
                                        let assigned = session
                                            .gui
                                            .blocker_assignments
                                            .get(&blocker_id)
                                            .copied();
                                        strip
                                            .spawn(Node {
                                                flex_direction: FlexDirection::Row,
                                                flex_wrap: FlexWrap::Wrap,
                                                align_items: AlignItems::Center,
                                                column_gap: Val::Px(4.0),
                                                row_gap: Val::Px(2.0),
                                                ..Default::default()
                                            })
                                            .with_children(|row| {
                                                spawn_label(row, blk_name, 10.0, COLOR_TEXT);
                                                for (atk_id, atk_name) in &incoming {
                                                    let active = assigned == Some(*atk_id);
                                                    spawn_button(
                                                        row,
                                                        format!("BLK {atk_name}"),
                                                        ArenaButtonAction::AssignBlocker {
                                                            blocker_id,
                                                            attacker_id: *atk_id,
                                                        },
                                                        if active {
                                                            COLOR_EMERALD
                                                        } else {
                                                            COLOR_SAPPHIRE
                                                        },
                                                        COLOR_CARD,
                                                    );
                                                }
                                                spawn_button(
                                                    row,
                                                    "CLR",
                                                    ArenaButtonAction::ClearBlocker(blocker_id),
                                                    COLOR_BORDER_MUTED,
                                                    COLOR_CARD,
                                                );
                                            });
                                    }
                                });
                        }
                    }

                    // Active Target Mode Banner (Esc to cancel)
                    if let Some(ctx) = targeting_ctx {
                        float_area
                            .spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                    border: UiRect::all(Val::Px(1.5)),
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_GLASS_DRAWER),
                                BorderColor::all(COLOR_AMBER),
                            ))
                            .with_children(|tb| {
                                spawn_label(
                                    tb,
                                    format!("TARGETING: {} (Esc to cancel)", ctx.prompt),
                                    12.0,
                                    COLOR_AMBER,
                                );
                                spawn_compact_pill(
                                    tb,
                                    "Cancel",
                                    ArenaButtonAction::CancelTarget,
                                    COLOR_AMBER,
                                    COLOR_PANEL,
                                    11.0,
                                );
                            });
                    }

                    // Interactive targeting buttons for valid battlefield targets when targeting
                    if let Some(ctx) = targeting_ctx {
                        float_area
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    flex_wrap: FlexWrap::Wrap,
                                    column_gap: Val::Px(6.0),
                                    row_gap: Val::Px(4.0),
                                    padding: UiRect::all(Val::Px(6.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_GLASS_DRAWER),
                                BorderColor::all(COLOR_AMBER),
                            ))
                            .with_children(|grid| {
                                let mut emitted_ids = std::collections::BTreeSet::new();
                                for perm in table
                                    .opponents
                                    .iter()
                                    .flat_map(|o| o.battlefield.iter())
                                    .chain(table.local_player.battlefield.iter())
                                    .filter(|p| ctx.valid_target_ids.contains(&p.object_id))
                                {
                                    emitted_ids.insert(perm.object_id);
                                    spawn_mini_permanent(grid, perm, true);
                                }
                                for &target_id in &ctx.valid_target_ids {
                                    if emitted_ids.contains(&target_id) {
                                        continue;
                                    }
                                    let label =
                                        if target_id == u64::from(table.local_player.seat) + 1 {
                                            format!(
                                                "TGT P{} {}",
                                                u16::from(table.local_player.seat) + 1,
                                                table.local_player.player_name
                                            )
                                        } else if let Some(opp) = table
                                            .opponents
                                            .iter()
                                            .find(|o| u64::from(o.seat) + 1 == target_id)
                                        {
                                            format!(
                                                "TGT P{} {}",
                                                u16::from(opp.seat) + 1,
                                                opp.player_name
                                            )
                                        } else if let Some(item) =
                                            table.stack.iter().find(|s| s.stack_id == target_id)
                                        {
                                            format!("TGT STACK {}", item.label)
                                        } else {
                                            format!("TGT #{target_id}")
                                        };
                                    spawn_button(
                                        grid,
                                        label,
                                        ArenaButtonAction::SelectTarget(target_id),
                                        COLOR_AMBER,
                                        COLOR_CARD,
                                    );
                                }
                            });
                    }

                    // Active mandatory modals (only render when open!)
                    spawn_blocker_order_modal(float_area, ux);
                    spawn_command_zone_prompt_modal(float_area, ux);
                    spawn_zone_drawer_overlay(float_area, ux);
                    if polish
                        .library_modal
                        .view_for_seat(session.local_seat)
                        .is_some()
                    {
                        spawn_library_modal_panel(float_area, polish, session.local_seat);
                    }
                    if !table.token_clusters.is_empty() {
                        float_area
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(6.0),
                                row_gap: Val::Px(4.0),
                                ..Default::default()
                            })
                            .with_children(|row| {
                                for cluster in &table.token_clusters {
                                    let expanded = session
                                        .gui
                                        .expanded_token_clusters
                                        .contains(&cluster.cluster_id);
                                    spawn_token_cluster_badge(row, cluster, expanded);
                                }
                            });
                    }

                    // Collapsible Tools & Feature Strips Drawer (DEFAULT CLOSED on Live Tabletop!)
                    if hub.tabletop_drawer_open {
                        float_area
                            .spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::all(Val::Px(8.0)),
                                    row_gap: Val::Px(6.0),
                                    border: UiRect::all(Val::Px(1.5)),
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_GLASS_DRAWER),
                                BorderColor::all(COLOR_GOLD),
                            ))
                            .with_children(|drawer| {
                                spawn_dual_phase_stops_row(drawer, ux);
                                spawn_phase_rail_and_emote_bar(drawer, polish, session.local_seat);
                                spawn_combat_choreography_panel(drawer, polish);
                                spawn_commander_politics_panel(drawer, polish);
                                spawn_library_modal_panel(drawer, polish, session.local_seat);
                                spawn_stack_and_priority_panel(drawer, ux);
                                spawn_smart_autopass_and_stack_panel(drawer, suite);
                                spawn_voice_quip_panel(drawer, suite);
                                spawn_auto_tap_preview_banner(drawer, hub);
                                spawn_g76_tabletop_strip(drawer, g76);
                            });
                    }
                });

            // Right Edge Floating Column: Non-empty Stack + Optional Inspector / Log Drawers
            let stack_non_empty = !ux.stack_inspector.entries.is_empty();
            if stack_non_empty || hub.tabletop_inspector_open || hub.tabletop_log_open {
                center_row
                    .spawn((
                        Node {
                            width: Val::Px(260.0),
                            max_height: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(Val::Px(8.0)),
                            row_gap: Val::Px(8.0),
                            border: UiRect::all(Val::Px(1.5)),
                            flex_shrink: 0.0,
                            overflow: Overflow::scroll_y(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_GLASS_DRAWER),
                        BorderColor::all(if stack_non_empty {
                            COLOR_SAPPHIRE
                        } else {
                            COLOR_BORDER_MUTED
                        }),
                    ))
                    .with_children(|side| {
                        if stack_non_empty {
                            spawn_stack_and_priority_panel(side, ux);
                        }
                        if hub.tabletop_inspector_open {
                            spawn_enhanced_card_inspector(side, session, ux, hub);
                        }
                        if hub.tabletop_log_open {
                            spawn_label(side, "Action Log", 13.0, COLOR_GOLD);
                            for line in session.gui.action_log.iter().rev().take(10) {
                                spawn_label(side, line.clone(), 10.0, COLOR_TEXT_MUTED);
                            }
                        }
                    });
            }
            spawn_odds_side_rail(center_row, odds_persona);
        });

    // === BOTTOM EDGE: Slim Life/Mana/CZ (<=240px) | Fanned Hand | Phase Pips + Orange Action Button ===
    parent
        .spawn((
            BottomHudBarMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexEnd,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                border: UiRect::top(Val::Px(1.5)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_BOTTOM),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|bottom| {
            let lp = &table.local_player;
            let hand_layout = hand_card_layout(lp.hand.len());

            // Left: Slim Player Life Orb + Mana Pool + Command Zone chip + GY/Exile (capped at 240px).
            bottom
                .spawn((
                    BottomLeftDockMarker,
                    Node {
                        width: Val::Px(BOTTOM_LEFT_DOCK_MAX_WIDTH_PX),
                        max_width: Val::Px(BOTTOM_LEFT_DOCK_MAX_WIDTH_PX),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.0),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                ))
                .with_children(|left| {
                    left.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        min_width: Val::Px(0.0),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    })
                    .with_children(|top_row| {
                        // Compact Player Life Badge
                        top_row
                            .spawn((
                                Node {
                                    width: Val::Px(48.0),
                                    height: Val::Px(48.0),
                                    flex_direction: FlexDirection::Column,
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border: UiRect::all(Val::Px(2.0)),
                                    flex_shrink: 0.0,
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_PANEL_ALT),
                                BorderColor::all(COLOR_GOLD),
                            ))
                            .with_children(|orb| {
                                spawn_label(orb, lp.life.to_string(), 18.0, COLOR_GOLD);
                                spawn_label(orb, "LIFE", 8.0, COLOR_TEXT_MUTED);
                            });

                        // Mana & Command Zone chip
                        top_row
                            .spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(2.0),
                                flex_grow: 1.0,
                                flex_shrink: 1.0,
                                min_width: Val::Px(0.0),
                                overflow: Overflow::clip(),
                                ..Default::default()
                            })
                            .with_children(|meta| {
                                spawn_label(
                                    meta,
                                    format!("{} | Mana: {}", lp.player_name, lp.available_mana),
                                    10.5,
                                    COLOR_TEXT,
                                );
                                spawn_label(
                                    meta,
                                    format!(
                                        "Pool: {} | Land: {}",
                                        lp.mana_pool_summary, lp.land_drops_remaining
                                    ),
                                    9.0,
                                    COLOR_TEAL,
                                );
                                let multi_cmdr = lp.commanders.len() > 1;
                                for (idx, cmdr) in lp.commanders.iter().enumerate() {
                                    let border = if cmdr.is_glow_playable() {
                                        COLOR_SAPPHIRE
                                    } else {
                                        COLOR_GOLD
                                    };
                                    let cmdr_label = if multi_cmdr {
                                        format!("Cmdr {} (+{})", idx + 1, cmdr.commander_tax)
                                    } else {
                                        format!("Cmdr (+{})", cmdr.commander_tax)
                                    };
                                    meta.spawn(Node {
                                        flex_direction: FlexDirection::Row,
                                        flex_wrap: FlexWrap::Wrap,
                                        column_gap: Val::Px(4.0),
                                        row_gap: Val::Px(2.0),
                                        ..Default::default()
                                    })
                                    .with_children(
                                        |cmdr_row| {
                                            spawn_compact_pill_padded(
                                                cmdr_row,
                                                cmdr_label,
                                                ArenaButtonAction::CastCommander(cmdr.object_id),
                                                border,
                                                COLOR_CARD,
                                                9.0,
                                                (4.0, 2.0),
                                            );
                                            spawn_compact_pill_padded(
                                                cmdr_row,
                                                "Inspect",
                                                ArenaButtonAction::InspectCard(cmdr.object_id),
                                                COLOR_BORDER_MUTED,
                                                COLOR_CARD,
                                                9.0,
                                                (4.0, 2.0),
                                            );
                                        },
                                    );
                                }
                            });
                    });

                    left.spawn((
                        ActiveSeatZoneBadgesMarker,
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(4.0),
                            row_gap: Val::Px(2.0),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                    ))
                    .with_children(|zones| {
                        for (label, color) in [
                            (format!("LIB:{}", lp.library_count), COLOR_TEAL),
                            (format!("GY:{}", lp.graveyard_count), COLOR_AMBER),
                            (format!("EX:{}", lp.exile_count), COLOR_GOLD),
                        ] {
                            zones
                                .spawn((
                                    ActiveSeatZoneBadgeMarker,
                                    Node {
                                        padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        flex_shrink: 0.0,
                                        overflow: Overflow::clip(),
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_CARD),
                                    BorderColor::all(color),
                                ))
                                .with_children(|pill| {
                                    spawn_label(pill, label, 8.5, color);
                                });
                        }
                    });

                    spawn_zone_drawer_buttons(left, lp.seat, ux);
                });

            // Center: Playable Hand Cards (adaptive width + MTG Arena negative-margin fanning for 7-10+ cards
            // inside flex_basis 0 so M2/END/Pass Priority never clip at 1280px or 1318px).
            bottom
                .spawn((
                    BottomHandRowMarker,
                    Node {
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        flex_basis: Val::Px(0.0),
                        min_width: Val::Px(0.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::FlexEnd,
                        column_gap: Val::Px(hand_layout.card_gap_px.max(0.0)),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                ))
                .with_children(|hand| {
                    let mut display_hand: Vec<&GuiCardView> = lp.hand.iter().collect();
                    if display_hand.len() > 10 {
                        // Keep playable lands and castable spells clickable inside the 10-card fan window.
                        display_hand.sort_by_key(|c| match c.legality {
                            LegalityStatus::Playable => 0_u8,
                            LegalityStatus::PlayableWithMana => 1_u8,
                            _ => 2_u8,
                        });
                    }
                    for (idx, card) in display_hand.into_iter().take(10).enumerate() {
                        let is_hovered = hub.hovered_hand_card_id == Some(card.object_id);
                        spawn_hand_card(hand, card, is_hovered, hand_layout, idx);
                    }
                    if lp.hand.len() > 10 {
                        spawn_label(hand, format!("+{}", lp.hand.len() - 10), 10.0, COLOR_GOLD);
                    }
                });

            // Right: Compact Phase Stop Pips + Chunky Iconic MTG Arena Orange/Gold Action Button
            let primary = session.gui.active_primary_action();
            bottom
                .spawn((
                    BottomRightDockMarker,
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        row_gap: Val::Px(5.0),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                ))
                .with_children(|controls| {
                    // Compact Phase Stop Pips right above the Pass button (~217px total width)
                    controls
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(2.0),
                            ..Default::default()
                        })
                        .with_children(|stops| {
                            for stop in PhaseStop::ALL {
                                let is_cur = table.current_phase == stop;
                                let is_set = session.gui.is_stop_enabled(stop);
                                let border = if is_cur {
                                    COLOR_ARENA_ORANGE_BORDER
                                } else if is_set {
                                    COLOR_GOLD
                                } else {
                                    COLOR_BORDER_MUTED
                                };
                                let bg = if is_cur {
                                    COLOR_ARENA_ORANGE
                                } else {
                                    COLOR_PANEL
                                };
                                spawn_compact_pill_padded(
                                    stops,
                                    stop.short_label(),
                                    ArenaButtonAction::TogglePhaseStop(stop),
                                    border,
                                    bg,
                                    8.0,
                                    (3.5, 2.5),
                                );
                            }
                        });

                    // Two-tier MTG Arena priority control: glowing ember-orange primary CTA + `>>` Pass Turn badge
                    let pass_turn_active =
                        ux.stack_inspector.yield_mode == PriorityYieldMode::AutoPassUntilEndStepF6;
                    controls
                        .spawn((
                            BottomPriorityRowMarker,
                            Node {
                                min_width: Val::Px(214.0),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Stretch,
                                column_gap: Val::Px(4.0),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                        ))
                        .with_children(|priority_row| {
                            let awaiting_ack = session.is_awaiting_primary_ack();
                            let primary_enabled = primary.enabled && !awaiting_ack;
                            let primary_label = if awaiting_ack {
                                "Waiting...".to_owned()
                            } else {
                                format!("{} [{}]", primary.label, primary.hotkey_hint)
                            };
                            #[allow(deprecated)]
                            priority_row
                                .spawn((
                                    ArenaButtonAction::PrimaryAction,
                                    Interaction::default(),
                                    ArenaButtonStyle {
                                        normal: if primary_enabled {
                                            COLOR_ARENA_CTA_ORANGE
                                        } else {
                                            COLOR_PANEL_ALT
                                        },
                                        hover: if primary_enabled {
                                            COLOR_ARENA_CTA_ORANGE_HOVER
                                        } else {
                                            COLOR_PANEL_HOVER
                                        },
                                        pressed: if primary_enabled {
                                            COLOR_ARENA_CTA_ORANGE_PRESSED
                                        } else {
                                            COLOR_PANEL_PRESSED
                                        },
                                    },
                                    Node {
                                        min_width: Val::Px(174.0),
                                        padding: UiRect::axes(Val::Px(8.0), Val::Px(9.0)),
                                        border: UiRect::all(Val::Px(2.0)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        flex_shrink: 0.0,
                                        ..Default::default()
                                    },
                                    BackgroundColor(if primary_enabled {
                                        COLOR_ARENA_CTA_ORANGE
                                    } else {
                                        COLOR_PANEL_ALT
                                    }),
                                    BorderColor::all(if primary_enabled {
                                        COLOR_ARENA_CTA_ORANGE_BORDER
                                    } else {
                                        COLOR_BORDER_MUTED
                                    }),
                                ))
                                .with_children(|b| {
                                    spawn_label(b, primary_label, 11.5, COLOR_TEXT);
                                });

                            #[allow(deprecated)]
                            priority_row
                                .spawn((
                                    PassTurnToggleMarker,
                                    ArenaButtonAction::TogglePassTurn,
                                    Interaction::default(),
                                    ArenaButtonStyle {
                                        normal: if pass_turn_active {
                                            COLOR_ARENA_KEEP_ORANGE
                                        } else {
                                            COLOR_PANEL_ALT
                                        },
                                        hover: if pass_turn_active {
                                            COLOR_ARENA_KEEP_ORANGE_HOVER
                                        } else {
                                            COLOR_PANEL_HOVER
                                        },
                                        pressed: if pass_turn_active {
                                            COLOR_ARENA_KEEP_ORANGE_PRESSED
                                        } else {
                                            COLOR_PANEL_PRESSED
                                        },
                                    },
                                    Node {
                                        min_width: Val::Px(36.0),
                                        padding: UiRect::axes(Val::Px(7.0), Val::Px(9.0)),
                                        border: UiRect::all(Val::Px(1.5)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        flex_shrink: 0.0,
                                        ..Default::default()
                                    },
                                    BackgroundColor(if pass_turn_active {
                                        COLOR_ARENA_KEEP_ORANGE
                                    } else {
                                        COLOR_PANEL_ALT
                                    }),
                                    BorderColor::all(if pass_turn_active {
                                        COLOR_ARENA_CTA_ORANGE_BORDER
                                    } else {
                                        COLOR_GOLD
                                    }),
                                ))
                                .with_children(|b| {
                                    spawn_label(b, ">>", 11.5, COLOR_TEXT);
                                });
                        });
                });
        });

    // === QUICK-HELP TOOLTIP STRIP (toggled by `? Quick Help` pill in footer) ===
    if hub.tabletop_quick_help_open {
        let phase_tip = phase_quick_help_tip(table.current_phase);
        let hover_text = g143.and_then(|s| s.active_hover.as_ref()).map_or_else(
            || "Hover: none (move over a card for mana, type, and keywords)".to_owned(),
            format_card_hover_summary_readout,
        );
        parent
            .spawn((
                TabletopQuickHelpTooltipMarker,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: Val::Px(10.0),
                    row_gap: Val::Px(2.0),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                    border: UiRect::top(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
                BorderColor::all(COLOR_TEAL),
            ))
            .with_children(|tip| {
                tip.spawn((
                    TabletopQuickHelpReadoutMarker,
                    Text::new(format!("{phase_tip} | {hover_text}")),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(9.5),
                        ..Default::default()
                    },
                    TextColor(COLOR_TEXT),
                ));
            });
    }

    // === SHORTCUT LEGEND FOOTER: Phase Badge + Quick-Help Toggle + Bound Desktop Keys ===
    parent
        .spawn((
            TabletopShortcutStripMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(2.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(2.5)),
                border: UiRect::top(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_BOTTOM),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|strip| {
            strip
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(2.0),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                })
                .with_children(|left| {
                    left.spawn((
                        TabletopActivePhaseBadgeMarker,
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(1.5)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_PANEL_ALT),
                        BorderColor::all(COLOR_GOLD),
                    ))
                    .with_children(|badge| {
                        spawn_label(
                            badge,
                            format!("Phase: {}", table.current_phase.short_label()),
                            9.5,
                            COLOR_GOLD,
                        );
                    });

                    let stack_combat_border = if !table.stack.is_empty() {
                        COLOR_SAPPHIRE
                    } else if !table.legal_attacker_ids.is_empty()
                        || !table.legal_blocker_ids.is_empty()
                    {
                        COLOR_AMBER
                    } else {
                        COLOR_BORDER_MUTED
                    };
                    left.spawn((
                        TabletopStackCombatCountsPillMarker,
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(1.5)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(stack_combat_border),
                    ))
                    .with_children(|counts| {
                        counts.spawn((
                            Text::new(format_tabletop_stack_combat_counts(table)),
                            TextFont {
                                font_size: bevy::text::FontSize::Px(9.5),
                                ..Default::default()
                            },
                            bevy::text::TextLayout::no_wrap(),
                            TextColor(if !table.stack.is_empty() {
                                COLOR_SAPPHIRE
                            } else {
                                COLOR_TEXT
                            }),
                        ));
                    });

                    left.spawn((
                        TabletopAutoPassHintBadgeMarker,
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(1.5)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(COLOR_EMERALD),
                    ))
                    .with_children(|hint| {
                        hint.spawn((
                            Text::new(TABLETOP_AUTO_PASS_HINT),
                            TextFont {
                                font_size: bevy::text::FontSize::Px(9.5),
                                ..Default::default()
                            },
                            bevy::text::TextLayout::no_wrap(),
                            TextColor(COLOR_EMERALD),
                        ));
                    });

                    let help_open = hub.tabletop_quick_help_open;
                    let help_bg = if help_open {
                        COLOR_CARD
                    } else {
                        COLOR_PANEL_ALT
                    };
                    let help_border = if help_open {
                        COLOR_TEAL
                    } else {
                        COLOR_BORDER_MUTED
                    };
                    #[allow(deprecated)]
                    left.spawn((
                        TabletopQuickHelpToggleButtonMarker,
                        ArenaButtonAction::ToggleTabletopQuickHelp,
                        Interaction::default(),
                        ArenaButtonStyle::from_base(help_bg),
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(1.5)),
                            border: UiRect::all(Val::Px(1.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(help_bg),
                        BorderColor::all(help_border),
                    ))
                    .with_children(|btn| {
                        spawn_label(
                            btn,
                            if help_open {
                                "Hide Help"
                            } else {
                                "? Quick Help"
                            },
                            9.5,
                            if help_open { COLOR_TEAL } else { COLOR_TEXT },
                        );
                    });
                });
            strip.spawn((
                TabletopShortcutReadoutMarker,
                Text::new(TABLETOP_SHORTCUT_LEGEND),
                TextFont {
                    font_size: bevy::text::FontSize::Px(9.5),
                    ..Default::default()
                },
                TextColor(COLOR_TEXT_MUTED),
            ));
        });
}

/// Marker component identifying a hand card's stylized pure-UI miniature art window.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandCardArtWindow;

/// Marker component identifying an ASCII mana-cost badge chip in a hand card header.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandCardManaBadgeMarker;

/// Terrain color tint applied inside an earthy dual-tone land frame's art window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandCardLandTint {
    /// Sunlit ivory-ochre plains.
    Plains,
    /// Coastal cerulean-slate island.
    Island,
    /// Twilight peat-violet swamp.
    Swamp,
    /// Basalt-ember mountain.
    Mountain,
    /// Cedar-moss emerald forest.
    Forest,
}

/// Visual color-identity frame family for an MTG Arena-inspired hand card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandCardFrameKind {
    /// Mono-white ivory-gold frame.
    White,
    /// Mono-blue sapphire frame.
    Blue,
    /// Mono-black obsidian-violet frame.
    Black,
    /// Mono-red crimson-amber frame.
    Red,
    /// Mono-green emerald frame.
    Green,
    /// Multicolor gold frame.
    Multicolor,
    /// Colorless / artifact slate-silver frame.
    Colorless,
    /// Earthy dual-tone land frame with optional basic-land terrain tint.
    Land(Option<HandCardLandTint>),
}

/// Playability highlight state controlling outer glow border and frame dimming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandCardPlayState {
    /// Currently hovered / previewed card (orange lift highlight).
    Hovered,
    /// Playable land drop from hand (warm luminous gold highlight).
    PlayableLand,
    /// Castable non-land spell (vibrant cyan/gold castable glow).
    CastableSpell,
    /// Currently unplayable card (dimmed frame and border).
    Dimmed,
}

/// Parsed ASCII mana-cost badge chip rendered top-right in a hand card header.
#[derive(Debug, Clone, PartialEq)]
pub struct HandCardManaBadge {
    /// Raw ASCII symbol (e.g. `"2"`, `"U"`, `"W/U"`).
    pub symbol: String,
    /// Bracketed ASCII badge label (e.g. `"[2]"`, `"[U]"`).
    pub label: String,
    /// Badge fill color.
    pub bg: Color,
    /// Badge outline color.
    pub border: Color,
    /// High-contrast ASCII label color.
    pub fg: Color,
}

/// Complete sRGB styling palette for a single hand card frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandCardFramePalette {
    /// Resolved frame family.
    pub kind: HandCardFrameKind,
    /// Resolved playability highlight state.
    pub play_state: HandCardPlayState,
    /// Outer card border color (glow, land-drop highlight, hover, or dimmed).
    pub outer_border: Color,
    /// Outer card border thickness in logical pixels.
    pub outer_border_px: f32,
    /// Luminous top sheen bar color just inside the outer bezel.
    pub top_sheen: Color,
    /// Main card body background color.
    pub frame_body: Color,
    /// Top header title-bar tint.
    pub title_bar: Color,
    /// Title text color.
    pub title_text: Color,
    /// Crisp inner pinline border around title bar / art window / P/T box.
    pub pinline: Color,
    /// Four stacked pure-UI horizontal gradient strips inside the art window.
    pub art_bands: [Color; 4],
    /// Primary geometric focal accent color inside the art window.
    pub art_accent: Color,
    /// Secondary silhouette color inside the art window.
    pub art_secondary: Color,
    /// Role tag pill background color.
    pub role_badge_bg: Color,
    /// Role tag pill border color.
    pub role_badge_border: Color,
    /// Role tag ASCII text color.
    pub role_badge_text: Color,
    /// Bottom P/T badge background color.
    pub pt_bg: Color,
    /// Bottom P/T badge text color.
    pub pt_text: Color,
}

#[inline]
fn clamp_channel_finite(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn scale_srgb(color: Color, factor: f32) -> Color {
    let s = color.to_srgba();
    let safe_factor = if factor.is_finite() { factor } else { 1.0 };
    Color::srgb(
        clamp_channel_finite(s.red * safe_factor),
        clamp_channel_finite(s.green * safe_factor),
        clamp_channel_finite(s.blue * safe_factor),
    )
}

fn shift_srgb(color: Color, delta: f32) -> Color {
    let s = color.to_srgba();
    let safe_delta = if delta.is_finite() { delta } else { 0.0 };
    Color::srgb(
        clamp_channel_finite(s.red + safe_delta),
        clamp_channel_finite(s.green + safe_delta),
        clamp_channel_finite(s.blue + safe_delta),
    )
}

fn is_card_land(card: &GuiCardView) -> bool {
    card.kind_flag == CardKindFlag::Land || card.type_line.contains("Land")
}

/// Returns the compact uppercase ASCII type-role tag for a hand card (`LAND`, `CAST`, `INST`, `CMDR`).
#[must_use]
pub fn hand_card_role_tag(card: &GuiCardView) -> &'static str {
    if card.kind_flag == CardKindFlag::Commander || card.commander_tax > 0 {
        "CMDR"
    } else if is_card_land(card) {
        "LAND"
    } else if card.type_line.contains("Instant") {
        "INST"
    } else {
        "CAST"
    }
}

/// Resolves the playability border/dimming state for a hand card.
#[must_use]
pub fn hand_card_play_state(card: &GuiCardView, is_hovered: bool) -> HandCardPlayState {
    if is_hovered {
        HandCardPlayState::Hovered
    } else if card.is_glow_playable() {
        if is_card_land(card) {
            HandCardPlayState::PlayableLand
        } else {
            HandCardPlayState::CastableSpell
        }
    } else {
        HandCardPlayState::Dimmed
    }
}

fn push_unique_wubrg(out: &mut Vec<char>, src: &str) {
    for ch in src.chars() {
        let upper = ch.to_ascii_uppercase();
        if matches!(upper, 'W' | 'U' | 'B' | 'R' | 'G') && !out.contains(&upper) {
            out.push(upper);
        }
    }
}

fn infer_land_tint(card: &GuiCardView) -> Option<HandCardLandTint> {
    let mut colors = Vec::new();
    push_unique_wubrg(&mut colors, &card.color_identity);
    if colors.len() == 1 {
        return match colors[0] {
            'W' => Some(HandCardLandTint::Plains),
            'U' => Some(HandCardLandTint::Island),
            'B' => Some(HandCardLandTint::Swamp),
            'R' => Some(HandCardLandTint::Mountain),
            'G' => Some(HandCardLandTint::Forest),
            _ => None,
        };
    }
    let name_lower = card.name.to_ascii_lowercase();
    if name_lower.contains("plains") {
        Some(HandCardLandTint::Plains)
    } else if name_lower.contains("island") {
        Some(HandCardLandTint::Island)
    } else if name_lower.contains("swamp") {
        Some(HandCardLandTint::Swamp)
    } else if name_lower.contains("mountain") {
        Some(HandCardLandTint::Mountain)
    } else if name_lower.contains("forest") {
        Some(HandCardLandTint::Forest)
    } else {
        None
    }
}

/// Classifies a [`GuiCardView`] into its MTG Arena color-identity frame family.
#[must_use]
pub fn hand_card_frame_kind(card: &GuiCardView) -> HandCardFrameKind {
    if is_card_land(card) {
        return HandCardFrameKind::Land(infer_land_tint(card));
    }
    let mut colors = Vec::new();
    push_unique_wubrg(&mut colors, &card.color_identity);
    if colors.is_empty() {
        push_unique_wubrg(&mut colors, &card.mana_cost);
    }
    match colors.as_slice() {
        [] => HandCardFrameKind::Colorless,
        ['W'] => HandCardFrameKind::White,
        ['U'] => HandCardFrameKind::Blue,
        ['B'] => HandCardFrameKind::Black,
        ['R'] => HandCardFrameKind::Red,
        ['G'] => HandCardFrameKind::Green,
        _ => HandCardFrameKind::Multicolor,
    }
}

/// Maximum mana badge chips emitted per card cost string to keep UI node counts bounded.
pub const MAX_ASCII_MANA_BADGES: usize = 16;

/// Parses braced mana cost tokens (e.g. `"{2}{U}"`) into strictly ASCII colored badge chips.
#[must_use]
pub fn parse_ascii_mana_badges(mana_cost: &str) -> Vec<HandCardManaBadge> {
    let mut badges = Vec::new();
    let mut rest = mana_cost;
    while badges.len() < MAX_ASCII_MANA_BADGES
        && let Some(start) = rest.find('{')
    {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            break;
        };
        let raw_sym = &after[..end];
        rest = &after[end + 1..];
        let symbol: String = raw_sym
            .chars()
            .filter(char::is_ascii_graphic)
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if symbol.is_empty() {
            continue;
        }
        let (bg, border, fg) = if symbol.contains('/') {
            (
                Color::srgb(0.42, 0.34, 0.14),
                Color::srgb(0.92, 0.76, 0.30),
                Color::srgb(0.99, 0.96, 0.86),
            )
        } else if symbol == "W" {
            (
                Color::srgb(0.76, 0.70, 0.48),
                Color::srgb(0.96, 0.91, 0.72),
                Color::srgb(0.14, 0.11, 0.06),
            )
        } else if symbol == "U" {
            (
                Color::srgb(0.10, 0.36, 0.62),
                Color::srgb(0.36, 0.80, 0.99),
                Color::srgb(0.90, 0.97, 1.0),
            )
        } else if symbol == "B" {
            (
                Color::srgb(0.24, 0.15, 0.34),
                Color::srgb(0.68, 0.48, 0.88),
                Color::srgb(0.94, 0.90, 0.98),
            )
        } else if symbol == "R" {
            (
                Color::srgb(0.56, 0.17, 0.13),
                Color::srgb(0.96, 0.44, 0.24),
                Color::srgb(1.0, 0.92, 0.86),
            )
        } else if symbol == "G" {
            (
                Color::srgb(0.12, 0.38, 0.23),
                Color::srgb(0.28, 0.82, 0.52),
                Color::srgb(0.89, 0.99, 0.92),
            )
        } else {
            (
                Color::srgb(0.26, 0.30, 0.37),
                Color::srgb(0.66, 0.72, 0.80),
                Color::srgb(0.95, 0.96, 0.98),
            )
        };
        let label = format!("[{symbol}]");
        badges.push(HandCardManaBadge {
            symbol,
            label,
            bg,
            border,
            fg,
        });
    }
    badges
}

/// Builds the full MTG Arena-inspired color palette for a hand card and hover state.
#[must_use]
pub fn hand_card_frame_palette(card: &GuiCardView, is_hovered: bool) -> HandCardFramePalette {
    let kind = hand_card_frame_kind(card);
    let play_state = hand_card_play_state(card, is_hovered);
    let role = hand_card_role_tag(card);

    let (
        base_body,
        base_title,
        base_title_text,
        base_pinline,
        base_art_bands,
        base_art_accent,
        base_art_secondary,
    ) = match kind {
        HandCardFrameKind::White => (
            Color::srgb(0.17, 0.15, 0.11),
            Color::srgb(0.36, 0.32, 0.21),
            Color::srgb(0.99, 0.96, 0.87),
            Color::srgb(0.93, 0.85, 0.60),
            [
                Color::srgb(0.56, 0.50, 0.34),
                Color::srgb(0.78, 0.68, 0.42),
                Color::srgb(0.34, 0.29, 0.19),
                Color::srgb(0.19, 0.16, 0.11),
            ],
            Color::srgb(0.98, 0.92, 0.70),
            Color::srgb(0.46, 0.39, 0.24),
        ),
        HandCardFrameKind::Blue => (
            Color::srgb(0.07, 0.12, 0.20),
            Color::srgb(0.10, 0.27, 0.44),
            Color::srgb(0.90, 0.97, 1.0),
            Color::srgb(0.24, 0.74, 0.98),
            [
                Color::srgb(0.12, 0.32, 0.54),
                Color::srgb(0.20, 0.58, 0.82),
                Color::srgb(0.08, 0.20, 0.38),
                Color::srgb(0.05, 0.12, 0.24),
            ],
            Color::srgb(0.58, 0.90, 1.0),
            Color::srgb(0.15, 0.38, 0.60),
        ),
        HandCardFrameKind::Black => (
            Color::srgb(0.11, 0.08, 0.15),
            Color::srgb(0.23, 0.14, 0.33),
            Color::srgb(0.94, 0.90, 0.98),
            Color::srgb(0.64, 0.42, 0.86),
            [
                Color::srgb(0.22, 0.13, 0.32),
                Color::srgb(0.44, 0.24, 0.58),
                Color::srgb(0.16, 0.09, 0.24),
                Color::srgb(0.09, 0.06, 0.13),
            ],
            Color::srgb(0.82, 0.62, 0.98),
            Color::srgb(0.30, 0.18, 0.42),
        ),
        HandCardFrameKind::Red => (
            Color::srgb(0.17, 0.09, 0.08),
            Color::srgb(0.39, 0.15, 0.11),
            Color::srgb(1.0, 0.93, 0.88),
            Color::srgb(0.94, 0.38, 0.20),
            [
                Color::srgb(0.46, 0.16, 0.11),
                Color::srgb(0.84, 0.38, 0.16),
                Color::srgb(0.32, 0.11, 0.09),
                Color::srgb(0.16, 0.07, 0.06),
            ],
            Color::srgb(0.99, 0.72, 0.30),
            Color::srgb(0.52, 0.19, 0.12),
        ),
        HandCardFrameKind::Green => (
            Color::srgb(0.08, 0.15, 0.10),
            Color::srgb(0.11, 0.31, 0.19),
            Color::srgb(0.90, 0.99, 0.92),
            Color::srgb(0.24, 0.82, 0.52),
            [
                Color::srgb(0.13, 0.34, 0.21),
                Color::srgb(0.24, 0.62, 0.36),
                Color::srgb(0.09, 0.24, 0.14),
                Color::srgb(0.06, 0.14, 0.09),
            ],
            Color::srgb(0.62, 0.95, 0.68),
            Color::srgb(0.16, 0.42, 0.24),
        ),
        HandCardFrameKind::Multicolor => (
            Color::srgb(0.16, 0.13, 0.08),
            Color::srgb(0.36, 0.28, 0.11),
            Color::srgb(0.99, 0.95, 0.82),
            Color::srgb(0.92, 0.74, 0.28),
            [
                Color::srgb(0.40, 0.29, 0.12),
                Color::srgb(0.82, 0.62, 0.22),
                Color::srgb(0.28, 0.20, 0.10),
                Color::srgb(0.15, 0.11, 0.06),
            ],
            Color::srgb(1.0, 0.86, 0.44),
            Color::srgb(0.50, 0.36, 0.14),
        ),
        HandCardFrameKind::Colorless => (
            Color::srgb(0.11, 0.13, 0.16),
            Color::srgb(0.22, 0.25, 0.31),
            Color::srgb(0.92, 0.95, 0.98),
            Color::srgb(0.68, 0.74, 0.82),
            [
                Color::srgb(0.24, 0.28, 0.34),
                Color::srgb(0.46, 0.52, 0.60),
                Color::srgb(0.18, 0.21, 0.26),
                Color::srgb(0.11, 0.13, 0.17),
            ],
            Color::srgb(0.84, 0.89, 0.95),
            Color::srgb(0.32, 0.37, 0.44),
        ),
        HandCardFrameKind::Land(tint) => {
            let (bands, accent, secondary) = match tint {
                Some(HandCardLandTint::Plains) => (
                    [
                        Color::srgb(0.44, 0.39, 0.25),
                        Color::srgb(0.74, 0.64, 0.38),
                        Color::srgb(0.36, 0.31, 0.19),
                        Color::srgb(0.22, 0.18, 0.12),
                    ],
                    Color::srgb(0.98, 0.89, 0.60),
                    Color::srgb(0.52, 0.43, 0.25),
                ),
                Some(HandCardLandTint::Island) => (
                    [
                        Color::srgb(0.15, 0.31, 0.44),
                        Color::srgb(0.24, 0.54, 0.68),
                        Color::srgb(0.13, 0.24, 0.32),
                        Color::srgb(0.09, 0.16, 0.22),
                    ],
                    Color::srgb(0.58, 0.88, 0.94),
                    Color::srgb(0.22, 0.38, 0.46),
                ),
                Some(HandCardLandTint::Swamp) => (
                    [
                        Color::srgb(0.22, 0.16, 0.24),
                        Color::srgb(0.38, 0.25, 0.42),
                        Color::srgb(0.18, 0.14, 0.17),
                        Color::srgb(0.12, 0.10, 0.11),
                    ],
                    Color::srgb(0.72, 0.54, 0.80),
                    Color::srgb(0.30, 0.22, 0.28),
                ),
                Some(HandCardLandTint::Mountain) => (
                    [
                        Color::srgb(0.38, 0.20, 0.14),
                        Color::srgb(0.72, 0.36, 0.20),
                        Color::srgb(0.28, 0.15, 0.12),
                        Color::srgb(0.18, 0.10, 0.08),
                    ],
                    Color::srgb(0.96, 0.64, 0.32),
                    Color::srgb(0.46, 0.24, 0.16),
                ),
                Some(HandCardLandTint::Forest) => (
                    [
                        Color::srgb(0.16, 0.30, 0.18),
                        Color::srgb(0.28, 0.52, 0.28),
                        Color::srgb(0.14, 0.24, 0.14),
                        Color::srgb(0.10, 0.16, 0.10),
                    ],
                    Color::srgb(0.60, 0.86, 0.52),
                    Color::srgb(0.24, 0.38, 0.20),
                ),
                None => (
                    [
                        Color::srgb(0.28, 0.24, 0.18),
                        Color::srgb(0.48, 0.40, 0.28),
                        Color::srgb(0.21, 0.22, 0.17),
                        Color::srgb(0.14, 0.12, 0.09),
                    ],
                    Color::srgb(0.82, 0.72, 0.48),
                    Color::srgb(0.34, 0.31, 0.22),
                ),
            };
            (
                Color::srgb(0.14, 0.12, 0.09),
                Color::srgb(0.28, 0.23, 0.16),
                Color::srgb(0.95, 0.90, 0.78),
                Color::srgb(0.68, 0.56, 0.34),
                bands,
                accent,
                secondary,
            )
        }
    };

    let (outer_border, outer_border_px, top_sheen, brightness) = match play_state {
        HandCardPlayState::Hovered => (
            COLOR_ARENA_ORANGE_BORDER,
            3.0,
            COLOR_ARENA_ORANGE_BORDER,
            1.08,
        ),
        HandCardPlayState::PlayableLand => (
            Color::srgb(1.0, 0.82, 0.24),
            2.5,
            Color::srgb(1.0, 0.90, 0.48),
            1.05,
        ),
        HandCardPlayState::CastableSpell => {
            let glow = match role {
                "CMDR" => Color::srgb(1.0, 0.78, 0.26),
                "INST" => Color::srgb(0.34, 0.92, 1.0),
                _ => Color::srgb(0.24, 0.82, 1.0),
            };
            (glow, 2.5, shift_srgb(glow, 0.12), 1.04)
        }
        HandCardPlayState::Dimmed => (
            scale_srgb(base_pinline, 0.42),
            1.5,
            scale_srgb(base_pinline, 0.28),
            0.66,
        ),
    };

    let (role_bg_base, role_border_base, role_text_base) = match role {
        "LAND" => (
            Color::srgb(0.26, 0.21, 0.12),
            Color::srgb(0.84, 0.66, 0.28),
            Color::srgb(0.98, 0.84, 0.42),
        ),
        "INST" => (
            Color::srgb(0.08, 0.24, 0.34),
            Color::srgb(0.32, 0.86, 0.98),
            Color::srgb(0.68, 0.95, 1.0),
        ),
        "CMDR" => (
            Color::srgb(0.30, 0.22, 0.08),
            Color::srgb(0.96, 0.74, 0.24),
            Color::srgb(1.0, 0.88, 0.48),
        ),
        _ => (scale_srgb(base_title, 0.95), base_pinline, base_title_text),
    };

    let (pt_bg, pt_text) = match play_state {
        HandCardPlayState::Dimmed => (
            scale_srgb(base_title, 0.68),
            scale_srgb(Color::srgb(0.93, 0.96, 0.92), 0.76),
        ),
        _ => (Color::srgb(0.10, 0.24, 0.18), Color::srgb(0.62, 0.96, 0.76)),
    };

    HandCardFramePalette {
        kind,
        play_state,
        outer_border,
        outer_border_px,
        top_sheen,
        frame_body: scale_srgb(base_body, brightness),
        title_bar: scale_srgb(base_title, brightness),
        title_text: if matches!(play_state, HandCardPlayState::Dimmed) {
            scale_srgb(base_title_text, 0.76)
        } else {
            base_title_text
        },
        pinline: if matches!(play_state, HandCardPlayState::Dimmed) {
            scale_srgb(base_pinline, 0.56)
        } else {
            base_pinline
        },
        art_bands: base_art_bands.map(|c| scale_srgb(c, brightness)),
        art_accent: scale_srgb(base_art_accent, brightness),
        art_secondary: scale_srgb(base_art_secondary, brightness),
        role_badge_bg: scale_srgb(role_bg_base, brightness),
        role_badge_border: if matches!(play_state, HandCardPlayState::Dimmed) {
            scale_srgb(role_border_base, 0.52)
        } else {
            role_border_base
        },
        role_badge_text: if matches!(play_state, HandCardPlayState::Dimmed) {
            scale_srgb(role_text_base, 0.74)
        } else {
            role_text_base
        },
        pt_bg,
        pt_text,
    }
}

/// Selection highlight state for a card rendered inside the London Mulligan modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MulliganCardSelectionState {
    /// Kept in opening hand (crisp color-identity border + emerald `KEEP` badge).
    Keep,
    /// Recommended by the Mulligan Coach to put on the bottom (amber border + `COACH: BOTTOM`).
    CoachBottom,
    /// Actively selected by the player to put on the bottom (crimson border + `BOTTOM`).
    SelectedBottom,
}

/// Resolves the [`MulliganCardSelectionState`] for a mulligan preview card.
#[must_use]
pub const fn mulligan_card_selection_state(
    is_selected_bottom: bool,
    is_coach_bottom: bool,
) -> MulliganCardSelectionState {
    if is_selected_bottom {
        MulliganCardSelectionState::SelectedBottom
    } else if is_coach_bottom {
        MulliganCardSelectionState::CoachBottom
    } else {
        MulliganCardSelectionState::Keep
    }
}

/// Builds the MTG Arena-inspired color-identity frame palette for a London Mulligan modal card.
#[must_use]
pub fn mulligan_card_frame_palette(
    card: &GuiCardView,
    selection: MulliganCardSelectionState,
) -> HandCardFramePalette {
    let mut preview = card.clone();
    preview.legality = LegalityStatus::Playable;
    let mut palette = hand_card_frame_palette(&preview, false);
    match selection {
        MulliganCardSelectionState::Keep => {
            palette.outer_border = palette.pinline;
            palette.outer_border_px = 2.5;
            palette.top_sheen = shift_srgb(palette.pinline, 0.12);
        }
        MulliganCardSelectionState::CoachBottom => {
            palette.outer_border = COLOR_AMBER;
            palette.outer_border_px = 3.0;
            palette.top_sheen = COLOR_AMBER;
        }
        MulliganCardSelectionState::SelectedBottom => {
            palette.outer_border = COLOR_CRIMSON;
            palette.outer_border_px = 3.5;
            palette.top_sheen = COLOR_CRIMSON;
            palette.frame_body = scale_srgb(palette.frame_body, 0.78);
            palette.title_bar = scale_srgb(palette.title_bar, 0.80);
            palette.art_bands = palette.art_bands.map(|c| scale_srgb(c, 0.74));
            palette.art_accent = scale_srgb(palette.art_accent, 0.78);
            palette.art_secondary = scale_srgb(palette.art_secondary, 0.74);
        }
    }
    palette
}

fn spawn_card_mana_badges(
    parent: &mut ChildSpawnerCommands,
    mana_badges: &[HandCardManaBadge],
    font_size: f32,
    pad_x: f32,
    pad_y: f32,
    max_width_pct: f32,
    wrap: FlexWrap,
) {
    if mana_badges.is_empty() {
        return;
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: wrap,
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            column_gap: Val::Px(1.0),
            row_gap: Val::Px(1.0),
            flex_shrink: 0.0,
            min_width: Val::Px(0.0),
            max_width: Val::Percent(max_width_pct),
            overflow: Overflow::clip(),
            ..Default::default()
        })
        .with_children(|pips| {
            for badge in mana_badges {
                pips.spawn((
                    HandCardManaBadgeMarker,
                    Node {
                        padding: UiRect::axes(Val::Px(pad_x), Val::Px(pad_y)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(badge.bg),
                    BorderColor::all(badge.border),
                ))
                .with_children(|chip| {
                    spawn_label(chip, badge.label.clone(), font_size, badge.fg);
                });
            }
        });
}

fn spawn_card_art_window(
    frame: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    palette: &HandCardFramePalette,
    role_tag: &'static str,
    min_height: f32,
) {
    // Stylized miniature art-window built strictly from pure Bevy UI nodes (wasm32 + headless safe).
    frame
        .spawn((
            HandCardArtWindow,
            Node {
                width: Val::Percent(100.0),
                flex_grow: 1.0,
                min_height: Val::Px(min_height),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.0)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(palette.art_bands[0]),
            BorderColor::all(palette.pinline),
        ))
        .with_children(|art| {
            // Band 1: upper sky / atmosphere with thin top highlight strip.
            art.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(28.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexStart,
                    ..Default::default()
                },
                BackgroundColor(palette.art_bands[0]),
            ))
            .with_children(|sky| {
                sky.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(2.0),
                        ..Default::default()
                    },
                    BackgroundColor(scale_srgb(palette.art_accent, 0.72)),
                ));
            });

            // Band 2: horizon glow band with role-distinct geometric focal silhouette.
            art.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(22.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(3.0),
                    ..Default::default()
                },
                BackgroundColor(palette.art_bands[1]),
            ))
            .with_children(|horizon| match role_tag {
                "LAND" => {
                    horizon.spawn((
                        Node {
                            width: Val::Percent(40.0),
                            height: Val::Percent(64.0),
                            border: UiRect::all(Val::Px(1.0)),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_accent),
                        BorderColor::all(palette.pinline),
                    ));
                }
                "INST" => {
                    horizon.spawn((
                        Node {
                            width: Val::Percent(66.0),
                            height: Val::Percent(38.0),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_accent),
                    ));
                }
                "CMDR" => {
                    horizon.spawn((
                        Node {
                            width: Val::Percent(16.0),
                            height: Val::Percent(58.0),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_secondary),
                    ));
                    horizon.spawn((
                        Node {
                            width: Val::Percent(28.0),
                            height: Val::Percent(92.0),
                            border: UiRect::all(Val::Px(1.0)),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_accent),
                        BorderColor::all(palette.outer_border),
                    ));
                    horizon.spawn((
                        Node {
                            width: Val::Percent(16.0),
                            height: Val::Percent(58.0),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_secondary),
                    ));
                }
                _ if card.power.is_some() => {
                    horizon.spawn((
                        Node {
                            width: Val::Percent(14.0),
                            height: Val::Percent(52.0),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_secondary),
                    ));
                    horizon.spawn((
                        Node {
                            width: Val::Percent(22.0),
                            height: Val::Percent(88.0),
                            border: UiRect::all(Val::Px(1.0)),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_accent),
                        BorderColor::all(palette.pinline),
                    ));
                    horizon.spawn((
                        Node {
                            width: Val::Percent(14.0),
                            height: Val::Percent(52.0),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_secondary),
                    ));
                }
                _ => {
                    horizon.spawn((
                        Node {
                            width: Val::Percent(46.0),
                            height: Val::Percent(52.0),
                            border: UiRect::all(Val::Px(1.0)),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_accent),
                        BorderColor::all(palette.pinline),
                    ));
                }
            });

            // Band 3: midground stepped silhouettes.
            art.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(26.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::FlexEnd,
                    ..Default::default()
                },
                BackgroundColor(palette.art_bands[2]),
            ))
            .with_children(|mid| {
                mid.spawn((
                    Node {
                        width: Val::Percent(30.0),
                        height: Val::Percent(58.0),
                        ..Default::default()
                    },
                    BackgroundColor(palette.art_secondary),
                ));
                mid.spawn((
                    Node {
                        width: Val::Percent(24.0),
                        height: Val::Percent(76.0),
                        ..Default::default()
                    },
                    BackgroundColor(palette.art_secondary),
                ));
            });

            // Band 4: foreground base with crisp horizon rule.
            art.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(24.0),
                    border: UiRect::top(Val::Px(1.0)),
                    ..Default::default()
                },
                BackgroundColor(palette.art_bands[3]),
                BorderColor::all(scale_srgb(palette.art_accent, 0.65)),
            ));
        });
}

fn spawn_card_footer(
    frame: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    palette: &HandCardFramePalette,
    role_tag: &'static str,
    role_font_size: f32,
    pt_font_size: f32,
) {
    // Footer: type-role pill on left (`LAND`, `CAST`, `INST`, `CMDR`) + P/T badge on right.
    frame
        .spawn(Node {
            width: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            min_height: Val::Px(15.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(2.0),
            padding: UiRect::axes(Val::Px(2.0), Val::Px(1.0)),
            flex_shrink: 0.0,
            overflow: Overflow::clip(),
            ..Default::default()
        })
        .with_children(|ftr| {
            ftr.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(3.0), Val::Px(1.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                BackgroundColor(palette.role_badge_bg),
                BorderColor::all(palette.role_badge_border),
            ))
            .with_children(|pill| {
                spawn_label(pill, role_tag, role_font_size, palette.role_badge_text);
            });
            if let (Some(p), Some(t)) = (card.power, card.toughness) {
                ftr.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(3.5), Val::Px(1.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(palette.pt_bg),
                    BorderColor::all(palette.pinline),
                ))
                .with_children(|pt| {
                    spawn_label(pt, format!("{p}/{t}"), pt_font_size, palette.pt_text);
                });
            }
        });
}

#[allow(deprecated)]
fn spawn_mulligan_card(
    parent: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    is_selected_bottom: bool,
    is_coach_bottom: bool,
) {
    let selection = mulligan_card_selection_state(is_selected_bottom, is_coach_bottom);
    let role_tag = hand_card_role_tag(card);
    let palette = mulligan_card_frame_palette(card, selection);
    let mana_badges = parse_ascii_mana_badges(&card.mana_cost);
    let (status_text, status_fg, status_bg, status_border) = match selection {
        MulliganCardSelectionState::SelectedBottom => (
            "BOTTOM",
            COLOR_CRIMSON,
            Color::srgb(0.24, 0.06, 0.07),
            COLOR_CRIMSON,
        ),
        MulliganCardSelectionState::CoachBottom => (
            "COACH: BOTTOM",
            COLOR_AMBER,
            Color::srgb(0.24, 0.16, 0.04),
            COLOR_AMBER,
        ),
        MulliganCardSelectionState::Keep => (
            "KEEP",
            COLOR_EMERALD,
            Color::srgb(0.06, 0.19, 0.14),
            COLOR_EMERALD,
        ),
    };

    parent
        .spawn((
            ArenaButtonAction::ToggleMulliganBottom(card.object_id),
            Interaction::default(),
            ArenaButtonStyle {
                normal: palette.frame_body,
                hover: shift_srgb(palette.frame_body, 0.07),
                pressed: shift_srgb(palette.frame_body, 0.13),
            },
            Node {
                width: Val::Px(148.0),
                min_width: Val::Px(0.0),
                max_width: Val::Px(152.0),
                height: Val::Px(206.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                row_gap: Val::Px(3.0),
                padding: UiRect::all(Val::Px(3.0)),
                border: UiRect::all(Val::Px(palette.outer_border_px)),
                flex_shrink: 1.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(palette.frame_body),
            BorderColor::all(palette.outer_border),
        ))
        .with_children(|frame| {
            // Top luminous sheen bar (color-identity on KEEP, amber on COACH: BOTTOM, crimson on BOTTOM).
            frame.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(3.0),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                BackgroundColor(palette.top_sheen),
            ));

            // Header: color-identity title bar with wrapped card name + top-right ASCII mana badges.
            frame
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        min_height: Val::Px(26.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::FlexStart,
                        column_gap: Val::Px(3.0),
                        padding: UiRect::axes(Val::Px(3.5), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(palette.title_bar),
                    BorderColor::all(palette.pinline),
                ))
                .with_children(|hdr| {
                    hdr.spawn(Node {
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        min_width: Val::Px(0.0),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    })
                    .with_children(|name_box| {
                        spawn_label(name_box, card.name.clone(), 9.0, palette.title_text);
                    });

                    spawn_card_mana_badges(hdr, &mana_badges, 7.5, 1.5, 0.5, 42.0, FlexWrap::Wrap);
                });

            // Pure Bevy UI 4-band gradient art window matching G91.5 hand frames.
            spawn_card_art_window(frame, card, &palette, role_tag, 72.0);

            // Type-line bar directly under the art window.
            frame
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        min_height: Val::Px(18.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(3.5), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(palette.title_bar),
                    BorderColor::all(palette.pinline),
                ))
                .with_children(|type_bar| {
                    type_bar
                        .spawn(Node {
                            flex_grow: 1.0,
                            flex_shrink: 1.0,
                            min_width: Val::Px(0.0),
                            ..Default::default()
                        })
                        .with_children(|tb| {
                            spawn_label(tb, card.type_line.clone(), 8.0, palette.title_text);
                        });
                });

            // Footer: type-role pill (`LAND`, `CAST`, `INST`, `CMDR`) + optional P/T badge.
            spawn_card_footer(frame, card, &palette, role_tag, 8.0, 9.0);

            // Bottom selection status pill (`KEEP` / `COACH: BOTTOM` / `BOTTOM`).
            frame
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(status_bg),
                    BorderColor::all(status_border),
                ))
                .with_children(|pill| {
                    spawn_label(pill, status_text, 8.5, status_fg);
                });
        });
}

#[allow(deprecated)]
fn spawn_hand_card(
    parent: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    is_hovered: bool,
    layout: HandCardLayout,
    card_index: usize,
) {
    let is_land = is_card_land(card);
    let role_tag = hand_card_role_tag(card);
    let palette = hand_card_frame_palette(card, is_hovered);
    let mana_badges = parse_ascii_mana_badges(&card.mana_cost);
    let card_height = if is_hovered {
        layout.hovered_height_px
    } else {
        layout.base_height_px
    };
    let overlap_margin = if card_index > 0 && layout.card_gap_px < 0.0 {
        UiRect::left(Val::Px(layout.card_gap_px))
    } else {
        UiRect::ZERO
    };
    let mana_justify = if layout.card_gap_px < 0.0 {
        JustifyContent::FlexStart
    } else {
        JustifyContent::FlexEnd
    };

    parent
        .spawn((
            ArenaButtonAction::ClickHandCard {
                card_id: card.object_id,
                is_land,
            },
            Interaction::default(),
            ZIndex(if is_hovered { 20 } else { card_index as i32 }),
            ArenaButtonStyle {
                normal: palette.frame_body,
                hover: shift_srgb(palette.frame_body, 0.07),
                pressed: shift_srgb(palette.frame_body, 0.13),
            },
            Node {
                width: Val::Px(layout.card_width_px),
                min_width: Val::Px(0.0),
                max_width: Val::Px(layout.card_width_px.max(128.0)),
                height: Val::Px(card_height),
                margin: overlap_margin,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                row_gap: Val::Px(2.0),
                padding: UiRect::all(Val::Px(2.0)),
                border: UiRect::all(Val::Px(palette.outer_border_px)),
                flex_shrink: 1.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(palette.frame_body),
            BorderColor::all(palette.outer_border),
        ))
        .with_children(|frame| {
            // Top luminous sheen bar (bright when playable/hovered, subdued when dimmed).
            frame.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(2.0),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                BackgroundColor(palette.top_sheen),
            ));

            // Header: full-width color-identity title bar on top + compact horizontal ASCII mana strip
            // sub-row below (left-aligned when fanned so the overlapping neighbor never covers pips).
            frame
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        min_width: Val::Px(0.0),
                        min_height: Val::Px(18.0),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::FlexStart,
                        align_items: AlignItems::Stretch,
                        row_gap: Val::Px(1.0),
                        padding: UiRect::axes(Val::Px(2.0), Val::Px(1.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(palette.title_bar),
                    BorderColor::all(palette.pinline),
                ))
                .with_children(|hdr| {
                    hdr.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_shrink: 1.0,
                        min_width: Val::Px(0.0),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    })
                    .with_children(|name_box| {
                        spawn_label(
                            name_box,
                            card.name.clone(),
                            layout.title_font_px,
                            palette.title_text,
                        );
                    });

                    if !mana_badges.is_empty() {
                        hdr.spawn(Node {
                            width: Val::Percent(100.0),
                            min_width: Val::Px(0.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: mana_justify,
                            align_items: AlignItems::Center,
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        })
                        .with_children(|strip| {
                            spawn_card_mana_badges(
                                strip,
                                &mana_badges,
                                layout.mana_font_px,
                                1.0,
                                0.0,
                                100.0,
                                FlexWrap::NoWrap,
                            );
                        });
                    }
                });

            // Stylized miniature art-window built strictly from pure Bevy UI nodes (wasm32 + headless safe).
            spawn_card_art_window(frame, card, &palette, role_tag, 30.0);

            // Footer: type-role pill on left (`LAND`, `CAST`, `INST`, `CMDR`) + P/T badge on right.
            spawn_card_footer(frame, card, &palette, role_tag, 7.5, 8.5);
        });
}

#[allow(deprecated)]
fn spawn_mini_permanent(
    parent: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    is_valid_target: bool,
) {
    spawn_mini_permanent_with_autotap(parent, card, is_valid_target, false);
}

#[allow(deprecated)]
fn spawn_mini_permanent_with_autotap(
    parent: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    is_valid_target: bool,
    is_auto_tap: bool,
) {
    let border = if is_auto_tap {
        COLOR_GOLD
    } else if is_valid_target {
        COLOR_AMBER
    } else {
        match card.legality {
            LegalityStatus::LegalAttacker => COLOR_AMBER,
            LegalityStatus::LegalBlocker => COLOR_SAPPHIRE,
            _ if card.commander_tax > 0 => COLOR_GOLD,
            _ => COLOR_BORDER_MUTED,
        }
    };
    let bg = if card.tapped {
        COLOR_CARD_TAPPED
    } else {
        COLOR_CARD
    };
    let action = if is_valid_target {
        ArenaButtonAction::SelectTarget(card.object_id)
    } else {
        ArenaButtonAction::InspectCard(card.object_id)
    };
    parent
        .spawn((
            action,
            Interaction::default(),
            ArenaButtonStyle::from_base(bg),
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(if is_auto_tap { 2.5 } else { 1.5 })),
                ..Default::default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|p| {
            let suffix = if card.tapped {
                " [T]"
            } else if is_auto_tap {
                " [AUTO-TAP]"
            } else {
                ""
            };
            spawn_label(p, format!("{}{}", card.name, suffix), 10.0, COLOR_TEXT);
            if let (Some(pow), Some(tou)) = (card.power, card.toughness) {
                spawn_label(p, format!("{pow}/{tou}"), 10.0, COLOR_EMERALD);
            }
        });
}

#[allow(deprecated)]
fn spawn_token_cluster_badge(
    parent: &mut ChildSpawnerCommands,
    cluster: &TokenClusterView,
    expanded: bool,
) {
    parent
        .spawn((
            ArenaButtonAction::ToggleTokenCluster(cluster.cluster_id.clone()),
            Interaction::default(),
            ArenaButtonStyle::from_base(COLOR_PANEL_ALT),
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|p| {
            let badge = ef_gpu_ecs_swarms::SwarmVisualBadge::new(
                u64::from(cluster.count),
                (cluster.power, cluster.toughness),
            );
            let tapped_suffix = if cluster.tapped_count > 0 {
                format!(" [T:{}]", cluster.tapped_count)
            } else {
                String::new()
            };
            spawn_label(
                p,
                format!(
                    "{} {} [{}x]{}",
                    cluster.name, badge.formatted_badge, badge.display_instances, tapped_suffix
                ),
                10.0,
                COLOR_GOLD,
            );
            spawn_label(
                p,
                format!("{}/{}", badge.cr_613_stats.0, badge.cr_613_stats.1),
                10.0,
                COLOR_EMERALD,
            );
            if expanded {
                let sample_count = cluster.sample_object_ids.len();
                let remaining = cluster.count.saturating_sub(sample_count as u32);
                spawn_label(
                    p,
                    format!(
                        "IDs: {:?}{}",
                        cluster.sample_object_ids,
                        if remaining > 0 {
                            format!(" (+{remaining} more)")
                        } else {
                            String::new()
                        }
                    ),
                    9.0,
                    COLOR_TEXT_MUTED,
                );
            }
        });
}

fn spawn_match_summary(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    polish: &ArenaPolishResource,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(24.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|node| {
            if let Some(summary) = &session.gui.summary {
                let headline = if summary.winner_name == "Match Ongoing" {
                    "Eliminated - Match Ongoing".to_owned()
                } else {
                    format!(
                        "Victory: {} (Seat {})",
                        summary.winner_name,
                        u16::from(summary.winner_seat) + 1
                    )
                };
                spawn_label(node, headline, 26.0, COLOR_GOLD);
                spawn_label(
                    node,
                    format!("{}  |  {} Turns", summary.reason, summary.total_turns),
                    14.0,
                    COLOR_TEXT_MUTED,
                );
                for entry in &summary.standings {
                    spawn_label(
                        node,
                        format!(
                            "#{}: {} - Life {} | Cmd Dmg Dealt {}",
                            entry.rank,
                            entry.player_name,
                            entry.final_life,
                            entry.commander_damage_dealt
                        ),
                        13.0,
                        COLOR_TEXT,
                    );
                }
            } else {
                spawn_label(node, "Match Complete", 24.0, COLOR_GOLD);
            }

            node.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(12.0),
                ..Default::default()
            })
            .with_children(|row| {
                spawn_button(
                    row,
                    "Rematch",
                    ArenaButtonAction::Rematch,
                    COLOR_EMERALD,
                    COLOR_PANEL_ALT,
                );
                spawn_button(
                    row,
                    if polish.summary_replay_open {
                        "Hide Replay Theater"
                    } else {
                        "Watch Replay Theater"
                    },
                    ArenaButtonAction::PolishToggleSummaryReplay,
                    COLOR_SAPPHIRE,
                    COLOR_PANEL_ALT,
                );
                spawn_button(
                    row,
                    "Return to Menu",
                    ArenaButtonAction::ReturnToMenu,
                    COLOR_BORDER_MUTED,
                    COLOR_PANEL_ALT,
                );
            });

            if polish.summary_replay_open {
                spawn_replay_theater_panel(node, polish);
            }
        });
}

fn format_g143_hover_detail(hover: &GuiCardHoverSummary) -> String {
    let folded = hover.fit_summary.folded_reminders_ascii.len();
    let kw_count = hover.keyword_chain.len();
    let kw_suffix = if hover.chain_truncated_to_caps {
        "+"
    } else {
        ""
    };
    let pip_shapes: Vec<&str> = hover
        .fit_summary
        .pip_badges
        .iter()
        .take(5)
        .map(|b| b.shape_tag.as_str())
        .collect();
    if pip_shapes.is_empty() {
        format!("{folded} reminder(s) folded | {kw_count}{kw_suffix} kw")
    } else {
        format!(
            "[{}] | {folded} reminder(s) folded | {kw_count}{kw_suffix} kw",
            pip_shapes.join(" ")
        )
    }
}

/// Marker component tagging the Tabletop card hover mana/type/keywords readout label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardHoverSummaryReadoutMarker;

/// Formats a compact, pure-ASCII Tabletop card hover summary readout (`Card Hover: ...`)
/// including mana cost, type line, and up to four extracted keyword titles.
#[must_use]
pub fn format_card_hover_summary_readout(hover: &GuiCardHoverSummary) -> String {
    let mana = if hover.fit_summary.mana_cost_ascii.trim().is_empty() {
        "none"
    } else {
        hover.fit_summary.mana_cost_ascii.as_str()
    };
    let card_type = if hover.type_line_ascii.trim().is_empty() {
        "Card"
    } else {
        hover.type_line_ascii.as_str()
    };
    let kw_titles: Vec<String> = hover
        .keyword_chain
        .iter()
        .take(4)
        .map(|k| {
            k.title
                .chars()
                .filter(|c| c.is_ascii() && !c.is_ascii_control())
                .collect()
        })
        .filter(|s: &String| !s.is_empty())
        .collect();
    let keywords = if kw_titles.is_empty() {
        "none".to_owned()
    } else {
        kw_titles.join(", ")
    };
    format!("Card Hover: Mana {mana} | Type: {card_type} | Keywords: {keywords}")
}

fn spawn_g143_card_hover_banner(parent: &mut ChildSpawnerCommands, hover: &GuiCardHoverSummary) {
    parent
        .spawn((
            G143CardHoverBannerMarker,
            Node {
                max_width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(2.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_DRAWER),
            BorderColor::all(COLOR_TEAL),
        ))
        .with_children(|row| {
            let title = if hover.title_ascii.is_empty() {
                "Card"
            } else {
                hover.title_ascii.as_str()
            };
            spawn_label(row, format!("Hover: {title}"), 11.0, COLOR_GOLD);
            if !hover.type_line_ascii.is_empty() {
                spawn_label(row, hover.type_line_ascii.clone(), 10.0, COLOR_TEXT_MUTED);
            }
            spawn_label(row, format_g143_hover_detail(hover), 10.0, COLOR_TEAL);
            row.spawn((
                CardHoverSummaryReadoutMarker,
                Text::new(format_card_hover_summary_readout(hover)),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.0),
                    ..Default::default()
                },
                TextColor(COLOR_TEXT),
            ));
        });
}

fn spawn_lobby_rule0_panel(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    g143: Option<&G143AnalyticsHoverState>,
) {
    let lobby = &session.gui.lobby;
    let is_admin = lobby.local_is_host();
    let active = &session.active_ruleset;
    let draft = &session.rule0_draft;

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                row_gap: Val::Px(3.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(if is_admin { COLOR_GOLD } else { COLOR_TEAL }),
        ))
        .with_children(|panel| {
            let role_tag = if is_admin {
                "ADMIN EDIT"
            } else {
                "READ-ONLY (Host Controls Rule-0)"
            };
            spawn_label(
                panel,
                format!(
                    "Format: {}  |  Life: {}  |  Deck: {}{}  |  Copy Cap: {}  |  Color ID: {}  |  Banlist: {}  |  {}  |  [{role_tag}]",
                    active.ruleset.display_name,
                    active.ruleset.starting_life,
                    active.ruleset.deck_size.min_deck_size,
                    active
                        .ruleset
                        .deck_size
                        .max_deck_size
                        .map_or_else(|| "+".to_owned(), |m| format!("-{m}")),
                    active
                        .ruleset
                        .deck_size
                        .copy_limit
                        .map_or_else(|| "Unl".to_owned(), |c| c.to_string()),
                    if active.ruleset.commander.color_identity.enforce_color_identity {
                        "ON"
                    } else {
                        "OFF"
                    },
                    if active.banlist_disabled { "OFF" } else { "ON" },
                    decklist_visibility_badge(active.decklist_visibility),
                ),
                12.0,
                COLOR_TEXT,
            );

            if !active.rule0_diffs.is_empty() {
                let badges = active
                    .rule0_diffs
                    .iter()
                    .map(|d| d.summary.as_str())
                    .collect::<Vec<_>>()
                    .join("  |  ");
                spawn_label(
                    panel,
                    format!("Active Rule-0 Overrides: {badges}"),
                    11.0,
                    COLOR_TEAL,
                );
            }

            // Always-visible quick controls: Decklist Visibility [OPEN / CLOSED] + 1-click Ban Sol Ring preview.
            let vis_open = session.rule0_draft_decklist_visibility
                == ef_format_ruleset_engine::DecklistVisibility::Open;
            let sol_ring_banned = draft
                .house_banned_cards
                .iter()
                .any(|c| c.eq_ignore_ascii_case("Sol Ring"));
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                })
                .with_children(|quick| {
                    #[allow(deprecated)]
                    quick
                        .spawn((
                            LobbyVisibilityTogglePillMarker,
                            ArenaButtonAction::ToggleDecklistVisibility,
                            Interaction::default(),
                            ArenaButtonStyle::from_base(COLOR_CARD),
                            Node {
                                padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                flex_shrink: 0.0,
                                overflow: Overflow::clip(),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(if vis_open { COLOR_EMERALD } else { COLOR_TEAL }),
                        ))
                        .with_children(|b| {
                            spawn_label(
                                b,
                                if vis_open {
                                    "Decklists: [OPEN]"
                                } else {
                                    "Decklists: [CLOSED]"
                                },
                                10.5,
                                if vis_open { COLOR_EMERALD } else { COLOR_TEAL },
                            );
                        });
                    #[allow(deprecated)]
                    quick
                        .spawn((
                            Rule0BanSolRingPillMarker,
                            ArenaButtonAction::Rule0ToggleHouseBanCard("Sol Ring".to_owned()),
                            Interaction::default(),
                            ArenaButtonStyle::from_base(COLOR_CARD),
                            Node {
                                padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                flex_shrink: 0.0,
                                overflow: Overflow::clip(),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(if sol_ring_banned {
                                COLOR_CRIMSON
                            } else {
                                COLOR_AMBER
                            }),
                        ))
                        .with_children(|b| {
                            spawn_label(
                                b,
                                if sol_ring_banned {
                                    "Ban Sol Ring: ON"
                                } else {
                                    "Rule-0: Ban Sol Ring"
                                },
                                10.5,
                                if sol_ring_banned {
                                    COLOR_CRIMSON
                                } else {
                                    COLOR_AMBER
                                },
                            );
                        });
                });

            // Always-visible Rule-0 Banlist Preset Picker (Official / Casual No-Fast-Mana / Kitchen Unbanned)
            let preset_readout = format_rule0_banlist_preset_readout(session);
            panel
                .spawn((
                    Rule0BanlistPresetBarMarker,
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
                    BackgroundColor(COLOR_PANEL),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|preset_box| {
                    preset_box
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(6.0),
                            row_gap: Val::Px(3.0),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        })
                        .with_children(|prow| {
                            spawn_label(prow, "Banlist Presets:", 10.5, COLOR_GOLD);
                            for preset in Rule0BanlistPreset::ALL {
                                let active = match preset {
                                    Rule0BanlistPreset::KitchenUnbanned => draft.disable_banlist,
                                    Rule0BanlistPreset::CasualNoFastMana => {
                                        !draft.disable_banlist
                                            && !draft.house_banned_cards.is_empty()
                                    }
                                    Rule0BanlistPreset::OfficialCommander => {
                                        !draft.disable_banlist
                                            && draft.house_banned_cards.is_empty()
                                    }
                                };
                                let border = if active {
                                    COLOR_GOLD
                                } else {
                                    COLOR_BORDER_MUTED
                                };
                                let bg = if active { COLOR_CARD } else { COLOR_PANEL_ALT };
                                #[allow(deprecated)]
                                prow.spawn((
                                    Rule0BanlistPresetButtonMarker(preset),
                                    ArenaButtonAction::Rule0ApplyBanlistPreset(preset),
                                    Interaction::default(),
                                    ArenaButtonStyle::from_base(bg),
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
                                        preset.label(),
                                        10.0,
                                        if active { COLOR_GOLD } else { COLOR_TEXT },
                                    );
                                });
                            }
                        });
                    preset_box.spawn((
                        Rule0BanlistPresetReadoutMarker,
                        Text::new(preset_readout),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(10.0),
                            ..Default::default()
                        },
                        TextColor(COLOR_TEXT_MUTED),
                    ));
                });

            if let Some(state) = g143 {
                let (tag, status_color) = if state.rule0_diff.is_none() {
                    ("[INVALID DRAFT]", COLOR_CRIMSON)
                } else if state.starter_floor_safe {
                    ("[STARTERS SAFE]", COLOR_EMERALD)
                } else {
                    ("[CHECK STARTERS]", COLOR_AMBER)
                };
                let summary = if state.rule0_summary_line.is_empty() {
                    "No changes"
                } else {
                    state.rule0_summary_line.as_str()
                };
                panel
                    .spawn((
                        G143Rule0DiffBannerMarker,
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(8.0),
                            row_gap: Val::Px(2.0),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(status_color),
                    ))
                    .with_children(|row| {
                        spawn_label(row, format!("Rule-0 Diff: {summary}"), 11.0, COLOR_TEXT);
                        spawn_label(row, tag, 10.5, status_color);
                    });
            }

            if !session.rule0_panel_open {
                return;
            }

            if !is_admin {
                spawn_label(
                    panel,
                    format!(
                        "Viewing live ruleset hash {:#018x}. Only host seat {} may modify format or Rule-0 settings.",
                        active.effective_ruleset_hash, lobby.host_seat
                    ),
                    11.0,
                    COLOR_TEXT_MUTED,
                );
                return;
            }

            // Format Preset Selector
            spawn_label(panel, "Format Preset", 12.0, COLOR_GOLD);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for fmt in ef_format_ruleset_engine::FormatId::ALL {
                        let slug = fmt.slug();
                        let selected = draft.format_id == slug;
                        spawn_button(
                            row,
                            fmt.display_name(),
                            ArenaButtonAction::Rule0SelectFormat(slug.to_owned()),
                            if selected {
                                COLOR_EMERALD
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if selected { COLOR_PANEL_HOVER } else { COLOR_CARD },
                        );
                    }
                });

            // Rule-0 Toggle Knobs
            spawn_label(panel, "Rules", 11.0, COLOR_GOLD);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    let toggles = [
                        ("disable_banlist", "Disable Banlist", draft.disable_banlist),
                        ("enforce_color_identity", "Color Identity", draft.enforce_color_identity),
                        ("hybrid_either", "Hybrid Either", draft.hybrid_counts_as_either_color),
                        ("planeswalker_cmdr", "PW Cmdr", draft.allow_planeswalker_commander),
                        ("any_creature_cmdr", "Any Creature Cmdr", draft.allow_any_creature_commander),
                        ("free_tax", "Free Cmdr Tax", draft.free_commander_tax),
                    ];
                    for (key, label, on) in toggles {
                        spawn_button(
                            row,
                            format!("{label}: {}", if on { "ON" } else { "OFF" }),
                            ArenaButtonAction::Rule0TogglePolicy(key.to_owned()),
                            if on { COLOR_TEAL } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                    let vis_open = session.rule0_draft_decklist_visibility
                        == ef_format_ruleset_engine::DecklistVisibility::Open;
                    spawn_button(
                        row,
                        decklist_visibility_badge(session.rule0_draft_decklist_visibility),
                        ArenaButtonAction::Rule0TogglePolicy("decklist_visibility".to_owned()),
                        if vis_open {
                            COLOR_TEAL
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_CARD,
                    );
                });

            // Numeric Rule-0 Presets (Copy Limit, Deck Size, Starting Life, Max MV)
            spawn_label(panel, "Deck / Life / MV", 11.0, COLOR_GOLD);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for (lbl, limit) in [("Singleton (1)", Some(1)), ("4-of", Some(4)), ("Unl Copies", None)] {
                        let on = draft.copy_limit_override == limit;
                        spawn_button(
                            row,
                            lbl,
                            ArenaButtonAction::Rule0SetCopyLimit(limit),
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                    for (lbl, min, max) in [
                        ("50 Cards", 50, Some(50)),
                        ("60+ Cards", 60, None),
                        ("100 Cards", 100, Some(100)),
                    ] {
                        let on = draft.min_deck_size == min && draft.max_deck_size == max;
                        spawn_button(
                            row,
                            lbl,
                            ArenaButtonAction::Rule0SetDeckSize { min, max },
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                    for life in [20, 25, 40, 60] {
                        let on = draft.starting_life == life;
                        spawn_button(
                            row,
                            format!("{life} Life"),
                            ArenaButtonAction::Rule0SetStartingLife(life),
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                    for (lbl, cap) in [("Any MV", None), ("MV<=3", Some(3)), ("MV<=5", Some(5))] {
                        let on = draft.max_mana_value == cap;
                        spawn_button(
                            row,
                            lbl,
                            ArenaButtonAction::Rule0SetMaxMv(cap),
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                });

            // Quick Unban / House-Ban Iconic Card Toggles
            spawn_label(panel, "Card Overrides", 11.0, COLOR_GOLD);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for &card_name in QUICK_RULE0_CARDS {
                        let key = card_name.to_ascii_lowercase();
                        let unbanned = draft
                            .unbanned_cards
                            .iter()
                            .any(|c| c.eq_ignore_ascii_case(&key));
                        let banned = draft
                            .house_banned_cards
                            .iter()
                            .any(|c| c.eq_ignore_ascii_case(&key));
                        spawn_button(
                            row,
                            if unbanned {
                                format!("Unban ON: {card_name}")
                            } else {
                                format!("Unban {card_name}")
                            },
                            ArenaButtonAction::Rule0ToggleUnbanCard(card_name.to_owned()),
                            if unbanned { COLOR_TEAL } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                        spawn_button(
                            row,
                            if banned {
                                format!("Ban ON: {card_name}")
                            } else {
                                format!("Ban {card_name}")
                            },
                            ArenaButtonAction::Rule0ToggleHouseBanCard(card_name.to_owned()),
                            if banned { COLOR_CRIMSON } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                });

            // Apply Button
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_button(
                        row,
                        "Apply Ruleset",
                        ArenaButtonAction::Rule0Apply,
                        COLOR_EMERALD,
                        COLOR_PANEL_PRESSED,
                    );
                    spawn_label(
                        row,
                        format!("Draft: {}  |  Life: {}", draft.format_id, draft.starting_life),
                        11.0,
                        COLOR_TEXT_MUTED,
                    );
                });
        });
}

fn spawn_deckbuilder(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    polish: &ArenaPolishResource,
    suite: &ArenaFullSuiteResource,
    fg: &KineticForegroundState,
    g143: Option<&G143AnalyticsHoverState>,
) {
    let preset = fg.preset();
    let db = &session.deckbuilder;
    let deck_view = db.active_deck_view();
    let analytics = &db.analytics;
    let legality = &db.legality;
    let all_rows: Vec<_> = db
        .collection_rows()
        .into_iter()
        .filter(|card| match session.deckbuilder_kind_filter {
            DeckbuilderQuickKindFilter::All => true,
            DeckbuilderQuickKindFilter::Lands => {
                card.type_line.to_ascii_lowercase().contains("land")
            }
            DeckbuilderQuickKindFilter::Nonlands => {
                !card.type_line.to_ascii_lowercase().contains("land")
            }
        })
        .collect();
    const PAGE_SIZE: usize = 8;
    let total_pages = all_rows.len().div_ceil(PAGE_SIZE).max(1);
    let page = session.collection_page.min(total_pages - 1);
    let start = page * PAGE_SIZE;
    let visible_rows = &all_rows[start..all_rows.len().min(start + PAGE_SIZE)];

    parent
        .spawn((
            DeckbuilderRootMarker,
            KineticForegroundRootMarker,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                max_height: Val::Percent(100.0),
                min_height: Val::Px(0.0),
                flex_shrink: 1.0,
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|root| {
            spawn_kinetic_ghost_layer(root, KineticPanelRole::DeckbuilderHeader, "DECKBUILDER", fg);
            // --- Header & Actions ---
            root.spawn((
                KineticSkewedPanel::from_preset(KineticPanelRole::DeckbuilderHeader, &preset),
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(4.0),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
            ))
            .with_children(|bar| {
                spawn_kinetic_slash_plate(bar, KineticPanelRole::DeckbuilderHeader, fg, true);
                spawn_label(
                    bar,
                    format!(
                        "MTG Arena Deckbuilder - {} ({})  [{}]",
                        deck_view.deck_name,
                        deck_view.count_indicator.label,
                        db.format.display_name(),
                    ),
                    17.0,
                    COLOR_GOLD,
                );
                let pill_color = if legality.is_legal {
                    COLOR_EMERALD
                } else {
                    COLOR_CRIMSON
                };
                spawn_label(
                    bar,
                    if legality.is_legal {
                        "LEGAL".to_owned()
                    } else {
                        format!("{} ERROR(S)", legality.error_count)
                    },
                    13.0,
                    pill_color,
                );
                bar.spawn((
                    DeckbuilderFormatDeckPillMarker,
                    Node {
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_CARD),
                    BorderColor::all(COLOR_TEAL),
                ))
                .with_children(|pill| {
                    pill.spawn((
                        Text::new(format_deckbuilder_format_deck_pill(session)),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(10.5),
                            ..Default::default()
                        },
                        bevy::text::TextLayout::no_wrap(),
                        TextColor(COLOR_TEAL),
                    ));
                });
                spawn_kinetic_theme_controls(bar, fg);
                #[allow(deprecated)]
                bar.spawn((
                    LoadStarterPreconButtonMarker,
                    ArenaButtonAction::LoadStarterPrecon,
                    Interaction::default(),
                    ArenaButtonStyle::from_base(COLOR_PANEL_ALT),
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_TEAL),
                ))
                .with_children(|b| {
                    spawn_label(b, "Load Starter Precon", 11.0, COLOR_TEXT);
                });
                spawn_kinetic_button(
                    bar,
                    if session.show_mtga_box {
                        "Hide Import/Export"
                    } else {
                        "Import / Export"
                    },
                    ArenaButtonAction::ToggleMtgaBox,
                    COLOR_SAPPHIRE,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::ActionButton,
                    session.show_mtga_box,
                    -0.30,
                );
                spawn_kinetic_button(
                    bar,
                    "Save Deck",
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SaveCurrentDeck),
                    COLOR_GOLD,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::ActionButton,
                    false,
                    -0.10,
                );
                spawn_kinetic_button(
                    bar,
                    "Use in Lobby",
                    ArenaButtonAction::UseDeckInLobby,
                    COLOR_EMERALD,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::PrimaryCta,
                    true,
                    0.15,
                );
                spawn_kinetic_button(
                    bar,
                    "Back",
                    ArenaButtonAction::CloseDeckbuilder,
                    COLOR_BORDER_MUTED,
                    COLOR_PANEL_ALT,
                    fg,
                    KineticControlRole::ActionButton,
                    false,
                    0.40,
                );
            });

            // --- 3-Archetype Quick-Load Strip (Desktop parity with Browser WASM G144.60) ---
            root.spawn((
                DeckArchetypeStripMarker,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                    row_gap: Val::Px(4.0),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
                BorderColor::all(COLOR_BORDER_MUTED),
            ))
            .with_children(|strip| {
                strip
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(3.0),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    })
                    .with_children(|row| {
                        spawn_label(row, "3-Archetype Quick-Load", 11.0, COLOR_GOLD);
                        row.spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(1.5)),
                                border: UiRect::all(Val::Px(1.0)),
                                flex_shrink: 0.0,
                                overflow: Overflow::clip(),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(COLOR_EMERALD),
                        ))
                        .with_children(|pill| {
                            spawn_label(pill, "[STARTERS SAFE]", 9.5, COLOR_EMERALD);
                        });
                        for preset_entry in crate::ruleset_bridge::DECKBUILDER_ARCHETYPE_PRESETS {
                            let active = session.active_deck_archetype == Some(preset_entry.id);
                            let border = if active { COLOR_GOLD } else { COLOR_TEAL };
                            let base_bg = if active { COLOR_CARD } else { COLOR_PANEL };
                            #[allow(deprecated)]
                            row.spawn((
                                DeckArchetypeButtonMarker(preset_entry.id),
                                ArenaButtonAction::LoadDeckArchetype(preset_entry.id),
                                Interaction::default(),
                                ArenaButtonStyle::from_base(base_bg),
                                Node {
                                    padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    flex_shrink: 0.0,
                                    overflow: Overflow::clip(),
                                    ..Default::default()
                                },
                                BackgroundColor(base_bg),
                                BorderColor::all(border),
                            ))
                            .with_children(|b| {
                                spawn_label(
                                    b,
                                    preset_entry.label,
                                    10.0,
                                    if active { COLOR_GOLD } else { COLOR_TEXT },
                                );
                            });
                        }
                    });
                strip.spawn((
                    DeckArchetypeReadoutMarker,
                    Text::new(crate::ruleset_bridge::format_deck_archetype_readout(
                        session.active_deck_archetype,
                    )),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.0),
                        ..Default::default()
                    },
                    TextColor(COLOR_TEXT_MUTED),
                ));
            });

            // --- Deckbuilder Legality & Foil Tier Legend Strip ---
            root.spawn((
                DeckbuilderLegendStripMarker,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(3.0),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
                BorderColor::all(COLOR_BORDER_MUTED),
            ))
            .with_children(|legend| {
                spawn_label(legend, "Legend:", 10.0, COLOR_TEXT_MUTED);
                for (label, color) in [
                    ("[LEGAL]", COLOR_EMERALD),
                    ("[BANNED]", COLOR_BANNED_TEXT),
                    ("[RULE-0]", COLOR_AMBER),
                    ("[STARTERS SAFE]", COLOR_TEAL),
                    ("Foil: Standard / Prismatic / Flawless", COLOR_GOLD),
                ] {
                    legend
                        .spawn((
                            DeckbuilderLegendBadgeMarker,
                            Node {
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(1.5)),
                                border: UiRect::all(Val::Px(1.0)),
                                flex_shrink: 0.0,
                                overflow: Overflow::clip(),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(color),
                        ))
                        .with_children(|pill| {
                            spawn_label(pill, label, 9.5, color);
                        });
                }
            });

            // --- Deckbuilder Live Legality & Mana-Curve Quick-Status Line ---
            root.spawn((
                DeckbuilderQuickStatusStripMarker,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(2.0),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL_ALT),
                BorderColor::all(if legality.is_legal {
                    COLOR_EMERALD
                } else {
                    COLOR_CRIMSON
                }),
            ))
            .with_children(|status_row| {
                status_row.spawn((
                    DeckbuilderQuickStatusTextMarker,
                    Text::new(format_deckbuilder_quick_status_line(session, g143)),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.0),
                        ..Default::default()
                    },
                    TextColor(if legality.is_legal {
                        COLOR_EMERALD
                    } else {
                        COLOR_AMBER
                    }),
                ));
            });

            // --- Live Analytics Pips & Mana Curve Banner ---
            if let Some(state) = g143
                && (!state.pips_badge_summary.is_empty() || !state.mana_curve_summary.is_empty())
            {
                root.spawn((
                    G143DeckPipsBannerMarker,
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(10.0),
                        row_gap: Val::Px(2.0),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|strip| {
                    if !state.pips_badge_summary.is_empty() {
                        spawn_label(
                            strip,
                            format!("Pips: {}", state.pips_badge_summary),
                            10.5,
                            COLOR_GOLD,
                        );
                    }
                    if !state.mana_curve_summary.is_empty() {
                        spawn_label(
                            strip,
                            format!("Curve: {}", state.mana_curve_summary),
                            10.5,
                            COLOR_TEAL,
                        );
                    }
                });
            }

            // --- Format Picker Row ---
            root.spawn((
                KineticSkewedPanel::from_preset(KineticPanelRole::DeckbuilderFormatTabs, &preset),
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
            ))
            .with_children(|row| {
                spawn_kinetic_slash_plate(row, KineticPanelRole::DeckbuilderFormatTabs, fg, false);
                let fmt_count = DbFormatId::ALL.len().max(1);
                for (idx, fmt) in DbFormatId::ALL.into_iter().enumerate() {
                    let active = db.format == fmt;
                    let pan = ((idx as f32 / fmt_count as f32) * 2.0 - 1.0).clamp(-1.0, 1.0);
                    spawn_kinetic_button(
                        row,
                        fmt.display_name(),
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SelectFormat {
                            format: fmt,
                        }),
                        if active {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        if active {
                            COLOR_PANEL_HOVER
                        } else {
                            COLOR_CARD
                        },
                        fg,
                        KineticControlRole::FormatTab,
                        active,
                        pan,
                    );
                }
            });

            // --- Filter Bar (Search presets, Color Pips, Legality Pills, Sort) ---
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(5.0),
                row_gap: Val::Px(4.0),
                flex_shrink: 0.0,
                ..Default::default()
            })
            .with_children(|row| {
                for (lbl, color) in [
                    ("W", ManaColor::White),
                    ("U", ManaColor::Blue),
                    ("B", ManaColor::Black),
                    ("R", ManaColor::Red),
                    ("G", ManaColor::Green),
                ] {
                    let on = db.filter.color_pips.colors.contains(color);
                    spawn_button(
                        row,
                        lbl,
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ToggleColorPip {
                            color,
                        }),
                        if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                        COLOR_CARD,
                    );
                }
                spawn_button(
                    row,
                    "C",
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ToggleColorlessPip),
                    if db.filter.color_pips.colorless {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
                for (lbl, flt) in [
                    ("All", LegalityFilter::All),
                    ("Legal", LegalityFilter::LegalOnly),
                    ("Illegal", LegalityFilter::BannedOrIllegal),
                    ("Rule-0", LegalityFilter::Rule0Unbanned),
                ] {
                    let on = db.filter.legality == flt;
                    spawn_button(
                        row,
                        lbl,
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SetLegalityFilter {
                            filter: flt,
                        }),
                        if on { COLOR_TEAL } else { COLOR_BORDER_MUTED },
                        COLOR_CARD,
                    );
                }
                spawn_button(
                    row,
                    if db.filter.commander_only {
                        "Cmdr Only: ON"
                    } else {
                        "Cmdr Only"
                    },
                    ArenaButtonAction::DeckbuilderAction(
                        DeckbuilderInput::SetCommanderOnlyFilter {
                            enabled: !db.filter.commander_only,
                        },
                    ),
                    if db.filter.commander_only {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
                let next_sort = match db.filter.sort_by {
                    CollectionSort::ManaValue => CollectionSort::Name,
                    CollectionSort::Name => CollectionSort::Rarity,
                    CollectionSort::Rarity => CollectionSort::Color,
                    CollectionSort::Color => CollectionSort::ManaValue,
                };
                spawn_button(
                    row,
                    format!("Sort: {:?}", db.filter.sort_by),
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SetSortBy {
                        sort_by: next_sort,
                    }),
                    COLOR_SAPPHIRE,
                    COLOR_CARD,
                );
                for (lbl, q) in [
                    ("Find: Sol", "Sol"),
                    ("Find: Lotus", "Lotus"),
                    ("Find: Mana", "Mana"),
                ] {
                    spawn_button(
                        row,
                        lbl,
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SetSearchText {
                            text: q.to_owned(),
                        }),
                        COLOR_BORDER_MUTED,
                        COLOR_PANEL_ALT,
                    );
                }
                for (kind, lbl) in [
                    (DeckbuilderQuickKindFilter::Lands, "Lands"),
                    (DeckbuilderQuickKindFilter::Nonlands, "Nonlands"),
                ] {
                    let active = session.deckbuilder_kind_filter == kind;
                    let border = if active {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    };
                    let bg = if active { COLOR_CARD } else { COLOR_PANEL_ALT };
                    #[allow(deprecated)]
                    row.spawn((
                        DeckbuilderKindFilterChipMarker(kind),
                        ArenaButtonAction::DeckbuilderToggleKindFilter(kind),
                        Interaction::default(),
                        ArenaButtonStyle::from_base(bg),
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
                    .with_children(|chip| {
                        spawn_label(
                            chip,
                            lbl,
                            10.0,
                            if active { COLOR_GOLD } else { COLOR_TEXT },
                        );
                    });
                }
                if session.deckbuilder_kind_filter != DeckbuilderQuickKindFilter::All {
                    #[allow(deprecated)]
                    row.spawn((
                        DeckbuilderClearKindButtonMarker,
                        ArenaButtonAction::DeckbuilderToggleKindFilter(
                            DeckbuilderQuickKindFilter::All,
                        ),
                        Interaction::default(),
                        ArenaButtonStyle::from_base(COLOR_PANEL_ALT),
                        Node {
                            padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                            border: UiRect::all(Val::Px(1.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_PANEL_ALT),
                        BorderColor::all(COLOR_AMBER),
                    ))
                    .with_children(|btn| {
                        spawn_label(btn, "Clear Kind", 10.0, COLOR_AMBER);
                    });
                }
                #[allow(deprecated)]
                row.spawn((
                    DeckbuilderResetFiltersButtonMarker,
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ResetFilters),
                    Interaction::default(),
                    ArenaButtonStyle::from_base(COLOR_PANEL_ALT),
                    Node {
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|btn| {
                    spawn_label(btn, "Reset Filters", 10.0, COLOR_TEXT);
                });
            });

            // --- Optional Universal 13-Format Import/Export Panel ---
            if session.show_mtga_box {
                root.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        max_height: Val::Px(176.0),
                        flex_shrink: 0.0,
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(4.0),
                        border: UiRect::all(Val::Px(1.5)),
                        overflow: Overflow::scroll_y(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_SAPPHIRE),
                ))
                .with_children(|mtga| {
                    let detected_label = db.detected_import_format.map_or_else(
                        || "Detected: Auto".to_owned(),
                        |fmt| format!("Detected: {}", fmt.as_str()),
                    );
                    mtga.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(8.0),
                        ..Default::default()
                    })
                    .with_children(|hdr| {
                        spawn_label(
                            hdr,
                            "Universal Decklist Import / Export (13 Formats)",
                            12.0,
                            COLOR_SAPPHIRE,
                        );
                        spawn_label(hdr, detected_label, 11.0, COLOR_TEAL);
                    });
                    // Clickable export format selector pills
                    mtga.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(4.0),
                        row_gap: Val::Px(3.0),
                        align_items: AlignItems::Center,
                        ..Default::default()
                    })
                    .with_children(|pills| {
                        spawn_label(pills, "Export:", 10.5, COLOR_TEXT_MUTED);
                        for (lbl, fmt) in [
                            ("Moxfield", DecklistFormat::MoxfieldText),
                            ("Archidekt", DecklistFormat::ArchidektText),
                            ("MTGA", DecklistFormat::MtgaText),
                            ("MTGO .dek", DecklistFormat::MtgoDek),
                            ("EDHREC", DecklistFormat::EdhrecText),
                            ("Cockatrice .cod", DecklistFormat::CockatriceCod),
                            ("CSV", DecklistFormat::CsvGeneric),
                            ("JSON", DecklistFormat::MoxfieldJson),
                        ] {
                            let active = db.export_format == fmt;
                            spawn_button(
                                pills,
                                lbl,
                                ArenaButtonAction::DeckbuilderAction(
                                    DeckbuilderInput::SetExportFormat { format: fmt },
                                ),
                                if active {
                                    COLOR_EMERALD
                                } else {
                                    COLOR_BORDER_MUTED
                                },
                                if active {
                                    COLOR_PANEL_HOVER
                                } else {
                                    COLOR_CARD
                                },
                            );
                        }
                    });
                    if !db.import_warnings.is_empty() {
                        for warn in db.import_warnings.iter().take(4) {
                            spawn_label(mtga, format!("Warning: {warn}"), 10.0, COLOR_AMBER);
                        }
                        if db.import_warnings.len() > 4 {
                            spawn_label(
                                mtga,
                                format!("+{} more import warning(s)", db.import_warnings.len() - 4),
                                10.0,
                                COLOR_AMBER,
                            );
                        }
                    }
                    let preview_lines: String = session
                        .mtga_export_preview
                        .lines()
                        .take(6)
                        .collect::<Vec<_>>()
                        .join("  |  ");
                    spawn_label(
                        mtga,
                        format!("Preview ({}): {preview_lines}", db.export_format.as_str()),
                        10.0,
                        COLOR_TEXT_MUTED,
                    );
                    mtga.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..Default::default()
                    })
                    .with_children(|row| {
                        spawn_button(
                            row,
                            "Load Sample Commander",
                            ArenaButtonAction::LoadSampleMtgaBuffer,
                            COLOR_GOLD,
                            COLOR_CARD,
                        );
                        spawn_button(
                            row,
                            "Import Buffer",
                            ArenaButtonAction::ImportMtgaBuffer,
                            COLOR_EMERALD,
                            COLOR_CARD,
                        );
                        spawn_button(
                            row,
                            "Export Active Deck",
                            ArenaButtonAction::DeckbuilderAction(
                                DeckbuilderInput::ExportCurrentFormat,
                            ),
                            COLOR_SAPPHIRE,
                            COLOR_CARD,
                        );
                    });
                });
            }

            // --- Main Two-Column Area (Viewport-bounded Collection Browser + Scrollable Decklist) ---
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                flex_basis: Val::Px(0.0),
                min_height: Val::Px(0.0),
                min_width: Val::Px(0.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                overflow: Overflow::clip(),
                ..Default::default()
            })
            .with_children(|cols| {
                // LEFT: Scrollable Card Catalog / Collection Browser
                cols.spawn((
                    DeckbuilderCatalogColumnMarker,
                    Node {
                        flex_grow: 1.2,
                        flex_shrink: 1.0,
                        flex_basis: Val::Px(0.0),
                        height: Val::Percent(100.0),
                        max_height: Val::Percent(100.0),
                        min_height: Val::Px(0.0),
                        min_width: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(4.0),
                        border: UiRect::all(Val::Px(1.0)),
                        overflow: Overflow::scroll_y(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_BG),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|left| {
                    left.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..Default::default()
                    })
                    .with_children(|hdr| {
                        spawn_label(
                            hdr,
                            format!(
                                "Card Catalog - {} match(es)  (Page {}/{total_pages})",
                                all_rows.len(),
                                page + 1
                            ),
                            13.0,
                            COLOR_GOLD,
                        );
                        hdr.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(4.0),
                            ..Default::default()
                        })
                        .with_children(|pager| {
                            spawn_button(
                                pager,
                                "Prev",
                                ArenaButtonAction::DeckbuilderPage(-1),
                                COLOR_BORDER_MUTED,
                                COLOR_CARD,
                            );
                            spawn_button(
                                pager,
                                "Next",
                                ArenaButtonAction::DeckbuilderPage(1),
                                COLOR_BORDER_MUTED,
                                COLOR_CARD,
                            );
                        });
                    });

                    for card in visible_rows {
                        let badge_color = match card.badge_tone {
                            ef_arena_deckbuilder_ui::BadgeTone::Green => COLOR_EMERALD,
                            ef_arena_deckbuilder_ui::BadgeTone::Red => COLOR_BANNED_TEXT,
                            ef_arena_deckbuilder_ui::BadgeTone::Amber => COLOR_AMBER,
                            ef_arena_deckbuilder_ui::BadgeTone::Teal => COLOR_TEAL,
                        };
                        left.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                                column_gap: Val::Px(6.0),
                                border: UiRect::all(Val::Px(1.0)),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(badge_color),
                        ))
                        .with_children(|r| {
                            spawn_label(
                                r,
                                format!(
                                    "[{}] {}  ({})  MV {}  {}",
                                    card.badge.label(),
                                    card.name,
                                    card.color_identity_label,
                                    card.mana_value,
                                    if card.copies_in_deck > 0 {
                                        format!("x{}", card.copies_in_deck)
                                    } else {
                                        String::new()
                                    },
                                ),
                                11.0,
                                badge_color,
                            );
                            r.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(4.0),
                                ..Default::default()
                            })
                            .with_children(|btns| {
                                if card.can_be_commander {
                                    spawn_button(
                                        btns,
                                        "Cmdr",
                                        ArenaButtonAction::DeckbuilderAction(
                                            DeckbuilderInput::SetCommander {
                                                card_name: card.name.clone(),
                                            },
                                        ),
                                        COLOR_GOLD,
                                        COLOR_PANEL_ALT,
                                    );
                                }
                                spawn_button(
                                    btns,
                                    "+Main",
                                    ArenaButtonAction::DeckbuilderAction(
                                        DeckbuilderInput::AddCard {
                                            section: DeckPaneSection::Mainboard,
                                            card_name: card.name.clone(),
                                            quantity: 1,
                                        },
                                    ),
                                    COLOR_EMERALD,
                                    COLOR_PANEL_ALT,
                                );
                                spawn_button(
                                    btns,
                                    "+SB",
                                    ArenaButtonAction::DeckbuilderAction(
                                        DeckbuilderInput::AddCard {
                                            section: DeckPaneSection::Sideboard,
                                            card_name: card.name.clone(),
                                            quantity: 1,
                                        },
                                    ),
                                    COLOR_SAPPHIRE,
                                    COLOR_PANEL_ALT,
                                );
                            });
                        });
                    }
                });

                // RIGHT: Scrollable Active Decklist + Gold Commander Frame + Mini 6-Bar Curve + Diagnostics
                cols.spawn((
                    DeckbuilderDecklistColumnMarker,
                    Node {
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        flex_basis: Val::Px(0.0),
                        height: Val::Percent(100.0),
                        max_height: Val::Percent(100.0),
                        min_height: Val::Px(0.0),
                        min_width: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(6.0),
                        border: UiRect::all(Val::Px(1.0)),
                        overflow: Overflow::scroll_y(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_BG),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|right| {
                    // Gold-framed MTG Arena Brawl/Commander Card Frame Slot
                    let cmdr_label = deck_view
                        .commander
                        .as_ref()
                        .map_or_else(|| "No Commander Selected".to_owned(), |c| c.name.clone());
                    let cmdr_meta = deck_view.commander.as_ref().map(|c| {
                        format!(
                            "MV {}  |  {}  |  [{}]",
                            c.mana_value,
                            if c.type_line.is_empty() {
                                "Legendary"
                            } else {
                                &c.type_line
                            },
                            c.badge.label()
                        )
                    });
                    right
                        .spawn((
                            DeckbuilderCommanderFrameMarker,
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                                column_gap: Val::Px(8.0),
                                border: UiRect::all(Val::Px(2.0)),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_DECK_CMDR_BG),
                            BorderColor::all(COLOR_GOLD),
                        ))
                        .with_children(|frame| {
                            frame
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(2.0),
                                    flex_grow: 1.0,
                                    min_width: Val::Px(0.0),
                                    ..Default::default()
                                })
                                .with_children(|info| {
                                    spawn_label(info, "COMMANDER", 9.0, COLOR_AMBER);
                                    spawn_label(
                                        info,
                                        format!("Commander: {cmdr_label}"),
                                        12.5,
                                        COLOR_GOLD,
                                    );
                                    if let Some(meta) = cmdr_meta {
                                        spawn_label(info, meta, 10.0, COLOR_TEXT_MUTED);
                                    }
                                    if let Some(partner) = &deck_view.partner_commander {
                                        spawn_label(
                                            info,
                                            format!("Partner: {}", partner.name),
                                            10.5,
                                            COLOR_GOLD,
                                        );
                                    }
                                });
                            if deck_view.commander.is_some() {
                                spawn_button(
                                    frame,
                                    "Clear",
                                    ArenaButtonAction::DeckbuilderAction(
                                        DeckbuilderInput::ClearCommander,
                                    ),
                                    COLOR_BORDER_MUTED,
                                    COLOR_CARD,
                                );
                            }
                        });

                    // Compact Mini 6-Bar Mana Curve (0, 1, 2, 3, 4, 5+)
                    let curve_6: [u32; 6] = [
                        analytics.mana_curve[0],
                        analytics.mana_curve[1],
                        analytics.mana_curve[2],
                        analytics.mana_curve[3],
                        analytics.mana_curve[4],
                        analytics.mana_curve[5] + analytics.mana_curve[6] + analytics.mana_curve[7],
                    ];
                    let max_bucket = curve_6.iter().copied().max().unwrap_or(1).max(1);
                    right
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            flex_shrink: 0.0,
                            ..Default::default()
                        })
                        .with_children(|hdr| {
                            spawn_label(hdr, "Mana Curve", 11.5, COLOR_SAPPHIRE);
                            spawn_label(
                                hdr,
                                format!(
                                    "Main {} | SB {} | Avg MV {}",
                                    deck_view.count_indicator.mainboard,
                                    deck_view.count_indicator.sideboard,
                                    analytics.format_avg_mv(),
                                ),
                                10.0,
                                COLOR_TEXT_MUTED,
                            );
                        });
                    right
                        .spawn((
                            DeckbuilderMiniCurveMarker,
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Px(42.0),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::FlexEnd,
                                column_gap: Val::Px(4.0),
                                padding: UiRect::axes(Val::Px(4.0), Val::Px(3.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_PANEL_ALT),
                            BorderColor::all(COLOR_BORDER_MUTED),
                        ))
                        .with_children(|chart| {
                            for (idx, &count) in curve_6.iter().enumerate() {
                                let bar_h = 5.0 + (count as f32 / max_bucket as f32) * 20.0;
                                chart
                                    .spawn(Node {
                                        flex_grow: 1.0,
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Center,
                                        row_gap: Val::Px(1.0),
                                        ..Default::default()
                                    })
                                    .with_children(|col| {
                                        col.spawn((
                                            Node {
                                                width: Val::Percent(76.0),
                                                height: Val::Px(bar_h),
                                                ..Default::default()
                                            },
                                            BackgroundColor(if count > 0 {
                                                COLOR_ARENA_CTA_ORANGE
                                            } else {
                                                COLOR_BORDER_MUTED
                                            }),
                                        ));
                                        let lbl = if idx == 5 {
                                            format!("5+:{count}")
                                        } else {
                                            format!("{idx}:{count}")
                                        };
                                        spawn_label(col, lbl, 9.0, COLOR_TEXT_MUTED);
                                    });
                            }
                        });

                    // Compact CMC-grouped Mainboard Decklist Summary
                    let mut cmc_groups: [Vec<&ef_arena_deckbuilder_ui::DeckRowView>; 6] =
                        Default::default();
                    for entry in &deck_view.mainboard {
                        let bucket = (entry.mana_value as usize).min(5);
                        cmc_groups[bucket].push(entry);
                    }
                    let summary_parts: Vec<String> = cmc_groups
                        .iter()
                        .enumerate()
                        .map(|(idx, items)| {
                            let qty: u32 = items.iter().map(|e| e.quantity).sum();
                            if idx == 5 {
                                format!("5+:{qty}")
                            } else {
                                format!("{idx}:{qty}")
                            }
                        })
                        .collect();
                    spawn_label(
                        right,
                        format!("CMC Groups - {}", summary_parts.join(" | ")),
                        10.0,
                        COLOR_TEXT_MUTED,
                    );
                    let mut shown_entries = 0usize;
                    for (bucket, entries) in cmc_groups.iter().enumerate() {
                        if entries.is_empty() || shown_entries >= 10 {
                            continue;
                        }
                        let bucket_qty: u32 = entries.iter().map(|e| e.quantity).sum();
                        let hdr_text = if bucket == 5 {
                            format!("MV 5+ ({bucket_qty})")
                        } else {
                            format!("MV {bucket} ({bucket_qty})")
                        };
                        spawn_label(right, hdr_text, 9.5, COLOR_GOLD);
                        for entry in entries {
                            if shown_entries >= 10 {
                                break;
                            }
                            shown_entries += 1;
                            right
                                .spawn(Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                                    flex_shrink: 0.0,
                                    ..Default::default()
                                })
                                .with_children(|row| {
                                    spawn_label(
                                        row,
                                        format!(
                                            "{}x {} [{}]",
                                            entry.quantity,
                                            entry.name,
                                            entry.badge.label()
                                        ),
                                        10.5,
                                        if entry.badge.is_illegal() {
                                            COLOR_CRIMSON
                                        } else {
                                            COLOR_TEXT
                                        },
                                    );
                                    row.spawn(Node {
                                        flex_direction: FlexDirection::Row,
                                        column_gap: Val::Px(3.0),
                                        flex_shrink: 0.0,
                                        ..Default::default()
                                    })
                                    .with_children(|btns| {
                                        spawn_button(
                                            btns,
                                            "-",
                                            ArenaButtonAction::DeckbuilderAction(
                                                DeckbuilderInput::DecrementCard {
                                                    section: DeckPaneSection::Mainboard,
                                                    card_name: entry.name.clone(),
                                                },
                                            ),
                                            COLOR_BORDER_MUTED,
                                            COLOR_CARD,
                                        );
                                        spawn_button(
                                            btns,
                                            "+",
                                            ArenaButtonAction::DeckbuilderAction(
                                                DeckbuilderInput::IncrementCard {
                                                    section: DeckPaneSection::Mainboard,
                                                    card_name: entry.name.clone(),
                                                },
                                            ),
                                            COLOR_BORDER_MUTED,
                                            COLOR_CARD,
                                        );
                                    });
                                });
                        }
                    }
                    if deck_view.mainboard.len() > shown_entries {
                        spawn_label(
                            right,
                            format!(
                                "+{} more mainboard entries",
                                deck_view.mainboard.len() - shown_entries
                            ),
                            10.0,
                            COLOR_TEXT_MUTED,
                        );
                    }

                    // Clickable Legality Diagnostics
                    spawn_label(
                        right,
                        format!("Legality Diagnostics ({} issues)", legality.issues.len()),
                        12.0,
                        if legality.is_legal {
                            COLOR_EMERALD
                        } else {
                            COLOR_CRIMSON
                        },
                    );
                    for issue in legality.issues.iter().take(4) {
                        spawn_button(
                            right,
                            format!("[{}] {}", issue.badge.label(), issue.message),
                            ArenaButtonAction::DeckbuilderAction(
                                DeckbuilderInput::ClickDiagnosticIssue { issue_id: issue.id },
                            ),
                            if matches!(
                                issue.severity,
                                ef_arena_deckbuilder_ui::DiagnosticSeverity::Error
                            ) {
                                COLOR_CRIMSON
                            } else {
                                COLOR_TEAL
                            },
                            COLOR_CARD,
                        );
                    }

                    // Saved Decks Quick Load
                    if !db.saved_decks.decks.is_empty() {
                        spawn_label(right, "Saved Decks", 11.0, COLOR_GOLD);
                        right
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(4.0),
                                ..Default::default()
                            })
                            .with_children(|row| {
                                for saved in db.saved_decks.decks.values().take(4) {
                                    spawn_button(
                                        row,
                                        saved.name.clone(),
                                        ArenaButtonAction::DeckbuilderAction(
                                            DeckbuilderInput::LoadSavedDeck {
                                                deck_id: saved.id.clone(),
                                            },
                                        ),
                                        COLOR_GOLD,
                                        COLOR_PANEL_ALT,
                                    );
                                }
                            });
                    }

                    // G68 Deck Upgrade Advisor & Revision Diff Changelog
                    spawn_deck_upgrade_advisor_panel(right, polish);
                    // G73 Scryfall-Syntax Instant Search & Live Facet Counts
                    spawn_scryfall_search_panel(right, suite);
                });
            });
        });
}
