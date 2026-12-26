//! Integration tests covering every screen transition, interaction rule, validation gate,
//! deterministic digest replay, and showcase invariant in `ef-arena-gui-state`.

use std::collections::BTreeMap;

use ef_arena_gui_state::{
    ArenaGuiState, ArenaScreen, ArenaUiAction, ArenaUiInput, CardBadgeKind, CardKindFlag, CardZone,
    CombatStepMode, GuiActionIntent, GuiCardView, GuiTableView, LegalityStatus, LobbySeatStatus,
    LobbySeatView, LobbyView, LocalPlayerView, MAX_ACTION_LOG_ENTRIES, MAX_TOASTS,
    MatchSummaryView, MulliganView, OpponentPanelView, PhaseStop, PrimaryActionKind,
    SHOWCASE_TOKEN_STACK_COUNT, SeatKind, SeatTurnState, StackItemView, StandingEntry, TargetMode,
    TargetOrigin, ToastSeverity, TokenClusterView, run_arena_gui_state_showcase,
    run_arena_gui_state_showcase_json,
};

fn card(
    id: u64,
    name: &str,
    kind_flag: CardKindFlag,
    zone: CardZone,
    legality: LegalityStatus,
) -> GuiCardView {
    GuiCardView {
        object_id: id,
        name: name.to_string(),
        mana_cost: if matches!(kind_flag, CardKindFlag::Land) {
            String::new()
        } else {
            "{1}{W}".to_string()
        },
        mana_value: if matches!(kind_flag, CardKindFlag::Land) {
            0
        } else {
            2
        },
        type_line: match kind_flag {
            CardKindFlag::Land => "Basic Land — Plains".to_string(),
            CardKindFlag::Commander => "Legendary Creature — Hero".to_string(),
            CardKindFlag::Token => "Token Creature — Soldier".to_string(),
            CardKindFlag::Standard => "Creature — Knight".to_string(),
        },
        oracle_text: "Test oracle text.".to_string(),
        power: if matches!(kind_flag, CardKindFlag::Land) {
            None
        } else {
            Some(2)
        },
        toughness: if matches!(kind_flag, CardKindFlag::Land) {
            None
        } else {
            Some(2)
        },
        controller_seat: 0,
        owner_seat: 0,
        zone,
        legality,
        tapped: false,
        kind_flag,
        token_count: 1,
        commander_tax: if matches!(kind_flag, CardKindFlag::Commander) {
            4
        } else {
            0
        },
        counters: BTreeMap::new(),
        badges: if matches!(kind_flag, CardKindFlag::Commander) {
            vec![CardBadgeKind::Commander]
        } else {
            Vec::new()
        },
        art_key: format!("card/{id}"),
        color_identity: "W".to_string(),
    }
}

