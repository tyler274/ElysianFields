//! Browser WASM & Mobile Bevy `0.20.1` 3D PBR Commander tabletop plugin.
//!
//! Mounts [`EfTabletop3dScenePlugin`] (`ef-bevy-table-3d/3d-pbr`) at camera order `0`,
//! places a transparent `Camera2d` UI overlay at order `1` (`ClearColorConfig::None`),
//! enforces built-in shader [`Tonemapping::AcesFitted`] on `Camera3d` so no missing
//! `tonemapping_luts` ktx2 asset renders magenta, and keeps the Arena HUD shell
//! transparent on `LiveTabletop` screens.

use std::collections::{BTreeMap, BTreeSet};

use bevy::app::{App, Plugin, Startup, Update};
use bevy::camera::{Camera, Camera2d, ClearColor, ClearColorConfig};
use bevy::color::Color;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::light::{GlobalAmbientLight, PointLight};
use bevy::math::Vec3;
use bevy::state::state::State;
use bevy::time::Time;
use bevy::transform::components::Transform;
use bevy::ui::{BackgroundColor, IsDefaultUiCamera};
use ef_arena_bevy_gui::{
    ArenaBevyScreenState, ArenaGuiSessionResource, ArenaUiRoot, DesktopHubTab,
    DesktopModeHubResource, format_mana_cost,
};
use ef_arena_table_ux::{AnimClipState, CameraFocusTarget, ModelLodTier, TableViewportMode};
use ef_bevy_table_3d::{
    Card3dEntity, Card3dFaceSpec, Card3dMesh, Card3dRole, CommanderCameraRig,
    EfTabletop3dScenePlugin, HeroRigController, RuntimeTimeStep, SeatZoneCounts,
    SwarmClusterTransform, Table3dSceneConfig, Table3dZoneTowers, Tabletop3dCamera,
    default_seat_anchor,
};
use ef_mtg_rules::{CardKind, Color as ManaColor, CommanderStatus, ObjectId, PlayerId};
use ef_procedural_card_art::CardFaceRasterInput;

/// Translucent dark glass backdrop used behind non-tabletop modal/menu screens.
pub const WEB_GLASS_MODAL_COLOR: Color = Color::srgba(0.03, 0.05, 0.09, 0.84);

/// Tracks 3D card slab entities spawned by [`sync_web_tabletop_3d_scene`].
#[derive(Resource, Debug, Default)]
pub struct WebTabletop3dSyncIndex {
    /// Live ECS card entities keyed by rules `ObjectId`.
    pub entities_by_object: BTreeMap<u64, Entity>,
}

/// Bevy plugin mounting the real 3D PBR Commander tabletop behind the Arena HUD shell.
#[derive(Debug, Default, Clone, Copy)]
pub struct WebTabletop3dPlugin;

impl Plugin for WebTabletop3dPlugin {
    fn build(&self, app: &mut App) {
        let scene_config = Table3dSceneConfig {
            spawn_demo_arcs: true,
            enable_picking_observers: true,
            card_tilt_radians: 0.12,
            arc_segments: 28,
            ..Table3dSceneConfig::default()
        };

        app.insert_resource(ClearColor(Color::srgb(0.035, 0.055, 0.10)))
            .init_resource::<WebTabletop3dSyncIndex>()
            .add_plugins(EfTabletop3dScenePlugin {
                config: scene_config,
            })
            .add_systems(
                Startup,
                (
                    setup_web_ui_overlay_camera,
                    configure_web_overview_camera,
                    setup_web_arena_fill_lighting,
                ),
            )
            .add_systems(
                Update,
                (enforce_web_aces_tonemapping, sync_web_tabletop_3d_scene),
            );
    }
}

/// Spawns a transparent `Camera2d` at order `1` on top of `Camera3d` (`order: 0`).
pub fn setup_web_ui_overlay_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..Default::default()
        },
        Tonemapping::None,
        IsDefaultUiCamera,
    ));
}

/// Frames all 4 Commander seats, 12 zone towers, and targeting arcs in a wide overview.
pub fn configure_web_overview_camera(mut rig: ResMut<CommanderCameraRig>) {
    rig.viewport_mode = TableViewportMode::CommanderAdaptiveSeats;
    rig.focus_target = CameraFocusTarget::Overview;
    rig.current_eye = [0.0, 9.8, 12.6];
    rig.target_eye = [0.0, 9.8, 12.6];
    rig.current_look_at = [0.0, 0.15, -0.35];
    rig.target_look_at = [0.0, 0.15, -0.35];
}

