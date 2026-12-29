use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ui::widget::Text;
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig,
};
use ef_format_ruleset_engine::{
    FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
};
use ef_mtg_rules::PlayerId;
use ef_replay_match_theater::{
    ParsedReplay, PerspectiveMode, PlaybackControl, PlaybackState, REPLAY_FORMAT_VERSION,
    ReplayAnimationBridge, ReplayCommandRecord, ReplayControlEvent, ReplayFooter, ReplayHeader,
    ReplayHeaderText, ReplayHighlightRow, ReplayLoadJsonlEvent, ReplayMatchTheaterBevyPlugin,
    ReplayMatchTheaterState, ReplaySetPerspectiveEvent, ReplayTimelineText, apply_starting_life,
    export_efreplay_jsonl,
};

fn build_sample_efreplay_jsonl() -> String {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(0),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(1),
            display_name: "March 7th".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Dan Heng".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Kafka".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ];
    let base = builtin_ruleset(FormatId::Commander);
    let rule0 = LobbyRulesetOverride::default();
    let effective = apply_ruleset_override(&base, &rule0, 0, 0).unwrap();
    let seed = 0x1234_5678_ABCD_EF01;

    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seats.clone())).unwrap();
    apply_starting_life(&mut session, effective.ruleset.starting_life);

    let mut commands = Vec::new();
    for seat in 0..4u8 {
        let cmd = ClientCommand::KeepHand {
            bottom_card_ids: Vec::new(),
        };
        let outcome = session
            .submit_command(PlayerId(u32::from(seat)), cmd.clone())
            .unwrap();
        commands.push(ReplayCommandRecord {
            seq: u64::from(seat) + 1,
            seat,
            command: cmd,
            state_digest_after: session.replay_digest(),
            turn_number: session.turn_number(),
            phase: session.phase(),
            summary: outcome.summary,
        });
    }

    let parsed = ParsedReplay {
        header: ReplayHeader {
            version: REPLAY_FORMAT_VERSION,
            room_id: "plugin-theater-test".to_owned(),
            room_name: "Plugin Theater Test".to_owned(),
            format: FormatId::Commander,
            seed,
            seats,
            rule0_override: rule0,
            effective_ruleset_hash: effective.effective_ruleset_hash,
            starting_life: effective.ruleset.starting_life,
            chess_clock_secs: 0,
            custom_decks: Vec::new(),
        },
        commands,
        footer: ReplayFooter {
            total_commands: 4,
            final_digest: session.replay_digest(),
            winner: session.winner(),
        },
    };
    export_efreplay_jsonl(&parsed).unwrap()
}

#[test]
fn replay_theater_plugin_loads_scrubs_and_syncs_animation_bridge() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ReplayMatchTheaterBevyPlugin));
    app.update();

    let jsonl = build_sample_efreplay_jsonl();
    app.world_mut().write_message(ReplayLoadJsonlEvent {
        jsonl,
        checkpoint_interval: 2,
    });
    app.update();

    let state = app.world().resource::<ReplayMatchTheaterState>();
    assert!(state.last_error.is_none());
    assert_eq!(state.player.as_ref().unwrap().frame_count(), 5);

    app.world_mut().write_message(ReplayControlEvent {
        control: PlaybackControl::SetSpeed { bps: 20_000 },
    });
    app.world_mut().write_message(ReplayControlEvent {
        control: PlaybackControl::ScrubToFrame { frame_idx: 3 },
    });
    app.world_mut().write_message(ReplayControlEvent {
        control: PlaybackControl::Play,
    });
    app.world_mut().write_message(ReplaySetPerspectiveEvent {
        mode: PerspectiveMode::Seat(0),
    });
    app.update();

    let state = app.world().resource::<ReplayMatchTheaterState>();
    let player = state.player.as_ref().unwrap();
    assert_eq!(player.current_frame(), 3);
    assert_eq!(player.speed_bps(), 20_000);
    assert_eq!(player.playback_state(), PlaybackState::Playing);
    assert_eq!(player.perspective(), PerspectiveMode::Seat(0));

    let bridge = app
        .world_mut()
        .query::<&ReplayAnimationBridge>()
        .single(app.world())
        .unwrap();
    assert_eq!(bridge.current_frame, 3);
    assert_eq!(bridge.total_frames, 5);
    assert!((bridge.speed_scale - 2.0).abs() < f32::EPSILON);
    assert!(bridge.is_playing);
    assert!(
        bridge.active_clip_name.is_ascii(),
        "non-ASCII clip name: {:?}",
        bridge.active_clip_name
    );

    let header = app
        .world_mut()
        .query_filtered::<&Text, bevy::ecs::query::With<ReplayHeaderText>>()
        .single(app.world())
        .unwrap()
        .0
        .clone();
    let timeline = app
        .world_mut()
        .query_filtered::<&Text, bevy::ecs::query::With<ReplayTimelineText>>()
        .single(app.world())
        .unwrap()
        .0
        .clone();
    assert!(header.is_ascii(), "non-ASCII header text: {header:?}");
    assert!(timeline.is_ascii(), "non-ASCII timeline text: {timeline:?}");
    let highlight_rows: Vec<(String, String)> = app
        .world_mut()
        .query::<(&ReplayHighlightRow, &Text)>()
        .iter(app.world())
        .map(|(row, text)| (row.label.clone(), text.0.clone()))
        .collect();
    for (label, text) in &highlight_rows {
        assert!(label.is_ascii(), "non-ASCII highlight label: {label:?}");
        assert!(text.is_ascii(), "non-ASCII highlight text: {text:?}");
    }
}

#[test]
fn replay_theater_plugin_hud_snapshot_is_deterministic_and_ascii_safe() {
    let run_once = || {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, ReplayMatchTheaterBevyPlugin));
        app.update();

        let jsonl = build_sample_efreplay_jsonl();
        app.world_mut().write_message(ReplayLoadJsonlEvent {
            jsonl,
            checkpoint_interval: 2,
        });
        app.update();

        let header = app
            .world_mut()
            .query_filtered::<&Text, bevy::ecs::query::With<ReplayHeaderText>>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        let timeline = app
            .world_mut()
            .query_filtered::<&Text, bevy::ecs::query::With<ReplayTimelineText>>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        let mut rows: Vec<(usize, usize, String, String)> = app
            .world_mut()
            .query::<(&ReplayHighlightRow, &Text)>()
            .iter(app.world())
            .map(|(row, text)| {
                (
                    row.index,
                    row.start_frame,
                    row.label.clone(),
                    text.0.clone(),
                )
            })
            .collect();
        rows.sort_by_key(|r| r.0);

        let bridge = app
            .world_mut()
            .query::<&ReplayAnimationBridge>()
            .single(app.world())
            .unwrap()
            .clone();

        (header, timeline, rows, bridge)
    };

    let first = run_once();
    let second = run_once();
    assert_eq!(first, second);
    assert!(first.0.is_ascii(), "header not ASCII: {:?}", first.0);
    assert!(first.1.is_ascii(), "timeline not ASCII: {:?}", first.1);
    for (_, _, label, text) in &first.2 {
        assert!(label.is_ascii(), "highlight label not ASCII: {label:?}");
        assert!(text.is_ascii(), "highlight text not ASCII: {text:?}");
    }
    assert!(
        first.3.active_clip_name.is_ascii(),
        "clip name not ASCII: {:?}",
        first.3.active_clip_name
    );
}
