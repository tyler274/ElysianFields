//! Live tabletop HUD, hand card layout/palettes, card rendering, permanents, and hover banner.

#[allow(unused_imports)]
use super::constants_and_markers::*;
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

/// Marker component tagging a 4-player compass opponent HUD anchor pod (`Left=P2`, `Top=P3`, `Right=P4`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompassOpponentPodMarker(pub u8);

/// Cardinal compass anchor slot for an opponent HUD pod around the live battlefield.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpponentCompassSlot {
    /// Left edge (`seat % 4 == 1`, P2 / WEST).
    Left,
    /// Top centered edge (`seat % 4 == 2`, P3 / NORTH).
    Top,
    /// Right edge (`seat % 4 == 3`, P4 / EAST).
    Right,
    /// Local seat edge (`seat % 4 == 0`, P1 / SOUTH).
    Bottom,
}

/// Maps a 4-player table seat index relative to `local_seat` to its clockwise compass anchor.
#[must_use]
pub const fn opponent_compass_slot_for(seat: u8, local_seat: u8) -> OpponentCompassSlot {
    match ((seat % 4) + 4 - (local_seat % 4)) % 4 {
        1 => OpponentCompassSlot::Left,
        2 => OpponentCompassSlot::Top,
        3 => OpponentCompassSlot::Right,
        _ => OpponentCompassSlot::Bottom,
    }
}

/// Maps a 4-player table seat index (`0..=3`) relative to seat `0` to its cardinal compass HUD anchor.
#[must_use]
pub const fn opponent_compass_slot(seat: u8) -> OpponentCompassSlot {
    opponent_compass_slot_for(seat, 0)
}

/// Marker component tagging the MTG Arena right-side LIFO stack tray (expanded or collapsed).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopLiveStackTrayMarker;

/// Marker component tagging the crisp turn/phase/priority action banner above the battlefield.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopPriorityBannerMarker;

/// Marker component tagging the playability rim-glow container on each hand card.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandCardPlayabilityGlowMarker;

/// Marker component tagging the dedicated art thumbnail slot wrapping `HandCardArtWindow`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandCardArtThumbnailSlotMarker;

/// Formats a crisp pure-ASCII turn/priority action banner string for the live tabletop.
#[must_use]
pub fn format_priority_banner_text(
    combat_mode: CombatStepMode,
    is_selecting_target: bool,
    stack_non_empty: bool,
    priority_seat: u8,
    local_seat: u8,
    current_phase: PhaseStop,
) -> String {
    let phase = current_phase.short_label();
    if is_selecting_target {
        format!("SELECT TARGET [{phase}] - Click valid target (Esc cancels)")
    } else {
        match combat_mode {
            CombatStepMode::DeclareAttackers => {
                "DECLARE ATTACKERS - Choose defenders, then Confirm".to_owned()
            }
            CombatStepMode::DeclareBlockers => {
                "DECLARE BLOCKERS - Assign blocks, then Confirm".to_owned()
            }
            CombatStepMode::CombatDamage => {
                "COMBAT DAMAGE - Resolving damage assignments".to_owned()
            }
            CombatStepMode::None => {
                if priority_seat == local_seat {
                    if stack_non_empty {
                        format!("RESPOND OR RESOLVE [{phase}] - Play instant/ability or Pass")
                    } else {
                        format!("YOUR PRIORITY [{phase}] - Play a card or Pass")
                    }
                } else {
                    format!(
                        "WAITING FOR P{} [{phase}] - Opponents acting",
                        u16::from(priority_seat) + 1
                    )
                }
            }
        }
    }
}

