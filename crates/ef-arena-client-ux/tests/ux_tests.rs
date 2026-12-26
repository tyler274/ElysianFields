use std::collections::BTreeMap;

use ef_arena_client_ux::{
    ArenaClientUxState, AttackerDamageProfile, BlockerOrderEntry, CardFaceView, CardTypeTab,
    ClientUxAction, ClientUxInput, CommandZoneDecision, CommandZoneDestination,
    CommanderDamageSummary, DrawerZoneKind, FullControlHold, InspectableCardView, InspectedFace,
    LobbyRoomFormat, ManaPip, PendingCommandZonePrompt, PriorityYieldMode, RoomLifecycleStatus,
    RoomPrivacy, RoomSummaryView, RulingTip, SpectatorPolicy, TargetAnchor, TargetingConstraints,
    TurnOwnership, UiPoint, ZoneCardEntry, ZoneSortOrder, parse_color_identity_pips,
    parse_mana_pips, seat_color_hex, seat_color_name, showcase_arena_client_ux,
    showcase_arena_client_ux_json,
};
use ef_arena_gui_state::{
    CardBadgeKind, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LocalPlayerView, PhaseStop, SeatTurnState, StackItemView,
};

fn sample_rooms() -> Vec<RoomSummaryView> {
    vec![
        RoomSummaryView {
            room_id: "r1".to_string(),
            name: "Belobog Casual Pod".to_string(),
            host_name: "Gepard".to_string(),
            format: LobbyRoomFormat::Commander,
            rule_zero_preset: "Core".to_string(),
            seated_count: 2,
            max_seats: 4,
            spectator_count: 3,
            spectator_policy: SpectatorPolicy::Allowed,
            privacy: RoomPrivacy::Public,
            chess_clock_secs: 1_500,
            status: RoomLifecycleStatus::Waiting,
            latency_ms: 22,
        },
        RoomSummaryView {
            room_id: "r2".to_string(),
            name: "Penacony High Power".to_string(),
            host_name: "Aventurine".to_string(),
            format: LobbyRoomFormat::Commander,
            rule_zero_preset: "Upgraded".to_string(),
            seated_count: 3,
            max_seats: 4,
            spectator_count: 1,
            spectator_policy: SpectatorPolicy::Disabled,
            privacy: RoomPrivacy::PasswordProtected,
            chess_clock_secs: 1_200,
            status: RoomLifecycleStatus::Waiting,
            latency_ms: 35,
        },
        RoomSummaryView {
            room_id: "r3".to_string(),
            name: "Xianzhou Brawl Night".to_string(),
            host_name: "Jing Yuan".to_string(),
            format: LobbyRoomFormat::Brawl,
            rule_zero_preset: "Exhibition".to_string(),
            seated_count: 4,
            max_seats: 4,
            spectator_count: 12,
            spectator_policy: SpectatorPolicy::Allowed,
            privacy: RoomPrivacy::Public,
            chess_clock_secs: 900,
            status: RoomLifecycleStatus::InProgress,
            latency_ms: 14,
        },
    ]
}

fn sample_dfc() -> InspectableCardView {
    let mut dealt = BTreeMap::new();
    dealt.insert(1_u8, 18_u16);
    let mut taken = BTreeMap::new();
    taken.insert(2_u8, 21_u16);
    InspectableCardView {
        object_id: 900,
        owner_seat: 0,
        controller_seat: 0,
        commander_tax: 4,
        front_face: CardFaceView {
            face_name: "Chronicle Weaver".to_string(),
            mana_cost: "{2}{U/B}{R/P}".to_string(),
            mana_value: 4,
            mana_pips: parse_mana_pips("{2}{U/B}{R/P}"),
            type_line: "Legendary Creature — Rogue".to_string(),
            oracle_text: "Transform when an opponent draws two cards.".to_string(),
            keywords: vec!["Flash".to_string()],
            color_identity_pips: parse_color_identity_pips("UBR"),
            power: Some(3),
            toughness: Some(3),
            loyalty: None,
            flavor_text: "Ink remembers.".to_string(),
            art_key: "art/900f".to_string(),
        },
        back_face: Some(CardFaceView {
            face_name: "Echo of Midnight".to_string(),
            mana_cost: String::new(),
            mana_value: 4,
            mana_pips: Vec::new(),
            type_line: "Legendary Creature — Nightmare".to_string(),
            oracle_text: "Flying, Deathtouch.".to_string(),
            keywords: vec!["Flying".to_string(), "Deathtouch".to_string()],
            color_identity_pips: parse_color_identity_pips("UBR"),
            power: Some(5),
            toughness: Some(4),
            loyalty: None,
            flavor_text: String::new(),
            art_key: "art/900b".to_string(),
        }),
        commander_damage: Some(CommanderDamageSummary {
            dealt_by_seat: dealt,
            taken_by_seat: taken,
            lethal_threshold: 21,
        }),
        counters: BTreeMap::from([("+1/+1".to_string(), 2)]),
        rulings_tips: vec![RulingTip {
            cr_ref: "CR 712.8".to_string(),
            text: "Back face keeps front face mana value.".to_string(),
        }],
    }
}

