#![cfg(feature = "3d-pbr")]

use std::f32::consts::FRAC_PI_2;

use bevy::MinimalPlugins;
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::camera::Camera3d;
use bevy::image::Image;
use bevy::light::{DirectionalLight, PointLight};
use bevy::mesh::{Mesh, Mesh3d};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick, PointerOut, PointerOver};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::{App, Messages, Transform, Visibility};
use bevy::state::app::StatesPlugin;
use ef_arena_table_ux::{AnimClipState, ModelLodTier, TacticalClarityMode};
use ef_bevy_table_3d::fx_math::{
    COMMANDER_HALO_EMISSIVE_MAX, COMMANDER_HALO_EMISSIVE_MIN, COMMANDER_HALO_PULSE_AMPLITUDE,
    HOLO_CRYSTAL_BOB_AMPLITUDE, MIN_TARGETING_ARC_CLEARANCE, TargetingArcStyle,
    compute_targeting_arc_controls, evaluate_cubic_bezier_3d, shockwave_inner_ring_sample,
    targeting_arc_apex, targeting_arc_endpoint_chevron,
};
use ef_bevy_table_3d::{
    ArenaSeatLane, ArenaTableSurface, Card3dCommanderHalo, Card3dEntity, Card3dFaceSpec,
    Card3dHoloPrism, Card3dInspectState, Card3dLandHalo, Card3dMesh, Card3dRimGlow, CardBurstKind,
    CardFaceCacheKey, CardFaceTextureCache, ClarityTransitionState, EfTabletop3dScenePlugin,
    HeroRigController, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, RuntimeTimeStep,
    SPELL_STACK_MAX_VISIBLE_SLOTS, SpellStackItemSpec, SpellStackRimBorder, SpellStackTowerCard,
    StackManaColor, SwarmClusterTransform, Table3dBurstRingQueue, Table3dCombatLungeQueue,
    Table3dInteractionEvent, Table3dSceneAssets, Table3dSceneConfig, Table3dSpellStackQueue,
    Table3dTargetingArcQueue, Table3dZoneTowers, Tabletop3dCamera, TargetingArcKind,
    TokenFanLayerMesh, ZoneTower3d, ZoneTowerKind, default_face_spec_for_entity,
    scene_3d::{
        CARD_SLAB_WIDTH, HSR_PATH_EMBLEM_COUNT, STELLARON_ALPHA_MAX, STELLARON_ALPHA_MIN,
        STELLARON_EMISSIVE_MAX, STELLARON_EMISSIVE_MIN, STELLARON_LDR_MAX_BASE_EMISSIVE,
        STELLARON_MAX_HDR_EMISSIVE, StellaronCrystalPbrSpec, StellaronCrystalVariant,
        ZoneTowerRimAccent, ZoneTowerTextureCache, ZoneTowerTopCap, build_layered_zone_stack_mesh,
        build_stellaron_crystal_mesh, build_zone_rim_frame_mesh, build_zone_stack_edge_texture,
        build_zone_top_cap_texture, cubic_bezier_3d, infer_seat_index_from_pos,
        resolve_stellaron_variant_for_card, sample_stellaron_emissive_factor,
        targeting_arc_controls,
    },
    tower_height_for_count,
};
use ef_mtg_rules::{ObjectId, PlayerId};
use ef_procedural_card_art::{
    CardFaceRasterInput, CardLayoutMotif, EIGHT_HSR_PATHS, infer_layout_motif,
};

