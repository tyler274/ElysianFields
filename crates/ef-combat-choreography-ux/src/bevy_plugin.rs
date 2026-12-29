//! Opt-in Bevy `0.20.1` plugin driving `bevy_gizmos` combat arrows and
//! `bevy_animation`-aware lunge, attack, and block choreography over [`CombatUxController`].

use bevy::animation::AnimationPlayer;
use bevy::app::{App, FixedUpdate, Plugin, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::schedule::common_conditions::resource_exists;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::gizmos::prelude::Gizmos;
use bevy::math::Vec3;
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;

use crate::arrows::{ArrowColor, CombatArrowDescriptor, sample_quadratic_bezier_bps};
use crate::controller::CombatUxController;
use crate::predictor::CombatPrediction;
use crate::types::{AttackTarget, ViewportPoint};

/// Number of line segments used to draw each quadratic Bezier combat arrow gizmo.
pub const COMBAT_ARROW_GIZMO_SEGMENTS: usize = 12;

/// Semantic choreography clip role synchronized with a creature's [`AnimationPlayer`] rig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CombatLungeKind {
    /// Resting idle stance.
    #[default]
    Idle,
    /// Forward attack lunge toward target.
    AttackLunge,
    /// Defensive brace / intercept lunge for blockers.
    BlockBrace,
    /// Impact recoil knockback.
    HitRecoil,
}

impl CombatLungeKind {
    /// Default choreography duration in milliseconds.
    #[must_use]
    pub const fn default_duration_ms(self) -> u64 {
        match self {
            Self::Idle => 0,
            Self::AttackLunge => 320,
            Self::BlockBrace => 240,
            Self::HitRecoil => 180,
        }
    }

    /// Canonical animation clip name bound to Bevy `AnimationPlayer` rigs.
    #[must_use]
    pub const fn clip_name(self) -> &'static str {
        match self {
            Self::Idle => "combat_idle",
            Self::AttackLunge => "combat_attack_lunge",
            Self::BlockBrace => "combat_block_brace",
            Self::HitRecoil => "combat_hit_recoil",
        }
    }
}

/// ECS component binding a creature entity to [`CombatUxController`] snapshots.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct CombatCreatureEntity {
    /// Logical creature identifier matching [`crate::types::CombatCreature::id`].
    pub creature_id: String,
    /// Base tabletop anchor translation in world space.
    pub base_x_mm: i32,
    /// Base tabletop Z translation in world space.
    pub base_z_mm: i32,
}

/// ECS component driving deterministic lunge/attack/block displacement and
/// `bevy_animation` clip metadata on a creature entity.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct CombatLungeRig {
    /// Active choreography clip role.
    pub kind: CombatLungeKind,
    /// Active animation clip name (`bevy_animation` bridge).
    pub active_clip_name: String,
    /// Normalized progress in `0.0..=1.0`.
    pub progress: f32,
    /// Remaining duration in milliseconds.
    pub elapsed_ms: u64,
    /// Total duration in milliseconds.
    pub duration_ms: u64,
    /// Peak displacement vector applied along the attack/block axis.
    pub lunge_offset: Vec3,
    /// Whether an [`AnimationPlayer`] component is present on this entity.
    pub animation_player_attached: bool,
}

impl Default for CombatLungeRig {
    fn default() -> Self {
        Self {
            kind: CombatLungeKind::Idle,
            active_clip_name: CombatLungeKind::Idle.clip_name().to_owned(),
            progress: 0.0,
            elapsed_ms: 0,
            duration_ms: 0,
            lunge_offset: Vec3::ZERO,
            animation_player_attached: false,
        }
    }
}

impl CombatLungeRig {
    /// Begins a choreography clip with a peak displacement vector.
    pub fn trigger(&mut self, kind: CombatLungeKind, lunge_offset: Vec3) {
        self.kind = kind;
        self.active_clip_name = kind.clip_name().to_owned();
        self.progress = 0.0;
        self.elapsed_ms = 0;
        self.duration_ms = kind.default_duration_ms();
        const MAX_LUNGE_OFFSET_M: f32 = 100.0;
        self.lunge_offset = if lunge_offset.is_finite() {
            Vec3::new(
                lunge_offset
                    .x
                    .clamp(-MAX_LUNGE_OFFSET_M, MAX_LUNGE_OFFSET_M),
                lunge_offset
                    .y
                    .clamp(-MAX_LUNGE_OFFSET_M, MAX_LUNGE_OFFSET_M),
                lunge_offset
                    .z
                    .clamp(-MAX_LUNGE_OFFSET_M, MAX_LUNGE_OFFSET_M),
            )
        } else {
            Vec3::ZERO
        };
    }

    /// Evaluates the smooth forward-and-return lunge envelope `sin(pi * t)`.
    #[must_use]
    pub fn envelope(&self) -> f32 {
        if self.kind == CombatLungeKind::Idle || self.duration_ms == 0 || !self.progress.is_finite()
        {
            return 0.0;
        }
        (self.progress.clamp(0.0, 1.0) * std::f32::consts::PI).sin()
    }
}