fn sample_zone_cards(seat: u8, zone: DrawerZoneKind) -> Vec<ZoneCardEntry> {
    vec![
        ZoneCardEntry {
            object_id: 1,
            name: "Swiftfoot Boots".to_string(),
            mana_cost: "{2}".to_string(),
            mana_value: 2,
            type_line: "Artifact — Equipment".to_string(),
            oracle_text: "Equip {1}. Hexproof and haste.".to_string(),
            color_identity: "C".to_string(),
            owner_seat: seat,
            zone,
            commander_tax: 0,
        },
        ZoneCardEntry {
            object_id: 2,
            name: "Astral Titan".to_string(),
            mana_cost: "{4}{G}{G}".to_string(),
            mana_value: 6,
            type_line: "Creature — Giant".to_string(),
            oracle_text: "Trample. Search for two lands.".to_string(),
            color_identity: "G".to_string(),
            owner_seat: seat,
            zone,
            commander_tax: 0,
        },
        ZoneCardEntry {
            object_id: 3,
            name: "Counterflare".to_string(),
            mana_cost: "{U}{U}".to_string(),
            mana_value: 2,
            type_line: "Instant".to_string(),
            oracle_text: "Counter target spell.".to_string(),
            color_identity: "U".to_string(),
            owner_seat: seat,
            zone,
            commander_tax: 0,
        },
    ]
}

// --- Lobby Browser Tests ---

#[test]
fn lobby_browser_filters_by_search_format_open_seats_and_spectatable() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));
    assert_eq!(ux.lobby_browser.filtered_rooms().len(), 3);

    ux.apply(ClientUxInput::SetLobbyFormatFilter(Some(
        LobbyRoomFormat::Commander,
    )));
    assert_eq!(ux.lobby_browser.filtered_rooms().len(), 2);

    ux.apply(ClientUxInput::ToggleLobbyPublicOnly);
    assert_eq!(ux.lobby_browser.filtered_rooms().len(), 1);
    assert_eq!(ux.lobby_browser.filtered_rooms()[0].room_id, "r1");

    ux.apply(ClientUxInput::ClearLobbyFilters);
    ux.apply(ClientUxInput::ToggleLobbySpectatableOnly);
    assert_eq!(ux.lobby_browser.filtered_rooms().len(), 2);
    assert_eq!(ux.lobby_browser.filtered_rooms()[0].room_id, "r1");

    ux.apply(ClientUxInput::SetLobbySearch("jing yuan".to_string()));
    assert_eq!(ux.lobby_browser.filtered_rooms().len(), 1);
    assert_eq!(ux.lobby_browser.filtered_rooms()[0].room_id, "r3");

    ux.apply(ClientUxInput::ToggleLobbyOpenSeatsOnly);
    assert!(ux.lobby_browser.filtered_rooms().is_empty());
}

#[test]
fn lobby_browser_refresh_emits_request_and_clears_stale_selection() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));
    assert!(ux.lobby_browser.select_room("r2"));

    let acts = ux.apply(ClientUxInput::RefreshLobbyRooms);
    assert!(ux.lobby_browser.refreshing);
    assert!(acts.contains(&ClientUxAction::RequestRoomList));

    ux.apply(ClientUxInput::AdvanceTicks { delta: 42 });
    ux.apply(ClientUxInput::SyncLobbyRooms(vec![
        sample_rooms()[0].clone(),
    ]));
    assert!(!ux.lobby_browser.refreshing);
    assert_eq!(ux.lobby_browser.last_refresh_tick, 42);
    assert!(ux.lobby_browser.selected_room_id.is_none());
}

#[test]
fn lobby_browser_public_join_and_full_room_rejection() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));

    let acts = ux.apply(ClientUxInput::ClickJoinRoom {
        room_id: "r1".to_string(),
    });
    assert!(acts.contains(&ClientUxAction::JoinRoom {
        room_id: "r1".to_string(),
        password: None,
    }));

    let full_acts = ux.apply(ClientUxInput::ClickJoinRoom {
        room_id: "r3".to_string(),
    });
    assert!(
        full_acts
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );
}

#[test]
fn lobby_browser_password_prompt_empty_submit_and_server_rejection_retry() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));

    ux.apply(ClientUxInput::ClickJoinRoom {
        room_id: "r2".to_string(),
    });
    assert!(ux.lobby_browser.password_prompt.is_some());

    let empty_err = ux.apply(ClientUxInput::SubmitRoomPassword);
    assert!(
        empty_err
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );
    assert_eq!(
        ux.lobby_browser
            .password_prompt
            .as_ref()
            .expect("modal stays open")
            .attempt_count,
        1
    );

    ux.apply(ClientUxInput::SetPasswordInput("wrong".to_string()));
    let submit = ux.apply(ClientUxInput::SubmitRoomPassword);
    assert!(submit.contains(&ClientUxAction::JoinRoom {
        room_id: "r2".to_string(),
        password: Some("wrong".to_string()),
    }));

    ux.apply(ClientUxInput::RejectRoomPassword {
        room_id: "r2".to_string(),
        message: "Incorrect room password.".to_string(),
    });
    assert_eq!(
        ux.lobby_browser
            .password_prompt
            .as_ref()
            .expect("modal reopened")
            .error_message
            .as_deref(),
        Some("Incorrect room password.")
    );
}

#[test]
fn lobby_browser_spectate_enforces_room_policy() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));

    let ok_acts = ux.apply(ClientUxInput::ClickSpectateRoom {
        room_id: "r3".to_string(),
    });
    assert!(ok_acts.contains(&ClientUxAction::SpectateRoom {
        room_id: "r3".to_string(),
    }));

    let denied = ux.apply(ClientUxInput::ClickSpectateRoom {
        room_id: "r2".to_string(),
    });
    assert!(
        denied
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );
}

