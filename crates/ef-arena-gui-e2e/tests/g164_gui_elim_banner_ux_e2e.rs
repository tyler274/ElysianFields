#![forbid(unsafe_code)]
//! Wave G164.2: Strict GUI-only 4-player elimination-reason banner & ongoing match UX E2E.
//!
//! Verifies Wave G162.4 end-to-end across a real 4-seat loopback TCP pod driven strictly
//! via spawned `ArenaButtonAction` clicks:
//! - Non-final eliminated seats see `"Eliminated - Match Ongoing"` and their real reason
//!   (`"Player Conceded (Match Ongoing)"`) rather than falsely crowning Seat 0.
//! - Surviving seats stay on `LiveTabletop` (`SessionPhase::ActiveGame`) with pure-ASCII
//!   `WEST` / `NORTH` / `EAST` compass badges and finite transforms.
//! - Final survivor transitions cleanly to `MatchSummary` (`"Last Player Standing"`,
//!   `"Victory: Stelle (Seat 1)"`) and returns to `MainMenu` via spawned `ReturnToMenu`.

use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::transform::components::Transform;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app,
};
use ef_arena_gui_state::{ArenaScreen, LobbySeatStatus};
use ef_commander_live_session::{SessionPhase, fnv1a_64};

const MAX_WAIT_TICKS: usize = 1_000;
const MAX_TOTAL_WALL: Duration = Duration::from_secs(25);

fn click_action(app: &mut App, pred: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, action)| pred(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    if let Ok(mut ent) = app.world_mut().get_entity_mut(entity) {
        ent.remove::<Pressed>();
    }
    true
}

fn collect_rendered_texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    q.iter(world).map(|t| t.0.clone()).collect()
}

fn assert_all_transforms_finite(app: &mut App, seat_label: &str) {
    let world = app.world_mut();
    let mut q = world.query::<&Transform>();
    for tf in q.iter(world) {
        assert!(
            tf.translation.is_finite() && tf.rotation.is_finite() && tf.scale.is_finite(),
            "{seat_label}: non-finite transform {tf:?}"
        );
    }
}

fn assert_rendered_texts_ascii(texts: &[String], seat_label: &str) {
    for t in texts {
        if t.starts_with("Narrator Fallback: Aha ") {
            continue;
        }
        assert!(t.is_ascii(), "{seat_label}: non-ASCII UI text found: {t:?}");
    }
}

fn pump_until(apps: &mut [App], start: Instant, label: &str, pred: impl Fn(&[App]) -> bool) {
    for _ in 0..MAX_WAIT_TICKS {
        assert!(
            start.elapsed() < MAX_TOTAL_WALL,
            "{label}: exceeded {MAX_TOTAL_WALL:?} wall-clock cap"
        );
        for app in apps.iter_mut() {
            app.update();
        }
        if pred(apps) {
            return;
        }
    }
    panic!("{label}: timed out after {MAX_WAIT_TICKS} ticks");
}