fn sample_table(
    combat_mode: CombatStepMode,
    stack: Vec<StackItemView>,
    turn_state: SeatTurnState,
) -> GuiTableView {
    let mut cmd_dmg = BTreeMap::new();
    cmd_dmg.insert(1_u8, 7_u16);
    cmd_dmg.insert(2_u8, 3_u16);

    let mut tapped_land = card(
        203,
        "Island",
        CardKindFlag::Land,
        CardZone::Battlefield,
        LegalityStatus::NotPlayable,
    );
    tapped_land.tapped = true;

    GuiTableView {
        turn_number: 5,
        active_seat: 0,
        priority_seat: if turn_state.has_priority() { 0 } else { 1 },
        current_phase: match combat_mode {
            CombatStepMode::DeclareAttackers => PhaseStop::Attackers,
            CombatStepMode::DeclareBlockers => PhaseStop::Blockers,
            CombatStepMode::CombatDamage => PhaseStop::Damage,
            CombatStepMode::None => PhaseStop::Main1,
        },
        combat_mode,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: "Alice".to_string(),
            deck_name: "Astral Express Voyagers".to_string(),
            life: 33,
            poison: 1,
            commander_tax: 4,
            commander_damage_taken: cmd_dmg.clone(),
            mana_pool_summary: "{W}{U}{1}".to_string(),
            available_mana: 3,
            land_drops_remaining: 1,
            library_count: 82,
            graveyard_count: 3,
            exile_count: 1,
            hand: vec![
                card(
                    101,
                    "Plains",
                    CardKindFlag::Land,
                    CardZone::Hand,
                    LegalityStatus::Playable,
                ),
                card(
                    102,
                    "Arcane Flare",
                    CardKindFlag::Standard,
                    CardZone::Hand,
                    LegalityStatus::PlayableWithMana,
                ),
                card(
                    103,
                    "Dormant Relic",
                    CardKindFlag::Standard,
                    CardZone::Hand,
                    LegalityStatus::NotPlayable,
                ),
            ],
            battlefield: vec![
                card(
                    201,
                    "Plains",
                    CardKindFlag::Land,
                    CardZone::Battlefield,
                    LegalityStatus::NotPlayable,
                ),
                card(
                    202,
                    "Sacred Foundry",
                    CardKindFlag::Land,
                    CardZone::Battlefield,
                    LegalityStatus::NotPlayable,
                ),
                tapped_land,
                card(
                    210,
                    "Starlight Knight",
                    CardKindFlag::Standard,
                    CardZone::Battlefield,
                    LegalityStatus::LegalAttacker,
                ),
                card(
                    211,
                    "Vanguard Guard",
                    CardKindFlag::Standard,
                    CardZone::Battlefield,
                    LegalityStatus::LegalBlocker,
                ),
            ],
            commanders: vec![card(
                301,
                "Himeko, Starlight Navigator",
                CardKindFlag::Commander,
                CardZone::CommandZone,
                LegalityStatus::CommanderCastable,
            )],
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state,
        },
        opponents: (1_u8..4)
            .map(|seat| OpponentPanelView {
                seat,
                player_name: format!("Opponent {seat}"),
                deck_name: "Rival Deck".to_string(),
                life: 40 - i32::from(seat),
                poison: seat,
                commander_tax: u32::from(seat) * 2,
                commander_damage_taken: cmd_dmg.clone(),
                hand_count: 5 + u32::from(seat),
                library_count: 85,
                graveyard_count: u32::from(seat),
                exile_count: 0,
                battlefield: vec![card(
                    400 + u64::from(seat),
                    "Enemy Sentinel",
                    CardKindFlag::Standard,
                    CardZone::Battlefield,
                    LegalityStatus::ValidTarget,
                )],
                commanders: Vec::new(),
                turn_state: if seat == 3 {
                    SeatTurnState::Eliminated
                } else {
                    SeatTurnState::Idle
                },
            })
            .collect(),
        stack,
        token_clusters: vec![TokenClusterView {
            cluster_id: "soldiers-1024".to_string(),
            name: "Soldier Token".to_string(),
            controller_seat: 0,
            count: SHOWCASE_TOKEN_STACK_COUNT,
            power: 1,
            toughness: 1,
            tapped_count: 64,
            sample_object_ids: vec![7001, 7002, 7003],
            color_identity: "W".to_string(),
        }],
        legal_attacker_ids: vec![210],
        legal_blocker_ids: vec![211],
        legal_target_ids: vec![401, 402],
        auto_tap_preview_ids: vec![201, 202],
        action_log_entries: vec!["Snapshot applied.".to_string()],
        winner_seat: None,
    }
}

fn sample_mulligan() -> MulliganView {
    MulliganView {
        hand: (1_u64..=7)
            .map(|id| {
                card(
                    id,
                    &format!("Hand Card {id}"),
                    CardKindFlag::Standard,
                    CardZone::Hand,
                    LegalityStatus::NotPlayable,
                )
            })
            .collect(),
        mulligan_count: 0,
        free_first_mulligan_available: true,
        bottom_required: 0,
        selected_bottom_ids: Vec::new(),
    }
}

fn has_intent<F>(actions: &[ArenaUiAction], predicate: F) -> bool
where
    F: Fn(&GuiActionIntent) -> bool,
{
    actions.iter().any(|action| match action {
        ArenaUiAction::EmitIntent(intent) => predicate(intent),
        _ => false,
    })
}

fn has_toast_code(actions: &[ArenaUiAction], code: &str) -> bool {
    actions.iter().any(|action| match action {
        ArenaUiAction::ShowToast(toast) => toast.code == code,
        _ => false,
    })
}

#[test]
fn main_menu_starts_in_menu_with_four_decks() {
    let state = ArenaGuiState::new();
    assert_eq!(state.screen, ArenaScreen::MainMenu);
    assert_eq!(state.deck_catalog.len(), 4);
    assert!(!state.active_primary_action().enabled);
}