#[test]
fn lobby_browser_create_room_validation_and_success() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SetCreateRoomModalOpen(true));
    ux.apply(ClientUxInput::UpdateCreateRoomForm {
        name: "x".to_string(),
        format: LobbyRoomFormat::Commander,
        rule_zero_preset: "Core".to_string(),
        chess_clock_secs: 30,
        max_seats: 1,
        spectator_policy: SpectatorPolicy::Allowed,
        password: "pw".to_string(),
    });
    let invalid = ux.apply(ClientUxInput::SubmitCreateRoom);
    assert!(
        invalid
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );
    assert!(ux.lobby_browser.create_modal_open);

    ux.apply(ClientUxInput::UpdateCreateRoomForm {
        name: "Sunday Starlight Pod".to_string(),
        format: LobbyRoomFormat::Commander,
        rule_zero_preset: "Upgraded".to_string(),
        chess_clock_secs: 1_800,
        max_seats: 4,
        spectator_policy: SpectatorPolicy::Allowed,
        password: "stars".to_string(),
    });
    let ok = ux.apply(ClientUxInput::SubmitCreateRoom);
    assert!(!ux.lobby_browser.create_modal_open);
    assert!(ok.iter().any(|a| matches!(
        a,
        ClientUxAction::CreateRoom(req)
            if req.name == "Sunday Starlight Pod"
                && req.password.as_deref() == Some("stars")
                && req.allow_spectators
    )));
}

// --- Targeting Overlay Tests ---

#[test]
fn targeting_overlay_bezier_geometry_and_hover_preview() {
    let mut ux = ArenaClientUxState::new(0);
    let src = TargetAnchor::Card { object_id: 10 };
    let t1 = TargetAnchor::Card { object_id: 20 };
    let t2 = TargetAnchor::PlayerSeat { seat: 1 };

    ux.apply(ClientUxInput::RegisterAnchor {
        anchor: src.clone(),
        point: UiPoint::new(500, 900),
    });
    ux.apply(ClientUxInput::RegisterAnchor {
        anchor: t1.clone(),
        point: UiPoint::new(200, 200),
    });
    ux.apply(ClientUxInput::RegisterAnchor {
        anchor: t2.clone(),
        point: UiPoint::new(800, 200),
    });

    ux.apply(ClientUxInput::BeginTargeting {
        source: src,
        source_name: "Starlight Bolt".to_string(),
        prompt: "Select a target".to_string(),
        legal_targets: vec![t1.clone(), t2.clone()],
        constraints: TargetingConstraints::single(),
    });
    assert!(ux.targeting.is_legal_target(&t1));
    assert!(
        !ux.targeting
            .is_legal_target(&TargetAnchor::Card { object_id: 99 })
    );

    ux.apply(ClientUxInput::HoverTarget(Some(t1.clone())));
    assert_eq!(ux.targeting.arrows.len(), 1);
    assert!(!ux.targeting.arrows[0].confirmed);
    let mid = ux.targeting.arrows[0].sample_milli(500);
    assert!(mid.y_milli < 550, "bezier control lift curves upward");
    let (fx, fy) = mid.to_unit_f32();
    assert!((0.0..=1.0).contains(&fx) && (0.0..=1.0).contains(&fy));
}

#[test]
fn targeting_overlay_enforces_min_max_toggle_and_duplicate_rules() {
    let mut ux = ArenaClientUxState::new(0);
    let src = TargetAnchor::StackItem { stack_id: 5 };
    let a = TargetAnchor::Card { object_id: 1 };
    let b = TargetAnchor::Card { object_id: 2 };
    let c = TargetAnchor::Card { object_id: 3 };

    ux.apply(ClientUxInput::BeginTargeting {
        source: src.clone(),
        source_name: "Arcane Split".to_string(),
        prompt: "Choose 2 targets".to_string(),
        legal_targets: vec![a.clone(), b.clone(), c.clone()],
        constraints: TargetingConstraints::range(2, 2),
    });

    ux.apply(ClientUxInput::ClickTarget(a.clone()));
    assert!(!ux.targeting.can_confirm());
    let early = ux.apply(ClientUxInput::ConfirmTargeting);
    assert!(
        early
            .iter()
            .any(|act| matches!(act, ClientUxAction::ShowToast(_)))
    );

    ux.apply(ClientUxInput::ClickTarget(b.clone()));
    assert!(ux.targeting.can_confirm());

    let overflow = ux.apply(ClientUxInput::ClickTarget(c));
    assert!(
        overflow
            .iter()
            .any(|act| matches!(act, ClientUxAction::ShowToast(_)))
    );

    // Toggle off and back on.
    ux.apply(ClientUxInput::ClickTarget(a.clone()));
    assert_eq!(ux.targeting.selected_targets.len(), 1);
    ux.apply(ClientUxInput::ClickTarget(a.clone()));
    assert_eq!(ux.targeting.selected_targets.len(), 2);

    let confirmed = ux.apply(ClientUxInput::ConfirmTargeting);
    assert!(!ux.targeting.active);
    assert!(confirmed.iter().any(|act| matches!(
        act,
        ClientUxAction::ConfirmTargets(sel)
            if sel.source == src && sel.selected_targets == vec![b.clone(), a.clone()]
    )));
}

