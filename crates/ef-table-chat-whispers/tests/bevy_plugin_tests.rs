use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::query::With;
use bevy_replicon::prelude::Replicated;
use ef_table_chat_whispers::{
    ChatChannel, ChatSeatVisibilityFilter, ChatSendMessageEvent, ChatSetViewerEvent,
    ChatTogglePrivacyModeEvent, QuickCallout, ReplicatedPrivateChatEntry,
    ReplicatedPublicChatEntry, SEAT_0, SEAT_1, SEAT_2, ServerOnlyChatSecret,
    TableChatRedactionMetrics, TableChatRow, TableChatWhispersBevyPlugin, TableChatWhispersState,
    WhisperPrivacyMode,
};

#[test]
fn chat_plugin_enforces_strict_seat_and_spectator_redaction() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TableChatWhispersBevyPlugin));
    app.update();

    app.world_mut().write_message(ChatSendMessageEvent {
        sender: SEAT_0,
        channel: ChatChannel::PublicTable,
        tick: 1,
        text: "Good luck everyone.".to_owned(),
    });
    app.world_mut().write_message(ChatSendMessageEvent {
        sender: SEAT_0,
        channel: ChatChannel::Whisper {
            from: SEAT_0,
            to: SEAT_1,
        },
        tick: 2,
        text: "Secret truce token".to_owned(),
    });
    app.world_mut().write_message(ChatSendMessageEvent {
        sender: SEAT_1,
        channel: ChatChannel::QuickCallout {
            callout: QuickCallout::HoldPriority,
            target: Some(SEAT_2),
        },
        tick: 3,
        text: String::new(),
    });
    app.update();

    // Spectator view (default) must NOT see the whisper at all in StrictHidden mode.
    let state = app.world().resource::<TableChatWhispersState>();
    assert_eq!(state.projected_feed.entries.len(), 2);
    let rendered_rows = app
        .world_mut()
        .query::<&TableChatRow>()
        .iter(app.world())
        .count();
    assert_eq!(rendered_rows, 2);

    // Public replicated entities must only contain the 2 public entries (zero whispers).
    let public_count = app
        .world_mut()
        .query::<&ReplicatedPublicChatEntry>()
        .iter(app.world())
        .filter(|e| !e.text.contains("Secret truce"))
        .count();
    assert_eq!(public_count, 2);

    // Private replicated whisper must be strictly masked to SEAT_0 | SEAT_1 only.
    let private_entries: Vec<_> = app
        .world_mut()
        .query::<(&ReplicatedPrivateChatEntry, &ChatSeatVisibilityFilter)>()
        .iter(app.world())
        .collect();
    assert_eq!(private_entries.len(), 1);
    let (_, filter) = private_entries[0];
    assert!(filter.allows_seat(SEAT_0));
    assert!(filter.allows_seat(SEAT_1));
    assert!(!filter.allows_seat(SEAT_2));

    // Switch viewer to SEAT_2 in RedactedStub mode: sees opaque stub with zero leaked text.
    app.world_mut().write_message(ChatSetViewerEvent {
        viewer: Some(SEAT_2),
    });
    app.world_mut().write_message(ChatTogglePrivacyModeEvent {
        mode: WhisperPrivacyMode::RedactedStub,
    });
    app.update();

    let stub_rows: Vec<_> = app
        .world_mut()
        .query::<&TableChatRow>()
        .iter(app.world())
        .collect();
    assert_eq!(stub_rows.len(), 3);
    assert_eq!(stub_rows.iter().filter(|r| r.is_redacted_stub).count(), 1);

    // Switch viewer to SEAT_1: authorized to read the whisper.
    app.world_mut().write_message(ChatSetViewerEvent {
        viewer: Some(SEAT_1),
    });
    app.update();
    let seat1_state = app.world().resource::<TableChatWhispersState>();
    assert_eq!(seat1_state.projected_feed.entries.len(), 3);
    let json = serde_json::to_string(&seat1_state.projected_feed).unwrap();
    assert!(json.contains("Secret truce token"));
}

#[test]
fn chat_plugin_strips_replicated_from_server_secrets() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TableChatWhispersBevyPlugin));
    app.update();

    let secret = app
        .world_mut()
        .spawn((
            Replicated,
            ServerOnlyChatSecret {
                label: "moderator-key".to_owned(),
            },
        ))
        .id();
    app.update();

    let leaked = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<ServerOnlyChatSecret>, With<Replicated>)>()
        .iter(app.world())
        .count();
    assert_eq!(leaked, 0);
    assert!(app.world().entity(secret).get::<Replicated>().is_none());
    let metrics = app.world().resource::<TableChatRedactionMetrics>();
    assert_eq!(metrics.secrets_stripped, 1);
}
