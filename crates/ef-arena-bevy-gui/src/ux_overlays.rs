//! Dedicated Server Lobby Browser and MTG Arena client UX overlays rendered in Bevy `0.20.1` UI.
//!
//! Renders pure projections of [`ef_arena_client_ux::ArenaClientUxState`] as interactive
//! dark-fantasy Bevy UI widgets (`Button` + `Interaction` + `ArenaButtonAction`).

use std::collections::{BTreeMap, HashSet};

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::system::{Query, ResMut};
use bevy::text::{TextColor, TextFont};
#[allow(deprecated)]
use bevy::ui::Interaction;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, JustifyContent, Node,
    Overflow, UiRect, Val,
};
use ef_arena_client_ux::{
    ArenaClientUxState, CardFaceView, CardTypeTab, CommandZoneDecision, DrawerZoneKind,
    FullControlHold, InspectedFace, LobbyRoomFormat, ManaPip, PriorityControlKind,
    PriorityYieldMode, RoomLifecycleStatus, SpectatorPolicy, TurnOwnership, ZoneSortOrder,
};
use ef_arena_gui_state::PhaseStop;
use ef_commander_dedicated_server::RoomStatus;
use ef_format_ruleset_engine::DecklistVisibility;

use crate::desktop_hub::{DesktopModeHubResource, spawn_rich_inspector_sections};
use crate::plugin::{ArenaClientUxResource, ArenaGuiSessionResource};
use crate::ruleset_bridge::decklist_visibility_badge;
use crate::ui::{
    ArenaButtonAction, ArenaButtonStyle, COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD,
    COLOR_CRIMSON, COLOR_EMERALD, COLOR_GOLD, COLOR_PANEL, COLOR_PANEL_ALT, COLOR_PANEL_HOVER,
    COLOR_PANEL_PRESSED, COLOR_SAPPHIRE, COLOR_TEAL, COLOR_TEXT, COLOR_TEXT_MUTED, spawn_button,
    spawn_label,
};

/// Maximum number of stepped stack edge layers rendered behind the front item.
pub const STACK_CASCADE_MAX_BACK_LAYERS: usize = 3;
/// Horizontal pixel offset per stepped stack edge behind the front card.
pub const STACK_CASCADE_STEP_PX: f32 = 4.0;
/// Maximum number of dark keyword callout cards shown beside a hovered card preview.
pub const MAX_KEYWORD_TOOLTIP_CARDS: usize = 6;
/// Cyan targeting arc accent used by the stepped stack cascade.
pub const COLOR_CYAN_TARGET_ARC: Color = Color::srgb(0.18, 0.86, 0.96);
/// Ember-orange accent matching MTG Arena primary CTAs and transform arrows.
pub const COLOR_EMBER_ORANGE: Color = Color::srgb(0.96, 0.46, 0.14);
/// Dark surface color for stacked keyword tooltip callout cards.
pub const COLOR_KEYWORD_CARD_BG: Color = Color::srgb(0.08, 0.09, 0.13);
/// Gold border/text accent for the active Saga chapter pip.
pub const COLOR_SAGA_ACTIVE_GOLD: Color = Color::srgb(0.95, 0.78, 0.30);
/// Shield background for the Planeswalker loyalty badge (`[LOY N]`).
pub const COLOR_LOYALTY_BADGE_BG: Color = Color::srgb(0.11, 0.10, 0.16);
/// Dark pill fill for the stack cascade count badge (`[N]`).
pub const COLOR_STACK_PILL_BG: Color = Color::srgb(0.05, 0.07, 0.11);

/// Marker on the root container of the right-side stepped Stack Cascade widget.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackCascadeRoot;

/// Marker on the dark pill stack count badge (`[N]`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackCascadeCountBadge(pub usize);

/// Marker on the stack cascade collapse/expand toggle button (`>` when expanded, `<` collapsed).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackCascadeToggleButton {
    /// True when the cascade was expanded at spawn time.
    pub expanded: bool,
}

/// Marker on each visible stack card layer in the stepped cascade (`rank == 1` resolves next).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackCascadeCardLayer {
    /// 1-based LIFO resolution rank.
    pub rank: usize,
    /// True for the frontmost card resolving next.
    pub is_top: bool,
}

/// Marker on each stepped decorative edge peeking behind the front stack card.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackCascadeBackEdge(pub usize);

/// Marker on the side-by-side DFC `"TRANSFORMS INTO"` hover preview container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DfcTransformPreviewRoot;

/// Marker on the `"TRANSFORMS INTO"` header bar above the dual-face preview.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DfcTransformHeader;

/// Marker on each individual face card inside the side-by-side DFC preview.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DfcFacePreviewCard {
    /// True for the back face, false for the front face.
    pub is_back: bool,
    /// True when this face matches `card_inspector.active_face`.
    pub is_active: bool,
}

/// Marker on the stacked dark keyword callout card container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DfcKeywordTooltipStack;

/// Marker on one dark keyword tooltip callout card.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct DfcKeywordTooltipCard(pub String);

/// Marker on the Saga chapter pip row (`[I] [II] [III]`, etc.).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SagaChapterPipRow {
    /// Current lore counters on the Saga.
    pub current_lore: u8,
    /// Total chapter pips rendered for the Saga.
    pub total_chapters: u8,
}

/// Marker on an individual Saga chapter pip pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SagaChapterPip {
    /// 1-based chapter numeral.
    pub chapter: u8,
    /// True when `current_lore == chapter`.
    pub active: bool,
    /// True when `current_lore > chapter`.
    pub completed: bool,
}

/// Marker on the Planeswalker loyalty badge (`[LOY N]`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaneswalkerLoyaltyBadge(pub i32);

/// Toggles the expanded/collapsed state of the right-side stepped Stack Cascade.
///
/// Returns the new `expanded` flag value.
#[must_use]
pub fn toggle_stack_cascade_expanded(ux: &mut ArenaClientUxState) -> bool {
    ux.stack_inspector.expanded = !ux.stack_inspector.expanded;
    ux.stack_inspector.expanded
}

/// Bevy system handling clicks on [`StackCascadeToggleButton`] to collapse or expand the stack.
#[allow(deprecated)]
pub fn ux_handle_stack_cascade_toggle(
    mut interactions: Query<
        (&StackCascadeToggleButton, &Interaction),
        bevy::ecs::query::Changed<Interaction>,
    >,
    mut ux: ResMut<ArenaClientUxResource>,
    mut session: ResMut<ArenaGuiSessionResource>,
) {
    let mut toggled = false;
    for (_btn, interaction) in &mut interactions {
        if *interaction == Interaction::Pressed {
            let _ = toggle_stack_cascade_expanded(&mut ux.0);
            toggled = true;
            break;
        }
    }
    if toggled {
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
}

/// Returns a concise pure-ASCII Comprehensive Rules gloss for common MTG keywords.
#[must_use]
pub fn keyword_tooltip_gloss(keyword: &str) -> &'static str {
    match keyword.trim().to_ascii_lowercase().as_str() {
        "flying" => "Can only be blocked by creatures with flying or reach.",
        "first strike" => "Deals combat damage before creatures without first strike.",
        "double strike" => "Deals both first-strike and regular combat damage.",
        "deathtouch" => "Any amount of damage it deals to a creature is lethal.",
        "lifelink" => {
            "Damage dealt by this source also causes its controller to gain that much life."
        }
        "vigilance" => "Attacking does not cause this creature to tap.",
        "trample" => "Excess combat damage over lethal blocking damage hits the defender.",
        "haste" => "Can attack and use tap abilities immediately when entering.",
        "hexproof" => "Cannot be the target of spells or abilities opponents control.",
        "indestructible" => "Cannot be destroyed by damage or effects that say destroy.",
        "menace" => "Cannot be blocked except by two or more creatures.",
        "reach" => "Can block creatures with flying.",
        "flash" => "May be cast any time you could cast an instant.",
        "defender" => "Cannot attack.",
        "shroud" => "Cannot be the target of any spells or abilities.",
        "ward" => "Opponents must pay the ward cost or their targeting spell/ability is countered.",
        "transform" => "Turns this double-faced permanent over to its other face (CR 712).",
        "saga" => "Gains a lore counter on entry and after your draw step (CR 714).",
        "loyalty" => {
            "Planeswalker counters spent or gained to activate loyalty abilities (CR 306)."
        }
        _ => "Keyword ability (see card rules text).",
    }
}

