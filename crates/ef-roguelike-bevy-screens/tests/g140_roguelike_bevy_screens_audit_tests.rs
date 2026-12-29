#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-roguelike-bevy-screens`.

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{DivergentRunSession, RunConfig, WalletMode};
use ef_mtg_rules::PlayerId;
use ef_roguelike_bevy_screens::{MAX_TOAST_MESSAGES, RoguelikeScreensState, ScreensAction};

#[test]
fn toast_queue_is_bounded_and_preserves_monotonic_ids() {
    let cfg = RunConfig::coop(
        0xCAFE_BEEF,
        vec![(PlayerId(1), "Stelle".to_owned(), DeckId::BelobogCitadel)],
        WalletMode::Individual,
    );
    let run = DivergentRunSession::new(cfg).expect("valid run config");
    let mut state = RoguelikeScreensState::new(run, None);

    for _ in 0..(MAX_TOAST_MESSAGES + 40) {
        let _ = state.apply(ScreensAction::SkipBlessingDraft);
    }

    assert_eq!(state.toasts.len(), MAX_TOAST_MESSAGES);
    let first_id = state.toasts.first().expect("non-empty").id;
    let last_id = state.toasts.last().expect("non-empty").id;
    assert_eq!(first_id, 41);
    assert_eq!(last_id, (MAX_TOAST_MESSAGES + 40) as u64);
}

#[test]
fn star_map_team_bar_hp_pct_does_not_saturate_for_large_hp() {
    let cfg = RunConfig::coop(
        0x1234_5678,
        vec![(PlayerId(1), "Stelle".to_owned(), DeckId::BelobogCitadel)],
        WalletMode::Individual,
    );
    let run = DivergentRunSession::new(cfg).expect("valid run config");
    let mut val = serde_json::to_value(&run).expect("serialize run");
    let players = val
        .get_mut("players")
        .and_then(serde_json::Value::as_array_mut)
        .expect("players array");
    players[0]["max_hp"] = serde_json::json!(100_000_000);
    players[0]["hp"] = serde_json::json!(100_000_000);
    let patched: DivergentRunSession = serde_json::from_value(val).expect("deserialize run");

    let state = RoguelikeScreensState::new(patched, None);
    let view = state.star_map_view();
    assert_eq!(view.team_bar.seats[0].hp_pct, 100);
}