#[test]
fn play_solo_vs_bots_populates_four_ready_seats() {
    let mut state = ArenaGuiState::new();
    let actions = state.apply(ArenaUiInput::ClickPlaySoloVsBots);

    assert_eq!(state.screen, ArenaScreen::MultiplayerLobby);
    assert_eq!(state.lobby.occupied_count(), 4);
    assert_eq!(
        state
            .lobby
            .seats
            .iter()
            .filter(|s| matches!(s.kind, SeatKind::Bot))
            .count(),
        3
    );
    assert!(state.lobby.can_start_match());
    assert!(has_intent(&actions, |i| matches!(
        i,
        GuiActionIntent::StartSoloMatch { .. }
    )));
}

#[test]
fn host_and_join_pod_form_validation_and_deck_picker() {
    let mut state = ArenaGuiState::new();
    let bad_name = state.apply(ArenaUiInput::SetPlayerName("   ".to_string()));
    assert!(has_toast_code(&bad_name, "EMPTY_NAME"));

    let bad_deck = state.apply(ArenaUiInput::SelectDeck("missing-deck".to_string()));
    assert!(has_toast_code(&bad_deck, "UNKNOWN_DECK"));

    let _ = state.apply(ArenaUiInput::SetJoinAddress("127.0.0.1:48000".to_string()));
    let _ = state.apply(ArenaUiInput::SetPlayerName("DanHeng".to_string()));
    let _ = state.apply(ArenaUiInput::SelectDeck("belobog-bastion".to_string()));
    let join_actions = state.apply(ArenaUiInput::ClickJoinPod);
    assert!(has_intent(&join_actions, |i| matches!(
        i,
        GuiActionIntent::JoinPod { address, player_name, deck_id }
        if address == "127.0.0.1:48000" && player_name == "DanHeng" && deck_id == "belobog-bastion"
    )));

    let host_actions = state.apply(ArenaUiInput::ClickHostMultiplayerPod);
    assert_eq!(state.screen, ArenaScreen::MultiplayerLobby);
    assert!(state.lobby.local_is_host());
    assert!(has_intent(&host_actions, |i| matches!(
        i,
        GuiActionIntent::HostPod { .. }
    )));
}

#[test]
fn lobby_add_remove_bot_and_ready_toggle() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ClickHostMultiplayerPod);
    assert_eq!(state.lobby.occupied_count(), 1);

    let add_one = state.apply(ArenaUiInput::AddBotSeat);
    assert_eq!(state.lobby.occupied_count(), 2);
    assert!(has_intent(&add_one, |i| matches!(
        i,
        GuiActionIntent::AddBot
    )));

    let rm_actions = state.apply(ArenaUiInput::RemoveBotSeat { seat: 1 });
    assert_eq!(state.lobby.occupied_count(), 1);
    assert!(has_intent(&rm_actions, |i| matches!(
        i,
        GuiActionIntent::RemoveBot { seat: 1 }
    )));

    let rm_human = state.apply(ArenaUiInput::RemoveBotSeat { seat: 0 });
    assert!(has_toast_code(&rm_human, "NOT_A_BOT"));

    let ready_off = state.apply(ArenaUiInput::ToggleLobbyReady);
    assert!(has_intent(&ready_off, |i| matches!(
        i,
        GuiActionIntent::SetReady { ready: false }
    )));
}

#[test]
fn lobby_start_match_enforces_host_and_seat_minimum() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ClickHostMultiplayerPod);
    let too_few = state.apply(ArenaUiInput::ClickStartMatch);
    assert!(has_toast_code(&too_few, "INSUFFICIENT_SEATS"));

    // Non-host view cannot add bots or start match.
    let lobby = LobbyView {
        room_address: "127.0.0.1:47700".to_string(),
        pod_code: "TEST".to_string(),
        local_seat: 1,
        host_seat: 0,
        rule_zero_bracket: "Core".to_string(),
        seats: vec![
            LobbySeatView {
                seat: 0,
                kind: SeatKind::Human,
                player_name: "Host".to_string(),
                deck_id: "astral-express".to_string(),
                status: LobbySeatStatus::Ready,
                is_host: true,
            },
            LobbySeatView {
                seat: 1,
                kind: SeatKind::Human,
                player_name: "Guest".to_string(),
                deck_id: "xianzhou-vanguard".to_string(),
                status: LobbySeatStatus::Ready,
                is_host: false,
            },
            LobbySeatView::empty(2),
            LobbySeatView::empty(3),
        ],
    };
    let _ = state.apply(ArenaUiInput::SyncLobby(lobby));
    let non_host_bot = state.apply(ArenaUiInput::AddBotSeat);
    assert!(has_toast_code(&non_host_bot, "NON_HOST_BOT"));
    let non_host_start = state.apply(ArenaUiInput::ClickStartMatch);
    assert!(has_toast_code(&non_host_start, "NON_HOST_START"));
}