#[test]
fn four_player_tcp_ongoing_elim_banner_and_final_victory_ux() {
    let start = Instant::now();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];

    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: seats[0].0.to_owned(),
        deck_id: seats[0].1.to_owned(),
    });
    host.update();
    host.update();
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::HostPod));

    let bound_addr = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();
    assert!(bound_addr.starts_with("127.0.0.1:") && !bound_addr.ends_with(":0"));

    let mut apps = vec![host];
    for &(name, deck) in &seats[1..] {
        let mut client = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
            server_addr: bound_addr.clone(),
            player_name: name.to_owned(),
            deck_id: deck.to_owned(),
        });
        client.update();
        client.update();
        assert!(click_action(&mut client, |a| *a == ArenaButtonAction::JoinPod));
        apps.push(client);
    }

    pump_until(&mut apps, start, "lobby_4_seats", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MultiplayerLobby && s.gui.lobby.seats.len() == 4
        })
    });

    for (i, app) in apps.iter_mut().enumerate() {
        let is_ready = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .find(|seat| seat.seat == i as u8)
            .is_some_and(|seat| seat.status == LobbySeatStatus::Ready);
        if !is_ready {
            assert!(click_action(app, |a| *a == ArenaButtonAction::ToggleReady));
        }
    }
    pump_until(&mut apps, start, "all_ready", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .all(|s| s.status == LobbySeatStatus::Ready)
    });

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::StartMatch));
    pump_until(&mut apps, start, "mulligan_modal", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });

    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
    }
    pump_until(&mut apps, start, "live_tabletop", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Verify compass badges & pure-ASCII HUD on host LiveTabletop.
    let host_live_texts = collect_rendered_texts(&mut apps[0]);
    assert_rendered_texts_ascii(&host_live_texts, "host_live_tabletop");
    let joined_live = host_live_texts.join(" | ");
    for compass in ["WEST", "NORTH", "EAST"] {
        assert!(
            joined_live.contains(compass),
            "host LiveTabletop missing compass badge {compass}: {joined_live}"
        );
    }
    assert_all_transforms_finite(&mut apps[0], "host_live_tabletop");

    // 1. Non-final elimination: Seat 2 (Herta) concedes while seats 0, 1, 3 stay active.
    assert!(click_action(&mut apps[2], |a| *a == ArenaButtonAction::Concede));
    pump_until(&mut apps, start, "seat2_match_summary", |slice| {
        slice[2]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
    });
    apps[2].update();

    let herta_texts = collect_rendered_texts(&mut apps[2]);
    assert_rendered_texts_ascii(&herta_texts, "herta_elim_summary");
    assert_all_transforms_finite(&mut apps[2], "herta_elim_summary");
    assert!(
        herta_texts
            .iter()
            .any(|t| t == "Eliminated - Match Ongoing"),
        "Seat 2 missing ongoing elimination headline: {herta_texts:?}"
    );
    assert!(
        herta_texts
            .iter()
            .any(|t| t.contains("Player Conceded (Match Ongoing)")),
        "Seat 2 missing Player Conceded (Match Ongoing) reason: {herta_texts:?}"
    );
    assert!(
        !herta_texts.iter().any(|t| t.contains("Victory: Stelle")),
        "Seat 2 falsely claimed Stelle won while match is ongoing: {herta_texts:?}"
    );

    // Survivors (seats 0, 1, 3) remain in LiveTabletop with ActiveGame phase.
    for survivor in [0_usize, 1, 3] {
        let s = apps[survivor].world().resource::<ArenaGuiSessionResource>();
        assert_eq!(
            s.gui.screen,
            ArenaScreen::LiveTabletop,
            "survivor seat {survivor} prematurely left LiveTabletop"
        );
        assert!(
            matches!(
                s.last_snapshot.as_ref().map(|sn| sn.session_phase),
                Some(SessionPhase::ActiveGame)
            ),
            "survivor seat {survivor} snapshot phase is not ActiveGame"
        );
    }

    // 2. Second non-final elimination: Seat 1 (Kafka) concedes while seats 0, 3 stay active.
    assert!(click_action(&mut apps[1], |a| *a == ArenaButtonAction::Concede));
    pump_until(&mut apps, start, "seat1_match_summary", |slice| {
        slice[1]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
    });
    apps[1].update();

    let kafka_texts = collect_rendered_texts(&mut apps[1]);
    assert_rendered_texts_ascii(&kafka_texts, "kafka_elim_summary");
    assert!(
        kafka_texts
            .iter()
            .any(|t| t == "Eliminated - Match Ongoing"),
        "Seat 1 missing ongoing elimination headline: {kafka_texts:?}"
    );
    assert!(
        kafka_texts
            .iter()
            .any(|t| t.contains("Player Conceded (Match Ongoing)")),
        "Seat 1 missing Player Conceded (Match Ongoing) reason: {kafka_texts:?}"
    );
    assert!(
        !kafka_texts.iter().any(|t| t.contains("Victory: Stelle")),
        "Seat 1 falsely claimed Stelle won while match is ongoing: {kafka_texts:?}"
    );
    for survivor in [0_usize, 3] {
        assert_eq!(
            apps[survivor]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen,
            ArenaScreen::LiveTabletop
        );
    }

    // 3. Final elimination: Seat 3 (Aventurine) concedes -> Seat 0 (Stelle) wins!
    assert!(click_action(&mut apps[3], |a| *a == ArenaButtonAction::Concede));
    pump_until(&mut apps, start, "host_final_summary", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
    });
    apps[0].update();

    let host_final_texts = collect_rendered_texts(&mut apps[0]);
    assert_rendered_texts_ascii(&host_final_texts, "host_final_summary");
    assert_all_transforms_finite(&mut apps[0], "host_final_summary");
    let is_game_over = matches!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .as_ref()
            .map(|sn| sn.session_phase),
        Some(SessionPhase::GameOver { .. })
    );
    assert!(is_game_over, "host snapshot did not enter GameOver");
    assert!(
        host_final_texts
            .iter()
            .any(|t| t.contains("Victory: Stelle (Seat 1)")),
        "host missing final Victory headline: {host_final_texts:?}"
    );
    assert!(
        host_final_texts
            .iter()
            .any(|t| t.contains("Last Player Standing")),
        "host missing Last Player Standing reason: {host_final_texts:?}"
    );

    // Return to menu strictly via spawned ReturnToMenu button.
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::ReturnToMenu));
    apps[0].update();
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MainMenu
    );

    let digest_src = format!(
        "herta_ongoing={}|kafka_ongoing={}|host_victory={}|menu=MainMenu",
        herta_texts
            .iter()
            .any(|t| t == "Eliminated - Match Ongoing"),
        kafka_texts
            .iter()
            .any(|t| t == "Eliminated - Match Ongoing"),
        host_final_texts
            .iter()
            .any(|t| t.contains("Last Player Standing")),
    );
    let digest = fnv1a_64(digest_src.as_bytes());
    println!(
        "G164_2_BANNER_E2E: elapsed_ms={} compass=[WEST,NORTH,EAST] seat2_banner=\"Eliminated - Match Ongoing\" seat1_banner=\"Eliminated - Match Ongoing\" host_final=\"Victory: Stelle (Seat 1) | Last Player Standing\" menu_return=MainMenu digest=0x{digest:016x}",
        start.elapsed().as_millis()
    );
}
