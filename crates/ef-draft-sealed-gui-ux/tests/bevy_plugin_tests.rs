#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::feathers::theme::UiTheme;
use bevy::state::state::State;
use bevy::ui::{BackgroundColor, widget::Text};
use ef_draft_sealed_gui_ux::{
    DraftSealedBevyPlugin, LimitedArenaCommandEvent, LimitedArenaResource, LimitedHeaderText,
    LimitedLegalityBadge, LimitedScreenState, LimitedUiRoot, SHOWCASE_GUI_SEED,
};

#[test]
fn plugin_drives_booster_draft_and_sealed_deckbuilder_states() {
    let mut app = App::new();
    app.add_plugins(DraftSealedBevyPlugin);
    app.update();

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        *app.world().resource::<State<LimitedScreenState>>().get(),
        LimitedScreenState::Idle
    );

    // Start 8-player Booster Draft pod.
    app.world_mut()
        .write_message(LimitedArenaCommandEvent::StartStandard8pDraft {
            seed: SHOWCASE_GUI_SEED,
        });
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<LimitedScreenState>>().get(),
        LimitedScreenState::BoosterDraft
    );

    // Force timeout auto-pick on the current pick timer.
    app.world_mut()
        .write_message(LimitedArenaCommandEvent::TickPickTimer { elapsed_secs: 600 });
    app.update();
    assert!(
        app.world()
            .resource::<LimitedArenaResource>()
            .last_pick
            .is_some()
    );

    // Switch to 6-pack Sealed Pool event and auto-build a legal 40-card deck.
    app.world_mut()
        .write_message(LimitedArenaCommandEvent::StartSealedEvent {
            seed: SHOWCASE_GUI_SEED ^ 0x4242,
        });
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<LimitedScreenState>>().get(),
        LimitedScreenState::SealedPool
    );

    app.world_mut()
        .write_message(LimitedArenaCommandEvent::AutoBuildSealedDeck);
    app.update();

    let res = app.world().resource::<LimitedArenaResource>();
    assert!(res.last_error.is_none());

    let world = app.world_mut();
    let mut root_q = world.query::<(&LimitedUiRoot, &BackgroundColor)>();
    assert_eq!(root_q.iter(world).count(), 1);
    let mut header_q = world.query::<(&LimitedHeaderText, &Text)>();
    assert!(
        header_q
            .single(world)
            .expect("header")
            .1
            .0
            .contains("Sealed")
    );
    let mut badge_q = world.query::<(&LimitedLegalityBadge, &Text)>();
    assert!(badge_q.single(world).expect("badge").1.0.contains("Legal"));

    for _ in 0..5 {
        app.update();
    }
}

fn collect_sorted_ui_texts(app: &mut App) -> Vec<String> {
    let mut texts: Vec<String> = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .collect();
    texts.sort();
    texts
}

fn assert_all_texts_ascii(context: &str, texts: &[String]) {
    assert!(!texts.is_empty(), "{context}: expected non-empty UI texts");
    for label in texts {
        assert!(
            label.is_ascii(),
            "{context}: non-ASCII Bevy Text label: {label:?}"
        );
    }
}

fn run_limited_hud_snapshot() -> (Vec<String>, Vec<String>, Vec<String>, u64) {
    let mut app = App::new();
    app.add_plugins(DraftSealedBevyPlugin);
    app.update();
    let idle_texts = collect_sorted_ui_texts(&mut app);

    app.world_mut()
        .write_message(LimitedArenaCommandEvent::StartStandard8pDraft {
            seed: SHOWCASE_GUI_SEED,
        });
    app.update();
    app.update();
    let draft_texts = collect_sorted_ui_texts(&mut app);

    app.world_mut()
        .write_message(LimitedArenaCommandEvent::StartSealedEvent {
            seed: SHOWCASE_GUI_SEED ^ 0x4242,
        });
    app.update();
    app.update();
    app.world_mut()
        .write_message(LimitedArenaCommandEvent::AutoBuildSealedDeck);
    app.update();
    let sealed_texts = collect_sorted_ui_texts(&mut app);
    let digest = app
        .world()
        .resource::<LimitedArenaResource>()
        .controller
        .as_ref()
        .expect("sealed controller")
        .digest()
        .expect("digest");
    (idle_texts, draft_texts, sealed_texts, digest)
}

#[test]
fn limited_hud_ui_texts_are_ascii_safe_and_deterministic() {
    let (idle_a, draft_a, sealed_a, digest_a) = run_limited_hud_snapshot();
    let (idle_b, draft_b, sealed_b, digest_b) = run_limited_hud_snapshot();

    assert_eq!(idle_a, idle_b);
    assert_eq!(draft_a, draft_b);
    assert_eq!(sealed_a, sealed_b);
    assert_eq!(digest_a, digest_b);

    assert_all_texts_ascii("idle", &idle_a);
    assert_all_texts_ascii("draft", &draft_a);
    assert_all_texts_ascii("sealed", &sealed_a);
    assert!(idle_a.iter().any(|t| t == "Limited Arena | Idle"));
    assert!(draft_a.iter().any(|t| t.starts_with("Booster Draft | ")));
    assert!(draft_a.iter().any(|t| t.contains(" | Active Pack: ")));
    assert!(sealed_a.iter().any(|t| t.starts_with("Sealed Pool | ")));
    assert!(
        sealed_a
            .iter()
            .any(|t| t.starts_with("Deckbuilder | Pool: "))
    );
}