/// Converts a 1-based Saga chapter number (`1..=6`) into a pure-ASCII Roman numeral label.
#[must_use]
pub const fn roman_chapter_label(chapter: u8) -> &'static str {
    match chapter {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        _ => "?",
    }
}

/// Returns the total Saga chapter count (`1..=6`) when `type_line` indicates a Saga.
#[must_use]
pub fn parse_saga_chapter_count(type_line: &str, oracle_text: &str) -> Option<u8> {
    if !type_line.to_ascii_lowercase().contains("saga") {
        return None;
    }
    let mut max_chapter: u8 = 0;
    for raw_line in oracle_text.lines() {
        let mut rest = raw_line.trim();
        let mut line_max: u8 = 0;
        loop {
            let token_end = rest
                .find(|c: char| !matches!(c, 'I' | 'V' | 'X'))
                .unwrap_or(rest.len());
            if token_end == 0 {
                break;
            }
            let numeral = &rest[..token_end];
            let parsed = match numeral {
                "I" => Some(1),
                "II" => Some(2),
                "III" => Some(3),
                "IV" => Some(4),
                "V" => Some(5),
                "VI" => Some(6),
                _ => None,
            };
            let after = rest[token_end..].trim_start();
            if let Some(after_comma) = after.strip_prefix(',') {
                if let Some(ch) = parsed {
                    line_max = line_max.max(ch);
                }
                rest = after_comma.trim_start();
                continue;
            }
            let is_chapter_prefix = after.starts_with('-')
                || after.starts_with('\u{2014}')
                || after.starts_with('\u{2013}')
                || after.starts_with(':')
                || after.starts_with('[')
                || after.is_empty();
            if is_chapter_prefix && let Some(ch) = parsed {
                line_max = line_max.max(ch);
            }
            break;
        }
        max_chapter = max_chapter.max(line_max);
    }
    if max_chapter == 0 {
        Some(3)
    } else {
        Some(max_chapter)
    }
}

/// Reads the current Saga lore counter count case-insensitively from `counters`.
#[must_use]
pub fn saga_lore_count(counters: &BTreeMap<String, i32>) -> u8 {
    let raw = counters
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("lore"))
        .map_or(0, |(_, v)| *v);
    if raw <= 0 {
        0
    } else if raw >= i32::from(u8::MAX) {
        u8::MAX
    } else {
        u8::try_from(raw).unwrap_or(0)
    }
}

/// Resolves the live or starting loyalty value for a planeswalker card face.
#[must_use]
pub fn resolve_planeswalker_loyalty(
    type_line: &str,
    printed_loyalty: Option<i32>,
    counters: &BTreeMap<String, i32>,
) -> Option<i32> {
    if let Some((_, value)) = counters
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("loyalty"))
    {
        return Some(*value);
    }
    if let Some(loy) = printed_loyalty {
        return Some(loy);
    }
    let _ = type_line;
    None
}

fn collect_tooltip_keywords(
    active_face_keywords: &[String],
    secondary_face_keywords: Option<&[String]>,
) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let iter = active_face_keywords
        .iter()
        .chain(secondary_face_keywords.into_iter().flatten());
    for kw in iter {
        let trimmed = kw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(trimmed.to_owned());
            if out.len() >= MAX_KEYWORD_TOOLTIP_CARDS {
                break;
            }
        }
    }
    out
}

fn spawn_planeswalker_loyalty_badge(parent: &mut ChildSpawnerCommands, loyalty: i32) {
    parent
        .spawn((
            PlaneswalkerLoyaltyBadge(loyalty),
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                border: UiRect::all(Val::Px(1.5)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..Default::default()
            },
            BackgroundColor(COLOR_LOYALTY_BADGE_BG),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|badge| {
            badge.spawn((
                Text::new(format!("[LOY {loyalty}]")),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.0),
                    ..Default::default()
                },
                TextColor(COLOR_GOLD),
            ));
        });
}

fn spawn_saga_chapter_pips(
    parent: &mut ChildSpawnerCommands,
    total_chapters: u8,
    current_lore: u8,
) {
    parent
        .spawn((
            SagaChapterPipRow {
                current_lore,
                total_chapters,
            },
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(2.0),
                ..Default::default()
            },
        ))
        .with_children(|row| {
            spawn_label(
                row,
                format!("Saga Lore {current_lore}/{total_chapters}:"),
                9.0,
                COLOR_TEXT_MUTED,
            );
            for chapter in 1..=total_chapters {
                let active = current_lore == chapter;
                let completed = current_lore > chapter;
                let (border, bg, text_color) = if active {
                    (COLOR_SAGA_ACTIVE_GOLD, COLOR_CARD, COLOR_SAGA_ACTIVE_GOLD)
                } else if completed {
                    (COLOR_EMERALD, COLOR_PANEL_ALT, COLOR_EMERALD)
                } else {
                    (COLOR_BORDER_MUTED, COLOR_PANEL_ALT, COLOR_TEXT_MUTED)
                };
                row.spawn((
                    SagaChapterPip {
                        chapter,
                        active,
                        completed,
                    },
                    Node {
                        padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                        border: UiRect::all(Val::Px(if active { 1.5 } else { 1.0 })),
                        ..Default::default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(border),
                ))
                .with_children(|pip| {
                    pip.spawn((
                        Text::new(format!("[{}]", roman_chapter_label(chapter))),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(9.0),
                            ..Default::default()
                        },
                        TextColor(text_color),
                    ));
                });
            }
        });
}

fn spawn_dfc_face_preview_card(
    parent: &mut ChildSpawnerCommands,
    face: &CardFaceView,
    counters: &BTreeMap<String, i32>,
    is_back: bool,
    is_active: bool,
) {
    let border = if is_active {
        COLOR_GOLD
    } else if is_back {
        COLOR_EMBER_ORANGE
    } else {
        COLOR_BORDER_MUTED
    };
    parent
        .spawn((
            DfcFacePreviewCard { is_back, is_active },
            Node {
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(5.0)),
                row_gap: Val::Px(2.0),
                border: UiRect::all(Val::Px(if is_active { 1.5 } else { 1.0 })),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(border),
        ))
        .with_children(|box_node| {
            let role = if is_back { "BACK" } else { "FRONT" };
            spawn_label(
                box_node,
                format!("[{role}] {}", face.face_name),
                9.5,
                if is_active { COLOR_GOLD } else { COLOR_TEXT },
            );
            if !face.mana_cost.is_empty() {
                spawn_label(box_node, face.mana_cost.clone(), 8.5, COLOR_TEXT_MUTED);
            }
            spawn_label(box_node, face.type_line.clone(), 8.5, COLOR_TEXT_MUTED);
            if let (Some(p), Some(t)) = (face.power, face.toughness) {
                spawn_label(box_node, format!("P/T {p}/{t}"), 8.5, COLOR_EMERALD);
            } else if let Some(loy) =
                resolve_planeswalker_loyalty(&face.type_line, face.loyalty, counters)
            {
                spawn_label(box_node, format!("[LOY {loy}]"), 8.5, COLOR_GOLD);
            }
        });
}