#[test]
fn mulligan_free_first_commander_then_london_bottom_validation() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::SyncMulligan(sample_mulligan()));
    assert_eq!(state.screen, ArenaScreen::MulliganModal);
    assert!(state.mulligan.free_first_mulligan_available);
    assert_eq!(state.mulligan.bottom_required, 0);

    // First Commander mulligan is free (keep all 7).
    let _ = state.apply(ArenaUiInput::ClickMulligan);
    assert!(!state.mulligan.free_first_mulligan_available);
    assert_eq!(state.mulligan.mulligan_count, 1);
    assert_eq!(state.mulligan.bottom_required, 0);

    // Second mulligan requires bottoming 1 card.
    let _ = state.apply(ArenaUiInput::ClickMulligan);
    assert_eq!(state.mulligan.bottom_required, 1);
    assert!(!state.mulligan.can_confirm_keep());

    let reject = state.apply(ArenaUiInput::ClickKeepHand);
    assert!(has_toast_code(&reject, "MULLIGAN_BOTTOM_MISMATCH"));

    let _ = state.apply(ArenaUiInput::ToggleMulliganBottomCard { card_id: 2 });
    let extra = state.apply(ArenaUiInput::ToggleMulliganBottomCard { card_id: 3 });
    assert!(has_toast_code(&extra, "TOO_MANY_BOTTOM_CARDS"));

    let keep = state.apply(ArenaUiInput::ClickKeepHand);
    assert!(has_intent(&keep, |i| matches!(
        i,
        GuiActionIntent::KeepHand { bottom_ids } if bottom_ids == &vec![2]
    )));
}

#[test]
fn mulligan_rejects_card_not_in_preview_hand() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::SyncMulligan(sample_mulligan()));
    let actions = state.apply(ArenaUiInput::ToggleMulliganBottomCard { card_id: 999 });
    assert!(has_toast_code(&actions, "INVALID_BOTTOM_CARD"));
}

#[test]
fn live_tabletop_exposes_three_opponents_playable_hand_and_commander_tax_badge() {
    let mut state = ArenaGuiState::new();
    let table = sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    );
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));

    assert_eq!(state.screen, ArenaScreen::LiveTabletop);
    let view = state.table.as_ref().expect("table present");
    assert_eq!(view.opponents.len(), 3);
    assert_eq!(view.opponents[0].commander_damage_taken.get(&1), Some(&7));
    assert_eq!(state.playable_hand_card_ids(), vec![101, 102]);
    let badges = view.local_commander_badges();
    assert_eq!(badges.len(), 1);
    assert!(badges[0].contains("+4 Tax"));
}

#[test]
fn inspector_hover_and_pin_precedence_and_escape_clears_pin() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));

    let _ = state.apply(ArenaUiInput::HoverCard(Some(101)));
    assert_eq!(state.inspected_card().map(|c| c.object_id), Some(101));

    let _ = state.apply(ArenaUiInput::TogglePinCard(102));
    let _ = state.apply(ArenaUiInput::HoverCard(Some(103)));
    assert_eq!(state.inspected_card().map(|c| c.object_id), Some(102));

    let _ = state.apply(ArenaUiInput::PressEscape);
    assert_eq!(state.inspector.pinned_card_id, None);
    assert_eq!(state.inspected_card().map(|c| c.object_id), Some(103));
}

