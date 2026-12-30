#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::ecs::message::MessageWriter;
use bevy::feathers::theme::UiTheme;
use bevy::state::state::State;
use bevy::ui::{BackgroundColor, widget::Text};
use ef_arena_onboarding_quests::{
    FRAME_NARRATOR_ID, FRAME_NARRATOR_NAME, GameModeId, ManaColor, OnboardingCommandEvent,
    OnboardingHeaderText, OnboardingMentorCard, OnboardingNarratorFooter, OnboardingProgressText,
    OnboardingQuestsBevyPlugin, OnboardingQuestsResource, OnboardingScreenState, OnboardingStatus,
    OnboardingUiRoot,
};

#[test]
fn plugin_spawns_five_hsr_mentors_with_feathers_theme_and_zero_spoilers() {
    let mut app = App::new();
    app.add_plugins(OnboardingQuestsBevyPlugin);
    app.update();

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        *app.world().resource::<State<OnboardingScreenState>>().get(),
        OnboardingScreenState::NotStarted
    );

    let world = app.world_mut();
    let mut root_q = world.query::<(&OnboardingUiRoot, &BackgroundColor)>();
    assert_eq!(root_q.iter(world).count(), 1);

    let mut mentor_q = world.query::<&OnboardingMentorCard>();
    let mut mentors: Vec<(ManaColor, String)> = mentor_q
        .iter(world)
        .map(|m| (m.color, m.mentor_name.clone()))
        .collect();
    mentors.sort_by_key(|(c, _)| *c);
    assert_eq!(
        mentors,
        vec![
            (ManaColor::White, "Gepard".to_owned()),
            (ManaColor::Blue, "Dan Heng".to_owned()),
            (ManaColor::Black, "Kafka".to_owned()),
            (ManaColor::Red, "Himeko".to_owned()),
            (ManaColor::Green, "March 7th".to_owned()),
        ]
    );

    let mut text_q = world.query::<&Text>();
    for text in text_q.iter(world) {
        assert!(
            text.0.is_ascii(),
            "non-ASCII character detected in onboarding UI text: {}",
            text.0
        );
        assert!(
            !text.0.to_ascii_lowercase().contains(concat!("nihi", "lux")),
            "spoiler leak detected in UI text: {}",
            text.0
        );
    }

    let mut footer_q = world.query::<(&OnboardingNarratorFooter, &Text)>();
    let footer = footer_q.single(world).expect("narrator footer spawned").1;
    assert_eq!(footer.0, "Narrator Fallback: Aha - Calibre Narrator");
    assert!(footer.0.is_ascii(), "narrator footer must be pure ASCII");
    assert!(
        !footer.0.contains(FRAME_NARRATOR_ID),
        "raw narrator fallback UUID must not be exposed in player-facing footer"
    );
    assert!(
        !footer.0.contains(FRAME_NARRATOR_NAME),
        "non-ASCII FRAME_NARRATOR_NAME must be scrubbed from player-facing footer"
    );
}

#[test]
fn plugin_transitions_not_started_to_in_progress_and_veteran_skip_is_zero_ms() {
    let mut app = App::new();
    app.add_plugins(OnboardingQuestsBevyPlugin);
    app.update();

    let first_lesson_id = app
        .world()
        .resource::<OnboardingQuestsResource>()
        .catalog
        .challenges[0]
        .lessons[0]
        .lesson_id
        .clone();
    let first_reward_id = app
        .world()
        .resource::<OnboardingQuestsResource>()
        .catalog
        .challenges[0]
        .lessons[0]
        .reward_id
        .clone();

    app.world_mut()
        .write_message(OnboardingCommandEvent::CompleteLesson {
            lesson_id: first_lesson_id,
        });
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<OnboardingScreenState>>().get(),
        OnboardingScreenState::InProgress
    );

    // Idempotent reward claim twice.
    app.world_mut()
        .write_message(OnboardingCommandEvent::ClaimReward {
            reward_id: first_reward_id.clone(),
        });
    app.update();
    app.world_mut()
        .write_message(OnboardingCommandEvent::ClaimReward {
            reward_id: first_reward_id,
        });
    app.update();

    let res = app.world().resource::<OnboardingQuestsResource>();
    assert_eq!(res.progress.claimed_rewards.len(), 1);
    assert!(res.last_error.is_none());

    // Veteran Skip must be 0 ms and unlock all 5 starter decks + veteran-allowed modes.
    app.world_mut()
        .write_message(OnboardingCommandEvent::SkipTutorialVeteran);
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<OnboardingScreenState>>().get(),
        OnboardingScreenState::SkippedVeteran
    );
    let res = app.world().resource::<OnboardingQuestsResource>();
    assert_eq!(res.progress.status, OnboardingStatus::SkippedVeteran);
    assert_eq!(res.progress.skip_latency_ms, 0);
    assert_eq!(res.progress.granted_starter_decks.len(), 5);
    assert!(res.unlocked_modes().contains(&GameModeId::StandardQueue));

    let world = app.world_mut();
    let mut header_q = world.query::<(&OnboardingHeaderText, &Text)>();
    assert!(
        header_q
            .single(world)
            .expect("header")
            .1
            .0
            .contains("SkippedVeteran")
    );
    let mut progress_q = world.query::<(&OnboardingProgressText, &Text)>();
    assert!(
        progress_q
            .single(world)
            .expect("progress")
            .1
            .0
            .contains("Skip: 0 ms")
    );

    // Also verify zero-panic across extra ticks and MessageWriter usage.
    app.world_mut()
        .resource_mut::<bevy::ecs::message::Messages<OnboardingCommandEvent>>()
        .write(OnboardingCommandEvent::SelectColor {
            color: ManaColor::Blue,
        });
    for _ in 0..5 {
        app.update();
    }
    let _check: fn(&mut MessageWriter<OnboardingCommandEvent>) = |_| {};
}