/// ECS message declaring an attacker and triggering its lunge cue.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CombatDeclareAttackEvent {
    /// Creature ID declaring the attack.
    pub attacker_id: String,
    /// Target player seat or planeswalker.
    pub target: AttackTarget,
}

/// ECS message declaring a blocker against an active attacker.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CombatDeclareBlockEvent {
    /// Creature ID declaring the block.
    pub blocker_id: String,
    /// Attacking creature ID being blocked.
    pub attacker_id: String,
}

/// ECS message explicitly triggering a lunge/brace/recoil clip on a creature entity.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct CombatTriggerLungeEvent {
    /// Creature ID to animate.
    pub creature_id: String,
    /// Choreography clip kind.
    pub kind: CombatLungeKind,
    /// Peak displacement offset in world space.
    pub lunge_offset: Vec3,
}

/// ECS message clearing all pending combat declarations and arrows.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CombatClearEvent;

/// Bevy ECS resource wrapping [`CombatUxController`], predicted outcomes, and arrows.
#[derive(Resource, Debug, Clone, Default)]
pub struct CombatChoreographyResource {
    /// Authoritative combat UX controller.
    pub controller: CombatUxController,
    /// Cached combat prediction updated whenever declarations change.
    pub prediction: Option<CombatPrediction>,
    /// Cached deterministic quadratic Bezier arrow descriptors.
    pub arrows: Vec<CombatArrowDescriptor>,
    /// Diagnostics for invalid attack/block declaration events.
    pub errors: Vec<String>,
    /// World-space scale converting `0..=10000` bps viewport points into XZ coords.
    pub world_scale: f32,
    /// Total deterministic `FixedUpdate` ticks processed.
    pub fixed_ticks: u64,
}

impl CombatChoreographyResource {
    /// Creates a resource wrapping an existing [`CombatUxController`].
    #[must_use]
    pub fn from_controller(controller: CombatUxController) -> Self {
        let mut res = Self {
            controller,
            prediction: None,
            arrows: Vec::new(),
            errors: Vec::new(),
            world_scale: 0.001,
            fixed_ticks: 0,
        };
        res.recompute_prediction();
        res
    }

    /// Recomputes predicted combat outcomes and Bezier arrow descriptors.
    pub fn recompute_prediction(&mut self) {
        let prediction = self.controller.predict_combat_outcomes();
        self.arrows = prediction.arrows.clone();
        self.prediction = Some(prediction);
    }

    /// Projects a `0..=10000` bps viewport point into tabletop world coordinates.
    #[must_use]
    pub fn project_bps(&self, point: ViewportPoint, y: f32) -> Vec3 {
        let scale = if self.world_scale > 0.0 && self.world_scale.is_finite() {
            self.world_scale
        } else {
            0.001
        };
        Vec3::new(
            (f32::from(point.x_bps) - 5_000.0) * scale,
            y,
            (f32::from(point.y_bps) - 5_000.0) * scale,
        )
    }
}

/// Bevy `0.20.1` plugin integrating `bevy_gizmos` combat arrows and
/// `bevy_animation`-backed lunge/attack/block choreography into `Update` + `FixedUpdate`.
#[derive(Debug, Default, Clone, Copy)]
pub struct CombatChoreographyBevyPlugin;

impl Plugin for CombatChoreographyBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<CombatChoreographyResource>()
        {
            app.insert_resource(CombatChoreographyResource {
                world_scale: 0.001,
                ..Default::default()
            });
        }

        app.add_message::<CombatDeclareAttackEvent>()
            .add_message::<CombatDeclareBlockEvent>()
            .add_message::<CombatTriggerLungeEvent>()
            .add_message::<CombatClearEvent>()
            .add_systems(
                Update,
                (
                    apply_combat_clear_events,
                    apply_declare_attack_events,
                    apply_declare_block_events,
                    apply_trigger_lunge_events,
                    sync_lunge_transforms,
                )
                    .chain(),
            )
            .add_systems(FixedUpdate, advance_lunge_rigs_fixed)
            .add_systems(
                Update,
                draw_combat_arrow_gizmos
                    .after(sync_lunge_transforms)
                    .run_if(resource_exists::<GizmoConfigStore>),
            );
    }
}

fn apply_combat_clear_events(
    mut events: MessageReader<CombatClearEvent>,
    mut combat: ResMut<CombatChoreographyResource>,
    mut rigs: Query<&mut CombatLungeRig>,
) {
    for _ in events.read() {
        combat.controller.clear_all_assignments();
        combat.errors.clear();
        combat.recompute_prediction();
        for mut rig in &mut rigs {
            rig.trigger(CombatLungeKind::Idle, Vec3::ZERO);
        }
    }
}