#[test]
fn targeting_overlay_rejects_insufficient_legal_targets_and_cancels_on_esc() {
    let mut ux = ArenaClientUxState::new(0);
    let src = TargetAnchor::Card { object_id: 7 };
    let a = TargetAnchor::Card { object_id: 1 };

    let bad = ux.apply(ClientUxInput::BeginTargeting {
        source: src.clone(),
        source_name: "Hex".to_string(),
        prompt: "Destroy six creatures".to_string(),
        legal_targets: vec![a.clone()],
        constraints: TargetingConstraints::range(6, 6),
    });
    assert!(!ux.targeting.active);
    assert!(
        bad.iter()
            .any(|act| matches!(act, ClientUxAction::ShowToast(_)))
    );

    ux.apply(ClientUxInput::BeginTargeting {
        source: src,
        source_name: "Bolt".to_string(),
        prompt: "Choose target".to_string(),
        legal_targets: vec![a.clone()],
        constraints: TargetingConstraints::single(),
    });
    ux.apply(ClientUxInput::ClickTarget(a));
    assert!(ux.targeting.active);

    ux.apply(ClientUxInput::PressEscape);
    assert!(!ux.targeting.active);
    assert!(ux.targeting.arrows.is_empty());
    assert!(ux.targeting.selected_targets.is_empty());
}

#[test]
fn targeting_overlay_supports_duplicate_targets_when_allowed() {
    let mut ux = ArenaClientUxState::new(0);
    let t = TargetAnchor::PlayerSeat { seat: 2 };
    ux.apply(ClientUxInput::BeginTargeting {
        source: TargetAnchor::Card { object_id: 55 },
        source_name: "Volley".to_string(),
        prompt: "Pick up to 3 targets (may repeat)".to_string(),
        legal_targets: vec![t.clone()],
        constraints: TargetingConstraints {
            min_targets: 1,
            max_targets: 3,
            allow_duplicates: true,
        },
    });
    ux.apply(ClientUxInput::ClickTarget(t.clone()));
    ux.apply(ClientUxInput::ClickTarget(t.clone()));
    assert_eq!(ux.targeting.selected_targets.len(), 2);
    assert_eq!(ux.targeting.arrows.len(), 2);
}

// --- Stack Visualizer & Priority Control Tests ---

#[test]
fn stack_inspector_orders_lifo_with_seat_colors_and_target_links() {
    let mut ux = ArenaClientUxState::new(0);
    let items = vec![
        StackItemView {
            stack_id: 20,
            source_object_id: 200,
            label: "Negate".to_string(),
            controller_seat: 2,
            kind_label: "Spell".to_string(),
            target_labels: vec!["Sol Ring".to_string()],
            mana_cost: "{1}{U}".to_string(),
            oracle_preview: "Counter target noncreature spell.".to_string(),
            is_ability: false,
        },
        StackItemView {
            stack_id: 10,
            source_object_id: 100,
            label: "Sol Ring".to_string(),
            controller_seat: 0,
            kind_label: "Spell".to_string(),
            target_labels: Vec::new(),
            mana_cost: "{1}".to_string(),
            oracle_preview: "Add {C}{C}.".to_string(),
            is_ability: false,
        },
    ];
    ux.stack_inspector.sync_from_gui_stack(&items, 0);
    assert_eq!(ux.stack_inspector.entries.len(), 2);
    assert!(ux.stack_inspector.entries[0].resolves_next);
    assert_eq!(ux.stack_inspector.entries[0].rank, 1);
    assert_eq!(
        ux.stack_inspector.entries[0].controller_color_hex,
        seat_color_hex(2)
    );
    assert_eq!(
        ux.stack_inspector.entries[0].controller_color_name,
        seat_color_name(2)
    );
    assert_eq!(ux.stack_inspector.active_target_links().len(), 1);

    let anchor = TargetAnchor::StackItem { stack_id: 10 };
    ux.stack_inspector
        .bind_target_anchor(20, "Sol Ring", anchor.clone());
    assert_eq!(
        ux.stack_inspector.active_target_links()[0].target_anchor,
        Some(anchor)
    );
}

#[test]
fn stack_priority_f2_auto_pass_clears_when_stack_empties() {
    let mut ux = ArenaClientUxState::new(0);
    let item = StackItemView {
        stack_id: 1,
        source_object_id: 10,
        label: "Opt".to_string(),
        controller_seat: 1,
        kind_label: "Spell".to_string(),
        target_labels: Vec::new(),
        mana_cost: "{U}".to_string(),
        oracle_preview: "Scry 1, draw 1.".to_string(),
        is_ability: false,
    };
    ux.stack_inspector.sync_from_gui_stack(&[item], 0);
    ux.apply(ClientUxInput::PressF2AutoPassStack);
    assert_eq!(
        ux.stack_inspector.yield_mode,
        PriorityYieldMode::AutoPassStackF2
    );
    assert!(ux.stack_inspector.should_auto_pass(false));

    ux.stack_inspector.sync_from_gui_stack(&[], 0);
    assert_eq!(ux.stack_inspector.yield_mode, PriorityYieldMode::None);
    assert!(!ux.stack_inspector.should_auto_pass(false));
}

