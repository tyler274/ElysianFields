//! Integration QA for `ef-arena-client-ux`: end-to-end showcase determinism,
//! lobby/password/filter flow, toast cap & expiry invariants, auto-pass UX
//! banner safety, hypergeometric draw-odds bounds, and pure-ASCII accessibility.

#![forbid(unsafe_code)]

use ef_arena_client_ux::{
    ArenaClientUxState, AutoPassUxInputs, AutoPassUxStatus, ClientUxInput, DRAW_ODDS_BPS_SCALE,
    DrawOddsError, LobbyRoomFormat, MAX_HYPERGEOM_POPULATION, MAX_UX_TOASTS, ManaPip,
    RoomLifecycleStatus, RoomPrivacy, RoomSummaryView, SpectatorPolicy,
    evaluate_auto_pass_ux_banner, hypergeometric_at_least_bps, hypergeometric_exact_bps,
    parse_mana_pips, seat_color_hex, seat_color_name, showcase_arena_client_ux,
    showcase_arena_client_ux_json,
};

fn sample_room(id: &str, name: &str, privacy: RoomPrivacy, players: u8) -> RoomSummaryView {
    RoomSummaryView {
        room_id: id.to_owned(),
        name: name.to_owned(),
        host_name: "HostSeat".to_owned(),
        format: LobbyRoomFormat::Commander,
        rule_zero_preset: "Core".to_owned(),
        seated_count: players,
        max_seats: 4,
        privacy,
        spectator_policy: SpectatorPolicy::Allowed,
        spectator_count: 0,
        status: RoomLifecycleStatus::Waiting,
        chess_clock_secs: 600,
        latency_ms: 18,
    }
}

#[test]
fn showcase_flow_and_json_export_are_deterministic_and_pass_all_checks() {
    let first = showcase_arena_client_ux();
    let second = showcase_arena_client_ux();
    assert!(first.all_checks_passed);
    assert!(first.password_modal_verified);
    assert!(first.priority_modes_verified);
    assert!(first.dfc_flip_verified);
    assert!(first.zone_redaction_verified);
    assert!(first.command_zone_modal_verified);
    assert_eq!(first, second);
    assert_ne!(first.final_state_digest, 0);
    assert_eq!(first.final_state_digest, second.final_state_digest);

    let json = showcase_arena_client_ux_json().expect("showcase json serializes");
    assert!(json.is_ascii());
    assert!(!json.is_empty());
}

#[test]
fn lobby_filtering_password_rejection_toast_cap_and_ascii_labels_hold() {
    let mut ux = ArenaClientUxState::new(0);
    let rooms = vec![
        sample_room("r1", "Public Pod", RoomPrivacy::Public, 2),
        sample_room("r2", "Private Pod", RoomPrivacy::PasswordProtected, 3),
        sample_room("r3", "Full Pod", RoomPrivacy::Public, 4),
    ];
    let _ = ux.apply(ClientUxInput::SyncLobbyRooms(rooms));

    // Password-protected room opens prompt; server rejection records banner safely.
    let _ = ux.apply(ClientUxInput::ClickJoinRoom {
        room_id: "r2".to_owned(),
    });
    assert!(ux.lobby_browser.password_prompt.is_some());
    let _ = ux.apply(ClientUxInput::RejectRoomPassword {
        room_id: "r2".to_owned(),
        message: "Wrong password".to_owned(),
    });

    // Repeated password rejections cap retained toast notifications at MAX_UX_TOASTS.
    for i in 0..(MAX_UX_TOASTS + 5) {
        let _ = ux.apply(ClientUxInput::RejectRoomPassword {
            room_id: "r2".to_owned(),
            message: format!("Rejection {i}"),
        });
    }
    assert!(ux.toasts.len() <= MAX_UX_TOASTS);
    for toast in &ux.toasts {
        assert!(toast.code.is_ascii());
        assert!(toast.message.is_ascii());
    }

    // Pure-ASCII seat names, valid #RRGGBB hex colors, and mana pip parsing.
    for seat in 0..4_u8 {
        let name = seat_color_name(seat);
        let hex = seat_color_hex(seat);
        assert!(!name.is_empty() && name.is_ascii());
        assert_eq!(hex.len(), 7);
        assert!(hex.starts_with('#') && hex[1..].bytes().all(|b| b.is_ascii_hexdigit()));
    }
    let pips = parse_mana_pips("{2}{W}{U}{B}{R}{G}");
    assert_eq!(pips.len(), 6);
    assert_eq!(
        &pips[1..],
        &[
            ManaPip::White,
            ManaPip::Blue,
            ManaPip::Black,
            ManaPip::Red,
            ManaPip::Green,
        ]
    );
}

#[test]
fn auto_pass_ux_banner_and_hypergeometric_draw_odds_stay_safe() {
    // Auto-pass engages strictly when enabled, no full control, 0 legal actions, and stable stack.
    let engaged = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: false,
        legal_action_count: 0,
        opponent_or_stack_changed: false,
        turn_number: 3,
        priority_seq: 42,
    });
    assert_eq!(engaged.status, AutoPassUxStatus::EngagedNoMoves);
    assert!(engaged.should_auto_pass);
    assert!(engaged.reason_label.is_ascii());

    // Any legal action, stack change, full control hold, or disabled setting blocks auto-pass.
    for (enabled, fc, legal, changed, expected) in [
        (true, false, 1, false, AutoPassUxStatus::PausedLegalAction),
        (
            true,
            false,
            1,
            true,
            AutoPassUxStatus::PausedOpponentStackChange,
        ),
        (true, true, 0, false, AutoPassUxStatus::PausedFullControl),
        (false, false, 0, false, AutoPassUxStatus::Disabled),
    ] {
        let banner = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
            auto_pass_enabled: enabled,
            full_control_held: fc,
            legal_action_count: legal,
            opponent_or_stack_changed: changed,
            turn_number: 3,
            priority_seq: 43,
        });
        assert_eq!(banner.status, expected);
        assert!(!banner.should_auto_pass);
        assert!(banner.reason_label.is_ascii());
    }

    // Hypergeometric draw odds stay within [0, 10_000] bps and reject invalid populations.
    assert_eq!(
        hypergeometric_at_least_bps(99, 36, 7, 0),
        Ok(DRAW_ODDS_BPS_SCALE)
    );
    assert_eq!(hypergeometric_at_least_bps(99, 0, 7, 1), Ok(0));
    let zero = hypergeometric_exact_bps(60, 4, 7, 0).expect("valid exact");
    let one_plus = hypergeometric_at_least_bps(60, 4, 7, 1).expect("valid at least");
    assert!((9_998..=10_000).contains(&(zero + one_plus)));
    assert_eq!(
        hypergeometric_at_least_bps(0, 0, 0, 1),
        Err(DrawOddsError::InvalidPopulation { population: 0 })
    );
    assert_eq!(
        hypergeometric_at_least_bps(MAX_HYPERGEOM_POPULATION + 1, 1, 1, 1),
        Err(DrawOddsError::InvalidPopulation {
            population: MAX_HYPERGEOM_POPULATION + 1,
        })
    );
}
