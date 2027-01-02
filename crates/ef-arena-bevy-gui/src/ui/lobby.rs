//! Multiplayer lobby screen layout, seat readiness strip, and Rule-0 configuration panel.

#[allow(unused_imports)]
use super::constants_and_markers::*;
#[allow(unused_imports)]
use super::deckbuilder::*;
#[allow(unused_imports)]
use super::imports::*;
#[allow(unused_imports)]
use super::main_menu::*;
#[allow(unused_imports)]
use super::modals_and_settings::*;
#[allow(unused_imports)]
use super::tabletop_hud::*;

pub(super) fn spawn_lobby(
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

pub(super) fn spawn_lobby_rule0_panel(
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
