#![forbid(unsafe_code)]

use std::time::Instant;

use bevy::asset::{AssetApp, AssetPlugin};
use bevy::image::Image;
use bevy::mesh::Mesh;
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use ef_bevy_rules_ecs::{
    MtgRulesEcsPlugin, PrintedCharacteristics, SwarmBadge3dBridgePlugin, SwarmVisualBadge,
    TokenEquivalenceKey, TurnStep, apply_token_swarm_pt_sweep, double_token_swarm_buckets,
    run_rules_cycle, spawn_match_pod, spawn_token_swarm_bucket,
};
use ef_bevy_table_3d::{
    Card3dEntity, Card3dFaceSpec, CardFaceCacheKey, CardFaceTextureCache, EfTabletop3dScenePlugin,
    MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, SwarmBadgeAdapter, SwarmClusterTransform, Table3dSceneConfig,
    TokenFanLayerMesh, apply_swarm_badge_to_face_input, compose_card_face_with_pips_and_bevel,
    transform_is_finite,
};
use ef_mtg_rules::{FormatRules, ObjectId, PlayerId};
use ef_procedural_card_art::{CARD_FACE_HEIGHT, CARD_FACE_WIDTH};

const SCUTE_SWARM_TEMPLATE: u64 = 0x5C07_E001;

fn build_unified_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        MtgRulesEcsPlugin::default(),
        SwarmBadge3dBridgePlugin,
        EfTabletop3dScenePlugin {
            config: Table3dSceneConfig::default(),
        },
    ));
    app.init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>();
    let players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let _ = spawn_match_pod(
        app.world_mut(),
        &players,
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .expect("spawn commander pod");
    run_rules_cycle(&mut app);
    app
}

fn assert_all_transforms_finite(world: &mut World) {
    let mut q = world.query::<&Transform>();
    let mut checked = 0_usize;
    for tf in q.iter(world) {
        assert!(
            transform_is_finite(tf),
            "non-finite Transform detected: {tf:?}"
        );
        checked += 1;
    }
    assert!(checked > 0, "expected at least one Transform to validate");
}

#[test]
fn scute_swarm_1048576_syncs_to_bounded_3d_fan_ascii_rgba8_and_anthem_updates_face() {
    let mut app = build_unified_app();

    let key = TokenEquivalenceKey::new_token(SCUTE_SWARM_TEMPLATE, 1, 1);
    let (scute_ent, _) = spawn_token_swarm_bucket(
        app.world_mut(),
        ObjectId(5001),
        PrintedCharacteristics::creature("Scute Swarm", 3, 1, 1),
        PlayerId(1),
        key,
        1,
    )
    .expect("spawn scute bucket");

    for _ in 0..20 {
        let _ = double_token_swarm_buckets(app.world_mut(), SCUTE_SWARM_TEMPLATE, 1)
            .expect("double scute swarm");
    }

    // Single tick propagates SwarmVisualBadge -> SwarmBadgeAdapter -> SwarmClusterTransform ->
    // Card3dFaceSpec -> TokenFanLayerMesh + baked 160x224 RGBA8 texture.
    app.update();

    let badge = app
        .world()
        .get::<SwarmVisualBadge>(scute_ent)
        .expect("SwarmVisualBadge")
        .clone();
    assert_eq!(badge.count, 1_048_576);
    assert_eq!(badge.display_instances, 5);
    assert_eq!(badge.formatted_badge, "x1.0M");
    assert!(badge.formatted_badge.is_ascii());
    assert_eq!(badge.cr_613_stats, (1, 1));

    let adapter = app
        .world()
        .get::<SwarmBadgeAdapter>(scute_ent)
        .expect("SwarmBadgeAdapter")
        .clone();
    assert_eq!(adapter.count, 1_048_576);
    assert_eq!(adapter.display_instances, 5);
    assert_eq!(adapter.formatted_badge, "x1.0M");
    assert_eq!(adapter.cr_613_stats, (1, 1));

    let cluster_tf = app
        .world()
        .get::<SwarmClusterTransform>(scute_ent)
        .expect("SwarmClusterTransform");
    assert_eq!(cluster_tf.count, 1_048_576);
    assert_eq!(cluster_tf.badge_label, "x1.0M");
    assert!(cluster_tf.badge_label.is_ascii());

    let backing_count = app
        .world_mut()
        .query::<&TokenFanLayerMesh>()
        .iter(app.world())
        .filter(|layer| layer.owner == scute_ent)
        .count();
    assert_eq!(
        backing_count, 4,
        "1,048,576 Scute Swarms must spawn 1 base + 4 backing = 5 meshes"
    );

    let face_spec = app
        .world()
        .get::<Card3dFaceSpec>(scute_ent)
        .expect("Card3dFaceSpec");
    assert_eq!(face_spec.input.power_toughness, Some((1, 1)));
    let mut expected_input = face_spec.input.clone();
    apply_swarm_badge_to_face_input(&adapter, &mut expected_input);
    let expected_key = CardFaceCacheKey::from(&expected_input);
    let expected_rgba = compose_card_face_with_pips_and_bevel(
        &expected_input,
        expected_key.layout_motif,
        adapter.count,
    );

    let image_bytes_before = {
        let cache = app.world().resource::<CardFaceTextureCache>();
        assert_eq!(cache.face_allocations, 1);
        let (_, img_handle) = cache
            .face_images
            .iter()
            .find(|(k, _)| k.token_badge_count == Some(1_048_576))
            .expect("cached 1,048,576 face texture");
        let images = app.world().resource::<Assets<Image>>();
        let img = images.get(img_handle).expect("uploaded Image asset");
        assert_eq!(img.width(), CARD_FACE_WIDTH);
        assert_eq!(img.height(), CARD_FACE_HEIGHT);
        let bytes = img.data.as_ref().expect("image RGBA8 bytes").clone();
        assert_eq!(bytes, expected_rgba.pixels);
        bytes
    };

    assert_all_transforms_finite(app.world_mut());

    // Steady-state warm ticks must run in < 2 ms/tick with zero extra texture allocations.
    let ticks = 10_u32;
    let t0 = Instant::now();
    for _ in 0..ticks {
        app.update();
    }
    let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / f64::from(ticks);
    assert!(
        avg_ms < 2.0,
        "expected steady-state tick < 2.0 ms, got {avg_ms:.3} ms"
    );
    assert_eq!(
        app.world()
            .resource::<CardFaceTextureCache>()
            .face_allocations,
        1,
        "warm ticks must reuse cached 160x224 badge texture"
    );

    // Apply a CR 613 Layer 7c anthem (+1/+1) and confirm live P/T + baked texture refresh.
    let touched = apply_token_swarm_pt_sweep(app.world_mut(), Some(1), 1, 1);
    assert_eq!(touched, 1);
    app.update();

    let badge_after = app
        .world()
        .get::<SwarmVisualBadge>(scute_ent)
        .expect("anthem badge")
        .clone();
    assert_eq!(badge_after.cr_613_stats, (2, 2));
    let face_after = app
        .world()
        .get::<Card3dFaceSpec>(scute_ent)
        .expect("anthem face spec");
    assert_eq!(face_after.input.power_toughness, Some((2, 2)));

    let cache_after = app.world().resource::<CardFaceTextureCache>();
    assert_eq!(
        cache_after.face_allocations, 2,
        "CR 613 P/T change must bake a fresh cached texture"
    );
    let (_, img_handle_after) = cache_after
        .face_images
        .iter()
        .find(|(k, _)| k.token_badge_count == Some(1_048_576) && k.power_toughness == Some((2, 2)))
        .expect("cached 2/2 1,048,576 face texture");
    let images_after = app.world().resource::<Assets<Image>>();
    let img_after = images_after.get(img_handle_after).expect("anthem image");
    let image_bytes_after = img_after.data.as_ref().expect("anthem RGBA8 bytes");
    assert_ne!(
        image_bytes_before.as_slice(),
        image_bytes_after.as_slice(),
        "baked 160x224 pixels must reflect updated CR 613 P/T"
    );
    assert_all_transforms_finite(app.world_mut());
}