fn build_test_3d_app() -> App {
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

fn spawn_sample_card(
    app: &mut App,
    object_id: u64,
    cluster_id: u64,
    hero: bool,
) -> bevy::prelude::Entity {
    app.world_mut()
        .spawn((
            Card3dEntity {
                object_id: ObjectId(object_id),
                cluster_id,
                lod_tier: if hero {
                    ModelLodTier::Hero3dFull
                } else {
                    ModelLodTier::TacticalCardSlab
                },
                path_aura_id: hero.then(|| "preservation_gold".to_owned()),
            },
            HeroRigController {
                anim_clip: AnimClipState::Idle,
                clip_time_secs: 0.0,
                cloth_hair_lod_active: hero,
                vfx_aura_active: hero,
                rig_priority_score: if hero { 100 } else { 10 },
            },
            SwarmClusterTransform {
                cluster_id,
                count: 1,
                badge_label: "\u{00D7}1".to_owned(),
                current_pos: [if hero { 0.0 } else { 1.8 }, 0.0, 2.5],
                target_pos: [if hero { 0.0 } else { 1.8 }, 0.0, 2.5],
                current_elevation: if hero { 1.0 } else { 0.0 },
                target_elevation: if hero { 1.0 } else { 0.0 },
                current_opacity: 1.0,
                target_opacity: 1.0,
                split_anim_progress: 1.0,
            },
            Transform::default(),
        ))
        .id()
}

fn dummy_pointer(entity: bevy::prelude::Entity) -> (Pointer, HitData) {
    let location = Location {
        target: bevy::camera::NormalizedRenderTarget::None {
            width: 1280,
            height: 720,
        },
        position: bevy::math::Vec2::ZERO,
    };
    let pointer = Pointer::new(PointerId::Mouse, location);
    let hit = HitData::new(entity, 5.0, None, None);
    (pointer, hit)
}

#[test]
fn scene_spawns_camera_lights_table_lanes_and_zone_towers() {
    let mut app = build_test_3d_app();
    app.update();

    assert!(app.world().contains_resource::<Table3dSceneAssets>());

    let camera_count = app
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, bevy::prelude::With<Tabletop3dCamera>>()
        .iter(app.world())
        .count();
    let cam3d_count = app
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, bevy::prelude::With<Camera3d>>()
        .iter(app.world())
        .count();
    let dir_lights = app
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, bevy::prelude::With<DirectionalLight>>()
        .iter(app.world())
        .count();
    let point_lights = app
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, bevy::prelude::With<PointLight>>()
        .iter(app.world())
        .count();
    let table_count = app
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, bevy::prelude::With<ArenaTableSurface>>()
        .iter(app.world())
        .count();
    let lane_count = app
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, bevy::prelude::With<ArenaSeatLane>>()
        .iter(app.world())
        .count();
    let tower_count = app
        .world_mut()
        .query_filtered::<bevy::prelude::Entity, bevy::prelude::With<ZoneTower3d>>()
        .iter(app.world())
        .count();

    assert_eq!(camera_count, 1);
    assert_eq!(cam3d_count, 1);
    assert_eq!(dir_lights, 1);
    assert!(point_lights >= 2);
    assert_eq!(table_count, 1);
    assert_eq!(lane_count, 4);
    assert_eq!(tower_count, 12);
}

#[test]
fn card_sync_spawns_slabs_rims_halos_prisms_and_taps_90_degrees() {
    let mut app = build_test_3d_app();
    let hero_entity = spawn_sample_card(&mut app, 101, 1, true);
    let land_entity = spawn_sample_card(&mut app, 102, 2, false);
    app.update();

    assert!(app.world().get::<Mesh3d>(hero_entity).is_some());
    assert!(
        app.world()
            .get::<MeshMaterial3d<StandardMaterial>>(hero_entity)
            .is_some()
    );
    assert!(
        app.world()
            .get::<Card3dMesh>(hero_entity)
            .unwrap()
            .is_commander()
    );

    let rim_count = app
        .world_mut()
        .query::<&Card3dRimGlow>()
        .iter(app.world())
        .count();
    let halo_count = app
        .world_mut()
        .query::<&Card3dLandHalo>()
        .iter(app.world())
        .count();
    let prism_count = app
        .world_mut()
        .query::<&Card3dHoloPrism>()
        .iter(app.world())
        .count();
    assert_eq!(rim_count, 2);
    assert_eq!(halo_count, 2);
    assert_eq!(prism_count, 1);

    // Flag land as auto-tap and tapped; verify smooth 90-degree yaw rotation and visible halo.
    app.world_mut()
        .get_mut::<Card3dMesh>(land_entity)
        .unwrap()
        .is_tapped = true;
    app.world_mut()
        .get_mut::<Card3dMesh>(land_entity)
        .unwrap()
        .is_auto_tap_land = true;

    for _ in 0..45 {
        app.update();
    }

    let tf = app.world().get::<Transform>(land_entity).unwrap();
    let (yaw, _, _) = tf.rotation.to_euler(bevy::math::EulerRot::YXZ);
    assert!(
        (yaw - (-FRAC_PI_2)).abs() < 0.08,
        "expected ~-90 deg yaw, got {yaw}"
    );

    let land_halo_vis = app
        .world_mut()
        .query::<(&Card3dLandHalo, &Visibility)>()
        .iter(app.world())
        .find(|(h, _)| h.owner == land_entity)
        .map(|(_, v)| *v);
    assert_eq!(land_halo_vis, Some(Visibility::Visible));

    // Tactical flat mode flattens prism to hidden at elevation 0.
    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .active_mode = TacticalClarityMode::TacticalFlatOverlay;
    app.world_mut()
        .get_mut::<SwarmClusterTransform>(hero_entity)
        .unwrap()
        .current_elevation = 0.0;
    app.update();
    let prism_vis = app
        .world_mut()
        .query::<&Visibility>()
        .iter(app.world())
        .copied()
        .collect::<Vec<_>>();
    assert!(prism_vis.contains(&Visibility::Hidden));
}

#[test]
fn zone_towers_scale_with_live_counts_and_picking_observers_emit_events() {
    let mut app = build_test_3d_app();
    let card = spawn_sample_card(&mut app, 202, 7, false);
    app.update();

    // Update seat 0 library count and check height updates cleanly.
    app.world_mut().resource_mut::<Table3dZoneTowers>().seats[0].library = 40;
    app.update();
    let lib_scale = app
        .world_mut()
        .query::<(&ZoneTower3d, &Transform)>()
        .iter(app.world())
        .find(|(t, _)| t.seat_index == 0 && t.kind == ZoneTowerKind::Library)
        .map(|(_, tf)| tf.scale.y)
        .expect("seat 0 library tower present");
    assert!((lib_scale - tower_height_for_count(ZoneTowerKind::Library, 40)).abs() < 1e-4);

    // Fire real bevy_picking PointerOver / PointerClick / PointerOut observers.
    let mut cursor = app
        .world()
        .resource::<Messages<Table3dInteractionEvent>>()
        .get_cursor();
    let mut events = Vec::new();
    let (pointer, hit) = dummy_pointer(card);
    app.world_mut().commands().trigger(PointerOver {
        entity: card,
        pointer: pointer.clone(),
        hit: hit.clone(),
    });
    app.update();
    assert!(app.world().get::<Card3dMesh>(card).unwrap().is_hovered());
    events.extend(
        cursor
            .read(app.world().resource::<Messages<Table3dInteractionEvent>>())
            .cloned(),
    );

    app.world_mut().commands().trigger(PointerClick {
        entity: card,
        pointer: pointer.clone(),
        button: PointerButton::Primary,
        hit: hit.clone(),
        duration: std::time::Duration::from_millis(80),
        count: 1,
    });
    app.world_mut().commands().trigger(PointerOut {
        entity: card,
        pointer,
        hit,
    });
    app.update();
    assert!(!app.world().get::<Card3dMesh>(card).unwrap().is_hovered());
    events.extend(
        cursor
            .read(app.world().resource::<Messages<Table3dInteractionEvent>>())
            .cloned(),
    );
    assert!(events.iter().any(|e| matches!(
        e,
        Table3dInteractionEvent::CardHovered {
            object_id: ObjectId(202),
            ..
        }
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        Table3dInteractionEvent::CardClicked {
            object_id: ObjectId(202),
            ..
        }
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        Table3dInteractionEvent::CardUnhovered {
            object_id: ObjectId(202),
            ..
        }
    )));
}

#[test]
fn card_textures_cache_reuse_and_foil_mr_map_binding() {
    let mut app = build_test_3d_app();

    let mut plain_spec = CardFaceRasterInput::new("Plains", "Basic Land \u{2014} Plains", "W");
    plain_spec.is_foil = false;

    let mut foil_spec = CardFaceRasterInput::new(
        "Gepard, Shield of Belobog",
        "Legendary Creature \u{2014} Guard",
        "W",
    );
    foil_spec.mana_cost = "{2}{W}{W}".to_owned();
    foil_spec.hsr_path = Some("Preservation".to_owned());
    foil_spec.power_toughness = Some((3, 5));
    foil_spec.is_commander = true;

    let plain_a = spawn_sample_card(&mut app, 301, 11, false);
    app.world_mut()
        .entity_mut(plain_a)
        .insert(Card3dFaceSpec::new(plain_spec.clone()));

    let plain_b = spawn_sample_card(&mut app, 302, 12, false);
    app.world_mut()
        .entity_mut(plain_b)
        .insert(Card3dFaceSpec::new(plain_spec));

    let foil_cmdr = spawn_sample_card(&mut app, 303, 13, true);
    app.world_mut()
        .entity_mut(foil_cmdr)
        .insert(Card3dFaceSpec::new(foil_spec));

    app.update();
    app.update();

    let cache = app.world().resource::<CardFaceTextureCache>();
    assert_eq!(
        cache.face_allocations, 2,
        "duplicate Plains must share one Image"
    );
    assert_eq!(
        cache.foil_mr_allocations, 1,
        "only foil commander allocates MR map"
    );
    assert!(cache.cache_hits >= 1);

    let mats = app
        .world()
        .resource::<bevy::asset::Assets<StandardMaterial>>();
    let imgs = app.world().resource::<bevy::asset::Assets<Image>>();

    let mat_a = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(plain_a)
        .unwrap()
        .0
        .clone();
    let mat_b = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(plain_b)
        .unwrap()
        .0
        .clone();
    assert_eq!(
        mat_a, mat_b,
        "identical cards must reuse the exact same material handle"
    );
    assert!(mats.get(&mat_a).unwrap().base_color_texture.is_some());
    assert!(
        mats.get(&mat_a)
            .unwrap()
            .metallic_roughness_texture
            .is_none()
    );

    let mat_foil = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(foil_cmdr)
        .unwrap()
        .0
        .clone();
    let foil_std = mats.get(&mat_foil).unwrap();
    let face_tex = foil_std
        .base_color_texture
        .as_ref()
        .expect("face tex bound");
    let mr_tex = foil_std
        .metallic_roughness_texture
        .as_ref()
        .expect("foil MR tex bound");
    assert_eq!(
        imgs.get(face_tex).unwrap().texture_descriptor.format,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb
    );
    assert_eq!(
        imgs.get(mr_tex).unwrap().texture_descriptor.format,
        bevy::render::render_resource::TextureFormat::Rgba8Unorm
    );
}

#[test]
fn hover_lift_inspect_zoom_and_burst_ring_lifecycle() {
    let mut app = build_test_3d_app();
    let card = spawn_sample_card(&mut app, 401, 41, false);
    app.update();

    // Newly entered permanent automatically emits a Summon burst ring.
    {
        let bursts = app.world().resource::<Table3dBurstRingQueue>();
        assert!(
            bursts.rings.iter().any(|r| r.kind == CardBurstKind::Summon),
            "expected Summon burst ring when card entered battlefield"
        );
    }

    let rest_y = app.world().get::<Transform>(card).unwrap().translation.y;
    let rest_scale = app.world().get::<Transform>(card).unwrap().scale.x;

    // Trigger hover via real bevy_picking observer.
    let (pointer, hit) = dummy_pointer(card);
    app.world_mut().commands().trigger(PointerOver {
        entity: card,
        pointer: pointer.clone(),
        hit: hit.clone(),
    });
    for _ in 0..20 {
        app.update();
    }
    let hovered_tf = *app.world().get::<Transform>(card).unwrap();
    assert!(
        hovered_tf.translation.y > rest_y + 0.15,
        "hovered card should lift smoothly: {} vs {rest_y}",
        hovered_tf.translation.y
    );
    assert!(hovered_tf.scale.x > rest_scale + 0.02);

    // Pin zoom-inspect state and ensure higher elevation & scale.
    app.world_mut()
        .resource_mut::<Card3dInspectState>()
        .inspected_object = Some(ObjectId(401));
    for _ in 0..30 {
        app.update();
    }
    let inspect_tf = *app.world().get::<Transform>(card).unwrap();
    assert!(
        inspect_tf.translation.y > hovered_tf.translation.y + 0.25,
        "inspected card should lift above hover height: {} vs {}",
        inspect_tf.translation.y,
        hovered_tf.translation.y
    );
    assert!(inspect_tf.scale.x > hovered_tf.scale.x + 0.1);

    // Tapping a card emits an Attack burst ring; adding a Spell arc emits a Cast burst ring.
    app.world_mut()
        .get_mut::<Card3dMesh>(card)
        .unwrap()
        .is_tapped = true;
    app.world_mut()
        .resource_mut::<Table3dTargetingArcQueue>()
        .arcs
        .push(ef_bevy_table_3d::BattlefieldTargetingArc {
            source: [1.5, 0.2, 1.5],
            target: [-1.5, 0.2, -1.5],
            kind: TargetingArcKind::Spell,
        });
    app.update();
    {
        let bursts = app.world().resource::<Table3dBurstRingQueue>();
        assert!(bursts.rings.iter().any(|r| r.kind == CardBurstKind::Attack));
        assert!(bursts.rings.iter().any(|r| r.kind == CardBurstKind::Cast));
    }

    // Advance well past ring lifetime and verify all burst rings cleanly expire.
    for _ in 0..90 {
        app.update();
    }
    assert!(
        app.world()
            .resource::<Table3dBurstRingQueue>()
            .rings
            .is_empty()
    );

    // Clear inspect & hover and ensure card settles cleanly back toward rest height.
    app.world_mut()
        .resource_mut::<Card3dInspectState>()
        .inspected_object = None;
    app.world_mut().commands().trigger(PointerOut {
        entity: card,
        pointer,
        hit,
    });
    for _ in 0..45 {
        app.update();
    }
    let settled_y = app.world().get::<Transform>(card).unwrap().translation.y;
    assert!(
        (settled_y - rest_y).abs() < 0.05,
        "card should settle back to rest height: {settled_y} vs {rest_y}"
    );
}

#[test]
fn spell_stack_tower_spawns_mana_colored_slabs_lifo_beams_and_caps_storm_turns() {
    let mut app = build_test_3d_app();
    app.update();

    {
        let mut stack = app.world_mut().resource_mut::<Table3dSpellStackQueue>();
        stack.push(SpellStackItemSpec::new(
            ObjectId(701),
            "Sol Ring",
            "Artifact",
            "C",
            "{1}",
            0,
        ));
        stack.push(SpellStackItemSpec::new(
            ObjectId(702),
            "Counterspell",
            "Instant",
            "U",
            "{U}{U}",
            1,
        ));
        let mut bolt =
            SpellStackItemSpec::new(ObjectId(703), "Lightning Bolt", "Instant", "R", "{R}", 2);
        bolt.target_pos = Some([0, 0, -3]);
        stack.push(bolt);
    }
    app.update();

    let cards: Vec<(SpellStackTowerCard, Transform)> = app
        .world_mut()
        .query::<(&SpellStackTowerCard, &Transform)>()
        .iter(app.world())
        .map(|(c, tf)| (c.clone(), *tf))
        .collect();
    assert_eq!(cards.len(), 3);

    let rim_count = app
        .world_mut()
        .query::<&SpellStackRimBorder>()
        .iter(app.world())
        .count();
    assert_eq!(rim_count, 3);

    let top = cards
        .iter()
        .find(|(c, _)| c.object_id == ObjectId(703))
        .expect("top spell present");
    assert_eq!(top.0.resolve_order, 1);
    assert!(top.0.is_top_of_stack);
    assert_eq!(top.0.mana_color, StackManaColor::Red);

    let bottom = cards
        .iter()
        .find(|(c, _)| c.object_id == ObjectId(701))
        .expect("bottom spell present");
    assert_eq!(bottom.0.resolve_order, 3);
    assert!(!bottom.0.is_top_of_stack);
    assert_eq!(bottom.0.mana_color, StackManaColor::Colorless);
    assert!(top.1.translation.y > bottom.1.translation.y);
    assert!(top.0.beam_height > bottom.0.beam_height);

    // Pop top spell and verify clean despawn of both slab and rim border.
    app.world_mut()
        .resource_mut::<Table3dSpellStackQueue>()
        .pop();
    app.update();
    assert_eq!(
        app.world_mut()
            .query::<&SpellStackTowerCard>()
            .iter(app.world())
            .count(),
        2
    );
    assert_eq!(
        app.world_mut()
            .query::<&SpellStackRimBorder>()
            .iter(app.world())
            .count(),
        2
    );

    // Storm turn with 20 spells caps visible meshes cleanly.
    {
        let mut stack = app.world_mut().resource_mut::<Table3dSpellStackQueue>();
        stack.clear();
        for id in 800..820_u64 {
            stack.push(SpellStackItemSpec::new(
                ObjectId(id),
                format!("Storm {id}"),
                "Instant",
                "UR",
                "{U}",
                0,
            ));
        }
    }
    app.update();
    assert_eq!(
        app.world_mut()
            .query::<&SpellStackTowerCard>()
            .iter(app.world())
            .count(),
        SPELL_STACK_MAX_VISIBLE_SLOTS
    );
}

#[test]
fn combat_lunge_arcs_emit_impact_ring_and_commander_halo_respects_flat_mode() {
    let mut app = build_test_3d_app();
    let hero = spawn_sample_card(&mut app, 501, 51, true);
    app.update();

    // Commander gets a golden halo ring child.
    let halo_count = app
        .world_mut()
        .query::<&Card3dCommanderHalo>()
        .iter(app.world())
        .count();
    assert_eq!(halo_count, 1);

    let rest_pos = app.world().get::<Transform>(hero).unwrap().translation;

    // Trigger attack lunge arc toward enemy seat and step to apex.
    app.world_mut()
        .resource_mut::<Table3dCombatLungeQueue>()
        .trigger_attack(ObjectId(501), [0.0, 0.0, -3.0]);

    let mut max_y = rest_pos.y;
    let mut saw_impact = false;
    for _ in 0..16 {
        app.update();
        let pos = app.world().get::<Transform>(hero).unwrap().translation;
        if pos.y > max_y {
            max_y = pos.y;
        }
        if app
            .world()
            .resource::<Table3dBurstRingQueue>()
            .rings
            .iter()
            .any(|r| r.kind == CardBurstKind::Impact)
        {
            saw_impact = true;
        }
    }
    assert!(
        max_y > rest_pos.y + 0.45,
        "attack lunge should visibly arc upward: {max_y} vs {}",
        rest_pos.y
    );
    assert!(saw_impact, "attack lunge apex must emit Impact burst ring");

    // Finish lunge and confirm card returns cleanly to origin.
    for _ in 0..30 {
        app.update();
    }
    let settled = app.world().get::<Transform>(hero).unwrap().translation;
    assert!((settled.z - rest_pos.z).abs() < 0.05);

    // TacticalFlatOverlay hides Commander halo when flattened.
    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .active_mode = TacticalClarityMode::TacticalFlatOverlay;
    app.world_mut()
        .get_mut::<SwarmClusterTransform>(hero)
        .unwrap()
        .current_elevation = 0.0;
    app.update();
    let halo_vis = app
        .world_mut()
        .query::<(&Card3dCommanderHalo, &Visibility)>()
        .iter(app.world())
        .next()
        .map(|(_, v)| *v);
    assert_eq!(halo_vis, Some(Visibility::Hidden));
}

#[test]
fn million_token_stack_fan_caps_at_five_per_cluster_and_64_globally() {
    let mut app = build_test_3d_app();
    let mut entities = Vec::new();
    for i in 0..20_u64 {
        let e = spawn_sample_card(&mut app, 900 + i, 900 + i, false);
        let count = if i == 0 {
            1_000_000
        } else if i == 1 {
            10_000
        } else {
            100
        };
        app.world_mut()
            .get_mut::<SwarmClusterTransform>(e)
            .unwrap()
            .count = count;
        entities.push(e);
    }
    app.update();

    let fan_backing_count = app
        .world_mut()
        .query::<&TokenFanLayerMesh>()
        .iter(app.world())
        .count();
    let base_count = entities.len();
    let total_token_meshes = base_count + fan_backing_count;
    assert!(
        total_token_meshes <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M,
        "expected <= 64 token meshes at 1M+, got {total_token_meshes}"
    );

    let million_backing = app
        .world_mut()
        .query::<&TokenFanLayerMesh>()
        .iter(app.world())
        .filter(|l| l.owner == entities[0])
        .count();
    assert_eq!(
        million_backing, 4,
        "1,000,000-token stack gets 1 base + 4 backing = 5 meshes"
    );

    // Distinct token counts (100, 10K, 1.0M) must bake separate cached textures.
    let cache = app.world().resource::<CardFaceTextureCache>();
    assert!(
        cache.face_allocations >= 3,
        "expected distinct baked badge textures for 100 / 10K / 1M stacks, got {}",
        cache.face_allocations
    );
}

#[test]
fn layered_zone_stacks_have_proportional_heights_textured_caps_and_slim_seat_trim() {
    let mut app = build_test_3d_app();
    app.update();

    // 12 zone towers, 12 non-squashed top caps, 12 hollow glowing rim bezels.
    let tower_count = app
        .world_mut()
        .query::<&ZoneTower3d>()
        .iter(app.world())
        .count();
    let cap_count = app
        .world_mut()
        .query::<&ZoneTowerTopCap>()
        .iter(app.world())
        .count();
    let rim_count = app
        .world_mut()
        .query::<&ZoneTowerRimAccent>()
        .iter(app.world())
        .count();
    assert_eq!(tower_count, 12);
    assert_eq!(cap_count, 12);
    assert_eq!(rim_count, 12);

    // Realistic proportional heights: even 99-card library is < 50% of card width (no monoliths).
    let lib_99 = tower_height_for_count(ZoneTowerKind::Library, 99);
    let lib_92 = tower_height_for_count(ZoneTowerKind::Library, 92);
    let gy_0 = tower_height_for_count(ZoneTowerKind::Graveyard, 0);
    let gy_20 = tower_height_for_count(ZoneTowerKind::Graveyard, 20);
    let cmd_1 = tower_height_for_count(ZoneTowerKind::CommandZone, 1);
    assert!(lib_99 < CARD_SLAB_WIDTH * 0.5, "lib_99={lib_99} too tall");
    assert!(lib_92 > 0.25 && lib_92 < lib_99);
    assert!(gy_0 < 0.03 && gy_20 > gy_0 && gy_20 < 0.15);
    assert!(cmd_1 > 0.04 && cmd_1 <= 0.08);
    assert!(tower_height_for_count(ZoneTowerKind::Library, 500) <= 0.42);
    assert!(tower_height_for_count(ZoneTowerKind::Graveyard, 500) <= 0.34);
    assert!(tower_height_for_count(ZoneTowerKind::CommandZone, 50) <= 0.16);

    // All 4 seats initially share default counts (92, 4, 1), so only 3 unique top textures allocate.
    {
        let cache = app.world().resource::<ZoneTowerTextureCache>();
        assert_eq!(cache.top_allocations, 3);
        assert_eq!(cache.cache_hits, 9);
    }

    // All zone stack & seat lane transforms are strictly finite (zero NaN/Inf).
    for tf in app.world_mut().query::<&Transform>().iter(app.world()) {
        assert!(tf.translation.is_finite(), "NaN/Inf translation: {tf:?}");
        assert!(tf.rotation.is_finite(), "NaN/Inf rotation: {tf:?}");
        assert!(tf.scale.is_finite(), "NaN/Inf scale: {tf:?}");
    }

    // Capture initial seat-0 library cap height & material, then draw down to 40 cards.
    let (old_cap_y, old_cap_mat) = app
        .world_mut()
        .query::<(
            &ZoneTowerTopCap,
            &Transform,
            &MeshMaterial3d<StandardMaterial>,
        )>()
        .iter(app.world())
        .find(|(c, _, _)| c.seat_index == 0 && c.kind == ZoneTowerKind::Library)
        .map(|(_, tf, m)| (tf.translation.y, m.0.clone()))
        .expect("seat 0 lib cap");

    app.world_mut().resource_mut::<Table3dZoneTowers>().seats[0].library = 40;
    app.update();

    let (new_cap_y, new_cap_mat, new_cap_count) = app
        .world_mut()
        .query::<(
            &ZoneTowerTopCap,
            &Transform,
            &MeshMaterial3d<StandardMaterial>,
        )>()
        .iter(app.world())
        .find(|(c, _, _)| c.seat_index == 0 && c.kind == ZoneTowerKind::Library)
        .map(|(c, tf, m)| (tf.translation.y, m.0.clone(), c.card_count))
        .expect("seat 0 lib cap after update");
    assert_eq!(new_cap_count, 40);
    assert!(new_cap_y < old_cap_y, "top cap must lower as deck shrinks");
    assert_ne!(new_cap_mat, old_cap_mat, "count badge texture must refresh");
    assert_eq!(
        app.world()
            .resource::<ZoneTowerTextureCache>()
            .top_allocations,
        4
    );

    // Every zone tower body uses a textured PBR material (no untextured flat blocks).
    let tower_mats: Vec<_> = app
        .world_mut()
        .query::<(&ZoneTower3d, &MeshMaterial3d<StandardMaterial>)>()
        .iter(app.world())
        .map(|(t, m)| (*t, m.0.clone()))
        .collect();
    let mats = app
        .world()
        .resource::<bevy::asset::Assets<StandardMaterial>>();
    for (tower, mat_handle) in tower_mats {
        let mat = mats.get(&mat_handle).expect("tower material exists");
        assert!(
            mat.base_color_texture.is_some(),
            "tower {:?} seat {} must be textured",
            tower.kind,
            tower.seat_index
        );
    }

    // Layered stack mesh has 3 staggered card packets with finite attributes.
    let stack_mesh = build_layered_zone_stack_mesh();
    let pos = match stack_mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .expect("positions")
    {
        bevy::mesh::VertexAttributeValues::Float32x3(v) => v,
        other => panic!("unexpected pos format: {other:?}"),
    };
    assert_eq!(pos.len(), 72);
    assert!(pos.iter().all(|p| p.iter().all(|f| f.is_finite())));

    // Hollow rim frame mesh builds finite non-zero geometry.
    let rim_mesh = build_zone_rim_frame_mesh();
    let rim_pos = match rim_mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .expect("rim positions")
    {
        bevy::mesh::VertexAttributeValues::Float32x3(v) => v,
        other => panic!("unexpected rim pos format: {other:?}"),
    };
    assert!(rim_pos.len() >= 80);
    assert!(rim_pos.iter().all(|p| p.iter().all(|f| f.is_finite())));

    // Edge & top-cap textures are deterministic and distinct across all 3 zone kinds and empty state.
    let lib_edge = build_zone_stack_edge_texture(ZoneTowerKind::Library);
    let gy_edge = build_zone_stack_edge_texture(ZoneTowerKind::Graveyard);
    let cmd_edge = build_zone_stack_edge_texture(ZoneTowerKind::CommandZone);
    assert_eq!(lib_edge.data.as_ref().map(Vec::len), Some(128 * 128 * 4));
    assert_ne!(lib_edge.data, gy_edge.data);
    assert_ne!(lib_edge.data, cmd_edge.data);

    let lib_top_92 = build_zone_top_cap_texture(ZoneTowerKind::Library, 92);
    let lib_top_92_b = build_zone_top_cap_texture(ZoneTowerKind::Library, 92);
    let lib_top_0 = build_zone_top_cap_texture(ZoneTowerKind::Library, 0);
    let gy_top_4 = build_zone_top_cap_texture(ZoneTowerKind::Graveyard, 4);
    let cmd_top_1 = build_zone_top_cap_texture(ZoneTowerKind::CommandZone, 1);
    assert_eq!(lib_top_92.data, lib_top_92_b.data, "deterministic sleeve");
    assert_eq!(lib_top_92.data.as_ref().map(Vec::len), Some(160 * 224 * 4));
    assert_ne!(lib_top_92.data, lib_top_0.data);
    assert_ne!(lib_top_92.data, gy_top_4.data);
    assert_ne!(lib_top_92.data, cmd_top_1.data);

    // Seat lane divider trim bars are slim and low-profile.
    let lane_entries: Vec<_> = app
        .world_mut()
        .query::<(&ArenaSeatLane, &Mesh3d, &Transform)>()
        .iter(app.world())
        .map(|(l, m, tf)| (*l, m.0.clone(), *tf))
        .collect();
    let meshes = app.world().resource::<bevy::asset::Assets<Mesh>>();
    for (lane, mesh_handle, tf) in lane_entries {
        assert!(
            tf.translation.y <= 0.01,
            "seat lane {} too high: {}",
            lane.seat_index,
            tf.translation.y
        );
        let mesh = meshes.get(&mesh_handle).expect("lane mesh exists");
        let lpos = match mesh.attribute(Mesh::ATTRIBUTE_POSITION).expect("pos") {
            bevy::mesh::VertexAttributeValues::Float32x3(v) => v,
            other => panic!("unexpected format: {other:?}"),
        };
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in lpos {
            min_x = min_x.min(p[0]);
            max_x = max_x.max(p[0]);
            min_y = min_y.min(p[1]);
            max_y = max_y.max(p[1]);
            min_z = min_z.min(p[2]);
            max_z = max_z.max(p[2]);
        }
        let thickness_y = max_y - min_y;
        let narrow_xz = (max_x - min_x).min(max_z - min_z);
        assert!(
            thickness_y <= 0.012,
            "lane {} too thick vertically: {thickness_y}",
            lane.seat_index
        );
        assert!(
            narrow_xz <= 0.07,
            "lane {} too wide: {narrow_xz}",
            lane.seat_index
        );
    }
}

#[test]
fn targeting_arc_helpers_delegate_to_fx_math_and_clear_card_faces_with_chevrons() {
    let cases = [
        (
            TargetingArcStyle::Attack,
            [0.0, 0.12, 0.0],
            [1.0, 0.12, 0.0],
        ),
        (
            TargetingArcStyle::Block,
            [-2.0, 0.12, 2.0],
            [2.0, 0.12, -2.0],
        ),
        (
            TargetingArcStyle::Target,
            [1.5, 0.12, 1.5],
            [1.5, 0.12, 1.5],
        ),
        (
            TargetingArcStyle::Spell,
            [5.2, 1.4, 0.0],
            [-4.8, 0.12, -2.6],
        ),
    ];

    for (style, start, end) in cases {
        let apex = targeting_arc_apex(style, start, end);
        let (expected_c0, expected_c1) = compute_targeting_arc_controls(start, end, apex);
        let (got_c0, got_c1) = targeting_arc_controls(
            bevy::math::Vec3::from_array(start),
            bevy::math::Vec3::from_array(end),
            apex,
        );
        assert!((got_c0 - bevy::math::Vec3::from_array(expected_c0)).length() < 1e-5);
        assert!((got_c1 - bevy::math::Vec3::from_array(expected_c1)).length() < 1e-5);

        let mid_expected = evaluate_cubic_bezier_3d(start, expected_c0, expected_c1, end, 0.5);
        let mid_got = cubic_bezier_3d(
            bevy::math::Vec3::from_array(start),
            got_c0,
            got_c1,
            bevy::math::Vec3::from_array(end),
            0.5,
        );
        assert!((mid_got - bevy::math::Vec3::from_array(mid_expected)).length() < 1e-5);
        assert!(
            mid_got.y >= start[1].max(end[1]) + MIN_TARGETING_ARC_CLEARANCE,
            "{style:?} midpoint must clear card faces: {mid_got:?}"
        );

        let (left, right) =
            targeting_arc_endpoint_chevron(start, end, expected_c0, expected_c1, 0.32, 0.16);
        let l = bevy::math::Vec3::from_array(left);
        let r = bevy::math::Vec3::from_array(right);
        assert!(l.is_finite() && r.is_finite());
        assert!((l - r).length() > 0.2, "chevron wings must stay crisp");
    }
}

#[test]
fn live_fx_wires_recoil_scale_halo_prism_shockwave_and_reduced_motion_calm_pose() {
    let mut app = build_test_3d_app();
    let hero = spawn_sample_card(&mut app, 601, 61, true);
    app.update();

    let rest_scale = app.world().get::<Transform>(hero).unwrap().scale.x;
    let base_halo_emissive = {
        let assets = app.world().resource::<Table3dSceneAssets>();
        let mats = app
            .world()
            .resource::<bevy::asset::Assets<StandardMaterial>>();
        mats.get(&assets.commander_halo_material).unwrap().emissive
    };
    let (prism_base_height, _prism_phase) = app
        .world_mut()
        .query::<&Card3dHoloPrism>()
        .iter(app.world())
        .next()
        .map(|p| (p.base_height, p.bob_phase))
        .expect("hero prism spawned");

    // Attack lunge produces live recoil scale punch (> 1.0) while halo & prism stay bounded.
    app.world_mut()
        .resource_mut::<Table3dCombatLungeQueue>()
        .trigger_attack(ObjectId(601), [0.0, 0.0, -3.5]);

    let mut max_scale = rest_scale;
    let mut saw_halo_yaw_change = false;
    let mut saw_prism_spin = false;
    for _ in 0..16 {
        app.update();
        let hero_tf = app.world().get::<Transform>(hero).unwrap();
        max_scale = max_scale.max(hero_tf.scale.x);

        let halo_tf = app
            .world_mut()
            .query::<(&Card3dCommanderHalo, &Transform)>()
            .iter(app.world())
            .next()
            .map(|(_, tf)| *tf)
            .unwrap();
        assert!(
            halo_tf.scale.x >= 1.0 - COMMANDER_HALO_PULSE_AMPLITUDE - 1e-4
                && halo_tf.scale.x <= 1.0 + COMMANDER_HALO_PULSE_AMPLITUDE + 1e-4
        );
        let (halo_yaw, _, _) = halo_tf.rotation.to_euler(bevy::math::EulerRot::YXZ);
        if halo_yaw.abs() > 1e-3 {
            saw_halo_yaw_change = true;
        }

        let prism_tf = app
            .world_mut()
            .query::<(&Card3dHoloPrism, &Transform)>()
            .iter(app.world())
            .next()
            .map(|(_, tf)| *tf)
            .unwrap();
        assert!(
            prism_tf.translation.y >= prism_base_height - HOLO_CRYSTAL_BOB_AMPLITUDE - 1e-4
                && prism_tf.translation.y <= prism_base_height + HOLO_CRYSTAL_BOB_AMPLITUDE + 1e-4,
            "prism_tf.translation.y={} outside [{}, {}] (base={prism_base_height})",
            prism_tf.translation.y,
            prism_base_height - HOLO_CRYSTAL_BOB_AMPLITUDE,
            prism_base_height + HOLO_CRYSTAL_BOB_AMPLITUDE,
        );
        let (prism_yaw, _, _) = prism_tf.rotation.to_euler(bevy::math::EulerRot::YXZ);
        if prism_yaw.abs() > 1e-3 {
            saw_prism_spin = true;
        }
    }
    assert!(
        max_scale > rest_scale + 0.03,
        "attack lunge must apply live recoil scale punch: max_scale={max_scale} vs rest={rest_scale}"
    );
    assert!(saw_halo_yaw_change, "commander halo must rotate smoothly");
    assert!(saw_prism_spin, "holo prism must spin smoothly");

    // Verify emissive pulse stayed bounded relative to base HDR emissive.
    let pulsed_emissive = {
        let assets = app.world().resource::<Table3dSceneAssets>();
        let mats = app
            .world()
            .resource::<bevy::asset::Assets<StandardMaterial>>();
        mats.get(&assets.commander_halo_material).unwrap().emissive
    };
    let ratio = pulsed_emissive.red / base_halo_emissive.red;
    assert!(
        (COMMANDER_HALO_EMISSIVE_MIN - 1e-4..=COMMANDER_HALO_EMISSIVE_MAX + 1e-4).contains(&ratio),
        "halo emissive ratio out of bounds: {ratio}"
    );

    // Shockwave burst ring delegates outer/inner samples to G91.6 fx_math.
    {
        let mut q = Table3dBurstRingQueue::default();
        q.spawn_burst([0.0, 0.0, 0.0], CardBurstKind::Impact);
        q.tick(0.12);
        let ring = &q.rings[0];
        let spec = ring.shockwave_spec();
        assert_eq!(
            (ring.current_radius(), ring.current_alpha()),
            spec.sample_outer(ring.age_secs, false)
        );
        assert_eq!(
            ring.current_inner_ring(false),
            shockwave_inner_ring_sample(
                ring.start_radius,
                ring.end_radius,
                ring.age_secs,
                ring.duration_secs
            )
        );
        assert_eq!(ring.current_inner_ring(true).1, 0.0);
    }

    // Reduced motion (0 ms) snaps card, halo, prism, and burst queue immediately to calm poses.
    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .transition_duration_secs = 0.0;
    app.world_mut()
        .get_mut::<Card3dMesh>(hero)
        .unwrap()
        .is_tapped = true;
    app.world_mut()
        .resource_mut::<Table3dCombatLungeQueue>()
        .trigger_attack(ObjectId(601), [0.0, 0.0, -3.5]);
    app.world_mut()
        .resource_mut::<Table3dBurstRingQueue>()
        .spawn_burst([0.0, 0.0, 0.0], CardBurstKind::Impact);
    app.update();

    let hero_tf = app.world().get::<Transform>(hero).unwrap();
    let (hero_yaw, _, _) = hero_tf.rotation.to_euler(bevy::math::EulerRot::YXZ);
    assert!(
        (hero_yaw - (-FRAC_PI_2)).abs() < 1e-4,
        "reduced_motion must snap tap yaw immediately: {hero_yaw}"
    );
    assert!((hero_tf.scale.x - 1.0).abs() < 1e-4);

    let (halo, halo_tf) = app
        .world_mut()
        .query::<(&Card3dCommanderHalo, &Transform)>()
        .iter(app.world())
        .next()
        .map(|(h, tf)| (*h, *tf))
        .unwrap();
    assert_eq!(halo.anim_time, 0.0);
    assert!((halo_tf.scale.x - 1.0).abs() < 1e-5);
    assert!(halo_tf.rotation.angle_between(bevy::math::Quat::IDENTITY) < 1e-5);

    let (prism, prism_tf) = app
        .world_mut()
        .query::<(&Card3dHoloPrism, &Transform)>()
        .iter(app.world())
        .next()
        .map(|(p, tf)| (*p, *tf))
        .unwrap();
    assert_eq!(prism.anim_time, 0.0);
    assert!((prism_tf.translation.y - prism_base_height).abs() < 1e-5);
    assert!(prism_tf.rotation.angle_between(bevy::math::Quat::IDENTITY) < 1e-5);

    assert!(
        app.world()
            .resource::<Table3dBurstRingQueue>()
            .rings
            .is_empty(),
        "reduced_motion must settle burst rings in 0 ms"
    );
}

#[test]
fn extreme_dt_keeps_zero_nan_or_inf_transforms() {
    let mut app = build_test_3d_app();
    let hero = spawn_sample_card(&mut app, 701, 71, true);
    app.update();

    app.world_mut()
        .resource_mut::<Table3dCombatLungeQueue>()
        .trigger_attack(ObjectId(701), [f32::NAN, f32::INFINITY, -f32::INFINITY]);
    app.world_mut()
        .resource_mut::<Table3dBurstRingQueue>()
        .spawn_burst([f32::NAN, f32::INFINITY, 0.0], CardBurstKind::Cast);

    let extreme_dts = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -999.0,
        0.0,
        f32::MAX,
        1.0e9,
        1000.0,
    ];
    for dt in extreme_dts {
        app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = dt;
        app.update();
        assert!(
            app.world()
                .get::<Transform>(hero)
                .unwrap()
                .translation
                .is_finite()
        );
        for tf in app.world_mut().query::<&Transform>().iter(app.world()) {
            assert!(
                tf.translation.is_finite(),
                "NaN/Inf translation on dt={dt}: {tf:?}"
            );
            assert!(
                tf.rotation.is_finite(),
                "NaN/Inf rotation on dt={dt}: {tf:?}"
            );
            assert!(tf.scale.is_finite(), "NaN/Inf scale on dt={dt}: {tf:?}");
        }
        for halo in app
            .world_mut()
            .query::<&Card3dCommanderHalo>()
            .iter(app.world())
        {
            assert!(halo.anim_time.is_finite() && halo.anim_time >= 0.0);
        }
        for prism in app
            .world_mut()
            .query::<&Card3dHoloPrism>()
            .iter(app.world())
        {
            assert!(prism.anim_time.is_finite() && prism.anim_time >= 0.0);
        }
    }
}

