#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::asset::Assets;
use bevy::pbr::StandardMaterial;
use ef_cosmetics_playmats::{
    BoardPetAnchorMarker, BoardPetPhase, CardStyleTreatment, CosmeticsLoadoutResource,
    CosmeticsPbrMaterials, CosmeticsPlaymatsBevyPlugin, DEFAULT_BOARD_PET_ID, DistributionProfile,
    EquipCosmeticEvent, PlaymatSurfaceMarker, SleeveMaterialMarker, TriggerBoardPetFidgetEvent,
};

#[test]
fn plugin_creates_pbr_materials_and_markers_across_ticks() {
    let mut app = App::new();
    app.init_resource::<Assets<StandardMaterial>>();
    app.add_plugins(CosmeticsPlaymatsBevyPlugin);
    app.update();

    let mats = app.world().resource::<CosmeticsPbrMaterials>();
    assert!(mats.playmat_material.is_some());
    assert!(mats.sleeve_material.is_some());
    assert!(mats.sleeve_metallic_accent.is_some());
    assert_eq!(mats.material_build_count, 1);

    assert_eq!(
        app.world_mut()
            .query::<&PlaymatSurfaceMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&SleeveMaterialMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&BoardPetAnchorMarker>()
            .iter(app.world())
            .count(),
        1
    );
}

#[test]
fn equip_compliance_fallback_and_pet_fidget_update_ecs_state() {
    let mut app = App::new();
    app.init_resource::<Assets<StandardMaterial>>();
    app.add_plugins(CosmeticsPlaymatsBevyPlugin);
    app.update();

    let first_trigger = app
        .world()
        .resource::<CosmeticsLoadoutResource>()
        .catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default board pet")
        .fidget_triggers[0]
        .id
        .clone();

    app.world_mut().write_message(EquipCosmeticEvent::CardStyle(
        CardStyleTreatment::ParallaxFoil,
    ));
    app.world_mut()
        .write_message(EquipCosmeticEvent::SetDistributionProfile(
            DistributionProfile::Commercial,
        ));
    app.world_mut()
        .write_message(EquipCosmeticEvent::SetReducedMotion(true));
    app.world_mut().write_message(TriggerBoardPetFidgetEvent {
        pet_id: DEFAULT_BOARD_PET_ID.to_string(),
        trigger_id: first_trigger,
    });
    app.update();

    let res = app.world().resource::<CosmeticsLoadoutResource>();
    assert!(res.last_error.is_none());
    assert!(res.resolved.reduced_motion);
    assert_eq!(
        res.resolved.card_style.treatment,
        CardStyleTreatment::ParallaxFoil
    );
    assert!(!res.resolved.card_style.animation_enabled);
    assert!(res.last_fidget.is_some());

    let pet_marker = app
        .world_mut()
        .query::<&BoardPetAnchorMarker>()
        .single(app.world())
        .expect("single board pet marker");
    assert_eq!(pet_marker.total_fidgets, 1);
    assert!(pet_marker.motion_suppressed);
    assert_ne!(pet_marker.phase, BoardPetPhase::Idle);

    let mats = app.world().resource::<CosmeticsPbrMaterials>();
    assert_eq!(mats.style_treatment, Some(CardStyleTreatment::ParallaxFoil));
    assert!(mats.material_build_count >= 2);
}

#[test]
fn headless_app_without_material_assets_runs_without_panic() {
    let mut app = App::new();
    app.add_plugins(CosmeticsPlaymatsBevyPlugin);
    app.update();
    app.update();

    let mats = app.world().resource::<CosmeticsPbrMaterials>();
    assert!(mats.playmat_material.is_none());
    assert_eq!(mats.material_build_count, 0);
}