fn spawn_dfc_transform_preview(
    parent: &mut ChildSpawnerCommands,
    front: &CardFaceView,
    back: &CardFaceView,
    counters: &BTreeMap<String, i32>,
    active_face: InspectedFace,
) {
    parent
        .spawn((
            DfcTransformPreviewRoot,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(5.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_EMBER_ORANGE),
        ))
        .with_children(|wrap| {
            wrap.spawn((
                DfcTransformHeader,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                    ..Default::default()
                },
                BackgroundColor(COLOR_KEYWORD_CARD_BG),
            ))
            .with_children(|hdr| {
                spawn_label(hdr, "TRANSFORMS INTO", 9.5, COLOR_EMBER_ORANGE);
                spawn_label(hdr, "Front -> Back", 8.5, COLOR_TEXT_MUTED);
            });

            wrap.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Stretch,
                column_gap: Val::Px(4.0),
                ..Default::default()
            })
            .with_children(|pair| {
                spawn_dfc_face_preview_card(
                    pair,
                    front,
                    counters,
                    false,
                    active_face == InspectedFace::Front,
                );
                pair.spawn(Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(1.0), Val::Px(0.0)),
                    ..Default::default()
                })
                .with_children(|arrow| {
                    spawn_label(arrow, "->", 11.0, COLOR_EMBER_ORANGE);
                });
                spawn_dfc_face_preview_card(
                    pair,
                    back,
                    counters,
                    true,
                    active_face == InspectedFace::Back,
                );
            });
        });
}

fn spawn_keyword_tooltip_stack(parent: &mut ChildSpawnerCommands, keywords: &[String]) {
    if keywords.is_empty() {
        return;
    }
    parent
        .spawn((
            DfcKeywordTooltipStack,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                ..Default::default()
            },
        ))
        .with_children(|stack| {
            for kw in keywords {
                stack
                    .spawn((
                        DfcKeywordTooltipCard(kw.clone()),
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                            row_gap: Val::Px(1.0),
                            border: UiRect::all(Val::Px(1.0)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_KEYWORD_CARD_BG),
                        BorderColor::all(COLOR_BORDER_MUTED),
                    ))
                    .with_children(|card| {
                        spawn_label(card, kw.clone(), 9.5, COLOR_TEAL);
                        spawn_label(card, keyword_tooltip_gloss(kw), 8.5, COLOR_TEXT_MUTED);
                    });
            }
        });
}

fn parse_hex_color(hex: &str) -> Color {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6
        && clean.is_ascii()
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        )
    {
        return Color::srgb_u8(r, g, b);
    }
    COLOR_SAPPHIRE
}

fn format_mana_pip(pip: &ManaPip) -> (String, Color) {
    match pip {
        ManaPip::White => ("W".to_owned(), Color::srgb(0.96, 0.94, 0.80)),
        ManaPip::Blue => ("U".to_owned(), COLOR_SAPPHIRE),
        ManaPip::Black => ("B".to_owned(), Color::srgb(0.68, 0.56, 0.80)),
        ManaPip::Red => ("R".to_owned(), COLOR_CRIMSON),
        ManaPip::Green => ("G".to_owned(), COLOR_EMERALD),
        ManaPip::Colorless => ("C".to_owned(), COLOR_TEXT_MUTED),
        ManaPip::Generic(n) => (n.to_string(), COLOR_TEXT_MUTED),
        ManaPip::Hybrid(a, b) => (format!("{a}/{b}"), COLOR_GOLD),
        ManaPip::Phyrexian(c) => (format!("{c}/P"), COLOR_AMBER),
        ManaPip::VariableX => ("X".to_owned(), COLOR_GOLD),
    }
}