#[test]
fn stellaron_crystal_mesh_is_faceted_flat_shaded_and_outward_finite() {
    use bevy::mesh::{Indices, VertexAttributeValues};

    let mesh = build_stellaron_crystal_mesh();
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("expected Float32x3 positions");
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        panic!("expected Float32x3 normals");
    };
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        panic!("expected Float32x2 uvs");
    };
    let Some(Indices::U32(indices)) = mesh.indices() else {
        panic!("expected U32 indices");
    };

    assert_eq!(indices.len(), 36 * 3, "36 faceted jewel triangles expected");
    assert_eq!(
        positions.len(),
        36 * 3,
        "each facet must have unique flat-shaded vertices"
    );
    assert_eq!(normals.len(), positions.len());
    assert_eq!(uvs.len(), positions.len());

    for p in positions {
        assert!(p.iter().all(|v| v.is_finite()), "non-finite vertex: {p:?}");
    }
    for uv in uvs {
        assert!(
            uv.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
            "invalid uv: {uv:?}"
        );
    }
    for tri in indices.as_chunks::<3>().0 {
        let a = bevy::math::Vec3::from_array(positions[tri[0] as usize]);
        let b = bevy::math::Vec3::from_array(positions[tri[1] as usize]);
        let c = bevy::math::Vec3::from_array(positions[tri[2] as usize]);
        let n0 = bevy::math::Vec3::from_array(normals[tri[0] as usize]);
        let n1 = bevy::math::Vec3::from_array(normals[tri[1] as usize]);
        let n2 = bevy::math::Vec3::from_array(normals[tri[2] as usize]);
        assert!(n0.is_finite() && n1.is_finite() && n2.is_finite());
        assert!((n0.length() - 1.0).abs() < 1e-4, "unit normal expected");
        assert!(n0.distance(n1) < 1e-5 && n0.distance(n2) < 1e-5);
        let centroid = (a + b + c) / 3.0;
        assert!(
            n0.dot(centroid) > 0.0,
            "crystal facet normal must face outward"
        );
    }
}

