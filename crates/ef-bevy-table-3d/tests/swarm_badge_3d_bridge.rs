#![forbid(unsafe_code)]

use std::collections::HashSet;

use bevy::prelude::*;
use ef_bevy_table_3d::{
    MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, SwarmBadgeAdapter, SwarmClusterTransform,
    Tabletop3dRuntimePlugin, apply_swarm_badge_to_cluster_transform, bake_swarm_badge_face_rgba8,
    clamped_swarm_display_instances, enforce_swarm_badge_mesh_budget, sanitize_swarm_badge_ascii,
    transform_is_finite,
};
use ef_mtg_rules::ObjectId;
use ef_procedural_card_art::{
    CARD_FACE_HEIGHT, CARD_FACE_WIDTH, CardFaceRasterInput, render_card_face_with_count_rgba8,
};

#[test]
fn headless_swarm_badge_adapter_sanitizes_ascii_clamps_instances_and_bakes_160x224() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::state::app::StatesPlugin,
        Tabletop3dRuntimePlugin,
    ));

    let scute_ent = app
        .world_mut()
        .spawn(
            SwarmBadgeAdapter::new(1_048_576, 5, "x1.0M", (1, 1))
                .with_ids(1, ObjectId(4001))
                .with_face_metadata("Scute Swarm", "Creature - Insect", "G", false),
        )
        .id();

    app.update();

    let tf = app
        .world()
        .get::<SwarmClusterTransform>(scute_ent)
        .expect("SwarmClusterTransform synced");
    assert_eq!(tf.count, 1_048_576);
    assert_eq!(tf.badge_label, "x1.0M");
    assert!(tf.badge_label.is_ascii());

    let bevy_tf = app
        .world()
        .get::<Transform>(scute_ent)
        .expect("Transform synced");
    assert!(transform_is_finite(bevy_tf));

    // Verify NaN/Inf sanitization and non-ASCII fallback handling.
    let mut dirty_tf = tf.clone();
    dirty_tf.current_pos = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    dirty_tf.target_pos = [1.0, f32::NAN, 2.0];
    dirty_tf.current_elevation = f32::NAN;
    dirty_tf.current_opacity = f32::INFINITY;
    dirty_tf.split_anim_progress = f32::NEG_INFINITY;
    let dirty_badge = SwarmBadgeAdapter {
        count: 1_048_576,
        display_instances: 99,
        formatted_badge: "\u{00d7}1.0M".to_owned(),
        cr_613_stats: (2, 2),
        cluster_id: Some(1),
        object_id: Some(ObjectId(4001)),
        card_name: Some("Scute Swarm".to_owned()),
        typeline: Some("Creature - Insect".to_owned()),
        color_identity: Some("G".to_owned()),
        is_legendary: false,
    };
    assert_eq!(sanitize_swarm_badge_ascii(&dirty_badge), "x1.0M");
    assert_eq!(clamped_swarm_display_instances(&dirty_badge), 5);
    apply_swarm_badge_to_cluster_transform(&dirty_badge, &mut dirty_tf);
    assert_eq!(dirty_tf.badge_label, "x1.0M");
    assert!(dirty_tf.current_pos.iter().all(|v| v.is_finite()));
    assert!(dirty_tf.target_pos.iter().all(|v| v.is_finite()));
    assert!(dirty_tf.current_elevation.is_finite());
    assert!(dirty_tf.current_opacity.is_finite());
    assert!(dirty_tf.split_anim_progress.is_finite());

    // Verify 160x224 RGBA8 baking integrates CR 613 P/T and count badge deterministically.
    let base_input = CardFaceRasterInput::new("Scute Swarm", "Creature - Insect", "G");
    let badge = app
        .world()
        .get::<SwarmBadgeAdapter>(scute_ent)
        .expect("adapter");
    let baked = bake_swarm_badge_face_rgba8(&base_input, badge);
    let mut expected_input = base_input.clone();
    expected_input.power_toughness = Some((1, 1));
    let expected = render_card_face_with_count_rgba8(&expected_input, 1_048_576);
    assert_eq!(baked.width, CARD_FACE_WIDTH);
    assert_eq!(baked.height, CARD_FACE_HEIGHT);
    assert_eq!(baked.pixels, expected.pixels);

    // Budget cap across 20 huge swarm buckets stays <= 64 while largest keeps 5.
    let pairs: Vec<(u64, usize)> = (0..20)
        .map(|i| if i == 0 { (1_048_576, 5) } else { (16_384, 5) })
        .collect();
    let alloc = enforce_swarm_badge_mesh_budget(&pairs, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
    assert!(alloc.iter().sum::<usize>() <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
    assert_eq!(alloc[0], 5);

    let mut unique_digests = HashSet::new();
    let b_one = SwarmBadgeAdapter::new(1, 1, "x1", (1, 1));
    let b_hundred = SwarmBadgeAdapter::new(100, 4, "x100", (1, 1));
    let b_million = SwarmBadgeAdapter::new(1_048_576, 5, "x1.0M", (1, 1));
    let b_anthem = SwarmBadgeAdapter::new(1_048_576, 5, "x1.0M", (2, 2));
    for b in [&b_one, &b_hundred, &b_million, &b_anthem] {
        unique_digests.insert(bake_swarm_badge_face_rgba8(&base_input, b).digest_fnv1a());
    }
    assert_eq!(unique_digests.len(), 4);
}

#[cfg(feature = "3d-pbr")]
mod pbr_adapter_tests {
    use std::time::Instant;

    use bevy::asset::{AssetApp, AssetPlugin};
    use bevy::image::Image;
    use bevy::mesh::Mesh;
    use bevy::pbr::StandardMaterial;
    use bevy::prelude::*;
    use bevy::state::app::StatesPlugin;
    use ef_bevy_table_3d::{
        Card3dEntity, Card3dFaceSpec, CardFaceCacheKey, CardFaceTextureCache,
        EfTabletop3dScenePlugin, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, SwarmBadgeAdapter,
        SwarmClusterTransform, Table3dSceneConfig, TokenFanLayerMesh,
        apply_swarm_badge_to_face_input, compose_card_face_with_pips_and_bevel,
        transform_is_finite,
    };
    use ef_mtg_rules::ObjectId;
    use ef_procedural_card_art::{CARD_FACE_HEIGHT, CARD_FACE_WIDTH};

    fn build_pbr_app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            AssetPlugin::default(),
            EfTabletop3dScenePlugin {
                config: Table3dSceneConfig::default(),
            },
        ));
        app.init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>();
        app
    }

    #[test]
    fn adapter_1048576_drives_token_fan_baked_160x224_and_caps_20_swarms_at_64_meshes() {
        let mut app = build_pbr_app();

        let scute_ent = app
            .world_mut()
            .spawn(
                SwarmBadgeAdapter::new(1_048_576, 5, "x1.0M", (1, 1))
                    .with_ids(1, ObjectId(7000))
                    .with_face_metadata("Scute Swarm", "Creature - Insect", "G", false),
            )
            .id();
        for i in 1..20_u64 {
            app.world_mut().spawn(
                SwarmBadgeAdapter::new(16_384, 5, "x16K", (1, 1))
                    .with_ids(1 + i, ObjectId(7000 + i))
                    .with_face_metadata(format!("Drone {i}"), "Creature - Construct", "C", false),
            );
        }

        app.update();

        let base_meshes = app
            .world_mut()
            .query::<&Card3dEntity>()
            .iter(app.world())
            .count();
        let fan_backing = app
            .world_mut()
            .query::<&TokenFanLayerMesh>()
            .iter(app.world())
            .count();
        assert_eq!(base_meshes, 20);
        assert!(base_meshes + fan_backing <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);

        let scute_backing = app
            .world_mut()
            .query::<&TokenFanLayerMesh>()
            .iter(app.world())
            .filter(|l| l.owner == scute_ent)
            .count();
        assert_eq!(scute_backing, 4);

        let scute_tf = app
            .world()
            .get::<SwarmClusterTransform>(scute_ent)
            .expect("cluster tf");
        assert_eq!(scute_tf.badge_label, "x1.0M");
        assert!(scute_tf.badge_label.is_ascii());

        let face_spec = app
            .world()
            .get::<Card3dFaceSpec>(scute_ent)
            .expect("face spec");
        let badge = app
            .world()
            .get::<SwarmBadgeAdapter>(scute_ent)
            .expect("adapter");
        let mut expected_input = face_spec.input.clone();
        apply_swarm_badge_to_face_input(badge, &mut expected_input);
        let expected_key = CardFaceCacheKey::from(&expected_input);
        let expected_rgba = compose_card_face_with_pips_and_bevel(
            &expected_input,
            expected_key.layout_motif,
            badge.count,
        );

        let cache = app.world().resource::<CardFaceTextureCache>();
        let (_, img_handle) = cache
            .face_images
            .iter()
            .find(|(k, _)| k.token_badge_count == Some(1_048_576))
            .expect("x1.0M face texture");
        let img = app
            .world()
            .resource::<Assets<Image>>()
            .get(img_handle)
            .expect("uploaded image");
        assert_eq!(img.width(), CARD_FACE_WIDTH);
        assert_eq!(img.height(), CARD_FACE_HEIGHT);
        assert_eq!(img.data.as_deref(), Some(expected_rgba.pixels.as_slice()));

        for tf in app.world_mut().query::<&Transform>().iter(app.world()) {
            assert!(transform_is_finite(tf), "non-finite Transform: {tf:?}");
        }

        let t0 = Instant::now();
        for _ in 0..10 {
            app.update();
        }
        let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
        assert!(avg_ms < 2.0, "warm tick exceeded 2 ms: {avg_ms:.3} ms");
    }
}
