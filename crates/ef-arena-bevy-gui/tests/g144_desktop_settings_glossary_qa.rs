//! G144.75 Bevy ECS integration QA tests:
//! 1. Settings/Perf HUD renders the zero-restart diagnostic summary strip and interactive
//!    "Reset Defaults" button restoring canonical palette, reduced-motion, and kinetic style
//!    with zero restarts (`B0004`-safe, pure ASCII).
//! 2. Glossary renders the canonical 4-category `MechanicCategory` partition strip (plus `All`),
//!    where every category matches `>= 1` mechanic and all 4 sum cleanly to the full catalog
//!    (`99 / 99`), updating the live readout on click (`B0004`-safe, pure ASCII).

#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use bevy_kinetic_ui::KineticThemeStyle;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab,
    DesktopModeHubResource, GlossaryCategoryButtonMarker, GlossaryCategoryReadoutMarker,
    GlossaryCategoryStripMarker, KineticForegroundState, KineticStyleSelection,
    OddsPersonaHudResource, ReducedMotion, SettingsDiagnosticStripMarker,
    SettingsDiagnosticTextMarker, SettingsResetDefaultsButtonMarker, build_headless_arena_app,
    glossary_category_counts, glossary_category_short_label,
};
use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_mechanic_explainer::MechanicCategory;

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

fn click_action(app: &mut bevy::app::App, action: ArenaButtonAction) {
    let ent = app
        .world_mut()
        .spawn((
            action,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(ent);
    app.update();
}

#[test]
fn settings_diagnostic_strip_and_reset_defaults_restore_canonical_state() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut hub = app.world_mut().resource_mut::<DesktopModeHubResource>();
        hub.active_tab = DesktopHubTab::PerfHud;
        hub.set_colorblind_palette(ColorblindPalette::Protanopia);
        hub.toggle_reduced_motion();
        app.world_mut().resource_mut::<ReducedMotion>().enabled = true;
        app.world_mut()
            .resource_mut::<KineticStyleSelection>()
            .set(KineticThemeStyle::PunkCutout);
        app.world_mut()
            .resource_mut::<KineticForegroundState>()
            .set_reduced_motion(true);
        app.world_mut()
            .resource_mut::<OddsPersonaHudResource>()
            .set_reduced_motion(true);
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let strip_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<SettingsDiagnosticStripMarker>, With<Node>)>();
        let strip = q.single(app.world()).expect("settings diagnostic strip");
        collect_subtree_texts_checked(app.world(), strip)
    };
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let summary = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<SettingsDiagnosticTextMarker>>();
        q.single(app.world()).expect("diagnostic summary").0.clone()
    };
    assert_eq!(
        summary,
        "Zero-Restart Hot-Reload: ACTIVE | VRAM Tiers: 2G..24G (10% OS Reserve) | Cloud Calls: 0"
    );

    let (btn_texts, btn_action) = {
        let mut q = app.world_mut().query_filtered::<(
            Entity,
            &ArenaButtonAction,
        ), (With<SettingsResetDefaultsButtonMarker>, With<Node>)>();
        let row = q.single(app.world()).expect("reset defaults button");
        (
            collect_subtree_texts_checked(app.world(), row.0),
            row.1.clone(),
        )
    };
    assert_eq!(btn_action, ArenaButtonAction::HubResetSettingsDefaults);
    assert_eq!(btn_texts, vec!["Reset Defaults".to_owned()]);

    click_action(&mut app, ArenaButtonAction::HubResetSettingsDefaults);

    let default_style = KineticStyleSelection::default().active();
    assert_eq!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .colorblind_palette(),
        ColorblindPalette::Normal
    );
    assert!(
        !app.world()
            .resource::<DesktopModeHubResource>()
            .perf_hud
            .accessibility()
            .reduced_motion
    );
    assert!(!app.world().resource::<ReducedMotion>().enabled);
    assert!(
        !app.world()
            .resource::<KineticForegroundState>()
            .reduced_motion
    );
    assert!(
        !app.world()
            .resource::<OddsPersonaHudResource>()
            .reduced_motion
    );
    assert_eq!(
        app.world().resource::<KineticStyleSelection>().active(),
        default_style
    );
}

#[test]
fn glossary_category_filter_partitions_full_catalog_and_updates_readout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::Glossary;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let (total, per_cat) =
        glossary_category_counts(&app.world().resource::<DesktopModeHubResource>().explainer);
    assert_eq!(per_cat.len(), MechanicCategory::ALL.len());
    let mut sum = 0usize;
    for (_, count) in &per_cat {
        assert!(*count > 0, "expected every category to have >= 1 entry");
        sum += *count;
    }
    assert_eq!(sum, total);

    let strip_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<GlossaryCategoryStripMarker>, With<Node>)>();
        let strip = q.single(app.world()).expect("glossary category strip");
        collect_subtree_texts_checked(app.world(), strip)
    };
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let mut btn_q = app
        .world_mut()
        .query_filtered::<&GlossaryCategoryButtonMarker, With<Node>>();
    assert_eq!(btn_q.iter(app.world()).count(), 5);

    let initial_readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<GlossaryCategoryReadoutMarker>>();
        q.single(app.world()).expect("glossary readout").0.clone()
    };
    assert_eq!(
        initial_readout,
        format!("Showing {total} / {total} Mechanics | Category: All")
    );

    // Click each canonical category and confirm exact deterministic counts.
    for (cat, expected_count) in per_cat {
        click_action(
            &mut app,
            ArenaButtonAction::HubGlossarySetCategory(Some(cat)),
        );
        let readout = {
            let mut q = app
                .world_mut()
                .query_filtered::<&Text, With<GlossaryCategoryReadoutMarker>>();
            q.single(app.world())
                .expect("updated glossary readout")
                .0
                .clone()
        };
        let label = glossary_category_short_label(cat);
        assert_eq!(
            readout,
            format!("Showing {expected_count} / {total} Mechanics | Category: {label}")
        );
    }

    // Reset back to All.
    click_action(&mut app, ArenaButtonAction::HubGlossarySetCategory(None));
    let restored = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<GlossaryCategoryReadoutMarker>>();
        q.single(app.world())
            .expect("restored glossary readout")
            .0
            .clone()
    };
    assert_eq!(
        restored,
        format!("Showing {total} / {total} Mechanics | Category: All")
    );
}