#[test]
fn twenty_huge_swarm_buckets_with_1048576_scute_cap_at_64_meshes_under_2ms() {
    let mut app = build_unified_app();

    let scute_key = TokenEquivalenceKey::new_token(SCUTE_SWARM_TEMPLATE, 1, 1);
    let (scute_ent, _) = spawn_token_swarm_bucket(
        app.world_mut(),
        ObjectId(6000),
        PrintedCharacteristics::creature("Scute Swarm", 3, 1, 1),
        PlayerId(1),
        scute_key,
        1,
    )
    .expect("spawn scute bucket");
    for _ in 0..20 {
        let _ = double_token_swarm_buckets(app.world_mut(), SCUTE_SWARM_TEMPLATE, 1)
            .expect("double scute swarm");
    }

    for i in 1..20_u64 {
        let key = TokenEquivalenceKey::new_token(0xBEEF_0000 + i, 1, 1);
        let _ = spawn_token_swarm_bucket(
            app.world_mut(),
            ObjectId(6000 + i),
            PrintedCharacteristics::creature(format!("Drone Token {i}"), 0, 1, 1),
            PlayerId(1),
            key,
            16_384,
        )
        .expect("spawn sibling swarm bucket");
    }

    app.update();

    let base_meshes = app
        .world_mut()
        .query::<&Card3dEntity>()
        .iter(app.world())
        .count();
    let fan_backing_meshes = app
        .world_mut()
        .query::<&TokenFanLayerMesh>()
        .iter(app.world())
        .count();
    let total_meshes = base_meshes + fan_backing_meshes;
    assert_eq!(base_meshes, 20);
    assert!(
        total_meshes <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M,
        "expected <= 64 3D meshes globally, got {total_meshes}"
    );

    let scute_backing = app
        .world_mut()
        .query::<&TokenFanLayerMesh>()
        .iter(app.world())
        .filter(|layer| layer.owner == scute_ent)
        .count();
    assert_eq!(
        scute_backing, 4,
        "largest 1,048,576 Scute Swarm must retain its full 5-layer fan"
    );

    let scute_tf = app
        .world()
        .get::<SwarmClusterTransform>(scute_ent)
        .expect("scute cluster tf");
    assert_eq!(scute_tf.badge_label, "x1.0M");
    assert!(scute_tf.badge_label.is_ascii());

    let has_scute_tex = app
        .world()
        .resource::<CardFaceTextureCache>()
        .face_images
        .keys()
        .any(|k| k.token_badge_count == Some(1_048_576));
    assert!(has_scute_tex, "expected cached x1.0M RGBA8 face texture");

    assert_all_transforms_finite(app.world_mut());

    let ticks = 10_u32;
    let t0 = Instant::now();
    for _ in 0..ticks {
        app.update();
    }
    let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / f64::from(ticks);
    assert!(
        avg_ms < 2.0,
        "expected 20-swarm steady-state tick < 2.0 ms, got {avg_ms:.3} ms"
    );
    assert_all_transforms_finite(app.world_mut());
}