#[test]
fn target_mode_validates_target_emits_intent_and_cancels_on_escape_or_right_click() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));

    let _ = state.apply(ArenaUiInput::PlayHandSpell {
        card_id: 102,
        required_targets: 1,
        valid_target_ids: vec![401, 402],
    });
    assert!(matches!(state.target_mode, TargetMode::Selecting(_)));
    assert!(!state.active_primary_action().enabled);

    let bad = state.apply(ArenaUiInput::SelectTarget { target_id: 999 });
    assert!(has_toast_code(&bad, "ILLEGAL_TARGET"));

    let _ = state.apply(ArenaUiInput::RightClick);
    assert!(matches!(state.target_mode, TargetMode::Inactive));

    let _ = state.apply(ArenaUiInput::BeginTargetMode {
        source_object_id: 301,
        source_name: "Himeko, Starlight Navigator".to_string(),
        prompt: "Choose target".to_string(),
        valid_target_ids: vec![401, 402],
        required_targets: 1,
        origin: TargetOrigin::CommanderCast,
    });
    let _ = state.apply(ArenaUiInput::PressEscape);
    assert!(matches!(state.target_mode, TargetMode::Inactive));

    let _ = state.apply(ArenaUiInput::CastCommander {
        card_id: 301,
        required_targets: 1,
        valid_target_ids: vec![401, 402],
    });
    let ok = state.apply(ArenaUiInput::SelectTarget { target_id: 401 });
    assert!(matches!(state.target_mode, TargetMode::Inactive));
    assert!(has_intent(&ok, |i| matches!(
        i,
        GuiActionIntent::CastCommander { card_id: 301, target_ids, auto_tap: true }
        if target_ids == &vec![401]
    )));
}

#[test]
fn combat_attacker_assignment_rejects_eliminated_seat_and_confirms_via_space() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::DeclareAttackers,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));

    let elim = state.apply(ArenaUiInput::AssignAttacker {
        attacker_id: 210,
        defender_seat: 3,
    });
    assert!(has_toast_code(&elim, "ILLEGAL_DEFENDER"));

    let bad_creature = state.apply(ArenaUiInput::AssignAttacker {
        attacker_id: 211,
        defender_seat: 1,
    });
    assert!(has_toast_code(&bad_creature, "ILLEGAL_ATTACKER"));

    let _ = state.apply(ArenaUiInput::AssignAttacker {
        attacker_id: 210,
        defender_seat: 1,
    });
    let primary = state.active_primary_action();
    assert_eq!(primary.kind, PrimaryActionKind::ConfirmAttackers);
    assert!(primary.label.contains("(1)"));

    let confirm = state.apply(ArenaUiInput::PressSpace);
    assert!(has_intent(&confirm, |i| matches!(
        i,
        GuiActionIntent::ConfirmAttackers { assignments } if assignments.get(&210) == Some(&1)
    )));
}

#[test]
fn combat_blocker_assignment_and_confirm_via_space() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::DeclareBlockers,
        Vec::new(),
        SeatTurnState::HasPriority,
    ))));

    let illegal = state.apply(ArenaUiInput::AssignBlocker {
        blocker_id: 210,
        attacker_id: 401,
    });
    assert!(has_toast_code(&illegal, "ILLEGAL_BLOCKER"));

    let _ = state.apply(ArenaUiInput::AssignBlocker {
        blocker_id: 211,
        attacker_id: 401,
    });
    let primary = state.active_primary_action();
    assert_eq!(primary.kind, PrimaryActionKind::ConfirmBlockers);
    assert!(primary.label.contains("(1)"));

    let confirm = state.apply(ArenaUiInput::PressSpace);
    assert!(has_intent(&confirm, |i| matches!(
        i,
        GuiActionIntent::ConfirmBlockers { assignments } if assignments.get(&211) == Some(&401)
    )));
}

#[test]
fn space_passes_priority_or_resolves_stack_contextually() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));
    assert_eq!(
        state.active_primary_action().kind,
        PrimaryActionKind::PassPriority
    );
    let pass = state.apply(ArenaUiInput::PressSpace);
    assert!(has_intent(&pass, |i| matches!(
        i,
        GuiActionIntent::PassPriority
    )));

    let stack = vec![StackItemView {
        stack_id: 10,
        source_object_id: 401,
        label: "Counterspell".to_string(),
        controller_seat: 1,
        kind_label: "Spell".to_string(),
        target_labels: vec!["Arcane Flare".to_string()],
        mana_cost: "{U}{U}".to_string(),
        oracle_preview: "Counter target spell.".to_string(),
        is_ability: false,
    }];
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        stack,
        SeatTurnState::HasPriority,
    ))));
    assert_eq!(
        state.active_primary_action().kind,
        PrimaryActionKind::ResolveStack
    );
    assert_eq!(state.active_primary_action().label, "Resolve");
    let resolve = state.apply(ArenaUiInput::PressSpace);
    assert!(has_intent(&resolve, |i| matches!(
        i,
        GuiActionIntent::PassPriority
    )));
}

