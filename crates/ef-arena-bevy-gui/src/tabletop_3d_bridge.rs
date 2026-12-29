//! Native Bevy `0.20.1` 3D PBR Commander tabletop bridge (`--features native-window`).
//!
//! Mounts [`EfRenderer3dPbrPlugin`] (`EfTabletop3dScenePlugin`) behind the transparent
//! MTG Arena HUD overlay, drives `Camera3d` (`order: 0`) beneath `Camera2d` (`order: 1`,
//! `ClearColorConfig::None`), and synchronizes live `RedactedTableSnapshot` permanents,
//! tapped states, zone tower counts, auto-tap halos, playable rims, hovering holo prisms,
//! and soaring `bevy_gizmos` 3D Bezier arcs every frame.

use std::collections::{BTreeMap, BTreeSet};

use bevy::app::{App, Plugin, Startup, Update};
use bevy::camera::ClearColor;
use bevy::color::Color;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::light::{GlobalAmbientLight, PointLight};
use bevy::math::Vec3;
use bevy::prelude::{Time, Transform};
use bevy::ui::BackgroundColor;
use ef_arena_gui_state::{ArenaScreen, LegalityStatus, TargetMode};
use ef_arena_table_ux::{AnimClipState, CameraFocusTarget, ModelLodTier, TableViewportMode};
use ef_bevy_renderer::pbr_bridge::{
    BattlefieldTargetingArc, Card3dMesh, Card3dRole, EfRenderer3dPbrPlugin, SeatZoneCounts,
    Table3dSceneConfig, Table3dTargetingArcQueue, Table3dZoneTowers, Tabletop3dCamera,
    TargetingArcKind, default_commander_demo_arcs,
};
use ef_bevy_renderer::plugin::EfRendererPlugin;
use ef_bevy_renderer::profiler::HardwareExecutionLabel;
use ef_bevy_table_3d::{
    Card3dEntity, Card3dFaceSpec, CommanderCameraRig, HeroRigController, RuntimeTimeStep,
    SPELL_STACK_ANCHOR, SPELL_STACK_MAX_VISIBLE_SLOTS, SPELL_STACK_STAGGER_X,
    SPELL_STACK_STAGGER_Z, SPELL_STACK_STEP_HEIGHT, SwarmClusterTransform, default_seat_anchor,
};
use ef_commander_live_session::{CardView, RedactedTableSnapshot};
use ef_mtg_rules::{CardKind, Color as ManaColor, CommanderStatus, ObjectId, PlayerId};
use ef_procedural_card_art::CardFaceRasterInput;
use ef_render_viewport_plan::PlatformRenderTarget;

use crate::adapter::format_mana_cost;

use crate::desktop_hub::{DesktopHubTab, DesktopModeHubResource};
use crate::g76_ux::G76UxResource;
use crate::plugin::ArenaGuiSessionResource;
use crate::ui::{ArenaUiRoot, COLOR_BG_GLASS_MODAL};

/// Tracks entities spawned by [`sync_tabletop_3d_from_session`] so cards cleanly
/// despawn and reposition without duplicating or leaking ECS entities.
#[derive(Resource, Debug, Default)]
pub struct Tabletop3dSyncIndex {
    /// Live ECS entities keyed by rules `ObjectId` value.
    pub entities_by_object: BTreeMap<u64, Entity>,
    /// World coordinates of every synced 3D card slab keyed by `ObjectId` value.
    pub positions_by_object: BTreeMap<u64, [f32; 3]>,
}

/// Bevy plugin mounting the real 3D PBR Commander arena battlefield behind the HUD.
#[derive(Debug, Default, Clone, Copy)]
pub struct ArenaTabletop3dBridgePlugin;

impl Plugin for ArenaTabletop3dBridgePlugin {
    fn build(&self, app: &mut App) {
        let renderer = EfRendererPlugin::for_target(
            PlatformRenderTarget::DesktopHardwareRt,
            HardwareExecutionLabel::DesktopRtGpu,
        );
        let scene = Table3dSceneConfig {
            spawn_demo_arcs: false,
            enable_picking_observers: true,
            card_tilt_radians: 0.12,
            arc_segments: 28,
            ..Table3dSceneConfig::default()
        };

        app.insert_resource(ClearColor(Color::srgb(0.035, 0.055, 0.10)))
            .init_resource::<Tabletop3dSyncIndex>()
            .add_plugins(EfRenderer3dPbrPlugin { renderer, scene })
            .add_systems(
                Startup,
                (
                    configure_commander_overview_camera,
                    setup_arena_studio_fill_lighting,
                ),
            )
            .add_systems(Update, sync_tabletop_3d_from_session);
    }
}

