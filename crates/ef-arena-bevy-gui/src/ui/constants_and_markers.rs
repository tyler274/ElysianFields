//! Shared palette constants, marker components, action enums, formatters, and base UI spawn helpers.

#[allow(unused_imports)]
use super::deckbuilder::*;
#[allow(unused_imports)]
use super::imports::*;
#[allow(unused_imports)]
use super::lobby::*;
#[allow(unused_imports)]
use super::main_menu::*;
#[allow(unused_imports)]
use super::modals_and_settings::*;
#[allow(unused_imports)]
use super::tabletop_hud::*;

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

pub(super) fn spawn_keyart_banner_if_available<M: bevy::ecs::component::Component>(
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

#[cfg(feature = "native-window")]
pub(super) fn sanitize_default_font_text(text: String) -> String {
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

pub(super) fn spawn_toast_overlay(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
) {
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
pub(super) fn spawn_styled_button(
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