#[test]
fn space_is_disabled_when_opponent_holds_priority() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::Idle,
    ))));
    assert!(!state.active_primary_action().enabled);
    let actions = state.apply(ArenaUiInput::PressSpace);
    assert!(actions.is_empty());
}

#[test]
fn phase_stop_bar_has_all_nine_stops_and_toggles_cleanly() {
    assert_eq!(PhaseStop::ALL.len(), 9);
    let mut state = ArenaGuiState::new();
    assert!(!state.is_stop_enabled(PhaseStop::Upkeep));
    let _ = state.apply(ArenaUiInput::TogglePhaseStop(PhaseStop::Upkeep));
    assert!(state.is_stop_enabled(PhaseStop::Upkeep));
    let _ = state.apply(ArenaUiInput::TogglePhaseStop(PhaseStop::Upkeep));
    assert!(!state.is_stop_enabled(PhaseStop::Upkeep));
    assert!(state.is_stop_enabled(PhaseStop::Main1));
    assert!(state.is_stop_enabled(PhaseStop::End));
}

#[test]
fn auto_tapper_toggle_controls_land_preview() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));
    assert!(state.auto_tapper_enabled);
    assert_eq!(state.preview_auto_tap_lands(3), vec![201, 202]);

    let _ = state.apply(ArenaUiInput::ToggleAutoTapper);
    assert!(!state.auto_tapper_enabled);
    assert!(state.preview_auto_tap_lands(3).is_empty());
}

#[test]
fn token_cluster_expands_1024_badges_and_collapses_back() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));

    let collapsed = state.token_cluster_badges("soldiers-1024");
    assert_eq!(collapsed.len(), 1);
    assert_eq!(collapsed[0].token_count, SHOWCASE_TOKEN_STACK_COUNT);

    let _ = state.apply(ArenaUiInput::ToggleTokenCluster {
        cluster_id: "soldiers-1024".to_string(),
    });
    let expanded = state.token_cluster_badges("soldiers-1024");
    assert_eq!(expanded.len(), SHOWCASE_TOKEN_STACK_COUNT as usize);
    assert_eq!(expanded.iter().filter(|b| b.tapped).count(), 64);

    let _ = state.apply(ArenaUiInput::SetTokenClusterExpanded {
        cluster_id: "soldiers-1024".to_string(),
        expanded: false,
    });
    assert_eq!(state.token_cluster_badges("soldiers-1024").len(), 1);
}

#[test]
fn error_toast_queue_caps_and_expires_deterministically() {
    let mut state = ArenaGuiState::new();
    for i in 0..(MAX_TOASTS + 4) {
        let _ = state.apply(ArenaUiInput::PushToast {
            code: format!("ERR_{i}"),
            message: format!("Error {i}"),
            severity: ToastSeverity::RulesViolation,
            ttl_ticks: Some(50 + i as u64),
        });
    }
    assert_eq!(state.toasts.len(), MAX_TOASTS);

    let _ = state.apply(ArenaUiInput::AdvanceTicks { delta: 55 });
    assert!(state.toasts.iter().all(|t| t.expires_at_tick > 55));

    let _ = state.apply(ArenaUiInput::AdvanceTicks { delta: 200 });
    assert!(state.toasts.is_empty());
}

#[test]
fn action_log_enforces_cap_and_scroll_bounds() {
    let mut state = ArenaGuiState::new();
    for i in 0..(MAX_ACTION_LOG_ENTRIES + 50) {
        let _ = state.apply(ArenaUiInput::AppendActionLog(format!("Line {i}")));
    }
    assert_eq!(state.action_log.len(), MAX_ACTION_LOG_ENTRIES);
    assert_eq!(
        state.action_log.first().map(String::as_str),
        Some("Line 50")
    );
    assert_eq!(
        state.action_log.last().map(String::as_str),
        Some("Line 249")
    );

    let _ = state.apply(ArenaUiInput::ScrollActionLog { delta: 999 });
    assert_eq!(state.action_log_scroll_offset, MAX_ACTION_LOG_ENTRIES - 1);
    let _ = state.apply(ArenaUiInput::ScrollActionLog { delta: -50 });
    assert_eq!(state.action_log_scroll_offset, MAX_ACTION_LOG_ENTRIES - 51);
}