#[test]
fn stellaron_crystal_materials_are_distinct_translucent_and_bounded() {
    let mut app = build_test_3d_app();
    app.update();

    let assets = app.world().resource::<Table3dSceneAssets>();
    let mats = app
        .world()
        .resource::<bevy::asset::Assets<StandardMaterial>>();
    assert_eq!(
        assets.holo_prism_materials.len(),
        StellaronCrystalVariant::ALL.len()
    );

    let mut seen_handles = std::collections::HashSet::new();
    let mut seen_colors: Vec<[f32; 3]> = Vec::new();
    let mut seen_emissives: Vec<[f32; 3]> = Vec::new();

    for variant in StellaronCrystalVariant::ALL {
        let handle = assets
            .holo_prism_materials
            .get(&variant)
            .expect("variant material present");
        assert!(
            seen_handles.insert(handle.id()),
            "distinct handle required for {variant:?}"
        );
        let mat = mats.get(handle).expect("material asset allocated");
        assert!(matches!(mat.alpha_mode, bevy::material::AlphaMode::Blend));
        assert!(mat.double_sided);
        assert!(mat.cull_mode.is_none());

        let srgba = mat.base_color.to_srgba();
        assert!(
            srgba.red.is_finite()
                && srgba.green.is_finite()
                && srgba.blue.is_finite()
                && srgba.alpha.is_finite()
        );
        assert!(
            (STELLARON_ALPHA_MIN - 1e-5..=STELLARON_ALPHA_MAX + 1e-5).contains(&srgba.alpha),
            "{variant:?} alpha out of bounds: {}",
            srgba.alpha
        );
        assert!(
            mat.metallic.is_finite() && (0.35..=0.80).contains(&mat.metallic),
            "{variant:?} metallic out of crisp crystal band: {}",
            mat.metallic
        );
        assert!(
            mat.perceptual_roughness.is_finite()
                && (0.05..=0.22).contains(&mat.perceptual_roughness),
            "{variant:?} roughness out of crisp crystal band: {}",
            mat.perceptual_roughness
        );

        let e = mat.emissive;
        for ch in [e.red, e.green, e.blue] {
            assert!(
                ch.is_finite() && (0.0..=STELLARON_MAX_HDR_EMISSIVE + 1e-4).contains(&ch),
                "{variant:?} emissive channel out of bounds: {ch}"
            );
        }

        let rgb = [srgba.red, srgba.green, srgba.blue];
        let erbg = [e.red, e.green, e.blue];
        for prev in &seen_colors {
            let dist = ((rgb[0] - prev[0]).powi(2)
                + (rgb[1] - prev[1]).powi(2)
                + (rgb[2] - prev[2]).powi(2))
            .sqrt();
            assert!(dist > 0.15, "crystal base colors must be distinct: {rgb:?}");
        }
        for prev in &seen_emissives {
            let dist = ((erbg[0] - prev[0]).powi(2)
                + (erbg[1] - prev[1]).powi(2)
                + (erbg[2] - prev[2]).powi(2))
            .sqrt();
            assert!(dist > 0.25, "crystal emissives must be distinct: {erbg:?}");
        }
        seen_colors.push(rgb);
        seen_emissives.push(erbg);
    }

    // Per-seat mapping produces 4 distinct seat palettes matching the arena inlays.
    let seat_variants: Vec<_> = (0_u8..4)
        .map(StellaronCrystalVariant::from_seat_index)
        .collect();
    let unique_seats: std::collections::HashSet<_> = seat_variants.iter().copied().collect();
    assert_eq!(unique_seats.len(), 4);

    // Extreme NaN/Inf inputs sanitize cleanly to finite bounded values.
    let bad_spec = StellaronCrystalPbrSpec {
        base_rgba: [f32::NAN, f32::INFINITY, -f32::INFINITY, f32::NAN],
        emissive_rgb: [f32::INFINITY, f32::NAN, 999.0],
        metallic: f32::NAN,
        perceptual_roughness: f32::NEG_INFINITY,
        reflectance: f32::INFINITY,
    };
    let sanitized = bad_spec.build_material();
    let srgba = sanitized.base_color.to_srgba();
    assert!(
        srgba.red.is_finite()
            && srgba.green.is_finite()
            && srgba.blue.is_finite()
            && (STELLARON_ALPHA_MIN..=STELLARON_ALPHA_MAX).contains(&srgba.alpha)
    );
    assert!(
        sanitized.emissive.red.is_finite()
            && sanitized.emissive.green.is_finite()
            && (0.0..=STELLARON_MAX_HDR_EMISSIVE).contains(&sanitized.emissive.blue)
    );
    assert!(sanitized.metallic.is_finite() && sanitized.perceptual_roughness.is_finite());
    assert!(sanitized.reflectance.is_finite());
    assert_eq!(infer_seat_index_from_pos([f32::NAN, 0.0, f32::INFINITY]), 0);
    for (t, p, flat, rm) in [
        (f32::NAN, f32::INFINITY, false, false),
        (1.5, -f32::INFINITY, false, false),
        (2.3, 0.7, true, false),
        (2.3, 0.7, false, true),
    ] {
        let factor = sample_stellaron_emissive_factor(t, p, flat, rm);
        assert!(
            factor.is_finite()
                && (STELLARON_EMISSIVE_MIN..=STELLARON_EMISSIVE_MAX).contains(&factor)
        );
        if flat || rm {
            assert_eq!(factor, 1.0);
        }
    }
}