/// Renders the Dedicated Server Lobby Browser overlay when `session.lobby_browser_open` is true.
pub(crate) fn spawn_lobby_browser_overlay(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    ux: &ArenaClientUxState,
) {
    let lb = &ux.lobby_browser;
    let status_label = if session.dedicated_connected {
        if session.dedicated_spectating {
            format!(
                "Connected (Spectating {})",
                session
                    .dedicated_room_id
                    .as_ref()
                    .map_or("room", |r| r.as_str())
            )
        } else if let Some(rid) = &session.dedicated_room_id {
            format!(
                "Connected | Room: {} | Seat {}",
                rid.as_str(),
                u16::from(session.local_seat) + 1
            )
        } else {
            "Connected (Browsing)".to_owned()
        }
    } else {
        "Disconnected".to_owned()
    };

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(2.0)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_SAPPHIRE),
        ))
        .with_children(|panel| {
            // Header + connection controls
            panel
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
                        format!("Dedicated Server Browser  |  {status_label}"),
                        16.0,
                        COLOR_GOLD,
                    );
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..Default::default()
                    })
                    .with_children(|btns| {
                        spawn_button(
                            btns,
                            "Close Browser",
                            ArenaButtonAction::CloseLobbyBrowser,
                            COLOR_BORDER_MUTED,
                            COLOR_PANEL_ALT,
                        );
                    });
                });

            // Address bar + Connect / Disconnect / Refresh / Create Room
            panel
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(4.0),
                        padding: UiRect::all(Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|bar| {
                    spawn_label(
                        bar,
                        format!("Server: {}", session.dedicated_server_addr),
                        12.0,
                        COLOR_TEXT,
                    );
                    if let Some(custom) = session.last_custom_deck_submitted.as_ref() {
                        let cname = custom.name.as_deref().unwrap_or("Imported Deck");
                        spawn_label(
                            bar,
                            format!(
                                "[Custom Deck: {cname} ({} cards)]",
                                custom.commander_count() + custom.mainboard_count()
                            ),
                            11.0,
                            COLOR_EMERALD,
                        );
                    }
                    if session.dedicated_connected {
                        spawn_button(
                            bar,
                            "Disconnect",
                            ArenaButtonAction::LobbyDisconnectServer,
                            COLOR_CRIMSON,
                            COLOR_PANEL,
                        );
                    } else {
                        spawn_button(
                            bar,
                            "Connect",
                            ArenaButtonAction::LobbyConnectServer,
                            COLOR_EMERALD,
                            COLOR_PANEL,
                        );
                    }
                    spawn_button(
                        bar,
                        "Refresh Rooms",
                        ArenaButtonAction::LobbyRefreshRooms,
                        COLOR_SAPPHIRE,
                        COLOR_PANEL,
                    );
                    spawn_button(
                        bar,
                        if lb.create_modal_open {
                            "Close Create Form"
                        } else {
                            "Create Room"
                        },
                        ArenaButtonAction::LobbyToggleCreateModal,
                        COLOR_GOLD,
                        COLOR_PANEL,
                    );
                });

            if let Some(err) = lb.last_error.as_deref() {
                spawn_label(panel, format!("Lobby Notice: {err}"), 11.0, COLOR_AMBER);
            }

            // Active dedicated room lobby controls when seated/spectating before match start
            if let Some(room_lobby) = session.dedicated_lobby.as_ref()
                && room_lobby.status == RoomStatus::Lobby
            {
                spawn_active_dedicated_room_panel(panel, session, room_lobby);
            }

            // Filter bar
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    align_items: AlignItems::Center,
                    ..Default::default()
                })
                .with_children(|filters| {
                    let all_active = lb.filter.format.is_none();
                    spawn_button(
                        filters,
                        "All Formats",
                        ArenaButtonAction::LobbyFilterFormat(None),
                        if all_active {
                            COLOR_GOLD
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_PANEL_ALT,
                    );
                    for fmt in [
                        LobbyRoomFormat::Commander,
                        LobbyRoomFormat::Brawl,
                        LobbyRoomFormat::Oathbreaker,
                    ] {
                        let active = lb.filter.format == Some(fmt);
                        spawn_button(
                            filters,
                            fmt.display_name(),
                            ArenaButtonAction::LobbyFilterFormat(Some(fmt)),
                            if active {
                                COLOR_GOLD
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            COLOR_PANEL_ALT,
                        );
                    }
                    spawn_button(
                        filters,
                        if lb.filter.open_seats_only {
                            "[x] Open Seats"
                        } else {
                            "[ ] Open Seats"
                        },
                        ArenaButtonAction::LobbyToggleFilterOpenSeats,
                        if lb.filter.open_seats_only {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        filters,
                        if lb.filter.spectatable_only {
                            "[x] Spectatable"
                        } else {
                            "[ ] Spectatable"
                        },
                        ArenaButtonAction::LobbyToggleFilterSpectatable,
                        if lb.filter.spectatable_only {
                            COLOR_TEAL
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        filters,
                        if lb.filter.public_only {
                            "[x] Public"
                        } else {
                            "[ ] Public"
                        },
                        ArenaButtonAction::LobbyToggleFilterPublic,
                        if lb.filter.public_only {
                            COLOR_SAPPHIRE
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        filters,
                        "Clear Filters",
                        ArenaButtonAction::LobbyClearFilters,
                        COLOR_BORDER_MUTED,
                        COLOR_PANEL_ALT,
                    );
                });

            // Create Room modal
            if lb.create_modal_open {
                let form = &lb.create_form;
                panel
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(Val::Px(8.0)),
                            row_gap: Val::Px(6.0),
                            border: UiRect::all(Val::Px(1.5)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(COLOR_GOLD),
                    ))
                    .with_children(|modal| {
                        spawn_label(
                            modal,
                            format!(
                                "Create Dedicated Room: '{}' | Format: {} | Seats: {} | Clock: {}s | Spectators: {}",
                                form.name,
                                form.format.display_name(),
                                form.max_seats,
                                form.chess_clock_secs,
                                if matches!(form.spectator_policy, SpectatorPolicy::Allowed) {
                                    "Yes"
                                } else {
                                    "No"
                                }
                            ),
                            12.0,
                            COLOR_GOLD,
                        );
                        modal
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(6.0),
                                ..Default::default()
                            })
                            .with_children(|row| {
                                for fmt in [
                                    LobbyRoomFormat::Commander,
                                    LobbyRoomFormat::Brawl,
                                    LobbyRoomFormat::Oathbreaker,
                                    LobbyRoomFormat::Sandbox,
                                ] {
                                    spawn_button(
                                        row,
                                        fmt.display_name(),
                                        ArenaButtonAction::LobbyCreateSetFormat(fmt),
                                        if form.format == fmt {
                                            COLOR_EMERALD
                                        } else {
                                            COLOR_BORDER_MUTED
                                        },
                                        COLOR_PANEL_ALT,
                                    );
                                }
                                spawn_button(
                                    row,
                                    "Toggle Spectators",
                                    ArenaButtonAction::LobbyCreateToggleSpectators,
                                    COLOR_TEAL,
                                    COLOR_PANEL_ALT,
                                );
                                spawn_button(
                                    row,
                                    "Confirm Create Room",
                                    ArenaButtonAction::LobbySubmitCreateRoom,
                                    COLOR_EMERALD,
                                    COLOR_PANEL_ALT,
                                );
                                spawn_button(
                                    row,
                                    "Cancel",
                                    ArenaButtonAction::LobbyToggleCreateModal,
                                    COLOR_BORDER_MUTED,
                                    COLOR_PANEL_ALT,
                                );
                            });
                    });
            }

            // Password prompt modal
            if let Some(prompt) = lb.password_prompt.as_ref() {
                panel
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            padding: UiRect::all(Val::Px(8.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(COLOR_AMBER),
                    ))
                    .with_children(|pw| {
                        let err_suffix = prompt
                            .error_message
                            .as_deref()
                            .map(|e| format!(" - {e}"))
                            .unwrap_or_default();
                        spawn_label(
                            pw,
                            format!(
                                "Password required for '{}' ({}){err_suffix}",
                                prompt.room_name, prompt.room_id
                            ),
                            12.0,
                            COLOR_AMBER,
                        );
                        pw.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(6.0),
                            ..Default::default()
                        })
                        .with_children(|btns| {
                            spawn_button(
                                btns,
                                "Submit Password",
                                ArenaButtonAction::LobbySubmitPassword,
                                COLOR_EMERALD,
                                COLOR_PANEL_ALT,
                            );
                            spawn_button(
                                btns,
                                "Cancel",
                                ArenaButtonAction::LobbyCancelPassword,
                                COLOR_BORDER_MUTED,
                                COLOR_PANEL_ALT,
                            );
                        });
                    });
            }

            // Room listing
            let filtered = lb.filtered_rooms();
            spawn_label(
                panel,
                format!("Rooms ({} shown / {} total)", filtered.len(), lb.rooms.len()),
                12.0,
                COLOR_TEXT_MUTED,
            );
            if filtered.is_empty() {
                spawn_label(
                    panel,
                    "No matching rooms yet. Connect and refresh, or create a room.",
                    12.0,
                    COLOR_TEXT_MUTED,
                );
            } else {
                for room in filtered.into_iter().take(8) {
                    let status_text = match room.status {
                        RoomLifecycleStatus::Waiting => "Lobby",
                        RoomLifecycleStatus::InProgress => "In Progress",
                        RoomLifecycleStatus::Finished => "Finished",
                    };
                    let lock_badge = if room.requires_password() {
                        " [Locked]"
                    } else {
                        ""
                    };
                    panel
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(if room.has_open_seat() {
                                COLOR_EMERALD
                            } else {
                                COLOR_BORDER_MUTED
                            }),
                        ))
                        .with_children(|row| {
                            spawn_label(
                                row,
                                format!(
                                    "{}{}  |  {}  |  Seats {}/{}  |  Spec {}  |  {}  |  {}s",
                                    room.name,
                                    lock_badge,
                                    room.format.display_name(),
                                    room.seated_count,
                                    room.max_seats,
                                    room.spectator_count,
                                    status_text,
                                    room.chess_clock_secs
                                ),
                                12.0,
                                COLOR_TEXT,
                            );
                            row.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(6.0),
                                ..Default::default()
                            })
                            .with_children(|btns| {
                                if room.has_open_seat() {
                                    spawn_button(
                                        btns,
                                        "Join",
                                        ArenaButtonAction::LobbyJoinRoom(room.room_id.clone()),
                                        COLOR_EMERALD,
                                        COLOR_PANEL_ALT,
                                    );
                                }
                                if room.is_spectatable() {
                                    spawn_button(
                                        btns,
                                        "Spectate",
                                        ArenaButtonAction::LobbySpectateRoom(room.room_id.clone()),
                                        COLOR_SAPPHIRE,
                                        COLOR_PANEL_ALT,
                                    );
                                }
                            });
                        });
                }
            }
        });
}

