//! Main menu screen layout, home navigation bar, full-width kinetic hero key-art banner,
//! primary action CTA bar, commander deck showcase, and progressive-disclosure mode hub drawers.

use bevy::ecs::name::Name;
use bevy::ui::{OverflowAxis, PositionType};

#[allow(unused_imports)]
use super::constants_and_markers::*;
#[allow(unused_imports)]
use super::deckbuilder::*;
#[allow(unused_imports)]
use super::imports::*;
#[allow(unused_imports)]
use super::lobby::*;
#[allow(unused_imports)]
use super::modals_and_settings::*;
#[allow(unused_imports)]
use super::tabletop_hud::*;

/// Height in logical pixels of the full-width kinetic hero showcase banner.
pub const MAIN_MENU_HERO_BANNER_HEIGHT_PX: f32 = 220.0;

/// Maximum width in logical pixels of the full-width kinetic hero showcase banner.
pub const MAIN_MENU_HERO_BANNER_MAX_WIDTH_PX: f32 = 1280.0;

/// Collapsed maximum height of the secondary mode hub drawer when no hub tab is active.
pub const MAIN_MENU_MODE_HUB_COLLAPSED_MAX_HEIGHT_PX: f32 = 132.0;

/// Collapsed maximum height of the expansion vault drawer when no pack filter is active.
pub const MAIN_MENU_EXPANSION_COLLAPSED_MAX_HEIGHT_PX: f32 = 168.0;

/// Marker component tagging the full-width kinetic hero showcase banner container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainMenuHeroBannerMarker;

/// Marker component tagging the primary launch CTA bar below the hero banner.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainMenuPrimaryCtaBarMarker;

/// Marker component tagging the 4-deck commander showcase shelf.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainMenuDeckSelectorSectionMarker;

/// Marker component tagging the progressive-disclosure drawer wrapping the All-Modes Hub.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainMenuModeHubDrawerMarker {
    /// `true` when an active hub tab has expanded this drawer to full height.
    pub expanded: bool,
}

/// Marker component tagging the progressive-disclosure drawer wrapping the Expansion Vault.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainMenuExpansionDrawerMarker {
    /// `true` when an active pack filter has expanded this drawer to full height.
    pub expanded: bool,
}

/// Spawns the full-width kinetic hero key-art backdrop filling the showcase banner.
fn spawn_full_width_hero_keyart(
    parent: &mut ChildSpawnerCommands,
    asset_server: Option<&bevy::asset::AssetServer>,
    rel_path: &'static str,
    border_color: Color,
) {
    #[cfg(feature = "native-window")]
    {
        if let Some(server) = asset_server {
            let disk_path = crate::plugin::resolve_assets_root_path().join(rel_path);
            if disk_path.is_file() {
                parent.spawn((
                    Name::new("main_menu_hero_keyart"),
                    MenuHeroKeyArtMarker,
                    bevy::ui::widget::ImageNode::new(server.load(rel_path)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BorderColor::all(border_color),
                ));
                return;
            }
        }
    }
    #[cfg(not(feature = "native-window"))]
    {
        let _ = (asset_server, rel_path, border_color);
    }
    parent.spawn((
        Name::new("main_menu_hero_backdrop"),
        MenuHeroKeyArtMarker,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            overflow: Overflow::clip(),
            ..Default::default()
        },
        BackgroundColor(Color::srgb(0.07, 0.10, 0.16)),
    ));
}

