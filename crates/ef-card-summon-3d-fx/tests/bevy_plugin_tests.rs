#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::asset::Assets;
use bevy::gizmos::config::DefaultGizmoConfigGroup;
use bevy::gizmos::{AppGizmoBuilder, GizmoAsset, GizmoHandles};
use bevy::pbr::StandardMaterial;
use ef_card_summon_3d_fx::{
    BeginTurnFxMessage, CardArchetype, CardSummon3dFxBevyPlugin, CardSummonChoreographerResource,
    CardSummonFxConfig, CardSummonPbrMaterials, CombatFxKind, CombatFxRequest, HsrElement, HsrPath,
    PowerToughness, SubmitCombatFxMessage, SubmitSummonFxMessage, SubmitTokenBatchFxMessage,
    SummonPortalEntity, SummonRequest, Vec3Mm,
};

fn sample_summon(card_id: u64, name: &str, archetype: CardArchetype) -> SummonRequest {
    SummonRequest {
        card_id,
        card_name: name.to_string(),
        owner_seat: 0,
        archetype,
        path: HsrPath::Preservation,
        element: HsrElement::Imaginary,
        origin_mm: Vec3Mm::new(0, 0, 1800),
        target_mm: Vec3Mm::new(0, 0, 400),
        stats: Some(PowerToughness::new(4, 5)),
        loyalty_or_counters: None,
        keywords: vec!["Vigilance".to_string()],
        voice_cue_id: Some("vo.summon.enter".to_string()),
        ost_stinger_id: Some("hoyomix.summon.stinger".to_string()),
    }
}

#[test]
fn headless_app_runs_without_assets_or_gizmos() {
    let mut app = App::new();
    app.add_plugins(CardSummon3dFxBevyPlugin);
    app.update();
    app.update();

    let state = app.world().resource::<CardSummonChoreographerResource>();
    assert_eq!(state.ticks, 2);
    assert!(state.last_snapshot.is_some());
    assert!(state.last_error.is_none());

    let mats = app.world().resource::<CardSummonPbrMaterials>();
    assert_eq!(mats.build_count, 0);
}

#[test]
fn summon_token_batch_and_combat_fx_spawn_portals_and_pbr_materials() {
    let mut app = App::new();
    app.init_resource::<Assets<StandardMaterial>>();
    app.init_resource::<Assets<GizmoAsset>>();
    app.init_resource::<GizmoHandles>();
    app.init_gizmo_group::<DefaultGizmoConfigGroup>();
    app.insert_resource(CardSummonFxConfig {
        fixed_step_ms: Some(100),
    });
    app.add_plugins(CardSummon3dFxBevyPlugin);

    app.world_mut().write_message(BeginTurnFxMessage(2));
    app.world_mut()
        .write_message(SubmitSummonFxMessage(sample_summon(
            1,
            "Astraea, Starforged Sovereign",
            CardArchetype::Commander,
        )));
    app.world_mut().write_message(SubmitTokenBatchFxMessage {
        request: sample_summon(2, "Silvermane Soldier", CardArchetype::TokenCreature),
        count: 6,
    });
    app.world_mut()
        .write_message(SubmitCombatFxMessage(CombatFxRequest {
            kind: CombatFxKind::CounterspellShatter {
                countered_card_id: 77,
            },
            label: "Starlight Rift".to_string(),
            owner_seat: 0,
            path: HsrPath::Erudition,
            element: HsrElement::Quantum,
            origin_mm: Vec3Mm::new(0, 0, 1200),
            target_mm: Vec3Mm::new(0, 0, -1200),
        }));
    app.update();

    let state = app.world().resource::<CardSummonChoreographerResource>();
    assert!(state.last_error.is_none());
    assert!(state.last_outcome.is_some());

    let portals: Vec<_> = app
        .world_mut()
        .query::<&SummonPortalEntity>()
        .iter(app.world())
        .cloned()
        .collect();
    assert_eq!(portals.len(), 3);
    assert!(portals.iter().any(|p| p.badge.as_deref() == Some("x6")));

    let mats = app.world().resource::<CardSummonPbrMaterials>();
    assert_eq!(mats.materials_by_timeline.len(), 3);
    assert!(mats.build_count >= 3);
}