#[test]
fn stellaron_crystal_variants_have_high_chromatic_separation_and_distinct_pod_seats() {
    use ef_bevy_table_3d::default_seat_anchor;

    fn hsv_saturation(rgb: [f32; 3]) -> f32 {
        let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
        let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
        if max_c <= f32::EPSILON {
            0.0
        } else {
            (max_c - min_c) / max_c
        }
    }

    fn rgb_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    fn chromatic_angle_deg(a: [f32; 3], b: [f32; 3]) -> f32 {
        let va = bevy::math::Vec3::from_array(a).normalize();
        let vb = bevy::math::Vec3::from_array(b).normalize();
        va.dot(vb).clamp(-1.0, 1.0).acos().to_degrees()
    }

    let variants = StellaronCrystalVariant::ALL;
    for variant in variants {
        let spec = variant.pbr_spec();
        assert_eq!(
            spec,
            variant.pbr_spec(),
            "{variant:?} spec must be deterministic"
        );
        let base_rgb = [spec.base_rgba[0], spec.base_rgba[1], spec.base_rgba[2]];
        let alpha = spec.base_rgba[3];
        assert!(
            (0.55..=0.82).contains(&alpha)
                && (STELLARON_ALPHA_MIN..=STELLARON_ALPHA_MAX).contains(&alpha),
            "{variant:?} alpha {alpha} must be translucent within 0.55..=0.80"
        );
        assert!(
            hsv_saturation(base_rgb) >= 0.90,
            "{variant:?} base saturation too low for WebGL2 readability: {}",
            hsv_saturation(base_rgb)
        );
        assert!(
            hsv_saturation(spec.emissive_rgb) >= 0.95,
            "{variant:?} emissive saturation too low for WebGL2 readability: {}",
            hsv_saturation(spec.emissive_rgb)
        );
        for ch in spec.emissive_rgb {
            assert!(
                ch.is_finite() && (0.0..=STELLARON_MAX_HDR_EMISSIVE).contains(&ch),
                "{variant:?} base emissive channel out of bounds: {ch}"
            );
            assert!(
                ch * STELLARON_EMISSIVE_MAX <= STELLARON_MAX_HDR_EMISSIVE,
                "{variant:?} peak pulsed emissive channel {} exceeds {STELLARON_MAX_HDR_EMISSIVE}",
                ch * STELLARON_EMISSIVE_MAX
            );
        }

        let mat = spec.build_material();
        let built = mat.base_color.to_srgba();
        assert!((built.red - base_rgb[0]).abs() < 1e-4);
        assert!((built.green - base_rgb[1]).abs() < 1e-4);
        assert!((built.blue - base_rgb[2]).abs() < 1e-4);
        assert!((built.alpha - alpha).abs() < 1e-4);
    }

    for i in 0..variants.len() {
        for j in (i + 1)..variants.len() {
            let a = variants[i].pbr_spec();
            let b = variants[j].pbr_spec();
            let a_base = [a.base_rgba[0], a.base_rgba[1], a.base_rgba[2]];
            let b_base = [b.base_rgba[0], b.base_rgba[1], b.base_rgba[2]];

            let base_dist = rgb_distance(a_base, b_base);
            let em_dist = rgb_distance(a.emissive_rgb, b.emissive_rgb);
            let base_angle = chromatic_angle_deg(a_base, b_base);
            let em_angle = chromatic_angle_deg(a.emissive_rgb, b.emissive_rgb);

            assert!(
                base_dist >= 0.55,
                "{:?} vs {:?} base RGB distance {base_dist:.3} < 0.55",
                variants[i],
                variants[j]
            );
            assert!(
                em_dist >= 1.10,
                "{:?} vs {:?} emissive RGB distance {em_dist:.3} < 1.10",
                variants[i],
                variants[j]
            );
            assert!(
                base_angle >= 24.0,
                "{:?} vs {:?} base chromatic angle {base_angle:.1} deg < 24.0 deg",
                variants[i],
                variants[j]
            );
            assert!(
                em_angle >= 25.0,
                "{:?} vs {:?} emissive chromatic angle {em_angle:.1} deg < 25.0 deg",
                variants[i],
                variants[j]
            );
        }
    }

    // Verify all 4 seats in a Commander pod resolve deterministically to 4 distinct
    // strongly separated variants both directly and from default seat anchor positions.
    let mut seat_set = std::collections::HashSet::new();
    let mut seat_variants = Vec::with_capacity(4);
    for seat in 0_u8..4 {
        let direct = StellaronCrystalVariant::from_seat_index(seat);
        let pos = default_seat_anchor(PlayerId(u32::from(seat)), true);
        assert_eq!(infer_seat_index_from_pos(pos), seat);
        let card = Card3dEntity {
            object_id: ObjectId(900 + u64::from(seat)),
            cluster_id: u64::from(seat),
            lod_tier: ModelLodTier::Hero3dFull,
            path_aura_id: None,
        };
        let face = CardFaceRasterInput::new("Pod Commander", "Legendary Creature", "");
        let resolved = resolve_stellaron_variant_for_card(&card, &face, pos);
        assert_eq!(
            resolved, direct,
            "seat {seat} anchor must match direct seat"
        );
        assert!(
            seat_set.insert(resolved),
            "duplicate variant at seat {seat}"
        );
        seat_variants.push(resolved);
    }
    assert_eq!(seat_set.len(), 4);
    for i in 0..seat_variants.len() {
        for j in (i + 1)..seat_variants.len() {
            let em_angle = chromatic_angle_deg(
                seat_variants[i].pbr_spec().emissive_rgb,
                seat_variants[j].pbr_spec().emissive_rgb,
            );
            assert!(
                em_angle >= 40.0,
                "seat {i} ({:?}) vs seat {j} ({:?}) emissive angle {em_angle:.1} deg < 40.0 deg",
                seat_variants[i],
                seat_variants[j]
            );
        }
    }
}

