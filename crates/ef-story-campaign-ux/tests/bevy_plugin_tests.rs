#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::feathers::theme::UiTheme;
use bevy::state::state::State;
use bevy::ui::{BackgroundColor, widget::Text};
use ef_story_campaign_ux::{
    GuidanceLevel, StoryBossPhaseBanner, StoryCampaignBevyPlugin, StoryCampaignCommandEvent,
    StoryCampaignResource, StoryCampaignScreenState, StoryCampaignUiRoot, StoryEncounterHeaderText,
    StoryGuidanceTipPanel, StoryOutcomeText, StoryWorldBadge,
};

#[test]
fn plugin_drives_encounter_phase2_and_outcome_state_transitions() {
    let mut app = App::new();
    app.add_plugins(StoryCampaignBevyPlugin);
    app.update();

    {
        let world = app.world_mut();
        let mut init_header_q = world.query::<(&StoryEncounterHeaderText, &Text)>();
        let init_header = &init_header_q.single(world).expect("init header").1.0;
        assert_eq!(init_header, "HSR Story Campaign | Select Encounter");
        assert!(init_header.is_ascii());
    }

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        *app.world()
            .resource::<State<StoryCampaignScreenState>>()
            .get(),
        StoryCampaignScreenState::EncounterSelect
    );

    app.world_mut()
        .write_message(StoryCampaignCommandEvent::StartEncounter {
            encounter_id: "jarilo-act-01-cocolia".to_owned(),
            seed: 0x5702_CAFE_0001,
            guidance_level: GuidanceLevel::ContextualTips,
        });
    app.update();
    app.update();

    assert_eq!(
        *app.world()
            .resource::<State<StoryCampaignScreenState>>()
            .get(),
        StoryCampaignScreenState::ActiveDuel
    );

    app.world_mut()
        .write_message(StoryCampaignCommandEvent::EnterActiveGame);
    app.update();
    assert!(
        app.world()
            .resource::<StoryCampaignResource>()
            .last_tip
            .is_some()
    );

    // Push boss below Phase 2 threshold and verify single-fire transition.
    app.world_mut()
        .write_message(StoryCampaignCommandEvent::EvaluateBossPhase {
            boss_hp: 1,
            turn_number: 6,
        });
    app.update();
    app.update();

    assert_eq!(
        *app.world()
            .resource::<State<StoryCampaignScreenState>>()
            .get(),
        StoryCampaignScreenState::BossPhaseTwo
    );
    assert!(
        app.world()
            .resource::<StoryCampaignResource>()
            .last_phase2_event
            .is_some()
    );

    // Re-evaluating below threshold must NOT fire a second event.
    app.world_mut()
        .write_message(StoryCampaignCommandEvent::EvaluateBossPhase {
            boss_hp: 0,
            turn_number: 7,
        });
    app.update();
    let session = app
        .world()
        .resource::<StoryCampaignResource>()
        .session
        .as_ref()
        .expect("active session");
    assert_eq!(session.phase2_events().len(), 1);

    app.world_mut()
        .write_message(StoryCampaignCommandEvent::FinishEncounter { player_won: true });
    app.update();
    app.update();

    assert_eq!(
        *app.world()
            .resource::<State<StoryCampaignScreenState>>()
            .get(),
        StoryCampaignScreenState::EncounterComplete
    );

    let world = app.world_mut();
    let mut root_q = world.query::<(&StoryCampaignUiRoot, &BackgroundColor)>();
    assert_eq!(root_q.iter(world).count(), 1);
    let mut header_q = world.query::<(&StoryEncounterHeaderText, &Text)>();
    let header_text = header_q.single(world).expect("header").1.0.clone();
    assert!(header_text.contains("Cocolia"));
    assert!(header_text.is_ascii(), "header not ASCII: {header_text:?}");

    let mut world_badge_q = world.query::<(&StoryWorldBadge, &Text)>();
    let world_badge_text = world_badge_q
        .single(world)
        .expect("world badge")
        .1
        .0
        .clone();
    assert!(
        world_badge_text.is_ascii(),
        "world badge not ASCII: {world_badge_text:?}"
    );

    let mut banner_q = world.query::<(&StoryBossPhaseBanner, &Text)>();
    let banner_text = banner_q.single(world).expect("banner").1.0.clone();
    assert!(banner_text.contains("Boss Phase 2"));
    assert!(banner_text.is_ascii(), "banner not ASCII: {banner_text:?}");

    let mut tip_q = world.query::<(&StoryGuidanceTipPanel, &Text)>();
    let tip_text = tip_q.single(world).expect("tip").1.0.clone();
    assert!(tip_text.is_ascii(), "tip not ASCII: {tip_text:?}");

    let mut outcome_q = world.query::<(&StoryOutcomeText, &Text)>();
    let outcome_text = outcome_q.single(world).expect("outcome").1.0.clone();
    assert!(outcome_text.contains("Victory"));
    assert!(
        outcome_text.is_ascii(),
        "outcome not ASCII: {outcome_text:?}"
    );

    for _ in 0..5 {
        app.update();
    }
}
