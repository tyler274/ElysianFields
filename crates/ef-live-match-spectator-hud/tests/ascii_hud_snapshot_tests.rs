#![forbid(unsafe_code)]

use ef_live_match_spectator_hud::{
    BroadcastSpectatorHud, HighlightKind, TOTAL_WIN_PROB_BPS, fnv1a_64,
    showcase_live_match_spectator_hud,
};

fn assert_ascii_safe(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "{label} must be pure ASCII for Bevy default_font (got {text:?})"
    );
}

#[test]
fn highlight_labels_and_showcase_snapshot_are_pure_ascii() {
    for kind in [
        HighlightKind::LethalThreat,
        HighlightKind::BoardWipe,
        HighlightKind::CounterWar,
        HighlightKind::CommanderCast,
        HighlightKind::TopdeckOut,
        HighlightKind::Betrayal,
    ] {
        assert_ascii_safe("HighlightKind::label", kind.label());
    }

    let sc = showcase_live_match_spectator_hud();
    assert_ascii_safe("showcase.snapshot_json", &sc.snapshot_json);

    for view in [&sc.public_delayed_view, &sc.caster_live_view] {
        if let Some(headline) = &view.stack_headline {
            assert_ascii_safe("view.stack_headline", headline);
        }
        for ticker in view.odds_tickers.values() {
            for entry in &ticker.entries {
                assert_ascii_safe("odds.category.label", entry.category.label());
            }
        }
        for sidebar in view.sidebars.values() {
            for group in &sidebar.groups {
                assert_ascii_safe("sidebar.group.category.label", group.category.label());
                for card in &group.cards {
                    assert_ascii_safe("sidebar.card.card_name", &card.card_name);
                }
            }
        }
    }
}

#[test]
fn spectator_showcase_snapshot_is_deterministic() {
    let a = showcase_live_match_spectator_hud();
    let b = showcase_live_match_spectator_hud();
    assert_eq!(a, b);
    assert!(a.win_prob_conservation_verified);
    assert!(a.anti_snipe_redaction_verified);
    assert_eq!(a.public_delayed_view.tick, 120);
    assert_eq!(a.caster_live_view.tick, 240);
    assert_eq!(
        a.public_delayed_view
            .win_probs
            .iter()
            .map(|p| u32::from(p.win_prob_bps))
            .sum::<u32>(),
        u32::from(TOTAL_WIN_PROB_BPS)
    );
    assert_eq!(fnv1a_64(a.snapshot_json.as_bytes()), a.digest_fnv1a_64);

    let roundtrip = BroadcastSpectatorHud::from_json(&a.snapshot_json).expect("roundtrip");
    assert_eq!(roundtrip.to_json().expect("re-json"), a.snapshot_json);
    assert_eq!(
        roundtrip.fnv1a_64_digest().expect("digest"),
        a.digest_fnv1a_64
    );
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn bevy_plugin_hud_texts_are_ascii_and_deterministic() {
    use std::collections::BTreeMap;

    use bevy::app::App;
    use bevy::ui::widget::Text;
    use ef_live_match_spectator_hud::{
        BroadcastAccessMode, DeckCardCategory, DecklistEntry, SeatWinProbInput, SeatZoneState,
        SpectatorAddBookmarkEvent, SpectatorHudBevyPlugin, SpectatorHudState,
        SpectatorIngestFrameEvent, SpectatorInitMatchEvent, SpectatorSetCasterLiveOverrideEvent,
    };

    let capture_snapshot = || {
        let mut app = App::new();
        app.add_plugins(SpectatorHudBevyPlugin);
        app.update();

        let mut idle_texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        for text in &idle_texts {
            assert_ascii_safe("idle spectator Text", text);
        }
        idle_texts.sort();

        let decklist = vec![DecklistEntry {
            card_name: "Sol Ring".to_owned(),
            category: DeckCardCategory::Other,
            registered_count: 1,
        }];
        let mut decklists = BTreeMap::new();
        decklists.insert(1, decklist.clone());
        decklists.insert(2, decklist);

        app.world_mut().write_message(SpectatorInitMatchEvent {
            match_id: "snap-pod".to_owned(),
            delay_ticks: 120,
            capacity: 16,
            draw_horizon: 1,
            decklists,
            named_outs: BTreeMap::new(),
            initial_mode: BroadcastAccessMode::PublicDelayed,
        });
        app.world_mut().write_message(SpectatorIngestFrameEvent {
            tick: 10,
            turn: 1,
            timestamp_secs: 10,
            active_seat_id: 1,
            seats: vec![
                SeatWinProbInput {
                    seat_id: 1,
                    display_name: "Astra".to_owned(),
                    life: 40,
                    board_power: 0,
                    board_toughness: 0,
                    hand_count: 7,
                    open_mana: 1,
                    commander_damage_taken: 0,
                    poison_counters: 0,
                    is_monarch: false,
                    has_initiative: false,
                },
                SeatWinProbInput {
                    seat_id: 2,
                    display_name: "Boreal".to_owned(),
                    life: 40,
                    board_power: 0,
                    board_toughness: 0,
                    hand_count: 7,
                    open_mana: 1,
                    commander_damage_taken: 0,
                    poison_counters: 0,
                    is_monarch: false,
                    has_initiative: false,
                },
            ],
            seat_zones: BTreeMap::from([
                (1, SeatZoneState::default()),
                (2, SeatZoneState::default()),
            ]),
            stack_headline: Some("Opening hand".to_owned()),
        });
        app.world_mut().write_message(SpectatorAddBookmarkEvent {
            bookmark_id: "bm-1".to_owned(),
            tick: 10,
            turn: 1,
            timestamp_secs: 10,
            kind: HighlightKind::CommanderCast,
            headline: "Turn 1 ramp".to_owned(),
            featured_seat_id: 1,
        });
        app.world_mut()
            .write_message(SpectatorSetCasterLiveOverrideEvent { enabled: true });
        app.update();

        let state = app.world().resource::<SpectatorHudState>();
        let header = state.header_label();
        let badge = state.privacy_badge_label();
        assert_ascii_safe("SpectatorHudState::header_label", &header);
        assert_ascii_safe("SpectatorHudState::privacy_badge_label", &badge);

        let mut active_texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        for text in &active_texts {
            assert_ascii_safe("active spectator Text", text);
        }
        active_texts.sort();
        (idle_texts, header, badge, active_texts)
    };

    let (idle_a, header_a, badge_a, active_a) = capture_snapshot();
    let (idle_b, header_b, badge_b, active_b) = capture_snapshot();
    assert_eq!(idle_a, idle_b);
    assert_eq!(header_a, header_b);
    assert_eq!(badge_a, badge_b);
    assert_eq!(active_a, active_b);
    assert_eq!(
        idle_a,
        vec![
            "Delay: -- | HandsHidden: true".to_owned(),
            "Spectator HUD: Idle".to_owned(),
        ]
    );
    assert_eq!(
        header_a,
        "Spectator snap-pod | Waiting for delayed frame (delay=120t)"
    );
    assert_eq!(
        badge_a,
        "Delay: 120t | CasterOverride: true | HandsHidden: true"
    );
}