#[test]
fn stack_priority_f6_and_full_control_precedence_and_new_turn_reset() {
    let mut ux = ArenaClientUxState::new(0);
    ux.stack_inspector.sync_from_gui_stack(&[], 0);

    ux.apply(ClientUxInput::PressF6AutoPassEndStep);
    assert!(ux.stack_inspector.should_auto_pass(false));
    assert!(!ux.stack_inspector.should_auto_pass(true));

    // Ctrl overrides F6.
    ux.apply(ClientUxInput::PressCtrlFullControl);
    assert_eq!(ux.stack_inspector.full_control, FullControlHold::HoldStep);
    assert_eq!(ux.stack_inspector.yield_mode, PriorityYieldMode::None);
    assert!(!ux.stack_inspector.should_auto_pass(false));

    // Cycling Ctrl goes HoldStep -> Locked -> Off.
    ux.apply(ClientUxInput::PressCtrlFullControl);
    assert_eq!(ux.stack_inspector.full_control, FullControlHold::Locked);
    ux.apply(ClientUxInput::NotifyNewTurn);
    assert_eq!(ux.stack_inspector.full_control, FullControlHold::Locked);
    ux.apply(ClientUxInput::PressCtrlFullControl);
    assert_eq!(ux.stack_inspector.full_control, FullControlHold::Off);
}

#[test]
fn stack_respond_and_resolve_top_require_local_priority() {
    let mut ux = ArenaClientUxState::new(0);
    let item = StackItemView {
        stack_id: 9,
        source_object_id: 99,
        label: "Shock".to_string(),
        controller_seat: 1,
        kind_label: "Spell".to_string(),
        target_labels: vec!["Stelle".to_string()],
        mana_cost: "{R}".to_string(),
        oracle_preview: "Deal 2 damage.".to_string(),
        is_ability: false,
    };
    ux.stack_inspector
        .sync_from_gui_stack(std::slice::from_ref(&item), 1);
    let no_prio = ux.apply(ClientUxInput::ClickRespondToStack);
    assert!(
        no_prio
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );

    ux.stack_inspector.sync_from_gui_stack(&[item], 0);
    let resp = ux.apply(ClientUxInput::ClickRespondToStack);
    assert!(resp.contains(&ClientUxAction::RespondToStack));
    assert_eq!(ux.stack_inspector.full_control, FullControlHold::HoldStep);

    let res = ux.apply(ClientUxInput::ClickResolveTop);
    assert!(res.contains(&ClientUxAction::ResolveTopOfStack));
}

// --- Card Inspector Tests ---

#[test]
fn card_inspector_parses_hybrid_phyrexian_and_color_identity_pips() {
    let pips = parse_mana_pips("{2}{W/U}{B/P}{X}{C}");
    assert_eq!(
        pips,
        vec![
            ManaPip::Generic(2),
            ManaPip::Hybrid('W', 'U'),
            ManaPip::Phyrexian('B'),
            ManaPip::VariableX,
            ManaPip::Colorless,
        ]
    );
    assert_eq!(
        parse_color_identity_pips("WUBW"),
        vec![ManaPip::White, ManaPip::Blue, ManaPip::Black]
    );
}

#[test]
fn card_inspector_hover_pin_dfc_flip_and_commander_damage() {
    let mut ux = ArenaClientUxState::new(0);
    let dfc = sample_dfc();
    ux.apply(ClientUxInput::HoverInspectCard(Some(dfc.clone())));
    assert_eq!(
        ux.card_inspector
            .displayed_face()
            .map(|f| f.face_name.as_str()),
        Some("Chronicle Weaver")
    );

    ux.apply(ClientUxInput::ToggleInspectorFlipFace);
    assert_eq!(ux.card_inspector.active_face, InspectedFace::Back);
    assert_eq!(
        ux.card_inspector
            .displayed_face()
            .map(|f| f.face_name.as_str()),
        Some("Echo of Midnight")
    );

    let dmg = ux
        .card_inspector
        .active_card()
        .and_then(|c| c.commander_damage.as_ref())
        .expect("commander damage summary");
    assert!(dmg.has_lethal_threat());
    assert_eq!(dmg.remaining_to_lethal(1), 3);

    ux.apply(ClientUxInput::PinInspectCard(dfc));
    ux.apply(ClientUxInput::HoverInspectCard(None));
    assert!(ux.card_inspector.active_card().is_some());
    ux.apply(ClientUxInput::SetInspectorZoom(400));
    assert_eq!(ux.card_inspector.zoom_percent, 250);
    ux.apply(ClientUxInput::ToggleInspectorRulings);
    assert!(ux.card_inspector.rulings_expanded);
    ux.apply(ClientUxInput::PressEscape);
    assert!(ux.card_inspector.active_card().is_none());
}

#[test]
fn card_inspector_from_gui_card_extracts_keywords_and_single_face_rejects_flip() {
    let gui_card = GuiCardView {
        object_id: 42,
        name: "Sky Knight".to_string(),
        mana_cost: "{1}{W}{U}".to_string(),
        mana_value: 3,
        type_line: "Creature — Knight".to_string(),
        oracle_text: "Flying, Vigilance.".to_string(),
        power: Some(2),
        toughness: Some(3),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Battlefield,
        legality: LegalityStatus::LegalAttacker,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: vec![CardBadgeKind::Flying, CardBadgeKind::Vigilance],
        art_key: "art/42".to_string(),
        color_identity: "WU".to_string(),
    };
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::PinInspectCard(
        InspectableCardView::from_gui_card(&gui_card),
    ));
    assert!(!ux.card_inspector.toggle_flip_face());
    assert_eq!(
        ux.card_inspector.displayed_face().expect("face").keywords,
        vec!["Flying", "Vigilance"]
    );
}

// --- Zone Drawer Tests ---