#[test]
fn holo_prisms_spawn_per_variant_retint_and_honor_reduced_motion_and_flat_mode() {
    let mut app = build_test_3d_app();

    let specs = [
        (801, 81, "Harmony", "W", StellaronCrystalVariant::AstralGold),
        (
            802,
            82,
            "Preservation",
            "W",
            StellaronCrystalVariant::PreservationCyan,
        ),
        (
            803,
            83,
            "Nihility",
            "B",
            StellaronCrystalVariant::NihilityViolet,
        ),
        (804, 84, "Hunt", "G", StellaronCrystalVariant::HuntEmerald),
        (
            805,
            85,
            "Erudition",
            "U",
            StellaronCrystalVariant::EruditionSapphire,
        ),
    ];

    let mut entities = Vec::new();
    for (oid, cid, path, color, _expected) in specs {
        let e = spawn_sample_card(&mut app, oid, cid, true);
        let mut face = CardFaceRasterInput::new("Crystal Hero", "Legendary Creature", color);
        face.hsr_path = Some(path.to_owned());
        face.is_commander = true;
        app.world_mut().entity_mut(e).insert((
            Card3dEntity {
                object_id: ObjectId(oid),
                cluster_id: cid,
                lod_tier: ModelLodTier::Hero3dFull,
                path_aura_id: None,
            },
            Card3dFaceSpec::new(face),
        ));
        entities.push(e);
    }

    app.update();

    let assets = app.world().resource::<Table3dSceneAssets>().clone();
    let prisms: Vec<_> = app
        .world_mut()
        .query::<(&Card3dHoloPrism, &MeshMaterial3d<StandardMaterial>)>()
        .iter(app.world())
        .map(|(p, m)| (p.owner, p.variant, m.0.clone()))
        .collect();
    assert_eq!(prisms.len(), specs.len());
    for (idx, (_, _, _, _, expected)) in specs.iter().enumerate() {
        let owner = entities[idx];
        let (_, variant, handle) = prisms
            .iter()
            .find(|(o, _, _)| *o == owner)
            .expect("prism spawned for owner");
        assert_eq!(*variant, *expected);
        assert_eq!(handle, assets.holo_prism_materials.get(expected).unwrap());
    }

    // Dynamic Card3dFaceSpec update re-tints the existing child crystal live.
    let mut retinted = CardFaceRasterInput::new("Void Shift", "Legendary Creature", "B");
    retinted.hsr_path = Some("Nihility".to_owned());
    app.world_mut()
        .entity_mut(entities[0])
        .insert(Card3dFaceSpec::new(retinted));
    app.update();

    let updated_variant = app
        .world_mut()
        .query::<(&Card3dHoloPrism, &MeshMaterial3d<StandardMaterial>)>()
        .iter(app.world())
        .find(|(p, _)| p.owner == entities[0])
        .map(|(p, m)| (p.variant, m.0.clone()))
        .expect("updated prism present");
    assert_eq!(updated_variant.0, StellaronCrystalVariant::NihilityViolet);
    assert_eq!(
        updated_variant.1,
        *assets
            .holo_prism_materials
            .get(&StellaronCrystalVariant::NihilityViolet)
            .unwrap()
    );

    // Reduced motion clamps emissive back to exact base spec.
    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .transition_duration_secs = 0.0;
    app.update();
    {
        let mats = app
            .world()
            .resource::<bevy::asset::Assets<StandardMaterial>>();
        for variant in StellaronCrystalVariant::ALL {
            let expected = variant.pbr_spec().emissive_rgb;
            let mat = mats
                .get(assets.holo_prism_materials.get(&variant).unwrap())
                .unwrap();
            assert!((mat.emissive.red - expected[0]).abs() < 1e-4);
            assert!((mat.emissive.green - expected[1]).abs() < 1e-4);
            assert!((mat.emissive.blue - expected[2]).abs() < 1e-4);
        }
    }

    // TacticalFlatOverlay flattens and hides all prisms while keeping emissive strictly bounded.
    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .active_mode = TacticalClarityMode::TacticalFlatOverlay;
    for &e in &entities {
        app.world_mut()
            .get_mut::<SwarmClusterTransform>(e)
            .unwrap()
            .current_elevation = 0.0;
    }
    app.update();
    for (_, vis) in app
        .world_mut()
        .query::<(&Card3dHoloPrism, &Visibility)>()
        .iter(app.world())
    {
        assert_eq!(*vis, Visibility::Hidden);
    }
    {
        let mats = app
            .world()
            .resource::<bevy::asset::Assets<StandardMaterial>>();
        for variant in StellaronCrystalVariant::ALL {
            let mat = mats
                .get(assets.holo_prism_materials.get(&variant).unwrap())
                .unwrap();
            for ch in [mat.emissive.red, mat.emissive.green, mat.emissive.blue] {
                assert!(ch.is_finite() && (0.0..=STELLARON_MAX_HDR_EMISSIVE + 1e-4).contains(&ch));
            }
        }
    }
}