fn spawn_active_dedicated_room_panel(
    panel: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    lobby: &ef_commander_dedicated_server::RoomLobbySnapshot,
) {
    let is_admin = !session.dedicated_spectating && lobby.admin_seat == Some(session.local_seat);
    let my_ready = lobby
        .seats
        .iter()
        .find(|s| s.seat == session.local_seat)
        .is_some_and(|s| s.ready);

    panel
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|box_node| {
            let vis = lobby.effective_ruleset.decklist_visibility;
            let vis_badge = decklist_visibility_badge(vis);
            spawn_label(
                box_node,
                format!(
                    "Active Room: {} ({})  |  {} seat(s)  |  {} spectator(s)  |  {}",
                    lobby.name,
                    lobby.room_id.as_str(),
                    lobby.seats.len(),
                    lobby.spectators.len(),
                    vis_badge
                ),
                13.0,
                COLOR_GOLD,
            );
            if !lobby.rule0_diffs.is_empty() {
                let diff_text = lobby
                    .rule0_diffs
                    .iter()
                    .map(|d| d.summary.as_str())
                    .collect::<Vec<_>>()
                    .join("  |  ");
                spawn_label(
                    box_node,
                    format!("Rule-0 Diffs: {diff_text}"),
                    11.0,
                    COLOR_TEAL,
                );
            }
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|seats| {
                    for s in &lobby.seats {
                        let is_owner =
                            !session.dedicated_spectating && s.seat == session.local_seat;
                        let deck_badge = if !s.decklist_redacted
                            && (is_owner || vis == DecklistVisibility::Open)
                        {
                            s.custom_deck_name
                                .as_deref()
                                .unwrap_or_else(|| crate::adapter::deck_slug_for_gui(s.deck_id))
                        } else {
                            "hidden decklist"
                        };
                        let val_badge = if s.deck_validated { "valid" } else { "invalid" };
                        let tag = if s.is_admin {
                            " [ADMIN]"
                        } else if s.is_bot {
                            " [BOT]"
                        } else {
                            ""
                        };
                        let rdy = if s.ready { "READY" } else { "wait" };
                        spawn_label(
                            seats,
                            format!(
                                "P{} {}{tag} - {deck_badge} ({} cards, {val_badge}, {rdy})",
                                u16::from(s.seat) + 1,
                                s.player_name,
                                s.deck_card_count
                            ),
                            11.0,
                            if s.ready { COLOR_EMERALD } else { COLOR_TEXT },
                        );
                    }
                });
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|btns| {
                    if !session.dedicated_spectating {
                        spawn_button(
                            btns,
                            if my_ready { "Unready" } else { "Ready Up" },
                            ArenaButtonAction::LobbyToggleReady,
                            if my_ready { COLOR_AMBER } else { COLOR_EMERALD },
                            COLOR_PANEL,
                        );
                    }
                    if is_admin {
                        spawn_button(
                            btns,
                            vis_badge,
                            ArenaButtonAction::LobbyToggleDecklistVisibility,
                            if vis == DecklistVisibility::Open {
                                COLOR_TEAL
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            COLOR_PANEL,
                        );
                        spawn_button(
                            btns,
                            "Add Bot",
                            ArenaButtonAction::LobbyAddBot,
                            COLOR_SAPPHIRE,
                            COLOR_PANEL,
                        );
                        spawn_button(
                            btns,
                            "Start Match",
                            ArenaButtonAction::LobbyStartMatch,
                            COLOR_GOLD,
                            COLOR_PANEL,
                        );
                    }
                    spawn_button(
                        btns,
                        "Refresh Decklists",
                        ArenaButtonAction::LobbyRequestSeatDecklists,
                        COLOR_BORDER_MUTED,
                        COLOR_PANEL,
                    );
                    spawn_button(
                        btns,
                        "Leave Room",
                        ArenaButtonAction::LobbyLeaveRoom,
                        COLOR_CRIMSON,
                        COLOR_PANEL,
                    );
                });
        });
}