fn apply_declare_attack_events(
    mut events: MessageReader<CombatDeclareAttackEvent>,
    mut combat: ResMut<CombatChoreographyResource>,
    mut rigs: Query<(&CombatCreatureEntity, &mut CombatLungeRig)>,
) {
    let mut changed = false;
    for event in events.read() {
        match combat
            .controller
            .declare_attacker(&event.attacker_id, event.target.clone())
        {
            Ok(()) => {
                changed = true;
                for (creature, mut rig) in &mut rigs {
                    if creature.creature_id == event.attacker_id {
                        rig.trigger(CombatLungeKind::AttackLunge, Vec3::new(0.0, 0.25, -0.6));
                    }
                }
            }
            Err(err) => combat.errors.push(err.to_string()),
        }
    }
    if changed {
        combat.recompute_prediction();
    }
}

fn apply_declare_block_events(
    mut events: MessageReader<CombatDeclareBlockEvent>,
    mut combat: ResMut<CombatChoreographyResource>,
    mut rigs: Query<(&CombatCreatureEntity, &mut CombatLungeRig)>,
) {
    let mut changed = false;
    for event in events.read() {
        match combat
            .controller
            .declare_blocker(&event.blocker_id, &event.attacker_id)
        {
            Ok(()) => {
                changed = true;
                for (creature, mut rig) in &mut rigs {
                    if creature.creature_id == event.blocker_id {
                        rig.trigger(CombatLungeKind::BlockBrace, Vec3::new(0.0, 0.15, 0.35));
                    }
                }
            }
            Err(err) => combat.errors.push(err.to_string()),
        }
    }
    if changed {
        combat.recompute_prediction();
    }
}

fn apply_trigger_lunge_events(
    mut events: MessageReader<CombatTriggerLungeEvent>,
    mut rigs: Query<(&CombatCreatureEntity, &mut CombatLungeRig)>,
) {
    for event in events.read() {
        for (creature, mut rig) in &mut rigs {
            if creature.creature_id == event.creature_id {
                rig.trigger(event.kind, event.lunge_offset);
            }
        }
    }
}

fn advance_lunge_rigs_fixed(
    time: Res<Time<Fixed>>,
    mut combat: ResMut<CombatChoreographyResource>,
    mut rigs: Query<(&mut CombatLungeRig, Option<&AnimationPlayer>)>,
) {
    let dt_secs = time.delta_secs();
    let dt_ms = if dt_secs.is_finite() && dt_secs > 0.0 {
        (dt_secs * 1000.0).round() as u64
    } else {
        0
    };
    combat.fixed_ticks = combat.fixed_ticks.saturating_add(1);

    for (mut rig, anim_player) in &mut rigs {
        rig.animation_player_attached = anim_player.is_some();
        if rig.kind == CombatLungeKind::Idle || rig.duration_ms == 0 || dt_ms == 0 {
            continue;
        }
        rig.elapsed_ms = rig.elapsed_ms.saturating_add(dt_ms).min(rig.duration_ms);
        rig.progress = (rig.elapsed_ms as f32 / rig.duration_ms as f32).clamp(0.0, 1.0);
        if rig.elapsed_ms >= rig.duration_ms {
            rig.trigger(CombatLungeKind::Idle, Vec3::ZERO);
        }
    }
}

fn sync_lunge_transforms(
    mut query: Query<(&CombatCreatureEntity, &CombatLungeRig, &mut Transform)>,
) {
    for (creature, rig, mut transform) in &mut query {
        let base = Vec3::new(
            creature.base_x_mm as f32 * 0.001,
            0.0,
            creature.base_z_mm as f32 * 0.001,
        );
        transform.translation = base + rig.lunge_offset * rig.envelope();
    }
}

fn arrow_color(color: ArrowColor) -> Color {
    match color {
        ArrowColor::Crimson => Color::srgb(0.88, 0.11, 0.28),
        ArrowColor::Magenta => Color::srgb(0.85, 0.27, 0.94),
        ArrowColor::Sapphire => Color::srgb(0.23, 0.51, 0.96),
        ArrowColor::Amber => Color::srgb(0.96, 0.62, 0.04),
        ArrowColor::VioletGold => Color::srgb(0.66, 0.33, 0.97),
    }
}

fn draw_combat_arrow_gizmos(mut gizmos: Gizmos, combat: Res<CombatChoreographyResource>) {
    for arrow in &combat.arrows {
        let color = arrow_color(arrow.color);
        let mut prev = combat.project_bps(arrow.start_bps, 0.08);
        for step in 1..=COMBAT_ARROW_GIZMO_SEGMENTS {
            let t_bps = ((step * 10_000) / COMBAT_ARROW_GIZMO_SEGMENTS) as u16;
            let sample = sample_quadratic_bezier_bps(
                arrow.start_bps,
                arrow.control_bps,
                arrow.end_bps,
                t_bps,
            );
            let arc_y = 0.08
                + (step as f32 / COMBAT_ARROW_GIZMO_SEGMENTS as f32 * std::f32::consts::PI).sin()
                    * 0.35;
            let next = combat.project_bps(sample, arc_y);
            gizmos.line(prev, next, color);
            prev = next;
        }
    }
}
