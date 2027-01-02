//! Root UI systems, keyboard/button interaction handlers, London mulligan modal, and match summary.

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
use super::tabletop_hud::*;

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

pub(super) fn parse_mana_pips_from_cost(cost: &str) -> CoachManaPips {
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

pub(super) fn infer_land_colors_from_gui_card(card: &GuiCardView) -> CoachColorMask {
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

pub(super) fn gui_card_to_coach_card(id: u32, card: &GuiCardView) -> CoachHandCard {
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

pub(super) fn evaluate_mulligan_view_with_coach(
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

pub(super) fn spawn_mulligan_modal(
    parent: &mut ChildSpawnerCommands,
    session: &ArenaGuiSessionResource,
) {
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

#[allow(deprecated)]
pub(super) fn spawn_mulligan_card(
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

pub(super) fn spawn_match_summary(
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