/// Renders the enhanced Dual-Track Phase Stops Bar (Own Turn vs Opponent Turn).
pub(crate) fn spawn_dual_phase_stops_row(
    parent: &mut ChildSpawnerCommands,
    ux: &ArenaClientUxState,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|row| {
            spawn_label(row, "Opp Stops:", 10.0, COLOR_TEXT_MUTED);
            for stop in PhaseStop::ALL {
                let enabled = ux.phase_stops.is_enabled(TurnOwnership::OpponentTurn, stop);
                spawn_button(
                    row,
                    stop.short_label(),
                    ArenaButtonAction::UxTogglePhaseStop {
                        owner: TurnOwnership::OpponentTurn,
                        stop,
                    },
                    if enabled {
                        COLOR_AMBER
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    if enabled { COLOR_CARD } else { COLOR_PANEL_ALT },
                );
            }
            spawn_label(row, "  Own:", 10.0, COLOR_TEXT_MUTED);
            for stop in PhaseStop::ALL {
                let enabled = ux.phase_stops.is_enabled(TurnOwnership::OwnTurn, stop);
                spawn_button(
                    row,
                    stop.short_label(),
                    ArenaButtonAction::UxTogglePhaseStop {
                        owner: TurnOwnership::OwnTurn,
                        stop,
                    },
                    if enabled {
                        COLOR_EMERALD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    if enabled { COLOR_CARD } else { COLOR_PANEL_ALT },
                );
            }
        });
}

/// Renders the right-side stepped LIFO Stack Cascade and F2 / F6 / Full-Control Priority Strip.
#[allow(deprecated)]
pub(crate) fn spawn_stack_and_priority_panel(
    parent: &mut ChildSpawnerCommands,
    ux: &ArenaClientUxState,
) {
    let stk_state = &ux.stack_inspector;
    let count = stk_state.entries.len();
    let expanded = stk_state.expanded;
    parent
        .spawn((
            StackCascadeRoot,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(5.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(if count == 0 {
                COLOR_BORDER_MUTED
            } else {
                COLOR_SAPPHIRE
            }),
        ))
        .with_children(|panel| {
            // Header + dark pill count badge [N] + collapse/expand toggle (> / <)
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(3.0),
                    ..Default::default()
                })
                .with_children(|hdr| {
                    spawn_label(
                        hdr,
                        if count == 0 {
                            "Stack (Empty)  |  Priority Strip".to_owned()
                        } else {
                            format!("LIFO Stack ({count} item(s) - top resolves next)")
                        },
                        12.0,
                        if count == 0 {
                            COLOR_TEXT_MUTED
                        } else {
                            COLOR_SAPPHIRE
                        },
                    );
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(4.0),
                        ..Default::default()
                    })
                    .with_children(|pills| {
                        // Dark pill count badge [N]
                        pills
                            .spawn((
                                StackCascadeCountBadge(count),
                                Node {
                                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_STACK_PILL_BG),
                                BorderColor::all(if count == 0 {
                                    COLOR_BORDER_MUTED
                                } else {
                                    COLOR_EMBER_ORANGE
                                }),
                            ))
                            .with_children(|badge| {
                                badge.spawn((
                                    Text::new(format!("[{count}]")),
                                    TextFont {
                                        font_size: bevy::text::FontSize::Px(10.0),
                                        ..Default::default()
                                    },
                                    TextColor(if count == 0 {
                                        COLOR_TEXT_MUTED
                                    } else {
                                        COLOR_TEXT
                                    }),
                                ));
                            });

                        // Collapse/expand toggle button (">" collapses, "<" expands)
                        let toggle_bg = COLOR_STACK_PILL_BG;
                        pills
                            .spawn((
                                StackCascadeToggleButton { expanded },
                                Interaction::default(),
                                ArenaButtonStyle {
                                    normal: toggle_bg,
                                    hover: COLOR_PANEL_HOVER,
                                    pressed: COLOR_PANEL_PRESSED,
                                },
                                Node {
                                    padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..Default::default()
                                },
                                BackgroundColor(toggle_bg),
                                BorderColor::all(COLOR_SAPPHIRE),
                            ))
                            .with_children(|btn| {
                                spawn_label(
                                    btn,
                                    if expanded { ">" } else { "<" },
                                    11.0,
                                    COLOR_SAPPHIRE,
                                );
                            });
                    });
                });

            // Priority yield & full-control status row
            spawn_label(
                panel,
                format!(
                    "{}  |  {}",
                    stk_state.yield_mode.badge_label(),
                    stk_state.full_control.badge_label()
                ),
                10.0,
                if stk_state.full_control.is_active() {
                    COLOR_AMBER
                } else if stk_state.yield_mode != PriorityYieldMode::None {
                    COLOR_TEAL
                } else {
                    COLOR_TEXT_MUTED
                },
            );

            // Stepped Stack Cascade (hidden when collapsed)
            if expanded && count > 0 {
                // Top-most next-to-resolve item in front with cyan target arc badge
                if let Some(top) = stk_state.entries.first() {
                    let seat_color = parse_hex_color(&top.controller_color_hex);
                    panel
                        .spawn((
                            StackCascadeCardLayer {
                                rank: top.rank,
                                is_top: true,
                            },
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::all(Val::Px(6.0)),
                                row_gap: Val::Px(3.0),
                                border: UiRect::all(Val::Px(1.5)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(seat_color),
                        ))
                        .with_children(|card| {
                            let targets = if top.target_links.is_empty() {
                                String::new()
                            } else {
                                let joined: Vec<&str> = top
                                    .target_links
                                    .iter()
                                    .map(|t| t.target_label.as_str())
                                    .collect();
                                format!(" -> {}", joined.join(", "))
                            };
                            spawn_label(
                                card,
                                format!(
                                    "[TOP{}] [{} / {}] {} (P{}){targets}",
                                    top.rank,
                                    top.kind_label,
                                    top.controller_color_name,
                                    top.label,
                                    u16::from(top.controller_seat) + 1
                                ),
                                11.0,
                                seat_color,
                            );
                            if !top.mana_cost.is_empty() || !top.oracle_preview.is_empty() {
                                let detail = if top.mana_cost.is_empty() {
                                    top.oracle_preview.clone()
                                } else if top.oracle_preview.is_empty() {
                                    top.mana_cost.clone()
                                } else {
                                    format!("{}  {}", top.mana_cost, top.oracle_preview)
                                };
                                spawn_label(card, detail, 9.5, COLOR_TEXT_MUTED);
                            }
                            if !top.target_links.is_empty() {
                                let arc_targets: Vec<&str> = top
                                    .target_links
                                    .iter()
                                    .map(|t| t.target_label.as_str())
                                    .collect();
                                spawn_label(
                                    card,
                                    format!("ARC -> {}", arc_targets.join(", ")),
                                    9.5,
                                    COLOR_CYAN_TARGET_ARC,
                                );
                            }
                        });
                }

                // Stepped stack edge cards peeking behind the front item
                let back_count = count.saturating_sub(1).min(STACK_CASCADE_MAX_BACK_LAYERS);
                for (offset, item) in stk_state
                    .entries
                    .iter()
                    .skip(1)
                    .take(back_count)
                    .enumerate()
                {
                    let depth = offset + 1;
                    let step_px =
                        STACK_CASCADE_STEP_PX * f32::from(u8::try_from(depth).unwrap_or(1));
                    let seat_color = parse_hex_color(&item.controller_color_hex);
                    let targets = if item.target_links.is_empty() {
                        String::new()
                    } else {
                        let joined: Vec<&str> = item
                            .target_links
                            .iter()
                            .map(|t| t.target_label.as_str())
                            .collect();
                        format!(" -> {}", joined.join(", "))
                    };
                    panel
                        .spawn((
                            StackCascadeBackEdge(depth),
                            StackCascadeCardLayer {
                                rank: item.rank,
                                is_top: false,
                            },
                            Node {
                                width: Val::Percent(100.0),
                                margin: UiRect {
                                    left: Val::Px(step_px),
                                    top: Val::Px(1.0),
                                    ..Default::default()
                                },
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                                border: UiRect {
                                    left: Val::Px(3.0),
                                    right: Val::Px(1.0),
                                    top: Val::Px(1.0),
                                    bottom: Val::Px(1.0),
                                },
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_KEYWORD_CARD_BG),
                            BorderColor::all(seat_color),
                        ))
                        .with_children(|edge| {
                            spawn_label(
                                edge,
                                format!(
                                    "[#{}] [{} / {}] {} (P{}){targets}",
                                    item.rank,
                                    item.kind_label,
                                    item.controller_color_name,
                                    item.label,
                                    u16::from(item.controller_seat) + 1
                                ),
                                10.0,
                                seat_color,
                            );
                        });
                }

                // Overflow entries beyond the capped stepped edges remain readable
                for item in stk_state
                    .entries
                    .iter()
                    .skip(1 + STACK_CASCADE_MAX_BACK_LAYERS)
                {
                    let seat_color = parse_hex_color(&item.controller_color_hex);
                    let targets = if item.target_links.is_empty() {
                        String::new()
                    } else {
                        let joined: Vec<&str> = item
                            .target_links
                            .iter()
                            .map(|t| t.target_label.as_str())
                            .collect();
                        format!(" -> {}", joined.join(", "))
                    };
                    panel
                        .spawn((
                            StackCascadeCardLayer {
                                rank: item.rank,
                                is_top: false,
                            },
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                ..Default::default()
                            },
                        ))
                        .with_children(|row| {
                            spawn_label(
                                row,
                                format!(
                                    "[#{}] [{} / {}] {} (P{}){targets}",
                                    item.rank,
                                    item.kind_label,
                                    item.controller_color_name,
                                    item.label,
                                    u16::from(item.controller_seat) + 1
                                ),
                                10.0,
                                seat_color,
                            );
                        });
                }
            } else if !expanded
                && count > 0
                && let Some(top) = stk_state.entries.first()
            {
                spawn_label(
                    panel,
                    format!("Collapsed ({count}): Next -> {}", top.label),
                    10.0,
                    COLOR_TEXT_MUTED,
                );
            }

            // Priority Control Buttons (always clickable for F2/F6/Full Control testing & live play)
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    let f2_active = stk_state.yield_mode == PriorityYieldMode::AutoPassStackF2;
                    let f6_active =
                        stk_state.yield_mode == PriorityYieldMode::AutoPassUntilEndStepF6;
                    let fc_active = stk_state.full_control != FullControlHold::Off;
                    let buttons = [
                        (
                            "Respond",
                            PriorityControlKind::Respond,
                            COLOR_SAPPHIRE,
                            false,
                        ),
                        (
                            "Resolve Top",
                            PriorityControlKind::ResolveTop,
                            COLOR_EMERALD,
                            false,
                        ),
                        (
                            "Auto-Pass F2",
                            PriorityControlKind::AutoPassStackF2,
                            COLOR_TEAL,
                            f2_active,
                        ),
                        (
                            "Pass Turn F6",
                            PriorityControlKind::AutoPassUntilEndStepF6,
                            COLOR_GOLD,
                            f6_active,
                        ),
                        (
                            "Hold Full Control",
                            PriorityControlKind::HoldFullControl,
                            COLOR_AMBER,
                            fc_active,
                        ),
                    ];
                    for (label, kind, color, active) in buttons {
                        spawn_button(
                            row,
                            if active {
                                format!("[ON] {label}")
                            } else {
                                label.to_owned()
                            },
                            ArenaButtonAction::UxPriorityControl(kind),
                            if active { COLOR_EMERALD } else { color },
                            if active { COLOR_CARD } else { COLOR_PANEL },
                        );
                    }
                });
        });
}