fn spawn_compass_opponent_pod(
    parent: &mut ChildSpawnerCommands,
    opp: &ef_arena_gui_state::OpponentPanelView,
    local_seat: u8,
    compact_horizontal: bool,
) {
    let (compass_label, seat_accent) = match opponent_compass_slot_for(opp.seat, local_seat) {
        OpponentCompassSlot::Left => ("WEST", COLOR_EMERALD),
        OpponentCompassSlot::Top => ("NORTH", COLOR_GOLD),
        OpponentCompassSlot::Right => ("EAST", Color::srgb(0.82, 0.38, 0.62)),
        OpponentCompassSlot::Bottom => ("SOUTH", COLOR_SAPPHIRE),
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
    let cmd_dmg_total: u16 = opp
        .commander_damage_taken
        .values()
        .copied()
        .fold(0_u16, u16::saturating_add);
    parent
        .spawn((
            CompassOpponentPodMarker(opp.seat),
            Node {
                width: if compact_horizontal {
                    Val::Auto
                } else {
                    Val::Percent(100.0)
                },
                flex_direction: if compact_horizontal {
                    FlexDirection::Row
                } else {
                    FlexDirection::Column
                },
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(7.0), Val::Px(5.0)),
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(2.0),
                border: UiRect::all(Val::Px(1.5)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_DRAWER),
            BorderColor::all(ring_color),
        ))
        .with_children(|pod| {
            pod.spawn((
                Node {
                    width: Val::Px(26.0),
                    height: Val::Px(26.0),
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
                spawn_label(orb, opp.life.to_string(), 12.0, COLOR_GOLD);
            });
            spawn_label(
                pod,
                format!(
                    "{} P{} {}",
                    compass_label,
                    u16::from(opp.seat) + 1,
                    opp.player_name
                ),
                9.5,
                seat_accent,
            );
            spawn_label(
                pod,
                format!(
                    "H:{} L:{} GY:{} C:{}",
                    opp.hand_count, opp.library_count, opp.graveyard_count, cmd_dmg_total
                ),
                8.5,
                COLOR_TEXT_MUTED,
            );
        });
}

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
pub(super) fn spawn_compact_pill(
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
pub(super) fn spawn_live_tabletop(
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
            let left_opp = table.opponents.iter().find(|o| {
                opponent_compass_slot_for(o.seat, session.local_seat) == OpponentCompassSlot::Left
            });
            let top_opp = table.opponents.iter().find(|o| {
                opponent_compass_slot_for(o.seat, session.local_seat) == OpponentCompassSlot::Top
            });
            let right_opp = table.opponents.iter().find(|o| {
                opponent_compass_slot_for(o.seat, session.local_seat) == OpponentCompassSlot::Right
            });
            let stack_non_empty = !ux.stack_inspector.entries.is_empty();

            // Left Edge Compass Anchor (clockwise +1 from local seat)
            if let Some(opp) = left_opp {
                center_row
                    .spawn(Node {
                        width: Val::Px(134.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Stretch,
                        row_gap: Val::Px(6.0),
                        flex_shrink: 0.0,
                        ..Default::default()
                    })
                    .with_children(|left_col| {
                        spawn_compass_opponent_pod(left_col, opp, session.local_seat, false);
                    });
            }

            // Center Floating Area: Top Compass Anchor (P3 / NORTH) + Priority Banner + active strips/drawers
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
                    if let Some(opp) = top_opp {
                        float_area
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                flex_shrink: 0.0,
                                ..Default::default()
                            })
                            .with_children(|north_wrap| {
                                spawn_compass_opponent_pod(
                                    north_wrap,
                                    opp,
                                    session.local_seat,
                                    true,
                                );
                            });
                    }

                    let banner_text = format_priority_banner_text(
                        table.combat_mode,
                        targeting_ctx.is_some(),
                        stack_non_empty,
                        table.priority_seat,
                        session.local_seat,
                        table.current_phase,
                    );
                    let banner_color =
                        if targeting_ctx.is_some() || table.combat_mode != CombatStepMode::None {
                            COLOR_AMBER
                        } else if table.priority_seat == session.local_seat {
                            if stack_non_empty {
                                COLOR_SAPPHIRE
                            } else {
                                COLOR_GOLD
                            }
                        } else {
                            COLOR_BORDER_MUTED
                        };
                    float_area
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::Center,
                            flex_shrink: 0.0,
                            ..Default::default()
                        })
                        .with_children(|banner_wrap| {
                            banner_wrap
                                .spawn((
                                    TabletopPriorityBannerMarker,
                                    Node {
                                        padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                                        border: UiRect::all(Val::Px(1.5)),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_GLASS_DRAWER),
                                    BorderColor::all(banner_color),
                                ))
                                .with_children(|b| {
                                    spawn_label(b, banner_text, 10.5, banner_color);
                                });
                        });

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

            // Right Edge Floating Column: Right Compass Anchor (P4 / EAST) + LIFO Stack Tray + Optional Drawers
            let side_width =
                if stack_non_empty || hub.tabletop_inspector_open || hub.tabletop_log_open {
                    260.0
                } else {
                    148.0
                };
            center_row
                .spawn(Node {
                    width: Val::Px(side_width),
                    max_height: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Stretch,
                    row_gap: Val::Px(6.0),
                    flex_shrink: 0.0,
                    overflow: Overflow::scroll_y(),
                    ..Default::default()
                })
                .with_children(|right_col| {
                    if let Some(opp) = right_opp {
                        spawn_compass_opponent_pod(right_col, opp, session.local_seat, false);
                    }

                    // MTG Arena right-side LIFO stack tray (expanded when non-empty, compact collapsed when empty)
                    right_col
                        .spawn((
                            TabletopLiveStackTrayMarker,
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::axes(
                                    Val::Px(if stack_non_empty { 8.0 } else { 6.0 }),
                                    Val::Px(if stack_non_empty { 6.0 } else { 3.0 }),
                                ),
                                row_gap: Val::Px(4.0),
                                border: UiRect::all(Val::Px(if stack_non_empty {
                                    1.5
                                } else {
                                    1.0
                                })),
                                flex_shrink: 0.0,
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_GLASS_DRAWER),
                            BorderColor::all(if stack_non_empty {
                                COLOR_SAPPHIRE
                            } else {
                                COLOR_BORDER_MUTED
                            }),
                        ))
                        .with_children(|tray| {
                            if stack_non_empty {
                                let count = ux.stack_inspector.entries.len();
                                spawn_label(
                                    tray,
                                    format!("STACK LIFO ({count})"),
                                    10.5,
                                    COLOR_SAPPHIRE,
                                );
                                for (idx, entry) in ux.stack_inspector.entries.iter().enumerate() {
                                    let rank_tag = if entry.resolves_next || idx == 0 {
                                        "[TOP]".to_owned()
                                    } else {
                                        format!("[{}]", count.saturating_sub(idx))
                                    };
                                    tray.spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            padding: UiRect::axes(Val::Px(5.0), Val::Px(3.0)),
                                            flex_direction: FlexDirection::Row,
                                            justify_content: JustifyContent::SpaceBetween,
                                            align_items: AlignItems::Center,
                                            border: UiRect::all(Val::Px(1.0)),
                                            overflow: Overflow::clip(),
                                            ..Default::default()
                                        },
                                        BackgroundColor(if idx == 0 {
                                            COLOR_PANEL_ALT
                                        } else {
                                            COLOR_CARD
                                        }),
                                        BorderColor::all(if idx == 0 {
                                            COLOR_GOLD
                                        } else {
                                            COLOR_BORDER_MUTED
                                        }),
                                    ))
                                    .with_children(|row| {
                                        spawn_label(
                                            row,
                                            format!("{rank_tag} {}", entry.label),
                                            9.5,
                                            if idx == 0 { COLOR_GOLD } else { COLOR_TEXT },
                                        );
                                        spawn_label(
                                            row,
                                            format!("P{}", u16::from(entry.controller_seat) + 1),
                                            8.5,
                                            COLOR_TEXT_MUTED,
                                        );
                                    });
                                }
                                spawn_stack_and_priority_panel(tray, ux);
                            } else {
                                spawn_label(tray, "STACK [EMPTY]", 8.5, COLOR_TEXT_MUTED);
                            }
                        });

                    if hub.tabletop_inspector_open || hub.tabletop_log_open {
                        right_col
                            .spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::all(Val::Px(8.0)),
                                    row_gap: Val::Px(8.0),
                                    border: UiRect::all(Val::Px(1.5)),
                                    flex_shrink: 0.0,
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_GLASS_DRAWER),
                                BorderColor::all(COLOR_BORDER_MUTED),
                            ))
                            .with_children(|side| {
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
                });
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
pub(super) fn clamp_channel_finite(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(super) fn scale_srgb(color: Color, factor: f32) -> Color {
    let s = color.to_srgba();
    let safe_factor = if factor.is_finite() { factor } else { 1.0 };
    Color::srgb(
        clamp_channel_finite(s.red * safe_factor),
        clamp_channel_finite(s.green * safe_factor),
        clamp_channel_finite(s.blue * safe_factor),
    )
}

pub(super) fn shift_srgb(color: Color, delta: f32) -> Color {
    let s = color.to_srgba();
    let safe_delta = if delta.is_finite() { delta } else { 0.0 };
    Color::srgb(
        clamp_channel_finite(s.red + safe_delta),
        clamp_channel_finite(s.green + safe_delta),
        clamp_channel_finite(s.blue + safe_delta),
    )
}

pub(super) fn is_card_land(card: &GuiCardView) -> bool {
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

pub(super) fn spawn_card_mana_badges(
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

pub(super) fn spawn_card_art_window(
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

pub(super) fn spawn_card_footer(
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
pub(super) fn spawn_hand_card(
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
            HandCardPlayabilityGlowMarker,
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

            // Dedicated art thumbnail slot wrapping the pure-UI 4-band miniature art window.
            frame
                .spawn((
                    HandCardArtThumbnailSlotMarker,
                    Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(1.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(palette.frame_body),
                    BorderColor::all(
                        if is_hovered || !matches!(card.legality, LegalityStatus::NotPlayable) {
                            palette.top_sheen
                        } else {
                            palette.pinline
                        },
                    ),
                ))
                .with_children(|slot| {
                    spawn_card_art_window(slot, card, &palette, role_tag, 30.0);
                });

            // Footer: type-role pill on left (`LAND`, `CAST`, `INST`, `CMDR`) + P/T badge on right.
            spawn_card_footer(frame, card, &palette, role_tag, 7.5, 8.5);

            // Bottom playability rim sheen bar for instant peripheral readability.
            if is_hovered || !matches!(card.legality, LegalityStatus::NotPlayable) {
                frame.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(2.0),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(palette.top_sheen),
                ));
            }
        });
}

#[allow(deprecated)]
pub(super) fn spawn_mini_permanent(
    parent: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    is_valid_target: bool,
) {
    spawn_mini_permanent_with_autotap(parent, card, is_valid_target, false);
}

#[allow(deprecated)]
pub(super) fn spawn_mini_permanent_with_autotap(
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
pub(super) fn spawn_token_cluster_badge(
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

pub(super) fn format_g143_hover_detail(hover: &GuiCardHoverSummary) -> String {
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

pub(super) fn spawn_g143_card_hover_banner(
    parent: &mut ChildSpawnerCommands,
    hover: &GuiCardHoverSummary,
) {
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
