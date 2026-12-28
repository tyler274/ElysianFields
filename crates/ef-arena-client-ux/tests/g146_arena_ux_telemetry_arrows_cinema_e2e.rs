//! G146 E2E coverage for `ef-arena-client-ux`: control/invisible/BiDi
//! sanitization in lobby search filters and create-room form validation.

#![forbid(unsafe_code)]

use ef_arena_client_ux::{
    CreateRoomForm, LobbyFilter, LobbyRoomFormat, RoomLifecycleStatus, RoomPrivacy,
    RoomSummaryView, SpectatorPolicy,
};

#[test]
fn lobby_filter_and_create_room_sanitize_control_and_bidi() {
    let room = RoomSummaryView {
        room_id: "rm-1".to_owned(),
        name: "Astral Pod".to_owned(),
        host_name: "Stelle".to_owned(),
        format: LobbyRoomFormat::Commander,
        rule_zero_preset: "Core".to_owned(),
        seated_count: 1,
        max_seats: 4,
        spectator_count: 0,
        spectator_policy: SpectatorPolicy::Allowed,
        privacy: RoomPrivacy::Public,
        chess_clock_secs: 1_500,
        status: RoomLifecycleStatus::Waiting,
        latency_ms: 20,
    };

    let filter = LobbyFilter {
        search_query: "astral\u{200B} pod\u{202E}\x07".to_owned(),
        ..LobbyFilter::default()
    };
    assert!(filter.matches(&room));

    let invisible_name = CreateRoomForm {
        name: "\u{200B}\u{202E}\u{FEFF}\u{00AD}".to_owned(),
        ..CreateRoomForm::default()
    };
    assert!(invisible_name.build_request().is_err());

    let invisible_preset = CreateRoomForm {
        rule_zero_preset: "\u{200B}\u{200C}\u{FEFF}".to_owned(),
        ..CreateRoomForm::default()
    };
    assert!(invisible_preset.build_request().is_err());

    let bad_password = CreateRoomForm {
        password: "pass\u{202E}word".to_owned(),
        ..CreateRoomForm::default()
    };
    assert!(bad_password.build_request().is_err());

    let clean_form = CreateRoomForm {
        name: "March\u{200B} Pod\u{202E}\n".to_owned(),
        rule_zero_preset: "Core\u{00AD}".to_owned(),
        password: "safe-password".to_owned(),
        ..CreateRoomForm::default()
    };
    let req = clean_form
        .build_request()
        .expect("sanitized room form should succeed");
    assert_eq!(req.name, "March Pod");
    assert_eq!(req.rule_zero_preset, "Core");
    assert_eq!(req.password.as_deref(), Some("safe-password"));
}