/// Renders the enhanced Card Zoom / Oracle Inspector sidebar widget.
pub(crate) fn spawn_enhanced_card_inspector(
    side: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
    ux: &ArenaClientUxState,
    hub: &DesktopModeHubResource,
) {
    let panel = &ux.card_inspector;
    side.spawn(Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Row,
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..Default::default()
    })
    .with_children(|hdr| {
        spawn_label(
            hdr,
            format!("Card Inspector ({}%)", panel.zoom_percent),
            13.0,
            COLOR_GOLD,
        );
        if panel.pinned_card.is_some() {
            spawn_button(
                hdr,
                "Unpin",
                ArenaButtonAction::UxInspectorUnpin,
                COLOR_BORDER_MUTED,
                COLOR_PANEL_ALT,
            );
        }
    });

    if let Some(card) = panel.active_card() {
        let face = match (panel.active_face, card.back_face.as_ref()) {
            (InspectedFace::Back, Some(back)) => back,
            _ => &card.front_face,
        };
        let face_badge = if card.is_double_faced() {
            match panel.active_face {
                InspectedFace::Front => " [Front]",
                InspectedFace::Back => " [Back]",
            }
        } else {
            ""
        };
        spawn_label(
            side,
            format!("{}{face_badge}", face.face_name),
            13.0,
            COLOR_TEXT,
        );
        // Color pips row
        if !face.mana_pips.is_empty() || !face.color_identity_pips.is_empty() {
            side.spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(2.0),
                ..Default::default()
            })
            .with_children(|pips| {
                let source = if face.mana_pips.is_empty() {
                    &face.color_identity_pips
                } else {
                    &face.mana_pips
                };
                for pip in source {
                    let (label, color) = format_mana_pip(pip);
                    pips.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(color),
                    ))
                    .with_children(|badge| {
                        badge.spawn((
                            Text::new(label),
                            TextFont {
                                font_size: bevy::text::FontSize::Px(9.0),
                                ..Default::default()
                            },
                            TextColor(color),
                        ));
                    });
                }
            });
        }
        spawn_label(
            side,
            format!("{}  {}", face.mana_cost, face.type_line),
            11.0,
            COLOR_TEXT_MUTED,
        );
        if let (Some(p), Some(t)) = (face.power, face.toughness) {
            spawn_label(side, format!("P/T: {p}/{t}"), 11.0, COLOR_EMERALD);
        }
        if let Some(loyalty) =
            resolve_planeswalker_loyalty(&face.type_line, face.loyalty, &card.counters)
        {
            spawn_planeswalker_loyalty_badge(side, loyalty);
        }
        if let Some(total_chapters) = parse_saga_chapter_count(&face.type_line, &face.oracle_text) {
            let lore = saga_lore_count(&card.counters);
            spawn_saga_chapter_pips(side, total_chapters, lore);
        }
        if !face.keywords.is_empty() {
            spawn_label(side, face.keywords.join(", "), 10.0, COLOR_TEAL);
        }
        spawn_label(side, face.oracle_text.clone(), 10.0, COLOR_TEXT);
        if let Some(back) = card.back_face.as_ref() {
            spawn_dfc_transform_preview(
                side,
                &card.front_face,
                back,
                &card.counters,
                panel.active_face,
            );
        }
        let secondary_keywords = card.back_face.as_ref().map(|back| match panel.active_face {
            InspectedFace::Front => back.keywords.as_slice(),
            InspectedFace::Back => card.front_face.keywords.as_slice(),
        });
        let tooltip_keywords = collect_tooltip_keywords(&face.keywords, secondary_keywords);
        spawn_keyword_tooltip_stack(side, &tooltip_keywords);
        spawn_rich_inspector_sections(
            side,
            hub,
            &face.face_name,
            &face.mana_cost,
            &face.type_line,
            &face.oracle_text,
            &face.keywords,
        );
        if card.commander_tax > 0 {
            spawn_label(
                side,
                format!("Commander Tax: +{}", card.commander_tax),
                10.0,
                COLOR_AMBER,
            );
        }
        if let Some(dmg) = card.commander_damage.as_ref() {
            let summary: Vec<String> = dmg
                .taken_by_seat
                .iter()
                .filter(|(_, v)| **v > 0)
                .map(|(s, v)| format!("P{}: {v}/{}", u16::from(*s) + 1, dmg.lethal_threshold))
                .collect();
            if !summary.is_empty() {
                spawn_label(
                    side,
                    format!("Cmd Dmg Taken: {}", summary.join(", ")),
                    10.0,
                    if dmg.has_lethal_threat() {
                        COLOR_CRIMSON
                    } else {
                        COLOR_AMBER
                    },
                );
            }
        }
        side.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|btns| {
            spawn_button(
                btns,
                "Zoom -",
                ArenaButtonAction::UxInspectorZoomDelta(-25),
                COLOR_BORDER_MUTED,
                COLOR_PANEL_ALT,
            );
            spawn_button(
                btns,
                "Zoom +",
                ArenaButtonAction::UxInspectorZoomDelta(25),
                COLOR_BORDER_MUTED,
                COLOR_PANEL_ALT,
            );
            spawn_button(
                btns,
                "Rulings",
                ArenaButtonAction::UxInspectorToggleRulings,
                if panel.rulings_expanded {
                    COLOR_TEAL
                } else {
                    COLOR_BORDER_MUTED
                },
                COLOR_PANEL_ALT,
            );
            if card.is_double_faced() {
                spawn_button(
                    btns,
                    "Flip Face",
                    ArenaButtonAction::UxInspectorFlipFace,
                    COLOR_GOLD,
                    COLOR_PANEL_ALT,
                );
            }
        });
        if panel.rulings_expanded {
            if card.rulings_tips.is_empty() {
                spawn_label(
                    side,
                    "No extra rulings notes attached.",
                    9.0,
                    COLOR_TEXT_MUTED,
                );
            } else {
                for tip in card.rulings_tips.iter().take(2) {
                    spawn_label(
                        side,
                        format!("[{}] {}", tip.cr_ref, tip.text),
                        9.0,
                        COLOR_TEAL,
                    );
                }
            }
        }
    } else if let Some(card) = session.gui.inspected_card() {
        spawn_label(side, card.name.clone(), 13.0, COLOR_TEXT);
        spawn_label(
            side,
            format!("{}  {}", card.mana_cost, card.type_line),
            11.0,
            COLOR_TEXT_MUTED,
        );
        if let (Some(p), Some(t)) = (card.power, card.toughness) {
            spawn_label(side, format!("P/T: {p}/{t}"), 12.0, COLOR_EMERALD);
        }
        if let Some(loyalty) = resolve_planeswalker_loyalty(&card.type_line, None, &card.counters) {
            spawn_planeswalker_loyalty_badge(side, loyalty);
        }
        if let Some(total_chapters) = parse_saga_chapter_count(&card.type_line, &card.oracle_text) {
            let lore = saga_lore_count(&card.counters);
            spawn_saga_chapter_pips(side, total_chapters, lore);
        }
        spawn_label(side, card.oracle_text.clone(), 10.0, COLOR_TEXT);
        spawn_rich_inspector_sections(
            side,
            hub,
            &card.name,
            &card.mana_cost,
            &card.type_line,
            &card.oracle_text,
            &[],
        );
    } else {
        spawn_label(
            side,
            "Click or hover any card to inspect rules text & pips.",
            10.0,
            COLOR_TEXT_MUTED,
        );
        spawn_rich_inspector_sections(side, hub, "Inspector Ready", "", "Card", "", &[]);
    }
}

