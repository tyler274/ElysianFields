//! G144.70 Bevy ECS integration QA tests:
//! 1. Desktop Profile panel renders `[STARTERS SAFE]` + `[CLOSED DECKLISTS]` summary strip.
//! 2. Desktop Onboarding/Color Challenge panel renders `Completed X / 5 WUBRG Challenges | Skip Latency: 0 ms`
//!    and updates dynamically as lessons complete.
//! 3. Desktop Chat panel renders `[WHISPER ISOLATED]` + `[SPOILER FIREWALL: ACTIVE]` pill strip.
//!
//! All subtrees are `B0004`-safe and pure ASCII.

#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, ChatGuardPillsMarker, ClosedDecklistsPillMarker,
    DesktopHubTab, DesktopModeHubResource, G76UxResource, OnboardingWubrgProgressPillMarker,
    OnboardingWubrgProgressTextMarker, ProfilePrivacyPillsMarker, SpoilerFirewallPillMarker,
    StartersSafePillMarker, WhisperIsolatedPillMarker, build_headless_arena_app,
    format_onboarding_wubrg_progress,
};

fn collect_subtree_texts_checked(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

#[test]
fn profile_panel_renders_starters_safe_and_closed_decklists_pills() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::ProfileAndReplays;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<ProfilePrivacyPillsMarker>, With<Node>)>();
        let row = q.single(app.world()).expect("profile privacy pills row");
        collect_subtree_texts_checked(app.world(), row)
    };
    assert_eq!(texts.len(), 2);
    assert!(texts.iter().any(|t| t == "[STARTERS SAFE]"));
    assert!(texts.iter().any(|t| t == "[CLOSED DECKLISTS]"));
    assert!(texts.iter().all(|t| t.is_ascii()));

    let mut ss_q = app
        .world_mut()
        .query_filtered::<Entity, With<StartersSafePillMarker>>();
    let mut cd_q = app
        .world_mut()
        .query_filtered::<Entity, With<ClosedDecklistsPillMarker>>();
    assert_eq!(ss_q.iter(app.world()).count(), 1);
    assert_eq!(cd_q.iter(app.world()).count(), 1);
}

#[test]
fn onboarding_panel_renders_live_wubrg_progress_and_zero_ms_skip_latency() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::ColorChallenge;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let pill_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<OnboardingWubrgProgressPillMarker>, With<Node>)>();
        let pill = q.single(app.world()).expect("onboarding progress pill");
        collect_subtree_texts_checked(app.world(), pill)
    };
    assert!(pill_texts.iter().all(|t| t.is_ascii()));

    let initial_expected =
        format_onboarding_wubrg_progress(app.world().resource::<G76UxResource>());
    assert!(initial_expected.starts_with("Completed "));
    assert!(initial_expected.contains("/ 5 WUBRG Challenges | Skip Latency: 0 ms"));

    let rendered_initial = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<OnboardingWubrgProgressTextMarker>>();
        q.single(app.world()).expect("progress label").0.clone()
    };
    assert_eq!(rendered_initial, initial_expected);

    // Complete all lessons of the first WUBRG challenge and verify counter advances cleanly.
    let first_lessons: Vec<String> = app
        .world()
        .resource::<G76UxResource>()
        .onboarding_catalog
        .challenges[0]
        .lessons
        .iter()
        .map(|l| l.lesson_id.clone())
        .collect();
    {
        let mut g76 = app.world_mut().resource_mut::<G76UxResource>();
        for id in first_lessons {
            g76.onboarding_progress.completed_lessons.insert(id);
        }
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let updated_expected =
        format_onboarding_wubrg_progress(app.world().resource::<G76UxResource>());
    assert!(updated_expected.contains("Completed 1 / 5 WUBRG Challenges | Skip Latency: 0 ms"));
    let rendered_updated = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<OnboardingWubrgProgressTextMarker>>();
        q.single(app.world())
            .expect("updated progress label")
            .0
            .clone()
    };
    assert_eq!(rendered_updated, updated_expected);
}

#[test]
fn chat_panel_renders_whisper_isolated_and_spoiler_firewall_pills() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::TableChatAndWhispers;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<ChatGuardPillsMarker>, With<Node>)>();
        let row = q.single(app.world()).expect("chat guard pills row");
        collect_subtree_texts_checked(app.world(), row)
    };
    assert_eq!(texts.len(), 2);
    assert!(texts.iter().any(|t| t == "[WHISPER ISOLATED]"));
    assert!(texts.iter().any(|t| t == "[SPOILER FIREWALL: ACTIVE]"));
    assert!(texts.iter().all(|t| t.is_ascii()));

    let mut wi_q = app
        .world_mut()
        .query_filtered::<Entity, With<WhisperIsolatedPillMarker>>();
    let mut fw_q = app
        .world_mut()
        .query_filtered::<Entity, With<SpoilerFirewallPillMarker>>();
    assert_eq!(wi_q.iter(app.world()).count(), 1);
    assert_eq!(fw_q.iter(app.world()).count(), 1);
}