#[test]
fn card_face_cache_keys_g93_layout_motifs_and_covers_eight_hsr_paths() {
    assert_eq!(HSR_PATH_EMBLEM_COUNT, 8);
    assert_eq!(EIGHT_HSR_PATHS.len(), 8);
    for path in EIGHT_HSR_PATHS {
        let _ = StellaronCrystalVariant::from_hsr_path(path);
    }

    let mut app = build_test_3d_app();
    let motif_inputs = [
        (
            "Trailblazer Blade",
            "Creature \u{2014} Warrior",
            "R",
            CardLayoutMotif::Standard,
        ),
        ("Sol Ring", "Artifact", "C", CardLayoutMotif::Artifact),
        (
            "Welt Yang",
            "Legendary Planeswalker \u{2014} Welt",
            "UB",
            CardLayoutMotif::Planeswalker,
        ),
        (
            "Amber Era",
            "Enchantment \u{2014} Saga",
            "W",
            CardLayoutMotif::Saga,
        ),
        (
            "Dan Heng [F]",
            "DFC Creature \u{2014} Scout",
            "U",
            CardLayoutMotif::DoubleFacedFront,
        ),
        (
            "Imbibitor [B]",
            "DFC Back Creature \u{2014} Dragon",
            "U",
            CardLayoutMotif::DoubleFacedBack,
        ),
    ];

    let mut seen_keys = std::collections::HashSet::new();
    let mut seen_mats = std::collections::HashSet::new();
    let mut seen_digests = std::collections::HashSet::new();

    for (idx, (name, typeline, color, expected_motif)) in motif_inputs.iter().enumerate() {
        let mut face = CardFaceRasterInput::new(*name, *typeline, *color);
        face.hsr_path = Some("Erudition".to_owned());
        assert_eq!(infer_layout_motif(&face), *expected_motif);
        let key = CardFaceCacheKey::from(&face);
        assert_eq!(key.layout_motif, *expected_motif);
        assert!(seen_keys.insert(key));

        let e = spawn_sample_card(&mut app, 900 + idx as u64, 90 + idx as u64, false);
        app.world_mut()
            .entity_mut(e)
            .insert(Card3dFaceSpec::new(face));
    }

    app.update();

    let imgs = app.world().resource::<bevy::asset::Assets<Image>>();
    let mats = app
        .world()
        .resource::<bevy::asset::Assets<StandardMaterial>>();
    let cache = app.world().resource::<CardFaceTextureCache>();
    assert_eq!(cache.face_allocations, motif_inputs.len() as u64);

    for handle in cache.materials.values() {
        assert!(seen_mats.insert(handle.id()));
        let tex = mats
            .get(handle)
            .and_then(|m| m.base_color_texture.as_ref())
            .expect("face texture bound");
        let img = imgs.get(tex).expect("image present");
        let bytes = img.data.as_ref().expect("image bytes present");
        assert!(seen_digests.insert(bytes.clone()));
    }
    assert_eq!(seen_mats.len(), motif_inputs.len());
    assert_eq!(seen_digests.len(), motif_inputs.len());

    // Default fallback palette spans all 8 core HSR Paths and G93.2 non-Standard layout motifs.
    let mut seen_paths = std::collections::HashSet::new();
    let mut seen_motifs = std::collections::HashSet::new();
    for id in 0_u64..14 {
        let entity = Card3dEntity {
            object_id: ObjectId(id),
            cluster_id: 0,
            lod_tier: ModelLodTier::TacticalCardSlab,
            path_aura_id: None,
        };
        let face = default_face_spec_for_entity(&entity);
        if let Some(p) = face.hsr_path.as_deref() {
            seen_paths.insert(p.to_owned());
        }
        seen_motifs.insert(infer_layout_motif(&face));
    }
    for required in [
        "Preservation",
        "Hunt",
        "Erudition",
        "Harmony",
        "Nihility",
        "Abundance",
        "Destruction",
        "Remembrance",
    ] {
        assert!(
            seen_paths.contains(required),
            "default fallback palette missing HSR Path {required}"
        );
    }
    for motif in CardLayoutMotif::ALL {
        assert!(
            seen_motifs.contains(&motif),
            "default fallback palette missing layout motif {motif:?}"
        );
    }
}