/// Renders the clickable Zone Drawer launch buttons (`Graveyard`, `Exile`, `Command Zone`).
pub(crate) fn spawn_zone_drawer_buttons(
    parent: &mut ChildSpawnerCommands,
    local_seat: u8,
    ux: &ArenaClientUxState,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            for (label, zone) in [
                ("Graveyard", DrawerZoneKind::Graveyard),
                ("Exile", DrawerZoneKind::Exile),
                ("Command Zone", DrawerZoneKind::CommandZone),
            ] {
                let count = ux
                    .zone_drawer
                    .contents
                    .get(&(local_seat, zone))
                    .map_or(0, Vec::len);
                let active = ux.zone_drawer.open
                    && ux.zone_drawer.target_seat == local_seat
                    && ux.zone_drawer.active_zone == zone;
                spawn_button(
                    row,
                    format!("{label} ({count})"),
                    ArenaButtonAction::UxOpenZoneDrawer {
                        target_seat: local_seat,
                        zone,
                    },
                    if active {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    if active { COLOR_CARD } else { COLOR_PANEL_ALT },
                );
            }
        });
}

/// Renders the scrollable Zone Drawer overlay when open.
pub(crate) fn spawn_zone_drawer_overlay(
    parent: &mut ChildSpawnerCommands,
    ux: &ArenaClientUxState,
) {
    let drawer = &ux.zone_drawer;
    if !drawer.open {
        return;
    }
    let cards = drawer.visible_cards();
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(5.0),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_TEAL),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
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
                            "Zone Drawer: P{} {} ({} shown)",
                            u16::from(drawer.target_seat) + 1,
                            drawer.active_zone.display_name(),
                            cards.len()
                        ),
                        12.0,
                        COLOR_TEAL,
                    );
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(4.0),
                        ..Default::default()
                    })
                    .with_children(|btns| {
                        let next_sort = match drawer.sort_order {
                            ZoneSortOrder::ZoneOrder => ZoneSortOrder::ManaValueAsc,
                            ZoneSortOrder::ManaValueAsc => ZoneSortOrder::NameAsc,
                            ZoneSortOrder::NameAsc => ZoneSortOrder::ZoneOrder,
                        };
                        let sort_label = match drawer.sort_order {
                            ZoneSortOrder::ZoneOrder => "Sort: Zone",
                            ZoneSortOrder::ManaValueAsc => "Sort: MV",
                            ZoneSortOrder::NameAsc => "Sort: Name",
                        };
                        spawn_button(
                            btns,
                            sort_label,
                            ArenaButtonAction::UxZoneSetSort(next_sort),
                            COLOR_BORDER_MUTED,
                            COLOR_PANEL,
                        );
                        spawn_button(
                            btns,
                            "Close Drawer",
                            ArenaButtonAction::UxCloseZoneDrawer,
                            COLOR_CRIMSON,
                            COLOR_PANEL,
                        );
                    });
                });

            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|tabs| {
                    for tab in CardTypeTab::ALL {
                        let active = drawer.active_tab == tab;
                        spawn_button(
                            tabs,
                            tab.label(),
                            ArenaButtonAction::UxZoneSetTab(tab),
                            if active {
                                COLOR_TEAL
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if active { COLOR_CARD } else { COLOR_PANEL },
                        );
                    }
                });

            if cards.is_empty() {
                spawn_label(
                    panel,
                    "No cards match this zone filter.",
                    11.0,
                    COLOR_TEXT_MUTED,
                );
            } else {
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(4.0),
                        ..Default::default()
                    })
                    .with_children(|list| {
                        for entry in cards.into_iter().take(18) {
                            spawn_button(
                                list,
                                format!("{} {}", entry.name, entry.mana_cost),
                                ArenaButtonAction::UxZoneClickCard(entry.object_id),
                                COLOR_BORDER_MUTED,
                                COLOR_CARD,
                            );
                        }
                    });
            }
        });
}

/// Renders the Combat Blocker Damage Assignment Order modal when open.
pub(crate) fn spawn_blocker_order_modal(
    parent: &mut ChildSpawnerCommands,
    ux: &ArenaClientUxState,
) {
    let modal = &ux.blocker_order;
    if !modal.open {
        return;
    }
    let preview = modal.compute_damage_preview();
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(2.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(COLOR_AMBER),
        ))
        .with_children(|box_node| {
            spawn_label(
                box_node,
                format!(
                    "Combat Blocker Order: {} (Power {})  |  Trample Spill: {}  |  Legal: {}",
                    modal.attacker_name,
                    preview.attacker_power,
                    preview.trample_spillover,
                    if preview.legal_assignment {
                        "Yes"
                    } else {
                        "No"
                    }
                ),
                13.0,
                COLOR_AMBER,
            );
            for (idx, slot) in preview.slots.iter().enumerate() {
                box_node
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        ..Default::default()
                    })
                    .with_children(|row| {
                        spawn_label(
                            row,
                            format!(
                                "{}. {} - Dmg {}/{} (Lethal: {}){}",
                                idx + 1,
                                slot.name,
                                slot.assigned_damage,
                                slot.remaining_toughness,
                                slot.lethal_required,
                                if slot.indestructible {
                                    " [Indestructible]"
                                } else {
                                    ""
                                }
                            ),
                            11.0,
                            if slot.meets_lethal {
                                COLOR_EMERALD
                            } else {
                                COLOR_TEXT
                            },
                        );
                        row.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(4.0),
                            ..Default::default()
                        })
                        .with_children(|btns| {
                            spawn_button(
                                btns,
                                "Up",
                                ArenaButtonAction::UxBlockerMoveUp(slot.blocker_id),
                                COLOR_SAPPHIRE,
                                COLOR_PANEL_ALT,
                            );
                            spawn_button(
                                btns,
                                "Down",
                                ArenaButtonAction::UxBlockerMoveDown(slot.blocker_id),
                                COLOR_SAPPHIRE,
                                COLOR_PANEL_ALT,
                            );
                        });
                    });
            }
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(6.0),
                    ..Default::default()
                })
                .with_children(|footer| {
                    spawn_button(
                        footer,
                        "Auto Lethal Split",
                        ArenaButtonAction::UxBlockerResetAuto,
                        COLOR_TEAL,
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        footer,
                        "Confirm Blocker Order",
                        ArenaButtonAction::UxBlockerConfirm,
                        COLOR_EMERALD,
                        COLOR_PANEL_ALT,
                    );
                });
        });
}

/// Renders the CR 903.9a Command-Zone Replacement Prompt modal when queued.
pub(crate) fn spawn_command_zone_prompt_modal(
    parent: &mut ChildSpawnerCommands,
    ux: &ArenaClientUxState,
) {
    let Some(prompt) = ux.command_zone_prompt.active_prompt() else {
        return;
    };
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(2.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|box_node| {
            spawn_label(
                box_node,
                format!(
                    "CR 903.9a: {} moved to {} (Current Tax: +{})",
                    prompt.commander_name,
                    prompt.destination.display_name(),
                    prompt.current_commander_tax
                ),
                13.0,
                COLOR_GOLD,
            );
            spawn_label(box_node, prompt.hint_text.clone(), 11.0, COLOR_TEXT_MUTED);
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    ..Default::default()
                })
                .with_children(|btns| {
                    spawn_button(
                        btns,
                        prompt.return_button_label(),
                        ArenaButtonAction::UxCommandZoneChoose(
                            CommandZoneDecision::ReturnToCommandZone,
                        ),
                        COLOR_EMERALD,
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        btns,
                        prompt.leave_button_label(),
                        ArenaButtonAction::UxCommandZoneChoose(
                            CommandZoneDecision::LeaveInDestination,
                        ),
                        COLOR_AMBER,
                        COLOR_PANEL_ALT,
                    );
                });
        });
}