fn setup_arena_studio_fill_lighting(mut commands: Commands) {
    // Soft overhead arena dome fill so the procedural PBR stone/felt texture,
    // golden tactical rings, metallic dividers, and 3D deck towers read crisply
    // under ACES tonemapping without crushing shadows.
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

fn configure_commander_overview_camera(mut rig: ResMut<CommanderCameraRig>) {
    // Wide heroic MTG Arena perspective framing all 4 Commander seats, 12 zone towers,
    // hovering holo prisms, and soaring combat/targeting Bezier arcs.
    rig.viewport_mode = TableViewportMode::CommanderAdaptiveSeats;
    rig.focus_target = CameraFocusTarget::Overview;
    rig.current_eye = [0.0, 9.8, 12.6];
    rig.target_eye = [0.0, 9.8, 12.6];
    rig.current_look_at = [0.0, 0.15, -0.35];
    rig.target_look_at = [0.0, 0.15, -0.35];
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
struct CardSlabFlags(u8);

impl CardSlabFlags {
    const TAPPED: u8 = 1 << 0;
    const PLAYABLE: u8 = 1 << 1;
    const AUTO_TAP_LAND: u8 = 1 << 2;
    const COMMANDER: u8 = 1 << 3;

    #[must_use]
    const fn empty() -> Self {
        Self(0)
    }

    #[must_use]
    const fn with(self, flag: u8, enabled: bool) -> Self {
        if enabled {
            Self(self.0 | flag)
        } else {
            Self(self.0 & !flag)
        }
    }

    #[must_use]
    const fn contains(self, flag: u8) -> bool {
        (self.0 & flag) != 0
    }

    #[must_use]
    const fn is_tapped(self) -> bool {
        self.contains(Self::TAPPED)
    }

    #[must_use]
    const fn is_playable(self) -> bool {
        self.contains(Self::PLAYABLE)
    }

    #[must_use]
    const fn is_auto_tap_land(self) -> bool {
        self.contains(Self::AUTO_TAP_LAND)
    }

    #[must_use]
    const fn is_commander(self) -> bool {
        self.contains(Self::COMMANDER)
    }
}

struct DesiredCardSlab {
    object_id: ObjectId,
    cluster_id: u64,
    pos: [f32; 3],
    flags: CardSlabFlags,
    elevation: f32,
    face_spec: CardFaceRasterInput,
}

fn color_identity_from_card(card: &CardView) -> String {
    let mut letters = String::new();
    let push_color = |buf: &mut String, color: ManaColor| {
        let ch = match color {
            ManaColor::White => 'W',
            ManaColor::Blue => 'U',
            ManaColor::Black => 'B',
            ManaColor::Red => 'R',
            ManaColor::Green => 'G',
        };
        if !buf.contains(ch) {
            buf.push(ch);
        }
    };
    for color in card.mana_cost.color_identity().colors() {
        push_color(&mut letters, color);
    }
    for &color in &card.mana_production {
        push_color(&mut letters, color);
    }
    if letters.is_empty() {
        letters.push('C');
    }
    letters
}

fn typeline_from_card(card: &CardView, is_commander: bool) -> String {
    let base = match card.kind {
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
    } else if card.kind == CardKind::Land
        && matches!(
            card.name.as_str(),
            "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
        )
    {
        format!("Basic Land - {}", card.name)
    } else {
        base.to_owned()
    }
}

fn infer_hsr_path_from_name(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("preservation")
        || lower.contains("gepard")
        || lower.contains("belobog")
        || lower.contains("march 7th")
    {
        Some("Preservation")
    } else if lower.contains("hunt") || lower.contains("dan heng") || lower.contains("topaz") {
        Some("Hunt")
    } else if lower.contains("erudition")
        || lower.contains("himeko")
        || lower.contains("jing yuan")
        || lower.contains("herta")
    {
        Some("Erudition")
    } else if lower.contains("harmony")
        || lower.contains("bronya")
        || lower.contains("robin")
        || lower.contains("sunday")
    {
        Some("Harmony")
    } else if lower.contains("nihility")
        || lower.contains("kafka")
        || lower.contains("welt")
        || lower.contains("acheron")
        || lower.contains("silver wolf")
    {
        Some("Nihility")
    } else if lower.contains("abundance")
        || lower.contains("natasha")
        || lower.contains("luocha")
        || lower.contains("bailu")
    {
        Some("Abundance")
    } else if lower.contains("destruction")
        || lower.contains("stelle")
        || lower.contains("firefly")
        || lower.contains("blade")
    {
        Some("Destruction")
    } else if lower.contains("remembrance")
        || lower.contains("black swan")
        || lower.contains("castorice")
    {
        Some("Remembrance")
    } else if lower.contains("trailblaze") || lower.contains("astral express") {
        Some("Trailblaze")
    } else {
        None
    }
}

fn face_spec_from_card(card: &CardView, is_commander: bool) -> CardFaceRasterInput {
    CardFaceRasterInput {
        name: card.name.clone(),
        typeline: typeline_from_card(card, is_commander),
        color_identity: color_identity_from_card(card),
        mana_cost: format_mana_cost(&card.mana_cost),
        hsr_path: infer_hsr_path_from_name(&card.name).map(str::to_owned),
        power_toughness: card.power_toughness,
        is_foil: is_commander,
        is_commander,
        is_legendary: is_commander,
    }
}

fn showcase_face_spec(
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

fn layout_seat_cards(
    seat_index: u8,
    battlefield: &[CardView],
    command_zone: &[CardView],
    playable_ids: &BTreeSet<u64>,
    auto_tap_ids: &BTreeSet<u64>,
    out: &mut Vec<DesiredCardSlab>,
) {
    let mut non_lands: Vec<&CardView> = Vec::new();
    let mut lands: Vec<&CardView> = Vec::new();
    for card in battlefield {
        if card.kind == CardKind::Land {
            lands.push(card);
        } else {
            non_lands.push(card);
        }
    }

    let push_row = |cards: &[&CardView],
                    origin: Vec3,
                    axis: Vec3,
                    spacing: f32,
                    out: &mut Vec<DesiredCardSlab>| {
        if cards.is_empty() {
            return;
        }
        let max_shown = cards.len().min(7);
        let center_offset = ((max_shown as f32) - 1.0) * 0.5;
        for (idx, card) in cards.iter().take(max_shown).enumerate() {
            let offset = (idx as f32 - center_offset) * spacing;
            let pos = origin + axis * offset;
            let is_cmdr = matches!(card.commander_status, CommanderStatus::Commander);
            out.push(DesiredCardSlab {
                object_id: card.object_id,
                cluster_id: card.object_id.0,
                pos: [pos.x, pos.y, pos.z],
                flags: CardSlabFlags::empty()
                    .with(CardSlabFlags::TAPPED, card.tapped)
                    .with(
                        CardSlabFlags::PLAYABLE,
                        playable_ids.contains(&card.object_id.0) || is_cmdr,
                    )
                    .with(
                        CardSlabFlags::AUTO_TAP_LAND,
                        auto_tap_ids.contains(&card.object_id.0),
                    )
                    .with(CardSlabFlags::COMMANDER, is_cmdr),
                elevation: if is_cmdr { 0.85 } else { 0.25 },
                face_spec: face_spec_from_card(card, is_cmdr),
            });
        }
    };

    match seat_index % 4 {
        0 => {
            // Local player (front/bottom edge): creatures closer to center, lands clearly above hand dock.
            push_row(&non_lands, Vec3::new(0.0, 0.0, 1.85), Vec3::X, 1.28, out);
            push_row(&lands, Vec3::new(0.0, 0.0, 3.25), Vec3::X, 1.18, out);
        }
        1 => {
            // Left opponent lane.
            push_row(&non_lands, Vec3::new(-4.1, 0.0, -1.2), Vec3::Z, 1.35, out);
            push_row(&lands, Vec3::new(-5.5, 0.0, -1.2), Vec3::Z, 1.25, out);
        }
        2 => {
            // Top/across opponent lane.
            push_row(&non_lands, Vec3::new(0.0, 0.0, -2.55), Vec3::X, 1.28, out);
            push_row(&lands, Vec3::new(0.0, 0.0, -4.15), Vec3::X, 1.18, out);
        }
        _ => {
            // Right opponent lane.
            push_row(&non_lands, Vec3::new(4.1, 0.0, -1.2), Vec3::Z, 1.35, out);
            push_row(&lands, Vec3::new(5.5, 0.0, -1.2), Vec3::Z, 1.25, out);
        }
    }

    // Place resting Command Zone commanders prominently near each seat's gilded pedestal.
    let anchor = Vec3::from_array(default_seat_anchor(PlayerId(u32::from(seat_index)), true));
    let side = if anchor.x < 0.0 { 1.0 } else { -1.0 };
    for (idx, cmdr) in command_zone.iter().take(2).enumerate() {
        let pedestal = anchor + Vec3::new(-side * 2.55, 0.20 + (idx as f32) * 0.08, 0.75);
        out.push(DesiredCardSlab {
            object_id: cmdr.object_id,
            cluster_id: cmdr.object_id.0,
            pos: [pedestal.x, pedestal.y, pedestal.z],
            flags: CardSlabFlags::empty()
                .with(CardSlabFlags::PLAYABLE, true)
                .with(CardSlabFlags::COMMANDER, true),
            elevation: 1.0,
            face_spec: face_spec_from_card(cmdr, true),
        });
    }
}

fn collect_playable_object_ids(session: &ArenaGuiSessionResource) -> BTreeSet<u64> {
    let mut ids = BTreeSet::new();
    let Some(table) = session.gui.table.as_ref() else {
        return ids;
    };
    for card in &table.local_player.battlefield {
        if matches!(
            card.legality,
            LegalityStatus::Playable
                | LegalityStatus::PlayableWithMana
                | LegalityStatus::CommanderCastable
                | LegalityStatus::LegalAttacker
                | LegalityStatus::LegalBlocker
                | LegalityStatus::ValidTarget
        ) {
            ids.insert(card.object_id);
        }
    }
    for card in &table.local_player.commanders {
        if card.is_glow_playable() {
            ids.insert(card.object_id);
        }
    }
    ids
}

/// Sanity cap on simultaneous live stack target arcs emitted per frame.
pub const MAX_LIVE_STACK_TARGET_ARCS: usize = 64;

fn stack_slot_position(top_down_index: usize, total_items: usize) -> [f32; 3] {
    let visible_len = total_items.min(SPELL_STACK_MAX_VISIBLE_SLOTS);
    let slot_idx = visible_len
        .saturating_sub(1)
        .saturating_sub(top_down_index.min(visible_len.saturating_sub(1)));
    let fx = slot_idx as f32;
    [
        SPELL_STACK_ANCHOR[0] + fx * SPELL_STACK_STAGGER_X,
        SPELL_STACK_ANCHOR[1] + fx * SPELL_STACK_STEP_HEIGHT,
        SPELL_STACK_ANCHOR[2] + fx * SPELL_STACK_STAGGER_Z,
    ]
}

/// Builds strict MTG Arena live 3D arcs from the active snapshot and targeting state.
///
/// Never injects canned demo arcs: returns an empty `Vec` whenever `arrows_enabled` is
/// `false` or the live tabletop has no attackers, blockers, stack targets, or active
/// hovered/selected target.
#[must_use]
pub fn build_live_arcs(
    snap: &RedactedTableSnapshot,
    positions: &BTreeMap<u64, [f32; 3]>,
    target_mode: &TargetMode,
    hovered_card_id: Option<u64>,
    arrows_enabled: bool,
) -> Vec<BattlefieldTargetingArc> {
    if !arrows_enabled {
        return Vec::new();
    }
    let mut arcs = Vec::new();

    // Real combat attacker arcs from live snapshot.
    for atk in &snap.combat.attackers {
        let source = positions
            .get(&atk.attacker.0)
            .copied()
            .unwrap_or([0.0, 0.25, 2.0]);
        let anchor = default_seat_anchor(atk.defender, true);
        let target = [anchor[0], 0.35, anchor[2]];
        arcs.push(BattlefieldTargetingArc {
            source: [source[0], source[1] + 0.22, source[2]],
            target,
            kind: TargetingArcKind::Attack,
        });
    }

    // Real blocker intercept arcs.
    for blk in &snap.combat.blockers {
        let source = positions
            .get(&blk.blocker.0)
            .copied()
            .unwrap_or([0.0, 0.25, -2.0]);
        let target = positions
            .get(&blk.attacker.0)
            .copied()
            .unwrap_or([0.0, 0.25, 1.5]);
        arcs.push(BattlefieldTargetingArc {
            source: [source[0], source[1] + 0.22, source[2]],
            target: [target[0], target[1] + 0.22, target[2]],
            kind: TargetingArcKind::Block,
        });
    }

    // Active target-selection mode: emit at most 1 aiming arc to the hovered or
    // most recently selected target (legal target rings highlight all legal choices).
    if let TargetMode::Selecting(ctx) = target_mode {
        let active_target = hovered_card_id
            .filter(|id| ctx.valid_target_ids.contains(id))
            .or_else(|| ctx.selected_target_ids.last().copied());
        if let Some(target_id) = active_target
            && let Some(&dst) = positions.get(&target_id)
        {
            let origin = positions
                .get(&ctx.source_object_id)
                .copied()
                .unwrap_or([0.0, 0.35, 3.6]);
            arcs.push(BattlefieldTargetingArc {
                source: [origin[0], origin[1] + 0.3, origin[2]],
                target: [dst[0], dst[1] + 0.25, dst[2]],
                kind: TargetingArcKind::Target,
            });
        }
    }

    // Stack spell resolution arcs anchored to the exact 3D Spell Stack Tower slots.
    let stack_len = snap.stack_top_to_bottom.len();
    for (idx, item) in snap.stack_top_to_bottom.iter().enumerate() {
        if arcs.len() >= MAX_LIVE_STACK_TARGET_ARCS {
            break;
        }
        let source = stack_slot_position(idx, stack_len);
        for tgt in &item.targets {
            if arcs.len() >= MAX_LIVE_STACK_TARGET_ARCS {
                break;
            }
            let dst = match tgt {
                ef_mtg_rules::ActionTarget::Permanent(id) => {
                    positions.get(&id.0).copied().unwrap_or([0.0, 0.3, -2.6])
                }
                ef_mtg_rules::ActionTarget::Player(pid) => {
                    let a = default_seat_anchor(*pid, true);
                    [a[0], 0.35, a[2]]
                }
                ef_mtg_rules::ActionTarget::StackItem(stack_idx) => {
                    if *stack_idx < stack_len {
                        let top_down = stack_len.saturating_sub(1).saturating_sub(*stack_idx);
                        stack_slot_position(top_down, stack_len)
                    } else {
                        SPELL_STACK_ANCHOR
                    }
                }
            };
            arcs.push(BattlefieldTargetingArc {
                source,
                target: [dst[0], dst[1] + 0.25, dst[2]],
                kind: TargetingArcKind::Spell,
            });
        }
    }

    arcs
}

type CommanderFacePreset = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    (i32, i32),
);

fn spawn_showcase_demo_slabs() -> Vec<DesiredCardSlab> {
    // Rich visual showcase slabs shown on menus/lobby before a match starts.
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
        slabs.push(DesiredCardSlab {
            object_id: ObjectId(900_000 + u64::from(seat)),
            cluster_id: 900_000 + u64::from(seat),
            pos: [cmdr_pos.x, cmdr_pos.y, cmdr_pos.z],
            flags: CardSlabFlags::empty()
                .with(CardSlabFlags::PLAYABLE, true)
                .with(CardSlabFlags::COMMANDER, true),
            elevation: 1.0,
            face_spec: showcase_face_spec(name, typeline, ci, mana, Some(path), Some(pt), true),
        });
    }
    for (i, x) in [-2.2_f32, -0.75, 0.75, 2.2].iter().enumerate() {
        let face_spec = match i {
            0 => showcase_face_spec("Plains", "Basic Land - Plains", "W", "", None, None, false),
            1 => showcase_face_spec("Island", "Basic Land - Island", "U", "", None, None, false),
            2 => showcase_face_spec(
                "Dan Heng, Cloud Piercer",
                "Legendary Creature - Scout",
                "UG",
                "{1}{U}{G}",
                Some("Hunt"),
                Some((3, 3)),
                true,
            ),
            _ => showcase_face_spec(
                "Command Tower",
                "Land",
                "WUBRG",
                "",
                Some("Trailblaze"),
                None,
                false,
            ),
        };
        slabs.push(DesiredCardSlab {
            object_id: ObjectId(900_100 + i as u64),
            cluster_id: 900_100 + i as u64,
            pos: [*x, 0.0, 2.1],
            flags: CardSlabFlags::empty()
                .with(CardSlabFlags::TAPPED, i == 1)
                .with(CardSlabFlags::PLAYABLE, i == 2)
                .with(CardSlabFlags::AUTO_TAP_LAND, i == 0 || i == 3)
                .with(CardSlabFlags::COMMANDER, i == 2),
            elevation: if i == 2 { 0.85 } else { 0.2 },
            face_spec,
        });
    }
    for (i, x) in [-1.6_f32, 0.0, 1.6].iter().enumerate() {
        let face_spec = match i {
            0 => showcase_face_spec("Swamp", "Basic Land - Swamp", "B", "", None, None, false),
            1 => showcase_face_spec(
                "Welt, Gravity Architect",
                "Legendary Creature - Wizard",
                "UB",
                "{2}{U}{B}",
                Some("Nihility"),
                Some((4, 3)),
                true,
            ),
            _ => showcase_face_spec(
                "Sol Ring",
                "Artifact",
                "C",
                "{1}",
                Some("Preservation"),
                None,
                false,
            ),
        };
        slabs.push(DesiredCardSlab {
            object_id: ObjectId(900_200 + i as u64),
            cluster_id: 900_200 + i as u64,
            pos: [*x, 0.0, -2.5],
            flags: CardSlabFlags::empty()
                .with(CardSlabFlags::TAPPED, i == 0)
                .with(CardSlabFlags::PLAYABLE, i == 1)
                .with(CardSlabFlags::COMMANDER, i == 1),
            elevation: if i == 1 { 0.85 } else { 0.2 },
            face_spec,
        });
    }
    slabs
}

fn sanitize_dt_secs(raw_dt: f32) -> f32 {
    if raw_dt.is_finite() {
        raw_dt.clamp(1.0 / 240.0, 0.05)
    } else {
        1.0 / 60.0
    }
}

fn sanitize_slab_pos(pos: [f32; 3]) -> [f32; 3] {
    [
        if pos[0].is_finite() { pos[0] } else { 0.0 },
        if pos[1].is_finite() { pos[1] } else { 0.0 },
        if pos[2].is_finite() { pos[2] } else { 0.0 },
    ]
}

fn sanitize_elevation(elevation: f32) -> f32 {
    if elevation.is_finite() {
        elevation
    } else {
        0.0
    }
}

/// Synchronizes live `ArenaGuiSessionResource` match state into the 3D PBR Commander tabletop
/// and keeps `ArenaUiRoot` transparent during unobstructed `LiveTabletop` gameplay.
#[allow(clippy::too_many_arguments)]
pub fn sync_tabletop_3d_from_session(
    mut commands: Commands,
    time: Option<Res<Time>>,
    mut time_step: ResMut<RuntimeTimeStep>,
    session: Res<ArenaGuiSessionResource>,
    hub: Res<DesktopModeHubResource>,
    mut g76: ResMut<G76UxResource>,
    mut zone_towers: ResMut<Table3dZoneTowers>,
    mut arc_queue: ResMut<Table3dTargetingArcQueue>,
    mut sync_index: ResMut<Tabletop3dSyncIndex>,
    mut existing_cards: Query<(
        &mut Card3dEntity,
        &mut SwarmClusterTransform,
        Option<&mut Card3dMesh>,
        Option<&mut Card3dFaceSpec>,
    )>,
    mut root_bg: Query<&mut BackgroundColor, With<ArenaUiRoot>>,
    cam3d_query: Query<(Entity, Option<&Tonemapping>), With<Tabletop3dCamera>>,
) {
    // Replace default TonyMcMapFace (which needs `tonemapping_luts` ktx2 feature and
    // otherwise renders a magenta placeholder LUT) with built-in shader AcesFitted.
    for (cam_entity, tm) in &cam3d_query {
        if tm != Some(&Tonemapping::AcesFitted) {
            commands.entity(cam_entity).insert(Tonemapping::AcesFitted);
        }
    }

    if let Some(time) = time {
        time_step.dt_secs = sanitize_dt_secs(time.delta_secs());
    }

    // Make root HUD completely transparent on active LiveTabletop with no blocking Hub overlay!
    let clear_table_view =
        session.gui.screen == ArenaScreen::LiveTabletop && hub.active_tab == DesktopHubTab::None;
    for mut bg in &mut root_bg {
        bg.0 = if clear_table_view {
            Color::NONE
        } else {
            COLOR_BG_GLASS_MODAL
        };
    }

    let mut desired = Vec::new();
    if let Some(snap) = session.last_snapshot.as_ref() {
        let playable_ids = collect_playable_object_ids(&session);
        let auto_tap_ids: BTreeSet<u64> = hub.auto_tap_highlight_ids.iter().copied().collect();

        for (idx, seat) in snap.seats.iter().take(4).enumerate() {
            zone_towers.seats[idx] = SeatZoneCounts {
                library: u32::try_from(seat.library_count).unwrap_or(u32::MAX),
                graveyard: u32::try_from(seat.graveyard_count).unwrap_or(u32::MAX),
                command_zone: u32::try_from(seat.command_zone.len()).unwrap_or(u32::MAX),
            };
            layout_seat_cards(
                u8::try_from(idx).unwrap_or(0),
                &seat.battlefield,
                &seat.command_zone,
                &playable_ids,
                &auto_tap_ids,
                &mut desired,
            );
        }

        // Also seed a non-overlapping center preview on early turns when the table is still sparse
        // so the 3D battlefield immediately shows tactile cards, tapped states, halos, and prisms.
        if desired.len() <= 6 {
            let demo_slabs = spawn_showcase_demo_slabs();
            for slab in demo_slabs.into_iter().skip(4) {
                let overlaps = desired.iter().any(|existing| {
                    let dx = existing.pos[0] - slab.pos[0];
                    let dz = existing.pos[2] - slab.pos[2];
                    (dx * dx + dz * dz) < 1.35 * 1.35
                });
                if !overlaps {
                    desired.push(slab);
                }
            }
        }
    } else {
        desired = spawn_showcase_demo_slabs();
    }

    let mut seen_ids = BTreeSet::new();
    sync_index.positions_by_object.clear();

    for slab in &desired {
        let key = slab.object_id.0;
        let safe_pos = sanitize_slab_pos(slab.pos);
        let safe_elevation = sanitize_elevation(slab.elevation);
        seen_ids.insert(key);
        sync_index.positions_by_object.insert(key, safe_pos);

        if let Some(&entity) = sync_index.entities_by_object.get(&key)
            && let Ok((mut card, mut swarm, card_mesh_opt, face_spec_opt)) =
                existing_cards.get_mut(entity)
        {
            let is_commander = slab.flags.is_commander();
            card.object_id = slab.object_id;
            card.cluster_id = slab.cluster_id;
            card.lod_tier = if is_commander {
                ModelLodTier::Hero3dFull
            } else {
                ModelLodTier::TacticalCardSlab
            };
            swarm.current_pos = safe_pos;
            swarm.target_pos = safe_pos;
            swarm.current_elevation = safe_elevation;
            swarm.target_elevation = safe_elevation;
            if let Some(mut mesh) = card_mesh_opt {
                mesh.is_tapped = slab.flags.is_tapped();
                mesh.is_playable = slab.flags.is_playable();
                mesh.is_auto_tap_land = slab.flags.is_auto_tap_land();
                mesh.role = if is_commander {
                    Card3dRole::Commander
                } else {
                    Card3dRole::Standard
                };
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
        } else {
            let is_commander = slab.flags.is_commander();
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
                    Card3dFaceSpec::new(slab.face_spec.clone()),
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
                        current_pos: safe_pos,
                        target_pos: safe_pos,
                        current_elevation: safe_elevation,
                        target_elevation: safe_elevation,
                        current_opacity: 1.0,
                        target_opacity: 1.0,
                        split_anim_progress: 1.0,
                    },
                    Transform::from_xyz(safe_pos[0], safe_pos[1], safe_pos[2]),
                ))
                .id();
            sync_index.entities_by_object.insert(key, entity);
        }
    }

    // Despawn removed card slabs cleanly.
    let stale_keys: Vec<u64> = sync_index
        .entities_by_object
        .keys()
        .copied()
        .filter(|id| !seen_ids.contains(id))
        .collect();
    for key in stale_keys {
        if let Some(entity) = sync_index.entities_by_object.remove(&key) {
            commands.entity(entity).despawn();
        }
    }

    // Synchronize soaring 3D Bezier arcs via bevy_gizmos and 2D targeting overlay.
    let hovered_card_id = session.gui.inspector.hovered_card_id;
    if session.gui.screen == ArenaScreen::LiveTabletop {
        if let Some(snap) = session.last_snapshot.as_ref() {
            arc_queue.arcs = build_live_arcs(
                snap,
                &sync_index.positions_by_object,
                &session.gui.target_mode,
                hovered_card_id,
                g76.arrows_enabled,
            );
            g76.sync_live_targeting_overlay(snap, &session.gui.target_mode, hovered_card_id);
        } else {
            arc_queue.arcs.clear();
            g76.clear_live_targeting_overlay();
        }
    } else if let Some(snap) = session.last_snapshot.as_ref() {
        arc_queue.arcs = build_live_arcs(
            snap,
            &sync_index.positions_by_object,
            &session.gui.target_mode,
            hovered_card_id,
            g76.arrows_enabled,
        );
    } else {
        arc_queue.arcs = default_commander_demo_arcs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ef_procedural_card_art::{CardLayoutMotif, infer_layout_motif};

    #[test]
    fn card_slab_flags_toggle_independently() {
        let empty = CardSlabFlags::empty();
        assert!(!empty.is_tapped());
        assert!(!empty.is_playable());
        assert!(!empty.is_auto_tap_land());
        assert!(!empty.is_commander());

        let flags = empty
            .with(CardSlabFlags::TAPPED, true)
            .with(CardSlabFlags::COMMANDER, true)
            .with(CardSlabFlags::AUTO_TAP_LAND, true)
            .with(CardSlabFlags::AUTO_TAP_LAND, false);
        assert!(flags.is_tapped());
        assert!(!flags.is_playable());
        assert!(!flags.is_auto_tap_land());
        assert!(flags.is_commander());

        let playable = flags.with(CardSlabFlags::PLAYABLE, true);
        assert!(playable.is_playable());
        assert!(playable.is_tapped());
        assert!(playable.is_commander());
    }

    #[test]
    fn infer_hsr_path_and_layout_motifs_populate_cleanly() {
        assert_eq!(
            infer_hsr_path_from_name("Kafka, Stellaron Whisper"),
            Some("Nihility")
        );
        assert_eq!(
            infer_hsr_path_from_name("Gepard, Shield of Belobog"),
            Some("Preservation")
        );
        assert_eq!(
            infer_hsr_path_from_name("Dan Heng, Cloud Piercer"),
            Some("Hunt")
        );
        assert_eq!(
            infer_hsr_path_from_name("Himeko, Astral Navigator"),
            Some("Erudition")
        );
        assert_eq!(infer_hsr_path_from_name("Plains"), None);

        let artifact = showcase_face_spec("Sol Ring", "Artifact", "C", "{1}", None, None, false);
        assert_eq!(infer_layout_motif(&artifact), CardLayoutMotif::Artifact);

        let pw = showcase_face_spec(
            "Welt, Planeswalker",
            "Legendary Planeswalker - Welt",
            "UB",
            "{2}{U}{B}",
            Some("Nihility"),
            None,
            true,
        );
        assert_eq!(infer_layout_motif(&pw), CardLayoutMotif::Planeswalker);

        let saga = showcase_face_spec(
            "Fall of the Swarm",
            "Enchantment - Saga",
            "BG",
            "{2}{B}{G}",
            Some("Destruction"),
            None,
            false,
        );
        assert_eq!(infer_layout_motif(&saga), CardLayoutMotif::Saga);

        let dfc_front = showcase_face_spec(
            "Firefly // SAM",
            "Legendary Creature - Pilot",
            "RW",
            "{2}{R}{W}",
            Some("Destruction"),
            Some((3, 3)),
            true,
        );
        assert_eq!(
            infer_layout_motif(&dfc_front),
            CardLayoutMotif::DoubleFacedFront
        );
    }

    #[test]
    fn sanitize_dt_secs_and_slab_pos_reject_non_finite() {
        assert_eq!(sanitize_dt_secs(f32::NAN), 1.0 / 60.0);
        assert_eq!(sanitize_dt_secs(f32::INFINITY), 1.0 / 60.0);
        assert_eq!(sanitize_dt_secs(f32::NEG_INFINITY), 1.0 / 60.0);
        assert_eq!(sanitize_dt_secs(0.0), 1.0 / 240.0);
        assert_eq!(sanitize_dt_secs(-1.0), 1.0 / 240.0);
        assert_eq!(sanitize_dt_secs(10.0), 0.05);
        assert_eq!(sanitize_dt_secs(1.0 / 60.0), 1.0 / 60.0);

        assert_eq!(
            sanitize_slab_pos([f32::NAN, 1.5, f32::NEG_INFINITY]),
            [0.0, 1.5, 0.0]
        );
        assert_eq!(sanitize_slab_pos([2.0, 0.25, -3.5]), [2.0, 0.25, -3.5]);
        assert_eq!(sanitize_elevation(f32::NAN), 0.0);
        assert_eq!(sanitize_elevation(f32::INFINITY), 0.0);
        assert_eq!(sanitize_elevation(0.85), 0.85);
    }

    fn empty_snapshot() -> RedactedTableSnapshot {
        RedactedTableSnapshot {
            viewer: PlayerId(0),
            session_phase: ef_commander_live_session::SessionPhase::ActiveGame,
            turn_number: 1,
            phase: ef_mtg_rules::Phase::PrecombatMain,
            active_player: PlayerId(0),
            priority_player: Some(PlayerId(0)),
            winner: None,
            viewer_hand: Vec::new(),
            viewer_library_count: 93,
            seats: Vec::new(),
            stack_top_to_bottom: Vec::new(),
            exile_zone: Vec::new(),
            combat: ef_commander_live_session::CombatView::default(),
            commander_damage_matrix: BTreeMap::new(),
            commander_damage_entries: Vec::new(),
            legal_actions: Vec::new(),
            recent_log: Vec::new(),
            recent_emotes: Vec::new(),
            replay_digest: 0,
        }
    }

    #[test]
    fn live_arcs_empty_tabletop_emits_zero_arrows_even_when_enabled() {
        let snap = empty_snapshot();
        let positions = BTreeMap::new();
        assert!(build_live_arcs(&snap, &positions, &TargetMode::Inactive, None, true).is_empty());
        assert!(build_live_arcs(&snap, &positions, &TargetMode::Inactive, None, false).is_empty());
    }

    #[test]
    fn live_arcs_emit_exact_attack_block_stack_and_single_target() {
        let mut snap = empty_snapshot();
        snap.combat
            .attackers
            .push(ef_mtg_rules::AttackerDeclaration {
                attacker: ObjectId(10),
                defender: PlayerId(2),
            });
        snap.combat.blockers.push(ef_mtg_rules::BlockerDeclaration {
            blocker: ObjectId(20),
            attacker: ObjectId(10),
        });
        snap.stack_top_to_bottom
            .push(ef_commander_live_session::StackItemView {
                stack_item_id: ObjectId(30),
                source_object_id: ObjectId(30),
                name: "Lightning Bolt".to_owned(),
                controller: PlayerId(0),
                is_spell: true,
                targets: vec![
                    ef_mtg_rules::ActionTarget::Permanent(ObjectId(40)),
                    ef_mtg_rules::ActionTarget::Player(PlayerId(1)),
                    ef_mtg_rules::ActionTarget::Permanent(ObjectId(41)),
                ],
                effect_label: "Deal 3".to_owned(),
            });
        let mut positions = BTreeMap::new();
        positions.insert(10, [1.0, 0.25, 2.0]);
        positions.insert(20, [1.5, 0.25, -2.0]);
        positions.insert(40, [-1.0, 0.25, -2.5]);
        positions.insert(41, [2.0, 0.25, -2.5]);
        positions.insert(50, [0.0, 0.25, 3.0]);

        let selecting = TargetMode::Selecting(ef_arena_gui_state::TargetSelectionContext {
            source_object_id: 50,
            source_name: "Ping".to_owned(),
            prompt: "Choose target".to_owned(),
            valid_target_ids: vec![40, 41],
            required_targets: 1,
            selected_target_ids: Vec::new(),
            origin: ef_arena_gui_state::TargetOrigin::HandSpell,
        });

        // No hover or selection -> 0 Target aiming arcs (never sprays multiple).
        let unhovered = build_live_arcs(&snap, &positions, &selecting, None, true);
        assert_eq!(
            unhovered
                .iter()
                .filter(|a| a.kind == TargetingArcKind::Target)
                .count(),
            0
        );
        assert_eq!(
            unhovered
                .iter()
                .filter(|a| a.kind == TargetingArcKind::Attack)
                .count(),
            1
        );
        assert_eq!(
            unhovered
                .iter()
                .filter(|a| a.kind == TargetingArcKind::Block)
                .count(),
            1
        );
        // All 3 stack targets emitted from the exact Spell Stack Tower slot.
        let spell_arcs: Vec<_> = unhovered
            .iter()
            .filter(|a| a.kind == TargetingArcKind::Spell)
            .collect();
        assert_eq!(spell_arcs.len(), 3);
        assert_eq!(spell_arcs[0].source, SPELL_STACK_ANCHOR);

        // Hovered legal target -> exactly 1 aiming Target arc.
        let hovered = build_live_arcs(&snap, &positions, &selecting, Some(41), true);
        let target_arcs: Vec<_> = hovered
            .iter()
            .filter(|a| a.kind == TargetingArcKind::Target)
            .collect();
        assert_eq!(target_arcs.len(), 1);
        assert_eq!(target_arcs[0].target, [2.0, 0.5, -2.5]);

        // Disabled arrows -> always empty.
        assert!(build_live_arcs(&snap, &positions, &selecting, Some(41), false).is_empty());
    }
}