/// Adds soft studio overhead and rim fill lighting tuned for ACES tonemapping.
pub fn setup_web_arena_fill_lighting(mut commands: Commands) {
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.76, 0.82, 0.96),
        brightness: 680.0,
        ..GlobalAmbientLight::default()
    });
    commands.spawn((
        PointLight {
            color: Color::srgb(0.95, 0.96, 1.0),
            intensity: 1_900_000.0,
            range: 42.0,
            ..PointLight::default()
        },
        Transform::from_xyz(0.0, 11.5, 3.0),
    ));
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.88, 0.68),
            intensity: 750_000.0,
            range: 30.0,
            ..PointLight::default()
        },
        Transform::from_xyz(0.0, 8.0, -7.5),
    ));
}

/// Forces [`Tonemapping::AcesFitted`] on every `Tabletop3dCamera` so WebGL2/WebGPU builds
/// never reference an unbundled `tonemapping_luts` ktx2 placeholder texture.
pub fn enforce_web_aces_tonemapping(
    mut commands: Commands,
    cam3d_query: Query<(Entity, Option<&Tonemapping>), With<Tabletop3dCamera>>,
) {
    for (entity, tonemapping) in &cam3d_query {
        if tonemapping != Some(&Tonemapping::AcesFitted) {
            commands.entity(entity).insert(Tonemapping::AcesFitted);
        }
    }
}

struct DesiredWebCardSlab {
    object_id: ObjectId,
    cluster_id: u64,
    pos: [f32; 3],
    is_tapped: bool,
    is_playable: bool,
    is_auto_tap_land: bool,
    role: Card3dRole,
    elevation: f32,
    face_spec: CardFaceRasterInput,
}

fn web_face_spec(
    name: &str,
    typeline: &str,
    color_identity: &str,
    mana_cost: &str,
    hsr_path: Option<&str>,
    power_toughness: Option<(i32, i32)>,
    is_commander: bool,
) -> CardFaceRasterInput {
    CardFaceRasterInput {
        name: name.to_owned(),
        typeline: typeline.to_owned(),
        color_identity: color_identity.to_owned(),
        mana_cost: mana_cost.to_owned(),
        hsr_path: hsr_path.map(str::to_owned),
        power_toughness,
        is_foil: is_commander,
        is_commander,
        is_legendary: is_commander,
    }
}

fn web_typeline_for_kind(kind: CardKind, name: &str, is_commander: bool) -> String {
    let base = match kind {
        CardKind::Land => "Land",
        CardKind::Creature => "Creature",
        CardKind::Instant => "Instant",
        CardKind::Sorcery => "Sorcery",
        CardKind::Artifact => "Artifact",
        CardKind::Enchantment => "Enchantment",
        CardKind::Planeswalker => "Planeswalker",
    };
    if is_commander {
        format!("Legendary {base}")
    } else if kind == CardKind::Land
        && matches!(name, "Plains" | "Island" | "Swamp" | "Mountain" | "Forest")
    {
        format!("Basic Land - {name}")
    } else {
        base.to_owned()
    }
}

type CommanderFacePreset = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    (i32, i32),
);