#[test]
fn zone_drawer_redacts_opponent_library_and_non_tutor_own_library() {
    let mut ux = ArenaClientUxState::new(0);
    let sync_denied = ux.apply(ClientUxInput::SyncZoneCards {
        seat: 1,
        zone: DrawerZoneKind::LibraryTutor,
        cards: sample_zone_cards(1, DrawerZoneKind::LibraryTutor),
    });
    assert!(
        sync_denied
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );

    let open_opp = ux.apply(ClientUxInput::OpenZoneDrawer {
        target_seat: 1,
        zone: DrawerZoneKind::LibraryTutor,
    });
    assert!(!ux.zone_drawer.open);
    assert!(
        open_opp
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );

    let open_own_no_tutor = ux.apply(ClientUxInput::OpenZoneDrawer {
        target_seat: 0,
        zone: DrawerZoneKind::LibraryTutor,
    });
    assert!(!ux.zone_drawer.open);
    assert!(
        open_own_no_tutor
            .iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );
}

#[test]
fn zone_drawer_tutor_search_filters_sorts_and_purges_on_end() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::BeginTutorSearch {
        library_cards: sample_zone_cards(0, DrawerZoneKind::LibraryTutor),
    });
    assert!(ux.zone_drawer.open);
    assert_eq!(ux.zone_drawer.visible_cards().len(), 3);

    ux.apply(ClientUxInput::SetZoneSortOrder(ZoneSortOrder::ManaValueAsc));
    assert_eq!(ux.zone_drawer.visible_cards()[0].mana_value, 2);

    ux.apply(ClientUxInput::SetZoneSearch("trample".to_string()));
    assert_eq!(ux.zone_drawer.visible_cards().len(), 1);
    let pick = ux.apply(ClientUxInput::ClickZoneCard { object_id: 2 });
    assert!(pick.contains(&ClientUxAction::PickTutorCard {
        object_id: 2,
        name: "Astral Titan".to_string(),
    }));

    ux.apply(ClientUxInput::EndTutorSearch);
    assert!(!ux.zone_drawer.open);
    assert!(ux.zone_drawer.visible_cards().is_empty());
}

#[test]
fn zone_drawer_type_tabs_and_click_to_target_integration() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SyncZoneCards {
        seat: 2,
        zone: DrawerZoneKind::Graveyard,
        cards: sample_zone_cards(2, DrawerZoneKind::Graveyard),
    });
    ux.apply(ClientUxInput::OpenZoneDrawer {
        target_seat: 2,
        zone: DrawerZoneKind::Graveyard,
    });
    ux.apply(ClientUxInput::SetZoneTypeTab(CardTypeTab::Instant));
    assert_eq!(ux.zone_drawer.visible_cards().len(), 1);

    let target_anchor = TargetAnchor::ZoneCard {
        seat: 2,
        zone: CardZone::Graveyard,
        object_id: 3,
    };
    ux.apply(ClientUxInput::BeginTargeting {
        source: TargetAnchor::Card { object_id: 88 },
        source_name: "Grave Snatch".to_string(),
        prompt: "Target instant in graveyard".to_string(),
        legal_targets: vec![target_anchor.clone()],
        constraints: TargetingConstraints::single(),
    });
    let acts = ux.apply(ClientUxInput::ClickZoneCard { object_id: 3 });
    assert!(ux.targeting.is_selected(&target_anchor));
    assert!(
        acts.iter()
            .any(|a| matches!(a, ClientUxAction::PlaySfxCue(_)))
    );
}

// --- Combat Blocker Order Modal Tests ---

#[test]
fn blocker_order_reorders_and_computes_standard_lethal_split() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::OpenBlockerOrderModal {
        attacker_id: 100,
        attacker_name: "Express Golem".to_string(),
        attacker_power: 6,
        defender_seat: 1,
        profile: AttackerDamageProfile::Standard,
        blockers: vec![
            BlockerOrderEntry {
                blocker_id: 1,
                name: "Wall of Glass".to_string(),
                power: 0,
                toughness: 4,
                damage_marked: 0,
                indestructible: false,
            },
            BlockerOrderEntry {
                blocker_id: 2,
                name: "Scout".to_string(),
                power: 2,
                toughness: 2,
                damage_marked: 1,
                indestructible: false,
            },
        ],
    });
    let p1 = ux.blocker_order.compute_damage_preview();
    assert_eq!(p1.slots[0].assigned_damage, 4);
    assert_eq!(p1.slots[1].assigned_damage, 2); // leftover power assigned to last blocker
    assert_eq!(p1.trample_spillover, 0);

    ux.apply(ClientUxInput::MoveBlockerUp { blocker_id: 2 });
    let p2 = ux.blocker_order.compute_damage_preview();
    assert_eq!(p2.slots[0].blocker_id, 2);
    assert_eq!(p2.slots[0].lethal_required, 1);
    assert_eq!(p2.slots[0].assigned_damage, 1);
    assert_eq!(p2.slots[1].assigned_damage, 5);
}

#[test]
fn blocker_order_deathtouch_trample_and_indestructible_spillover() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::OpenBlockerOrderModal {
        attacker_id: 200,
        attacker_name: "Venom Leviathan".to_string(),
        attacker_power: 8,
        defender_seat: 2,
        profile: AttackerDamageProfile::DeathtouchTrample,
        blockers: vec![
            BlockerOrderEntry {
                blocker_id: 10,
                name: "Immortal Bastion".to_string(),
                power: 1,
                toughness: 10,
                damage_marked: 0,
                indestructible: true,
            },
            BlockerOrderEntry {
                blocker_id: 11,
                name: "Iron Knight".to_string(),
                power: 3,
                toughness: 5,
                damage_marked: 0,
                indestructible: false,
            },
        ],
    });
    let preview = ux.blocker_order.compute_damage_preview();
    assert_eq!(preview.slots[0].assigned_damage, 1);
    assert_eq!(preview.slots[1].assigned_damage, 1);
    assert_eq!(preview.trample_spillover, 6);
    assert!(preview.legal_assignment);

    let acts = ux.apply(ClientUxInput::ConfirmBlockerOrder);
    assert!(!ux.blocker_order.open);
    assert!(acts.iter().any(|a| matches!(
        a,
        ClientUxAction::ConfirmBlockerOrder(order)
            if order.ordered_blocker_ids == vec![10, 11] && order.trample_spillover == 6
    )));
}

