//! Deckbuilder screen layout, catalog/decklist columns, mana curve, filters, and advisor panels.

#[allow(unused_imports)]
use super::constants_and_markers::*;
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

pub(super) fn spawn_deckbuilder(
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