#[test]
fn web_wasm_solo_pod_commanders_resolve_to_four_distinct_crystal_variants() {
    use ef_bevy_table_3d::commander_seat_zone_layout;

    let mut app = build_test_3d_app();
    let expected_by_seat = [
        StellaronCrystalVariant::PreservationCyan,
        StellaronCrystalVariant::HuntEmerald,
        StellaronCrystalVariant::AstralGold,
        StellaronCrystalVariant::NihilityViolet,
    ];
    let color_identities = ["RW", "WU", "UB", "WG"];

    // Match the exact commander spawn metadata used by ef-bevy-web-app::tabletop_web:
    // hsr_path = None, path_aura_id = Some("astral_gold"), and canonical pinwheel zone layout.
    let mut entities = Vec::with_capacity(4);
    let mut resolved_variants = std::collections::HashSet::new();
    for seat in 0_u8..4 {
        let zones = commander_seat_zone_layout(seat);
        assert_eq!(infer_seat_index_from_pos(zones.library), seat);
        assert_eq!(infer_seat_index_from_pos(zones.graveyard), seat);
        assert_eq!(infer_seat_index_from_pos(zones.command_zone), seat);
        let cmdr_pos = [
            zones.command_zone[0],
            zones.command_zone[1] + 0.22,
            zones.command_zone[2],
        ];
        assert_eq!(infer_seat_index_from_pos(cmdr_pos), seat);

        let card = Card3dEntity {
            object_id: ObjectId(900_000 + u64::from(seat)),
            cluster_id: 900_000 + u64::from(seat),
            lod_tier: ModelLodTier::Hero3dFull,
            path_aura_id: Some("astral_gold".to_owned()),
        };
        let face = CardFaceRasterInput::new(
            format!("Pod Commander {seat}"),
            "Legendary Creature",
            color_identities[usize::from(seat)],
        );
        let variant = resolve_stellaron_variant_for_card(&card, &face, cmdr_pos);
        assert_eq!(variant, expected_by_seat[usize::from(seat)]);
        assert!(resolved_variants.insert(variant));

        let entity = app
            .world_mut()
            .spawn((
                card,
                Card3dFaceSpec::new(face),
                HeroRigController {
                    anim_clip: AnimClipState::Idle,
                    clip_time_secs: 0.0,
                    cloth_hair_lod_active: true,
                    vfx_aura_active: true,
                    rig_priority_score: 100,
                },
                SwarmClusterTransform {
                    cluster_id: 900_000 + u64::from(seat),
                    count: 1,
                    badge_label: "x1".to_owned(),
                    current_pos: cmdr_pos,
                    target_pos: cmdr_pos,
                    current_elevation: 1.0,
                    target_elevation: 1.0,
                    current_opacity: 1.0,
                    target_opacity: 1.0,
                    split_anim_progress: 1.0,
                },
                Transform::from_xyz(cmdr_pos[0], cmdr_pos[1], cmdr_pos[2]),
            ))
            .id();
        entities.push(entity);
    }
    assert_eq!(resolved_variants.len(), 4);

    // Explicit all-gold/missing/identical color identities with generic "astral_gold" aura
    // still produce 4 distinct seat variants.
    for ci in ["", "C", "W", "R", "WUBRG"] {
        let variants: std::collections::HashSet<_> = (0_u8..4)
            .map(|seat| {
                StellaronCrystalVariant::from_card_metadata(
                    Some("astral_gold"),
                    None,
                    ci,
                    Some(seat),
                )
            })
            .collect();
        assert_eq!(variants.len(), 4, "color_identity `{ci}` collapsed seats");
    }

    // Explicit HSR Path overrides still win over seat fallback and generic aura tags.
    assert_eq!(
        StellaronCrystalVariant::from_card_metadata(
            Some("astral_gold"),
            Some("Erudition"),
            "RW",
            Some(0),
        ),
        StellaronCrystalVariant::EruditionSapphire
    );
    assert_eq!(
        StellaronCrystalVariant::from_card_metadata(Some("nihility"), None, "W", Some(0)),
        StellaronCrystalVariant::NihilityViolet
    );

    // Seatless callers still fall back to MTG color identity mapping.
    assert_eq!(
        StellaronCrystalVariant::from_card_metadata(None, None, "WU", None),
        StellaronCrystalVariant::PreservationCyan
    );
    assert_eq!(
        StellaronCrystalVariant::from_card_metadata(None, None, "U", None),
        StellaronCrystalVariant::EruditionSapphire
    );
    assert_eq!(
        StellaronCrystalVariant::from_card_metadata(None, None, "B", None),
        StellaronCrystalVariant::NihilityViolet
    );

    app.update();

    let assets = app.world().resource::<Table3dSceneAssets>().clone();
    let mut mat_ids = std::collections::HashSet::new();
    let mut prism_variants = std::collections::HashSet::new();
    let prisms: Vec<_> = app
        .world_mut()
        .query::<(&Card3dHoloPrism, &MeshMaterial3d<StandardMaterial>)>()
        .iter(app.world())
        .map(|(p, m)| (p.owner, p.variant, m.0.clone()))
        .collect();
    assert_eq!(prisms.len(), 4);
    for (seat, &owner) in entities.iter().enumerate() {
        let (_, variant, handle) = prisms
            .iter()
            .find(|(o, _, _)| *o == owner)
            .expect("prism spawned for commander");
        assert_eq!(*variant, expected_by_seat[seat]);
        assert_eq!(handle, assets.holo_prism_materials.get(variant).unwrap());
        assert!(prism_variants.insert(*variant));
        assert!(mat_ids.insert(handle.id()));
    }
    assert_eq!(prism_variants.len(), 4);
    assert_eq!(mat_ids.len(), 4);
}

#[test]
fn stellaron_ldr_webgl2_clamped_output_preserves_hue_without_yellow_collapse() {
    fn clamp01_rgb(rgb: [f32; 3]) -> [f32; 3] {
        [
            rgb[0].clamp(0.0, 1.0),
            rgb[1].clamp(0.0, 1.0),
            rgb[2].clamp(0.0, 1.0),
        ]
    }

    fn hsv_saturation(rgb: [f32; 3]) -> f32 {
        let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
        let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
        if max_c <= f32::EPSILON {
            0.0
        } else {
            (max_c - min_c) / max_c
        }
    }

    fn chromatic_angle_deg(a: [f32; 3], b: [f32; 3]) -> f32 {
        let va = bevy::math::Vec3::from_array(a).normalize();
        let vb = bevy::math::Vec3::from_array(b).normalize();
        va.dot(vb).clamp(-1.0, 1.0).acos().to_degrees()
    }

    fn rgb_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    for variant in StellaronCrystalVariant::ALL {
        let spec = variant.pbr_spec();
        let hdr_mat = spec.build_material_for_target(false);
        let ldr_mat = spec.build_material_for_target(true);

        // Desktop HDR emissive remains untouched.
        assert!((hdr_mat.emissive.red - spec.emissive_rgb[0]).abs() < 1e-4);
        assert!((hdr_mat.emissive.green - spec.emissive_rgb[1]).abs() < 1e-4);
        assert!((hdr_mat.emissive.blue - spec.emissive_rgb[2]).abs() < 1e-4);

        // WebGL2 LDR emissive never clips even at peak animation pulse.
        let ldr_em = spec.effective_emissive_rgb(true);
        assert!((ldr_mat.emissive.red - ldr_em[0]).abs() < 1e-4);
        assert!((ldr_mat.emissive.green - ldr_em[1]).abs() < 1e-4);
        assert!((ldr_mat.emissive.blue - ldr_em[2]).abs() < 1e-4);
        for ch in ldr_em {
            assert!(ch.is_finite() && (0.0..=STELLARON_LDR_MAX_BASE_EMISSIVE + 1e-4).contains(&ch));
            assert!(
                ch * STELLARON_EMISSIVE_MAX <= 1.0,
                "{variant:?} pulsed LDR emissive {} exceeds 1.0",
                ch * STELLARON_EMISSIVE_MAX
            );
        }

        // Scaling preserves exact chromatic hue angle between HDR and LDR.
        let drift_deg = chromatic_angle_deg(spec.emissive_rgb, ldr_em);
        assert!(
            drift_deg < 0.5,
            "{variant:?} LDR scaling drifted hue by {drift_deg:.3} deg"
        );
    }

    // Simulate WebGL2 LDR clamped [0.0, 1.0] RGB output of (base_color + emissive)
    // across all 4 pod seats.
    let seat_variants: Vec<_> = (0_u8..4)
        .map(StellaronCrystalVariant::from_seat_index)
        .collect();
    let clamped_combined: Vec<[f32; 3]> = seat_variants
        .iter()
        .map(|variant| {
            let mat = variant.pbr_spec().build_material_for_target(true);
            let base = mat.base_color.to_srgba();
            let combined = clamp01_rgb([
                base.red + mat.emissive.red,
                base.green + mat.emissive.green,
                base.blue + mat.emissive.blue,
            ]);
            assert!(
                hsv_saturation(combined) >= 0.90,
                "{variant:?} clamped LDR output lost saturation: {combined:?}"
            );
            // Only AstralGold (seat 2) should look yellow/gold; all other seats stay distinct.
            if *variant != StellaronCrystalVariant::AstralGold {
                let is_pale_yellow = combined[0] > 0.80 && combined[1] > 0.70 && combined[2] < 0.35;
                assert!(
                    !is_pale_yellow,
                    "{variant:?} collapsed toward pale yellow under LDR clamp: {combined:?}"
                );
            }
            combined
        })
        .collect();

    for i in 0..seat_variants.len() {
        for j in (i + 1)..seat_variants.len() {
            let em_angle = chromatic_angle_deg(
                seat_variants[i].pbr_spec().effective_emissive_rgb(true),
                seat_variants[j].pbr_spec().effective_emissive_rgb(true),
            );
            assert!(
                em_angle >= 40.0,
                "seat {i} ({:?}) vs seat {j} ({:?}) LDR emissive hue angle {em_angle:.1} deg < 40.0 deg",
                seat_variants[i],
                seat_variants[j]
            );
            let dist = rgb_distance(clamped_combined[i], clamped_combined[j]);
            let angle = chromatic_angle_deg(clamped_combined[i], clamped_combined[j]);
            assert!(
                dist >= 0.55,
                "seat {i} ({:?}) vs seat {j} ({:?}) clamped LDR RGB distance {dist:.3} < 0.55",
                seat_variants[i],
                seat_variants[j]
            );
            assert!(
                angle >= 22.0,
                "seat {i} ({:?}) vs seat {j} ({:?}) clamped LDR hue angle {angle:.1} deg < 22.0 deg",
                seat_variants[i],
                seat_variants[j]
            );
        }
    }
}