fn spawn_section_disclosure_header(
    parent: &mut ChildSpawnerCommands,
    name: &'static str,
    title: &'static str,
    status_hint: &'static str,
    accent: Color,
) {
    parent
        .spawn((
            Name::new(name),
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border: UiRect::bottom(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(Color::srgba(0.08, 0.10, 0.15, 0.92)),
            BorderColor::all(accent),
        ))
        .with_children(|hdr| {
            spawn_label(hdr, title, 11.5, accent);
            spawn_label(hdr, status_hint, 10.5, COLOR_TEXT_MUTED);
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_main_menu(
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
    let mode_hub_expanded = hub.active_tab != DesktopHubTab::None;
    let expansion_expanded = polish.selected_pack_filter.is_some();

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
                    row_gap: Val::Px(8.0),
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
                    overflow: Overflow::scroll_y(),
                    ..Default::default()
                })
                .with_children(|box_node| {
                    // Full-width kinetic hero key-art showcase banner (replaces compact stamp)
                    box_node
                        .spawn((
                            Name::new("main_menu_hero_banner"),
                            MainMenuHeroBannerMarker,
                            KineticSkewedPanel::from_preset(
                                KineticPanelRole::MainMenuShell,
                                &preset,
                            ),
                            Node {
                                position_type: PositionType::Relative,
                                width: Val::Percent(100.0),
                                max_width: Val::Px(MAIN_MENU_HERO_BANNER_MAX_WIDTH_PX),
                                height: Val::Px(MAIN_MENU_HERO_BANNER_HEIGHT_PX),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                overflow: Overflow::clip(),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                            BackgroundColor(Color::srgb(0.06, 0.08, 0.13)),
                            BorderColor::all(fg_colors.accent),
                        ))
                        .with_children(|hero| {
                            spawn_full_width_hero_keyart(
                                hero,
                                asset_server,
                                MENU_HERO_KEYART_ASSET_PATH,
                                fg_colors.accent,
                            );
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
                            // High-contrast scrim holding hero typographic hierarchy
                            hero.spawn((
                                Name::new("main_menu_hero_scrim"),
                                Node {
                                    position_type: PositionType::Relative,
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    row_gap: Val::Px(6.0),
                                    padding: UiRect::axes(Val::Px(24.0), Val::Px(14.0)),
                                    overflow: Overflow::clip(),
                                    ..Default::default()
                                },
                                BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.62)),
                            ))
                            .with_children(|scrim| {
                                spawn_label(
                                    scrim,
                                    "SEASON I  |  COMMANDER EDITION",
                                    10.5,
                                    COLOR_AMBER,
                                );
                                spawn_label(scrim, "ELYSIAN FIELDS", 32.0, fg_colors.ink);
                                spawn_label(
                                    scrim,
                                    "Elysian Fields - MTG Arena Commander",
                                    14.0,
                                    COLOR_TEXT,
                                );
                                spawn_kinetic_starburst_strip(scrim, fg);
                                spawn_kinetic_callout_rail(scrim, fg);
                            });
                        });

                    // Primary Action Launch Deck (prominent ember-orange primary CTA)
                    box_node
                        .spawn((
                            Name::new("main_menu_primary_cta_bar"),
                            MainMenuPrimaryCtaBarMarker,
                            Node {
                                width: Val::Percent(100.0),
                                max_width: Val::Px(MAIN_MENU_HERO_BANNER_MAX_WIDTH_PX),
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(10.0),
                                row_gap: Val::Px(6.0),
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                overflow: Overflow::clip(),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_PANEL_ALT),
                            BorderColor::all(COLOR_BORDER_MUTED),
                        ))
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
                                    padding: UiRect::axes(Val::Px(24.0), Val::Px(10.0)),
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
                                spawn_label(b, "Play Solo vs 3 Bots", 14.5, COLOR_TEXT);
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

                    // 4 HSR Commander Deck Selector (above the fold with primary CTAs)
                    box_node
                        .spawn((
                            Name::new("main_menu_deck_selector_section"),
                            MainMenuDeckSelectorSectionMarker,
                            Node {
                                width: Val::Percent(100.0),
                                max_width: Val::Px(MAIN_MENU_HERO_BANNER_MAX_WIDTH_PX),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                row_gap: Val::Px(6.0),
                                flex_shrink: 0.0,
                                overflow: Overflow::clip(),
                                ..Default::default()
                            },
                        ))
                        .with_children(|deck_section| {
                            spawn_label(deck_section, "Select Commander Deck", 13.5, COLOR_TEXT);
                            deck_section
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
                                        let selected =
                                            session.gui.join_form.selected_deck_id == deck.id;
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
                                                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                                                row_gap: Val::Px(1.5),
                                                border: UiRect::all(Val::Px(2.0)),
                                                flex_shrink: 0.0,
                                                overflow: Overflow::clip(),
                                                ..Default::default()
                                            },
                                            BackgroundColor(COLOR_CARD),
                                            BorderColor::all(border),
                                        ))
                                        .with_children(
                                            |card| {
                                                if selected {
                                                    spawn_kinetic_slash_plate(
                                                        card,
                                                        KineticPanelRole::MainMenuShell,
                                                        fg,
                                                        true,
                                                    );
                                                }
                                                spawn_label(
                                                    card,
                                                    deck.name.clone(),
                                                    13.0,
                                                    COLOR_GOLD,
                                                );
                                                spawn_label(
                                                    card,
                                                    deck.commander_name.clone(),
                                                    11.5,
                                                    COLOR_TEXT,
                                                );
                                                spawn_label(
                                                    card,
                                                    format!(
                                                        "{} - {}",
                                                        deck.color_identity, deck.archetype
                                                    ),
                                                    10.5,
                                                    if selected {
                                                        fg_colors.accent
                                                    } else {
                                                        COLOR_TEXT_MUTED
                                                    },
                                                );
                                            },
                                        );
                                    }
                                });
                        });

                    // Progressive-disclosure drawer: All Game Modes Hub + Smart HSR Bots
                    box_node
                        .spawn((
                            Name::new("main_menu_mode_hub_drawer"),
                            MainMenuModeHubDrawerMarker {
                                expanded: mode_hub_expanded,
                            },
                            Node {
                                width: Val::Percent(100.0),
                                max_width: Val::Px(MAIN_MENU_HERO_BANNER_MAX_WIDTH_PX),
                                max_height: if mode_hub_expanded {
                                    Val::Auto
                                } else {
                                    Val::Px(MAIN_MENU_MODE_HUB_COLLAPSED_MAX_HEIGHT_PX)
                                },
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(if mode_hub_expanded {
                                    1.5
                                } else {
                                    1.0
                                })),
                                flex_shrink: 0.0,
                                overflow: Overflow {
                                    x: OverflowAxis::Clip,
                                    y: OverflowAxis::Scroll,
                                },
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_PANEL_ALT),
                            BorderColor::all(if mode_hub_expanded {
                                fg_colors.accent
                            } else {
                                COLOR_BORDER_MUTED
                            }),
                        ))
                        .with_children(|drawer| {
                            spawn_section_disclosure_header(
                                drawer,
                                "main_menu_mode_hub_header",
                                "MORE MODES, WORKSHOP & SETTINGS",
                                if mode_hub_expanded {
                                    "Expanded - active hub panel"
                                } else {
                                    "Compact - select any mode tab to expand"
                                },
                                if mode_hub_expanded {
                                    fg_colors.accent
                                } else {
                                    COLOR_GOLD
                                },
                            );
                            spawn_all_modes_hub_bar(drawer, hub, fg);
                        });

                    // Progressive-disclosure drawer: 7 HSR Planetary Packs / 8 Commander Precons
                    box_node
                        .spawn((
                            Name::new("main_menu_expansion_drawer"),
                            MainMenuExpansionDrawerMarker {
                                expanded: expansion_expanded,
                            },
                            Node {
                                width: Val::Percent(100.0),
                                max_width: Val::Px(MAIN_MENU_HERO_BANNER_MAX_WIDTH_PX),
                                max_height: if expansion_expanded {
                                    Val::Auto
                                } else {
                                    Val::Px(MAIN_MENU_EXPANSION_COLLAPSED_MAX_HEIGHT_PX)
                                },
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(if expansion_expanded {
                                    1.5
                                } else {
                                    1.0
                                })),
                                flex_shrink: 0.0,
                                overflow: Overflow {
                                    x: OverflowAxis::Clip,
                                    y: OverflowAxis::Scroll,
                                },
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_PANEL_ALT),
                            BorderColor::all(if expansion_expanded {
                                COLOR_EMERALD
                            } else {
                                COLOR_BORDER_MUTED
                            }),
                        ))
                        .with_children(|drawer| {
                            spawn_section_disclosure_header(
                                drawer,
                                "main_menu_expansion_header",
                                "EXPANSION VAULT  |  7 PACKS & 8 PRECONS",
                                if expansion_expanded {
                                    "Filtered - showing selected set"
                                } else {
                                    "Compact - select a set chip to focus"
                                },
                                if expansion_expanded {
                                    COLOR_EMERALD
                                } else {
                                    COLOR_TEAL
                                },
                            );
                            spawn_expansion_packs_panel(drawer, polish);
                        });
                });
        });
}