fn spawn_showcase_demo_slabs() -> Vec<DesiredWebCardSlab> {
    const COMMANDER_FACES: [CommanderFacePreset; 4] = [
        (
            "Himeko, Astral Navigator",
            "Legendary Creature - Pilot",
            "RW",
            "{2}{R}{W}",
            "Erudition",
            (4, 4),
        ),
        (
            "Gepard, Shield of Belobog",
            "Legendary Creature - Guard",
            "WU",
            "{2}{W}{U}",
            "Preservation",
            (3, 5),
        ),
        (
            "Kafka, Stellaron Whisper",
            "Legendary Creature - Rogue",
            "UB",
            "{2}{U}{B}",
            "Nihility",
            (3, 4),
        ),
        (
            "Jing Yuan, Cloud General",
            "Legendary Creature - General",
            "WG",
            "{3}{W}{G}",
            "Erudition",
            (5, 5),
        ),
    ];
    let mut slabs = Vec::new();
    for seat in 0_u8..4_u8 {
        let anchor = Vec3::from_array(default_seat_anchor(PlayerId(u32::from(seat)), true));
        let side = if anchor.x < 0.0 { 1.0 } else { -1.0 };
        let cmdr_pos = anchor + Vec3::new(-side * 2.55, 0.22, 0.75);
        let (name, typeline, ci, mana, path, pt) = COMMANDER_FACES[usize::from(seat) % 4];
        slabs.push(DesiredWebCardSlab {
            object_id: ObjectId(900_000 + u64::from(seat)),
            cluster_id: 900_000 + u64::from(seat),
            pos: [cmdr_pos.x, cmdr_pos.y, cmdr_pos.z],
            is_tapped: false,
            is_playable: true,
            is_auto_tap_land: false,
            role: Card3dRole::Commander,
            elevation: 1.0,
            face_spec: web_face_spec(name, typeline, ci, mana, Some(path), Some(pt), true),
        });
    }
    for (i, x) in [-2.2_f32, -0.75, 0.75, 2.2].iter().enumerate() {
        let role = if i == 2 {
            Card3dRole::Commander
        } else {
            Card3dRole::Standard
        };
        let face_spec = match i {
            0 => web_face_spec("Plains", "Basic Land - Plains", "W", "", None, None, false),
            1 => web_face_spec("Island", "Basic Land - Island", "U", "", None, None, false),
            2 => web_face_spec(
                "Dan Heng, Cloud Piercer",
                "Legendary Creature - Scout",
                "UG",
                "{1}{U}{G}",
                Some("Hunt"),
                Some((3, 3)),
                true,
            ),
            _ => web_face_spec(
                "Command Tower",
                "Land",
                "WUBRG",
                "",
                Some("Trailblaze"),
                None,
                false,
            ),
        };
        slabs.push(DesiredWebCardSlab {
            object_id: ObjectId(900_100 + i as u64),
            cluster_id: 900_100 + i as u64,
            pos: [*x, 0.0, 2.1],
            is_tapped: i == 1,
            is_playable: i == 2,
            is_auto_tap_land: i == 0 || i == 3,
            role,
            elevation: if i == 2 { 0.85 } else { 0.2 },
            face_spec,
        });
    }
    for (i, x) in [-1.6_f32, 0.0, 1.6].iter().enumerate() {
        let role = if i == 1 {
            Card3dRole::Commander
        } else {
            Card3dRole::Standard
        };
        let face_spec = match i {
            0 => web_face_spec("Swamp", "Basic Land - Swamp", "B", "", None, None, false),
            1 => web_face_spec(
                "Welt, Gravity Architect",
                "Legendary Creature - Wizard",
                "UB",
                "{2}{U}{B}",
                Some("Nihility"),
                Some((4, 3)),
                true,
            ),
            _ => web_face_spec(
                "Sol Ring",
                "Artifact",
                "C",
                "{1}",
                Some("Preservation"),
                None,
                false,
            ),
        };
        slabs.push(DesiredWebCardSlab {
            object_id: ObjectId(900_200 + i as u64),
            cluster_id: 900_200 + i as u64,
            pos: [*x, 0.0, -2.5],
            is_tapped: i == 0,
            is_playable: i == 1,
            is_auto_tap_land: false,
            role,
            elevation: if i == 1 { 0.85 } else { 0.2 },
            face_spec,
        });
    }
    slabs
}