#[test]
fn concede_and_play_land_validations() {
    let mut state = ArenaGuiState::new();
    let out_of_match = state.apply(ArenaUiInput::ClickConcede);
    assert!(has_toast_code(&out_of_match, "NOT_IN_MATCH"));

    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));
    let bad_land = state.apply(ArenaUiInput::PlayLandFromHand { card_id: 102 });
    assert!(has_toast_code(&bad_land, "NOT_A_LAND_IN_HAND"));

    let ok_land = state.apply(ArenaUiInput::PlayLandFromHand { card_id: 101 });
    assert!(has_intent(&ok_land, |i| matches!(
        i,
        GuiActionIntent::PlayLand { card_id: 101 }
    )));

    let concede = state.apply(ArenaUiInput::ClickConcede);
    assert!(has_intent(&concede, |i| matches!(
        i,
        GuiActionIntent::Concede
    )));
}

#[test]
fn match_summary_rematch_and_return_to_menu_transitions() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
        CombatStepMode::None,
        Vec::new(),
        SeatTurnState::ActiveWithPriority,
    ))));

    let summary = MatchSummaryView {
        winner_seat: 0,
        winner_name: "Alice".to_string(),
        reason: "21 Commander Damage".to_string(),
        total_turns: 8,
        standings: vec![StandingEntry {
            rank: 1,
            seat: 0,
            player_name: "Alice".to_string(),
            deck_name: "Astral Express Voyagers".to_string(),
            final_life: 24,
            commander_damage_dealt: 21,
            eliminated_on_turn: None,
        }],
    };
    let _ = state.apply(ArenaUiInput::ShowMatchSummary(summary));
    assert_eq!(state.screen, ArenaScreen::MatchSummary);

    let rematch = state.apply(ArenaUiInput::ClickRematch);
    assert_eq!(state.screen, ArenaScreen::MultiplayerLobby);
    assert!(has_intent(&rematch, |i| matches!(
        i,
        GuiActionIntent::RequestRematch
    )));

    let back = state.apply(ArenaUiInput::ClickReturnToMenu);
    assert_eq!(state.screen, ArenaScreen::MainMenu);
    assert!(state.table.is_none());
    assert!(has_intent(&back, |i| matches!(
        i,
        GuiActionIntent::ReturnToMenu
    )));
}

#[test]
fn deterministic_digest_replay_and_serde_roundtrip() {
    let run_script = || {
        let mut s = ArenaGuiState::new();
        let _ = s.apply(ArenaUiInput::ClickPlaySoloVsBots);
        let _ = s.apply(ArenaUiInput::SyncMulligan(sample_mulligan()));
        let _ = s.apply(ArenaUiInput::ClickMulligan);
        let _ = s.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(sample_table(
            CombatStepMode::DeclareAttackers,
            Vec::new(),
            SeatTurnState::ActiveWithPriority,
        ))));
        let _ = s.apply(ArenaUiInput::AssignAttacker {
            attacker_id: 210,
            defender_seat: 1,
        });
        let _ = s.apply(ArenaUiInput::ToggleTokenCluster {
            cluster_id: "soldiers-1024".to_string(),
        });
        let _ = s.apply(ArenaUiInput::AdvanceTicks { delta: 12 });
        s
    };

    let s1 = run_script();
    let s2 = run_script();
    assert_eq!(s1.deterministic_digest(), s2.deterministic_digest());

    let json = serde_json::to_string(&s1).expect("serialize state");
    let decoded: ArenaGuiState = serde_json::from_str(&json).expect("deserialize state");
    assert_eq!(decoded.deterministic_digest(), s1.deterministic_digest());
}

#[test]
fn showcase_report_and_json_roundtrip_pass_all_checks() {
    let report = run_arena_gui_state_showcase();
    assert!(report.all_checks_passed);
    assert_eq!(report.screens_visited.len(), 5);
    assert_eq!(
        report.expanded_token_badges,
        SHOWCASE_TOKEN_STACK_COUNT as usize
    );
    assert_eq!(report.toasts_after_expiry, 0);
    assert_eq!(report.action_log_count, MAX_ACTION_LOG_ENTRIES);

    let json = run_arena_gui_state_showcase_json().expect("showcase json");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(parsed["all_checks_passed"], true);
}