#[test]
fn blocker_order_rejects_illegal_manual_split_before_lethal() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::OpenBlockerOrderModal {
        attacker_id: 300,
        attacker_name: "Rampaging Beast".to_string(),
        attacker_power: 5,
        defender_seat: 3,
        profile: AttackerDamageProfile::Trample,
        blockers: vec![
            BlockerOrderEntry {
                blocker_id: 21,
                name: "Guard A".to_string(),
                power: 2,
                toughness: 3,
                damage_marked: 0,
                indestructible: false,
            },
            BlockerOrderEntry {
                blocker_id: 22,
                name: "Guard B".to_string(),
                power: 2,
                toughness: 3,
                damage_marked: 0,
                indestructible: false,
            },
        ],
    });
    ux.apply(ClientUxInput::SetBlockerManualDamage {
        blocker_id: 21,
        damage: 1,
    });
    ux.apply(ClientUxInput::SetBlockerManualDamage {
        blocker_id: 22,
        damage: 2,
    });
    let bad = ux.apply(ClientUxInput::ConfirmBlockerOrder);
    assert!(ux.blocker_order.open);
    assert!(
        bad.iter()
            .any(|a| matches!(a, ClientUxAction::ShowToast(_)))
    );

    ux.apply(ClientUxInput::ResetBlockerDamageAuto);
    let preview = ux.blocker_order.compute_damage_preview();
    assert!(preview.legal_assignment);
    assert_eq!(preview.slots[0].assigned_damage, 3);
    assert_eq!(preview.slots[1].assigned_damage, 2);
}

// --- Phase Stops & CR 903.9a Modal Tests ---

#[test]
fn phase_stops_bar_tracks_own_and_opponent_turns_independently() {
    let mut ux = ArenaClientUxState::new(0);
    assert_eq!(ux.phase_stops.pills(TurnOwnership::OwnTurn).len(), 9);
    assert!(
        ux.phase_stops
            .is_enabled(TurnOwnership::OwnTurn, PhaseStop::Main1)
    );
    assert!(
        !ux.phase_stops
            .is_enabled(TurnOwnership::OpponentTurn, PhaseStop::Main1)
    );

    let acts = ux.apply(ClientUxInput::TogglePhaseStop {
        owner: TurnOwnership::OpponentTurn,
        stop: PhaseStop::Upkeep,
    });
    assert!(acts.contains(&ClientUxAction::PhaseStopChanged {
        owner: TurnOwnership::OpponentTurn,
        stop: PhaseStop::Upkeep,
        enabled: true,
    }));

    ux.phase_stops.sync_current_step(PhaseStop::Upkeep, false);
    assert!(ux.phase_stops.should_stop_now());
    ux.phase_stops.sync_current_step(PhaseStop::Upkeep, true);
    assert!(!ux.phase_stops.should_stop_now());
}

#[test]
fn command_zone_prompt_queues_partner_commanders_and_resolves_in_fifo_order() {
    let mut ux = ArenaClientUxState::new(0);
    let p1 = PendingCommandZonePrompt {
        prompt_id: 1,
        commander_id: 101,
        commander_name: "Partner One".to_string(),
        owner_seat: 0,
        destination: CommandZoneDestination::Graveyard,
        current_commander_tax: 0,
        next_commander_tax: 2,
        hint_text: "May return to command zone.".to_string(),
    };
    let p2 = PendingCommandZonePrompt {
        prompt_id: 2,
        commander_id: 102,
        commander_name: "Partner Two".to_string(),
        owner_seat: 0,
        destination: CommandZoneDestination::Exile,
        current_commander_tax: 2,
        next_commander_tax: 4,
        hint_text: "May leave in exile.".to_string(),
    };
    assert_eq!(p1.return_button_label(), "Return to Command Zone (+2 Tax)");
    assert_eq!(p2.leave_button_label(), "Leave in Exile");

    ux.apply(ClientUxInput::EnqueueCommandZonePrompt(p1));
    ux.apply(ClientUxInput::EnqueueCommandZonePrompt(p2));
    assert!(ux.command_zone_prompt.is_open());

    let r1 = ux.apply(ClientUxInput::ChooseCommandZoneAction {
        decision: CommandZoneDecision::LeaveInDestination,
    });
    assert!(r1.contains(&ClientUxAction::ResolveCommandZoneChoice {
        prompt_id: 1,
        commander_id: 101,
        decision: CommandZoneDecision::LeaveInDestination,
    }));
    assert_eq!(
        ux.command_zone_prompt
            .active_prompt()
            .expect("second partner queued")
            .prompt_id,
        2
    );

    let r2 = ux.apply(ClientUxInput::ChooseCommandZoneAction {
        decision: CommandZoneDecision::ReturnToCommandZone,
    });
    assert!(r2.contains(&ClientUxAction::ResolveCommandZoneChoice {
        prompt_id: 2,
        commander_id: 102,
        decision: CommandZoneDecision::ReturnToCommandZone,
    }));
    assert!(!ux.command_zone_prompt.is_open());
}