fn collect_live_slabs(
    session: &ArenaGuiSessionResource,
    hub: &DesktopModeHubResource,
    zone_towers: &mut Table3dZoneTowers,
) -> Vec<DesiredWebCardSlab> {
    let Some(snap) = session.last_snapshot.as_ref() else {
        return spawn_showcase_demo_slabs();
    };

    let auto_tap_ids: BTreeSet<u64> = hub.auto_tap_highlight_ids.iter().copied().collect();
    let mut slabs = Vec::new();
    for (idx, seat) in snap.seats.iter().take(4).enumerate() {
        zone_towers.seats[idx] = SeatZoneCounts {
            library: u32::try_from(seat.library_count).unwrap_or(u32::MAX),
            graveyard: u32::try_from(seat.graveyard_count).unwrap_or(u32::MAX),
            command_zone: u32::try_from(seat.command_zone.len()).unwrap_or(u32::MAX),
        };

        let seat_idx = u8::try_from(idx).unwrap_or(0);
        let anchor = Vec3::from_array(default_seat_anchor(PlayerId(u32::from(seat_idx)), true));
        let side = if anchor.x < 0.0 { 1.0 } else { -1.0 };

        let mut non_land_idx = 0_usize;
        let mut land_idx = 0_usize;
        let non_land_total = seat
            .battlefield
            .iter()
            .filter(|c| c.kind != CardKind::Land)
            .count();
        let land_total = seat.battlefield.len().saturating_sub(non_land_total);

        for card in &seat.battlefield {
            let is_land = card.kind == CardKind::Land;
            let (col_idx, count) = if is_land {
                let i = land_idx;
                land_idx += 1;
                (i, land_total)
            } else {
                let i = non_land_idx;
                non_land_idx += 1;
                (i, non_land_total)
            };
            let centered = col_idx as f32 - (count.saturating_sub(1) as f32) * 0.5;
            // Align with native tabletop_3d_bridge.rs so Seat 0 lands sit visibly above the hand bar.
            let pos = match seat_idx % 4 {
                0 => Vec3::new(
                    centered * if is_land { 1.18 } else { 1.28 },
                    0.0,
                    if is_land { 3.25 } else { 1.85 },
                ),
                1 => Vec3::new(
                    if is_land { -5.5 } else { -4.1 },
                    0.0,
                    -1.2 + centered * if is_land { 1.25 } else { 1.35 },
                ),
                2 => Vec3::new(
                    centered * if is_land { 1.18 } else { 1.28 },
                    0.0,
                    if is_land { -4.15 } else { -2.55 },
                ),
                _ => Vec3::new(
                    if is_land { 5.5 } else { 4.1 },
                    0.0,
                    -1.2 + centered * if is_land { 1.25 } else { 1.35 },
                ),
            };
            let is_commander = matches!(card.commander_status, CommanderStatus::Commander);
            let mut color_identity = String::new();
            for c in card.mana_cost.color_identity().colors() {
                let ch = match c {
                    ManaColor::White => 'W',
                    ManaColor::Blue => 'U',
                    ManaColor::Black => 'B',
                    ManaColor::Red => 'R',
                    ManaColor::Green => 'G',
                };
                if !color_identity.contains(ch) {
                    color_identity.push(ch);
                }
            }
            for &c in &card.mana_production {
                let ch = match c {
                    ManaColor::White => 'W',
                    ManaColor::Blue => 'U',
                    ManaColor::Black => 'B',
                    ManaColor::Red => 'R',
                    ManaColor::Green => 'G',
                };
                if !color_identity.contains(ch) {
                    color_identity.push(ch);
                }
            }
            if color_identity.is_empty() {
                color_identity.push('C');
            }
            slabs.push(DesiredWebCardSlab {
                object_id: card.object_id,
                cluster_id: card.object_id.0,
                pos: [pos.x, 0.0, pos.z],
                is_tapped: card.tapped,
                is_playable: false,
                is_auto_tap_land: auto_tap_ids.contains(&card.object_id.0),
                role: if is_commander {
                    Card3dRole::Commander
                } else {
                    Card3dRole::Standard
                },
                elevation: if is_commander { 0.85 } else { 0.25 },
                face_spec: web_face_spec(
                    &card.name,
                    &web_typeline_for_kind(card.kind, &card.name, is_commander),
                    &color_identity,
                    &format_mana_cost(&card.mana_cost),
                    None,
                    card.power_toughness,
                    is_commander,
                ),
            });
        }

        for (c_idx, cmdr) in seat.command_zone.iter().enumerate() {
            let pos = anchor + Vec3::new(-side * 2.55, 0.20 + (c_idx as f32) * 0.08, 0.75);
            let mut color_identity = String::new();
            for c in cmdr.mana_cost.color_identity().colors() {
                let ch = match c {
                    ManaColor::White => 'W',
                    ManaColor::Blue => 'U',
                    ManaColor::Black => 'B',
                    ManaColor::Red => 'R',
                    ManaColor::Green => 'G',
                };
                if !color_identity.contains(ch) {
                    color_identity.push(ch);
                }
            }
            if color_identity.is_empty() {
                color_identity.push('C');
            }
            slabs.push(DesiredWebCardSlab {
                object_id: cmdr.object_id,
                cluster_id: cmdr.object_id.0,
                pos: [pos.x, pos.y, pos.z],
                is_tapped: cmdr.tapped,
                is_playable: true,
                is_auto_tap_land: false,
                role: Card3dRole::Commander,
                elevation: 1.0,
                face_spec: web_face_spec(
                    &cmdr.name,
                    &web_typeline_for_kind(cmdr.kind, &cmdr.name, true),
                    &color_identity,
                    &format_mana_cost(&cmdr.mana_cost),
                    None,
                    cmdr.power_toughness,
                    true,
                ),
            });
        }
    }

    if slabs.is_empty() {
        spawn_showcase_demo_slabs()
    } else {
        slabs
    }
}

