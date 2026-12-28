#![forbid(unsafe_code)]
//! Regression tests for `ef-arena-client-ux` audit findings.

use std::collections::BTreeMap;

use ef_arena_client_ux::{
    ArenaClientUxState, AttackerDamageProfile, BlockerOrderEntry, BlockerOrderModal, ClientUxToast,
    CreateRoomForm, DrawerZoneKind, LobbyRoomFormat, MAX_UX_TOASTS, SpectatorPolicy, TargetAnchor,
    TargetingArrowDescriptor, TargetingConstraints, TargetingOverlay, UiPoint, ZoneCardEntry,
};
use ef_arena_gui_state::{
    CombatStepMode, GuiTableView, LocalPlayerView, PhaseStop, SeatTurnState, ToastSeverity,
};

#[test]
fn blocker_order_prevents_overflow_and_negative_manual_damage() {
    let entry = BlockerOrderEntry {
        blocker_id: 1,
        name: "Extreme Blocker".to_string(),
        power: 0,
        toughness: i32::MIN,
        damage_marked: 5,
        indestructible: false,
    };
    assert_eq!(entry.remaining_toughness(), 0);

    let entry_neg_marked = BlockerOrderEntry {
        blocker_id: 2,
        name: "Neg Marked Blocker".to_string(),
        power: 0,
        toughness: 10,
        damage_marked: i32::MIN,
        indestructible: false,
    };
    assert_eq!(entry_neg_marked.remaining_toughness(), i32::MAX);

    let mut modal = BlockerOrderModal::new();
    modal.open_for(
        10,
        "Titan".to_string(),
        5,
        1,
        AttackerDamageProfile::Trample,
        vec![BlockerOrderEntry {
            blocker_id: 1,
            name: "Guard".to_string(),
            power: 2,
            toughness: 3,
            damage_marked: 0,
            indestructible: false,
        }],
    );
    // Simulate deserialized negative manual override.
    modal.manual_overrides.insert(1, -10);
    let preview = modal.compute_damage_preview();
    assert_eq!(preview.slots[0].assigned_damage, 0);
    assert_eq!(preview.total_assigned_to_blockers, 0);
    assert_eq!(preview.trample_spillover, 0);
    assert_eq!(preview.unassigned_power, 5);
    assert!(!preview.legal_assignment);
}

#[test]
fn targeting_bezier_handles_extreme_coords_and_rejects_duplicate_legal_targets() {
    let arrow = TargetingArrowDescriptor::bezier(
        TargetAnchor::Card { object_id: 1 },
        TargetAnchor::Card { object_id: 2 },
        UiPoint::new(i32::MIN, i32::MIN),
        UiPoint::new(i32::MAX, i32::MAX),
        ef_arena_client_ux::ArrowColorRole::SpellTarget,
        "Extreme".to_string(),
        true,
    );
    let sample = arrow.sample_milli(500);
    let _ = sample.to_unit_f32();

    let mut overlay = TargetingOverlay::new();
    let dup = TargetAnchor::Card { object_id: 7 };
    let res = overlay.begin(
        TargetAnchor::Card { object_id: 1 },
        "Twin Target".to_string(),
        "Pick two distinct targets".to_string(),
        vec![dup.clone(), dup],
        TargetingConstraints::range(2, 2),
    );
    assert!(res.is_err());
    assert!(!overlay.active);
}

#[test]
fn create_room_form_counts_chars_and_enforces_password_upper_bound() {
    let too_long_pw = CreateRoomForm {
        name: "Valid Room".to_string(),
        format: LobbyRoomFormat::Commander,
        rule_zero_preset: "Core".to_string(),
        chess_clock_secs: 900,
        max_seats: 4,
        spectator_policy: SpectatorPolicy::Allowed,
        password: "a".repeat(129),
    };
    assert!(too_long_pw.build_request().is_err());

    let short_name_utf8 = CreateRoomForm {
        name: "\u{00e9}\u{00e9}".to_string(), // 4 UTF-8 bytes, only 2 chars
        format: LobbyRoomFormat::Commander,
        rule_zero_preset: "Core".to_string(),
        chess_clock_secs: 900,
        max_seats: 4,
        spectator_policy: SpectatorPolicy::Allowed,
        password: String::new(),
    };
    assert!(short_name_utf8.build_request().is_err());
}

#[test]
fn seat_switch_purges_tutor_library_and_toast_cap_drains_deserialized_excess() {
    let mut ux = ArenaClientUxState::new(0);
    ux.zone_drawer.begin_tutor_search(vec![ZoneCardEntry {
        object_id: 99,
        name: "Secret Card".to_string(),
        mana_cost: "{1}".to_string(),
        mana_value: 1,
        type_line: "Artifact".to_string(),
        oracle_text: "Hidden.".to_string(),
        color_identity: "C".to_string(),
        owner_seat: 0,
        zone: DrawerZoneKind::LibraryTutor,
        commander_tax: 0,
    }]);
    assert!(ux.zone_drawer.tutor_search_active);

    let table = GuiTableView {
        turn_number: 1,
        active_seat: 1,
        priority_seat: 1,
        current_phase: PhaseStop::Main1,
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: 1,
            player_name: "SeatOne".to_string(),
            deck_name: "Deck".to_string(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: String::new(),
            available_mana: 0,
            land_drops_remaining: 1,
            library_count: 99,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::HasPriority,
        },
        opponents: Vec::new(),
        stack: Vec::new(),
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    };
    ux.sync_from_table_view(&table);
    assert!(!ux.zone_drawer.tutor_search_active);
    assert!(ux.zone_drawer.visible_cards().is_empty());
    assert!(
        !ux.zone_drawer
            .contents
            .contains_key(&(0, DrawerZoneKind::LibraryTutor))
    );

    // Inflate toasts past MAX_UX_TOASTS as if deserialized from untrusted state.
    for i in 0..(MAX_UX_TOASTS + 4) {
        ux.toasts.push(ClientUxToast {
            id: i as u64,
            code: "OLD".to_string(),
            message: "old".to_string(),
            severity: ToastSeverity::Info,
            expires_at_tick: 1000,
        });
    }
    let _ = ux.apply(ef_arena_client_ux::ClientUxInput::ClickJoinRoom {
        room_id: "missing".to_string(),
    });
    assert_eq!(ux.toasts.len(), MAX_UX_TOASTS);
}