// --- Integration, Determinism & Showcase Tests ---

#[test]
fn sync_from_gui_table_view_updates_stack_priority_and_phase_bar() {
    let mut ux = ArenaClientUxState::new(0);
    let table = GuiTableView {
        turn_number: 5,
        active_seat: 2,
        priority_seat: 1,
        current_phase: PhaseStop::Blockers,
        combat_mode: CombatStepMode::DeclareBlockers,
        local_player: LocalPlayerView {
            seat: 1,
            player_name: "March".to_string(),
            deck_name: "Deck".to_string(),
            life: 36,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: "{W}{U}".to_string(),
            available_mana: 2,
            land_drops_remaining: 0,
            library_count: 80,
            graveyard_count: 3,
            exile_count: 1,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::HasPriority,
        },
        opponents: Vec::new(),
        stack: vec![StackItemView {
            stack_id: 77,
            source_object_id: 700,
            label: "Instant Shield".to_string(),
            controller_seat: 1,
            kind_label: "Spell".to_string(),
            target_labels: vec!["March".to_string()],
            mana_cost: "{W}".to_string(),
            oracle_preview: "Gain hexproof.".to_string(),
            is_ability: false,
        }],
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    };
    ux.apply(ClientUxInput::SyncFromTableView(Box::new(table)));
    assert_eq!(ux.local_seat, 1);
    assert!(ux.stack_inspector.local_has_priority());
    assert_eq!(ux.phase_stops.current_step, PhaseStop::Blockers);
    assert_eq!(
        ux.phase_stops.current_turn_owner,
        TurnOwnership::OpponentTurn
    );
    assert!(ux.phase_stops.should_stop_now());
}

#[test]
fn state_json_roundtrip_and_digest_determinism() {
    let mut a = ArenaClientUxState::new(0);
    let mut b = ArenaClientUxState::new(0);
    a.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));
    b.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));
    assert_eq!(a.deterministic_digest(), b.deterministic_digest());

    let encoded = serde_json::to_string(&a).expect("serialize");
    let decoded: ArenaClientUxState = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded, a);
}

#[test]
fn showcase_arena_client_ux_passes_all_checks_and_emits_valid_json() {
    let report = showcase_arena_client_ux();
    assert!(report.all_checks_passed);
    assert_eq!(report.filtered_lobby_rooms, 2);
    assert_eq!(report.trample_spillover_preview, 5);
    assert!(report.password_modal_verified);
    assert!(report.priority_modes_verified);
    assert!(report.dfc_flip_verified);
    assert!(report.zone_redaction_verified);
    assert!(report.command_zone_modal_verified);

    let json = showcase_arena_client_ux_json().expect("showcase json");
    assert!(json.contains("all_checks_passed"));
}

#[test]
fn escape_closes_transient_overlays_in_priority_order() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::SyncLobbyRooms(sample_rooms()));
    ux.apply(ClientUxInput::SetCreateRoomModalOpen(true));
    ux.apply(ClientUxInput::ClickJoinRoom {
        room_id: "r2".to_string(),
    });
    ux.apply(ClientUxInput::SyncZoneCards {
        seat: 0,
        zone: DrawerZoneKind::Exile,
        cards: sample_zone_cards(0, DrawerZoneKind::Exile),
    });
    ux.apply(ClientUxInput::OpenZoneDrawer {
        target_seat: 0,
        zone: DrawerZoneKind::Exile,
    });
    ux.apply(ClientUxInput::BeginTargeting {
        source: TargetAnchor::Card { object_id: 1 },
        source_name: "Ping".to_string(),
        prompt: "Pick".to_string(),
        legal_targets: vec![TargetAnchor::PlayerSeat { seat: 1 }],
        constraints: TargetingConstraints::single(),
    });

    ux.apply(ClientUxInput::PressEscape);
    assert!(!ux.targeting.active);
    assert!(ux.lobby_browser.password_prompt.is_some());

    ux.apply(ClientUxInput::PressEscape);
    assert!(ux.lobby_browser.password_prompt.is_none());
    assert!(ux.lobby_browser.create_modal_open);

    ux.apply(ClientUxInput::PressEscape);
    assert!(!ux.lobby_browser.create_modal_open);
    assert!(ux.zone_drawer.open);

    ux.apply(ClientUxInput::PressEscape);
    assert!(!ux.zone_drawer.open);
}

#[test]
fn toast_expiry_and_zone_drawer_command_zone_access() {
    let mut ux = ArenaClientUxState::new(0);
    ux.apply(ClientUxInput::ClickJoinRoom {
        room_id: "missing-room".to_string(),
    });
    assert_eq!(ux.toasts.len(), 1);
    ux.apply(ClientUxInput::AdvanceTicks { delta: 500 });
    assert!(ux.toasts.is_empty());

    ux.apply(ClientUxInput::SyncZoneCards {
        seat: 3,
        zone: DrawerZoneKind::CommandZone,
        cards: sample_zone_cards(3, DrawerZoneKind::CommandZone),
    });
    ux.apply(ClientUxInput::OpenZoneDrawer {
        target_seat: 3,
        zone: DrawerZoneKind::CommandZone,
    });
    assert!(ux.zone_drawer.open);
    assert_eq!(ux.zone_drawer.visible_cards().len(), 3);
}