/// Synchronizes `ArenaGuiSessionResource` state, HUD transparency, and 3D card slabs.
#[allow(clippy::too_many_arguments)]
pub fn sync_web_tabletop_3d_scene(
    mut commands: Commands,
    time: Option<Res<Time>>,
    mut time_step: ResMut<RuntimeTimeStep>,
    screen: Option<Res<State<ArenaBevyScreenState>>>,
    session: Option<Res<ArenaGuiSessionResource>>,
    hub: Option<Res<DesktopModeHubResource>>,
    mut zone_towers: ResMut<Table3dZoneTowers>,
    mut sync_index: ResMut<WebTabletop3dSyncIndex>,
    mut existing_cards: Query<(
        &mut Card3dEntity,
        &mut SwarmClusterTransform,
        Option<&mut Card3dMesh>,
        Option<&mut Card3dFaceSpec>,
    )>,
    mut root_bg: Query<&mut BackgroundColor, With<ArenaUiRoot>>,
) {
    if let Some(time) = time {
        time_step.dt_secs = time.delta_secs().clamp(1.0 / 240.0, 0.05);
    }

    let is_live_tabletop = screen
        .as_deref()
        .is_some_and(|s| *s.get() == ArenaBevyScreenState::LiveTabletop);
    let hub_open = hub
        .as_deref()
        .is_some_and(|h| h.active_tab != DesktopHubTab::None);
    for mut bg in &mut root_bg {
        bg.0 = if is_live_tabletop && !hub_open {
            Color::NONE
        } else {
            WEB_GLASS_MODAL_COLOR
        };
    }

    let desired = match (session.as_deref(), hub.as_deref()) {
        (Some(session), Some(hub)) => collect_live_slabs(session, hub, &mut zone_towers),
        _ => spawn_showcase_demo_slabs(),
    };

    let mut seen_ids = BTreeSet::new();
    for slab in desired {
        seen_ids.insert(slab.object_id.0);
        let role = slab.role;
        let is_commander = matches!(role, Card3dRole::Commander);

        if let Some(&entity) = sync_index.entities_by_object.get(&slab.object_id.0)
            && let Ok((mut card_ent, mut tf, mesh_opt, face_spec_opt)) =
                existing_cards.get_mut(entity)
        {
            card_ent.lod_tier = if is_commander {
                ModelLodTier::Hero3dFull
            } else {
                ModelLodTier::TacticalCardSlab
            };
            tf.current_pos = slab.pos;
            tf.target_pos = slab.pos;
            tf.current_elevation = slab.elevation;
            tf.target_elevation = slab.elevation;
            if let Some(mut mesh) = mesh_opt {
                mesh.is_tapped = slab.is_tapped;
                mesh.is_playable = slab.is_playable;
                mesh.is_auto_tap_land = slab.is_auto_tap_land;
                mesh.role = role;
            }
            if let Some(mut spec) = face_spec_opt {
                if spec.input != slab.face_spec {
                    spec.input = slab.face_spec.clone();
                }
            } else {
                commands
                    .entity(entity)
                    .insert(Card3dFaceSpec::new(slab.face_spec.clone()));
            }
            continue;
        }

        // Do NOT insert Card3dMesh here: sync_card_3d_meshes attaches Mesh3d,
        // procedural CardFaceTextureCache material, Card3dMesh, rims, halos, and
        // picking observers on the first tick once Transform is present.
        let entity = commands
            .spawn((
                Card3dEntity {
                    object_id: slab.object_id,
                    cluster_id: slab.cluster_id,
                    lod_tier: if is_commander {
                        ModelLodTier::Hero3dFull
                    } else {
                        ModelLodTier::TacticalCardSlab
                    },
                    path_aura_id: is_commander.then(|| "astral_gold".to_owned()),
                },
                Card3dFaceSpec::new(slab.face_spec),
                HeroRigController {
                    anim_clip: AnimClipState::Idle,
                    clip_time_secs: 0.0,
                    cloth_hair_lod_active: is_commander,
                    vfx_aura_active: is_commander,
                    rig_priority_score: if is_commander { 100 } else { 10 },
                },
                SwarmClusterTransform {
                    cluster_id: slab.cluster_id,
                    count: 1,
                    badge_label: "x1".to_owned(),
                    current_pos: slab.pos,
                    target_pos: slab.pos,
                    current_elevation: slab.elevation,
                    target_elevation: slab.elevation,
                    current_opacity: 1.0,
                    target_opacity: 1.0,
                    split_anim_progress: 1.0,
                },
                Transform::from_xyz(slab.pos[0], slab.pos[1], slab.pos[2]),
            ))
            .id();
        sync_index
            .entities_by_object
            .insert(slab.object_id.0, entity);
    }

    let stale_ids: Vec<u64> = sync_index
        .entities_by_object
        .keys()
        .copied()
        .filter(|id| !seen_ids.contains(id))
        .collect();
    for id in stale_ids {
        if let Some(entity) = sync_index.entities_by_object.remove(&id) {
            commands.entity(entity).despawn();
        }
    }
}
