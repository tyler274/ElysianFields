//! Pure-Rust, `wasm32`-clean math and state models for 3D Spell Stack Tower layout,
//! smooth attack/block lunge arcs, 90-degree tap easing, and logarithmic token stack fans.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use ef_mtg_rules::ObjectId;
use serde::{Deserialize, Serialize};

use crate::resources::ease_out_cubic;
use crate::swarm_bridge::{sanitize_finite_f32, sanitize_finite_vec3};

/// Default floating pedestal anchor for the 3D Spell Stack Tower (right flank outside combat lanes).
pub const SPELL_STACK_ANCHOR: [f32; 3] = [5.2, 0.95, 0.0];

/// Vertical spacing in tabletop meters between stacked spell slabs.
pub const SPELL_STACK_STEP_HEIGHT: f32 = 0.42;

/// Horizontal diagonal stagger per stacked spell slab so rim borders stay readable.
pub const SPELL_STACK_STAGGER_X: f32 = -0.14;

/// Depth diagonal stagger per stacked spell slab.
pub const SPELL_STACK_STAGGER_Z: f32 = -0.08;

/// Maximum number of floating spell slabs spawned simultaneously (storm-turn mesh cap).
pub const SPELL_STACK_MAX_VISIBLE_SLOTS: usize = 12;

/// Maximum number of meshes allocated for any single logarithmic token stack fan (`1..=5`).
pub const MAX_TOKEN_FAN_LAYERS: usize = 5;

/// Global upper bound on token stack fan meshes across a board at `1,000,000` tokens.
pub const MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M: usize = 64;

/// Default attack lunge animation duration in seconds.
pub const ATTACK_LUNGE_DURATION_SECS: f32 = 0.42;

/// Default block intercept lunge animation duration in seconds.
pub const BLOCK_LUNGE_DURATION_SECS: f32 = 0.36;

/// Maximum magnitude applied when sanitizing world-space coordinates to avoid subtraction overflow.
pub const MAX_SAFE_WORLD_COORD: f32 = 1.0e5;

/// Maximum frame delta accepted by deterministic FX samplers (guards against huge spike jumps).
pub const MAX_SAFE_DT_SECS: f32 = 1.0e3;

/// Minimum vertical clearance above card resting plane so targeting arcs never clip adjacent faces.
pub const MIN_TARGETING_ARC_CLEARANCE: f32 = 0.42;

/// Minimum vertical endpoint tangent lift so arcs launch/land steeply above neighboring slabs.
pub const TARGETING_ARC_ENDPOINT_SNAP_LIFT: f32 = 0.28;

/// Upper bound on targeting-arc apex elevation in tabletop meters.
pub const TARGETING_ARC_MAX_APEX: f32 = 4.2;

/// Distance-proportional apex lift factor keeping long cross-table arcs legible without flattening.
pub const TARGETING_ARC_SPAN_APEX_FACTOR: f32 = 0.24;

/// Horizontal control-point lead fraction along the arc chord (`0.0..0.5`).
pub const TARGETING_ARC_TANGENT_LEAD: f32 = 0.26;

/// Lateral loop radius used for degenerate zero-length self-targeting arcs.
pub const TARGETING_ARC_SELF_LOOP_RADIUS: f32 = 0.65;

/// Peak opacity for expanding combat shockwave burst rings.
pub const SHOCKWAVE_MAX_ALPHA: f32 = 0.95;

/// Decay exponent controlling crisp flash-then-fade shockwave dissipation.
pub const SHOCKWAVE_ALPHA_DECAY_EXPONENT: f32 = 1.6;

/// Commander halo radial breathing scale amplitude (`+/-4.5%`).
pub const COMMANDER_HALO_PULSE_AMPLITUDE: f32 = 0.045;

/// Commander halo breathing angular frequency in rad/s.
pub const COMMANDER_HALO_BREATHE_FREQ_RAD: f32 = 2.4;

/// Commander halo steady yaw rotation speed in rad/s.
pub const COMMANDER_HALO_SPIN_RATE_RAD: f32 = 0.65;

/// Minimum emissive intensity multiplier during Commander halo breathing cycle.
pub const COMMANDER_HALO_EMISSIVE_MIN: f32 = 0.85;

/// Maximum emissive intensity multiplier during Commander halo breathing cycle.
pub const COMMANDER_HALO_EMISSIVE_MAX: f32 = 1.18;

/// Floating holographic crystal vertical bob amplitude in tabletop meters.
pub const HOLO_CRYSTAL_BOB_AMPLITUDE: f32 = 0.09;

/// Floating holographic crystal bob angular frequency in rad/s.
pub const HOLO_CRYSTAL_BOB_FREQ_RAD: f32 = 2.2;

/// Floating holographic crystal yaw rotation speed in rad/s.
pub const HOLO_CRYSTAL_SPIN_Y_RATE_RAD: f32 = 1.15;

/// Floating holographic crystal pitch tilt rotation speed in rad/s.
pub const HOLO_CRYSTAL_SPIN_X_RATE_RAD: f32 = 0.45;

/// Canonical mana-color rim/beam palette for 3D Spell Stack Tower items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackManaColor {
    /// Mono-white spell rim & beam.
    White,
    /// Mono-blue spell rim & beam.
    Blue,
    /// Mono-black spell rim & beam.
    Black,
    /// Mono-red spell rim & beam.
    Red,
    /// Mono-green spell rim & beam.
    Green,
    /// Two or more colors (gold prismatic).
    Multicolor,
    /// Colorless / generic artifact or ability.
    Colorless,
}

impl StackManaColor {
    /// All canonical variants for deterministic material caching.
    pub const ALL: [Self; 7] = [
        Self::White,
        Self::Blue,
        Self::Black,
        Self::Red,
        Self::Green,
        Self::Multicolor,
        Self::Colorless,
    ];

    /// Infers stack mana color from MTG color identity letters (`W/U/B/R/G/C`).
    #[must_use]
    pub fn from_color_identity(colors: &str) -> Self {
        let mut mask: u8 = 0;
        for ch in colors.chars() {
            match ch.to_ascii_uppercase() {
                'W' => mask |= 1 << 0,
                'U' => mask |= 1 << 1,
                'B' => mask |= 1 << 2,
                'R' => mask |= 1 << 3,
                'G' => mask |= 1 << 4,
                _ => {}
            }
        }
        match mask.count_ones() {
            0 => Self::Colorless,
            1 => match mask {
                1 => Self::White,
                2 => Self::Blue,
                4 => Self::Black,
                8 => Self::Red,
                _ => Self::Green,
            },
            _ => Self::Multicolor,
        }
    }

    /// Emissive rim border RGB tint for the floating spell slab.
    #[must_use]
    pub const fn rim_rgb(self) -> [f32; 3] {
        match self {
            Self::White => [0.98, 0.94, 0.78],
            Self::Blue => [0.16, 0.68, 1.0],
            Self::Black => [0.58, 0.30, 0.82],
            Self::Red => [1.0, 0.34, 0.18],
            Self::Green => [0.22, 0.88, 0.44],
            Self::Multicolor => [1.0, 0.80, 0.24],
            Self::Colorless => [0.76, 0.80, 0.88],
        }
    }

    /// Vertical resolve-order beam RGB tint.
    #[must_use]
    pub const fn beam_rgb(self) -> [f32; 3] {
        match self {
            Self::White => [1.0, 0.96, 0.84],
            Self::Blue => [0.28, 0.82, 1.0],
            Self::Black => [0.74, 0.42, 0.96],
            Self::Red => [1.0, 0.48, 0.22],
            Self::Green => [0.32, 0.96, 0.56],
            Self::Multicolor => [1.0, 0.86, 0.36],
            Self::Colorless => [0.84, 0.88, 0.94],
        }
    }
}

/// Specification for one item sitting on the 3D floating Spell Stack Tower.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellStackItemSpec {
    /// Rules object identifier of the spell or ability on the stack.
    pub object_id: ObjectId,
    /// Display name rendered on the floating spell slab (sanitized to ASCII when needed).
    pub label: String,
    /// Typeline string driving procedural face styling.
    pub typeline: String,
    /// MTG color identity letters (`W/U/B/R/G/C`).
    pub color_identity: String,
    /// Mana cost string (e.g. `"{1}{U}{U}"`).
    pub mana_cost: String,
    /// Optional HSR Path emblem name.
    pub hsr_path: Option<String>,
    /// Derived mana-color rim & beam category.
    pub mana_color: StackManaColor,
    /// Controller seat index (`0..4`).
    pub controller_seat: u8,
    /// Optional world-space target coordinate for stack targeting beam.
    pub target_pos: Option<[i32; 3]>,
}

impl SpellStackItemSpec {
    /// Constructs a spell stack item deriving `mana_color` from `color_identity`.
    #[must_use]
    pub fn new(
        object_id: ObjectId,
        label: impl Into<String>,
        typeline: impl Into<String>,
        color_identity: impl Into<String>,
        mana_cost: impl Into<String>,
        controller_seat: u8,
    ) -> Self {
        let color_identity = color_identity.into();
        let mana_color = StackManaColor::from_color_identity(&color_identity);
        Self {
            object_id,
            label: label.into(),
            typeline: typeline.into(),
            color_identity,
            mana_cost: mana_cost.into(),
            hsr_path: None,
            mana_color,
            controller_seat,
            target_pos: None,
        }
    }
}

/// Computed world-space pose and resolve-order beam geometry for one stacked spell slab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpellStackSlotPose {
    /// Rules object identifier.
    pub object_id: ObjectId,
    /// LIFO resolve order (`1` = top of stack / resolves first, `N` = resolves last).
    pub resolve_order: usize,
    /// Zero-based vertical height slot from the base of the visible tower.
    pub stack_index_from_bottom: usize,
    /// World-space center position `[x, y, z]`.
    pub position: [f32; 3],
    /// Rim border RGB tint.
    pub rim_rgb: [f32; 3],
    /// Vertical resolve-order beam RGB tint.
    pub beam_rgb: [f32; 3],
    /// Beam vertical span from pedestal base to slab top.
    pub beam_height: f32,
    /// `true` when this item is on top of the stack (`resolve_order == 1`).
    pub is_top_of_stack: bool,
}

/// Computes deterministic LIFO floating poses for the 3D Spell Stack Tower.
///
/// `items[0]` is treated as the bottom of the stack (resolves last) and `items.last()` is the
/// top of the stack (`resolve_order == 1`, resolves first). At most
/// [`SPELL_STACK_MAX_VISIBLE_SLOTS`] top items are emitted so storm turns keep bounded meshes.
#[must_use]
pub fn compute_spell_stack_poses(
    items: &[SpellStackItemSpec],
    anchor: [f32; 3],
) -> Vec<SpellStackSlotPose> {
    if items.is_empty() {
        return Vec::new();
    }
    let start = items.len().saturating_sub(SPELL_STACK_MAX_VISIBLE_SLOTS);
    let visible = &items[start..];
    let visible_len = visible.len();
    let safe_anchor = sanitize_world_coord(anchor);

    visible
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let resolve_order = visible_len - idx;
            let fx = idx as f32;
            let y = safe_anchor[1] + fx * SPELL_STACK_STEP_HEIGHT;
            let pos = [
                safe_anchor[0] + fx * SPELL_STACK_STAGGER_X,
                y,
                safe_anchor[2] + fx * SPELL_STACK_STAGGER_Z,
            ];
            let beam_height = (y + if resolve_order == 1 { 0.85 } else { 0.25 }).max(0.25);
            SpellStackSlotPose {
                object_id: item.object_id,
                resolve_order,
                stack_index_from_bottom: idx,
                position: pos,
                rim_rgb: item.mana_color.rim_rgb(),
                beam_rgb: item.mana_color.beam_rgb(),
                beam_height,
                is_top_of_stack: resolve_order == 1,
            }
        })
        .collect()
}

/// Kind of physical card lunge arc performed during combat declaration/resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatLungeKind {
    /// Forward aggressive strike arc toward defender.
    Attack,
    /// Tighter defensive intercept brace arc toward attacker.
    Block,
}

/// Active smooth attack or block lunge arc state attached to a 3D card slab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CombatLungeState {
    /// Semantic lunge style controlling reach, height, and timing.
    pub kind: CombatLungeKind,
    /// Origin world-space position `[x, y, z]`.
    pub origin: [f32; 3],
    /// Target world-space position `[x, y, z]`.
    pub target: [f32; 3],
    /// Normalized animation progress clamped to `0.0..=1.0`.
    pub progress: f32,
    /// Total duration in seconds.
    pub duration_secs: f32,
    /// Vertical arc peak offset in tabletop meters.
    pub peak_height: f32,
    /// Whether the apex impact burst ring has already been emitted.
    pub impact_emitted: bool,
}

impl CombatLungeState {
    /// Creates a new attack or block lunge arc from `origin` toward `target`.
    #[must_use]
    pub const fn new(kind: CombatLungeKind, origin: [f32; 3], target: [f32; 3]) -> Self {
        let (duration_secs, peak_height) = match kind {
            CombatLungeKind::Attack => (ATTACK_LUNGE_DURATION_SECS, 0.95),
            CombatLungeKind::Block => (BLOCK_LUNGE_DURATION_SECS, 0.58),
        };
        Self {
            kind,
            origin,
            target,
            progress: 0.0,
            duration_secs,
            peak_height,
            impact_emitted: false,
        }
    }

    /// Advances the lunge by `dt_secs` and returns `true` exactly once when crossing the
    /// impact apex (`progress >= 0.50`).
    pub fn tick(&mut self, dt_secs: f32) -> bool {
        self.tick_with_reduced_motion(dt_secs, false)
    }

    /// Advances the lunge by `dt_secs`, or snaps immediately to completion in `0 ms` when
    /// `reduced_motion` is `true`, emitting the apex impact burst exactly once.
    pub fn tick_with_reduced_motion(&mut self, dt_secs: f32, reduced_motion: bool) -> bool {
        self.progress = sanitize_finite_f32(self.progress, 1.0).clamp(0.0, 1.0);
        if self.is_finished() {
            return false;
        }
        if reduced_motion {
            self.progress = 1.0;
            if !self.impact_emitted {
                self.impact_emitted = true;
                return true;
            }
            return false;
        }
        let dt = sanitize_dt_secs(dt_secs);
        let dur = sanitize_finite_f32(self.duration_secs, ATTACK_LUNGE_DURATION_SECS).max(1.0e-4);
        self.progress = (self.progress + dt / dur).clamp(0.0, 1.0);
        if !self.impact_emitted && self.progress >= 0.50 {
            self.impact_emitted = true;
            true
        } else {
            false
        }
    }

    /// Returns `true` when the lunge has returned cleanly to rest.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        !self.progress.is_finite() || self.progress >= 1.0
    }

    /// World-space impact apex point where the `bevy_gizmos` impact burst ring spawns.
    #[must_use]
    pub fn impact_point(&self) -> [f32; 3] {
        let origin = sanitize_world_coord(self.origin);
        let target = sanitize_world_coord(self.target);
        let reach = match self.kind {
            CombatLungeKind::Attack => 0.62,
            CombatLungeKind::Block => 0.42,
        };
        [
            origin[0] + (target[0] - origin[0]) * reach,
            origin[1] + 0.08,
            origin[2] + (target[2] - origin[2]) * reach,
        ]
    }

    /// Returns the smooth world-space displacement `[dx, dy, dz]` from `origin` at `progress`.
    ///
    /// Uses an asymmetric MTG Arena-style punch curve: snappy acceleration into contact at
    /// `progress == 0.5`, then crisp damped recoil back to `[0, 0, 0]` at `progress == 1.0`.
    #[must_use]
    pub fn sample_offset(&self) -> [f32; 3] {
        let t = sanitize_finite_f32(self.progress, 0.0).clamp(0.0, 1.0);
        if t <= 0.0 || t >= 1.0 {
            return [0.0, 0.0, 0.0];
        }
        let origin = sanitize_world_coord(self.origin);
        let target = sanitize_world_coord(self.target);
        let peak_height = sanitize_finite_f32(self.peak_height, 0.0).clamp(0.0, 4.0);
        let reach = match self.kind {
            CombatLungeKind::Attack => 0.62,
            CombatLungeKind::Block => 0.42,
        };
        let pulse = combat_lunge_punch_curve(t, self.kind);
        let arc_env = (PI * t).sin().max(0.0);
        let arc_y = arc_env.powf(0.85) * peak_height;
        sanitize_finite_vec3([
            (target[0] - origin[0]) * reach * pulse,
            arc_y,
            (target[2] - origin[2]) * reach * pulse,
        ])
    }

    /// Returns the extra X-axis pitch tilt in radians emphasizing forward lunge momentum.
    #[must_use]
    pub fn sample_pitch_radians(&self) -> f32 {
        let t = sanitize_finite_f32(self.progress, 0.0).clamp(0.0, 1.0);
        if t <= 0.0 || t >= 1.0 {
            return 0.0;
        }
        let max_pitch = match self.kind {
            CombatLungeKind::Attack => 0.36,
            CombatLungeKind::Block => -0.18,
        };
        sanitize_finite_f32(combat_lunge_punch_curve(t, self.kind) * max_pitch, 0.0)
    }

    /// Returns a subtle squash-and-stretch scale pulse (`0.94..=1.08`) emphasizing impact punch.
    #[must_use]
    pub fn sample_recoil_scale(&self) -> f32 {
        let t = sanitize_finite_f32(self.progress, 0.0).clamp(0.0, 1.0);
        if t <= 0.0 || t >= 1.0 {
            return 1.0;
        }
        let pulse = combat_lunge_punch_curve(t, self.kind);
        let bump = match self.kind {
            CombatLungeKind::Attack => 0.08 * pulse,
            CombatLungeKind::Block => -0.05 * pulse,
        };
        sanitize_finite_f32(1.0 + bump, 1.0).clamp(0.94, 1.08)
    }
}

/// Sanitizes a world-space coordinate vector to strictly finite bounded floats.
#[must_use]
pub fn sanitize_world_coord(v: [f32; 3]) -> [f32; 3] {
    let s = sanitize_finite_vec3(v);
    [
        s[0].clamp(-MAX_SAFE_WORLD_COORD, MAX_SAFE_WORLD_COORD),
        s[1].clamp(-MAX_SAFE_WORLD_COORD, MAX_SAFE_WORLD_COORD),
        s[2].clamp(-MAX_SAFE_WORLD_COORD, MAX_SAFE_WORLD_COORD),
    ]
}

/// Sanitizes frame delta time to a finite non-negative value capped at [`MAX_SAFE_DT_SECS`].
#[must_use]
pub fn sanitize_dt_secs(dt_secs: f32) -> f32 {
    let d = sanitize_finite_f32(dt_secs, 0.0);
    if d <= 0.0 {
        0.0
    } else {
        d.min(MAX_SAFE_DT_SECS)
    }
}

/// Returns the global motion scaling multiplier (`0.0` for reduced motion, `1.0` otherwise).
#[must_use]
pub const fn motion_scale_factor(reduced_motion: bool) -> f32 {
    if reduced_motion { 0.0 } else { 1.0 }
}

/// Wraps any angle in radians into `[0.0, TAU)`, returning `0.0` for non-finite inputs.
#[must_use]
pub fn wrap_phase_radians(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    let wrapped = angle.rem_euclid(TAU);
    if wrapped >= TAU || !wrapped.is_finite() {
        0.0
    } else {
        wrapped
    }
}

/// Advances a wrapped angular phase deterministically, holding steady under `reduced_motion`.
#[must_use]
pub fn advance_bounded_angle(
    current_angle: f32,
    omega_rad_per_sec: f32,
    dt_secs: f32,
    reduced_motion: bool,
) -> f32 {
    if reduced_motion {
        return 0.0;
    }
    let cur = wrap_phase_radians(current_angle);
    let omega = sanitize_finite_f32(omega_rad_per_sec, 0.0).clamp(-100.0, 100.0);
    let dt = sanitize_dt_secs(dt_secs);
    wrap_phase_radians(cur + omega * dt)
}

/// Smooth quadratic ease-in curve clamped to `0.0..=1.0`.
#[must_use]
pub fn ease_in_quad(t: f32) -> f32 {
    let x = sanitize_finite_f32(t, 0.0).clamp(0.0, 1.0);
    x * x
}

/// Crisp exponential ease-out curve clamped to `0.0..=1.0`.
#[must_use]
pub fn ease_out_expo(t: f32) -> f32 {
    let x = sanitize_finite_f32(t, 0.0).clamp(0.0, 1.0);
    if x >= 1.0 {
        1.0
    } else if x <= 0.0 {
        0.0
    } else {
        (1.0 - 2.0_f32.powf(-10.0 * x)).clamp(0.0, 1.0)
    }
}

/// Smooth cubic ease-in-out curve clamped to `0.0..=1.0`.
#[must_use]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let x = sanitize_finite_f32(t, 0.0).clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        let f = -2.0 * x + 2.0;
        1.0 - (f * f * f) * 0.5
    }
}

/// Asymmetric MTG Arena-style lunge punch curve (`0.0` at endpoints, `1.0` at `t == 0.5`).
///
/// Accelerates sharply into contact for unmistakable kinetic impact, then rebounds cleanly
/// with damped cubic-out deceleration back to rest.
#[must_use]
pub fn combat_lunge_punch_curve(t: f32, kind: CombatLungeKind) -> f32 {
    let x = sanitize_finite_f32(t, 0.0).clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return 0.0;
    }
    if x < 0.5 {
        let u = (x * 2.0).clamp(0.0, 1.0);
        match kind {
            // Fast strike snap: blend quadratic commit with slight cubic punch.
            CombatLungeKind::Attack => {
                let raw = 0.65 * ease_in_quad(u) + 0.35 * (u * u * u);
                raw.clamp(0.0, 1.0)
            }
            // Quick defensive intercept brace rising smoothly to hold at impact.
            CombatLungeKind::Block => ease_out_cubic(u).clamp(0.0, 1.0),
        }
    } else {
        let u = ((x - 0.5) * 2.0).clamp(0.0, 1.0);
        match kind {
            // Snappy rebound off contact tapering cleanly into resting stance.
            CombatLungeKind::Attack => (1.0 - ease_out_cubic(u)).clamp(0.0, 1.0),
            // Controlled defensive settle back onto the blocking lane.
            CombatLungeKind::Block => (1.0 - ease_in_out_cubic(u)).clamp(0.0, 1.0),
        }
    }
}

/// Semantic arc category matching `TargetingArcKind` for pure-math curve evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetingArcStyle {
    /// Aggressive high-contrast attack declaration arc.
    Attack,
    /// Tighter low defensive intercept arc.
    Block,
    /// Standard targeting reticle arc.
    Target,
    /// Tall dramatic spell/stack targeting arc.
    Spell,
}

impl TargetingArcStyle {
    /// Base apex elevation added on top of distance-scaled curvature.
    #[must_use]
    pub const fn base_apex(self) -> f32 {
        match self {
            Self::Attack => 1.45,
            Self::Block => 1.05,
            Self::Target => 1.25,
            Self::Spell => 1.85,
        }
    }
}

/// Computes adaptive targeting-arc apex elevation guaranteeing face clearance across short,
/// adjacent, cross-table, and zero-length self-targeting chords.
#[must_use]
pub fn targeting_arc_apex(style: TargetingArcStyle, start: [f32; 3], end: [f32; 3]) -> f32 {
    let s = sanitize_world_coord(start);
    let e = sanitize_world_coord(end);
    let dx = e[0] - s[0];
    let dz = e[2] - s[2];
    let span = (dx * dx + dz * dz).sqrt();
    let dy = (e[1] - s[1]).abs();
    let raw = style.base_apex() + span * TARGETING_ARC_SPAN_APEX_FACTOR + dy * 0.25;
    sanitize_finite_f32(raw, style.base_apex())
        .clamp(MIN_TARGETING_ARC_CLEARANCE + 0.50, TARGETING_ARC_MAX_APEX)
}

/// Computes cubic Bezier control points `(c0, c1)` with vertical endpoint snap tangent offsets
/// so targeting arcs lift cleanly above adjacent card faces instead of flattening or clipping.
///
/// For zero-distance self-targeting arcs, injects a bounded lateral loop offset along `+X`.
#[must_use]
pub fn compute_targeting_arc_controls(
    start: [f32; 3],
    end: [f32; 3],
    apex: f32,
) -> ([f32; 3], [f32; 3]) {
    let s = sanitize_world_coord(start);
    let e = sanitize_world_coord(end);
    let dx = e[0] - s[0];
    let dz = e[2] - s[2];
    let horiz_span = (dx * dx + dz * dz).sqrt();

    let safe_apex = sanitize_finite_f32(apex, MIN_TARGETING_ARC_CLEARANCE + 0.5).clamp(
        MIN_TARGETING_ARC_CLEARANCE + TARGETING_ARC_ENDPOINT_SNAP_LIFT,
        TARGETING_ARC_MAX_APEX,
    );
    let max_y = s[1].max(e[1]);
    // Control-point elevation pulls the interior Bezier belly comfortably above max(start.y, end.y).
    let control_y = (max_y + safe_apex).max(s[1] + TARGETING_ARC_ENDPOINT_SNAP_LIFT);

    if horiz_span < 1.0e-3 {
        let loop_r = TARGETING_ARC_SELF_LOOP_RADIUS;
        return (
            sanitize_finite_vec3([s[0] + loop_r, control_y, s[2] + loop_r * 0.35]),
            sanitize_finite_vec3([e[0] + loop_r, control_y, e[2] - loop_r * 0.35]),
        );
    }

    let lead = TARGETING_ARC_TANGENT_LEAD.clamp(0.10, 0.42);
    // Slightly pull tangent elevation above endpoints even on steep vertical height deltas.
    let c0_y = (s[1] + (control_y - s[1]) * 0.92).max(s[1] + TARGETING_ARC_ENDPOINT_SNAP_LIFT);
    let c1_y = (e[1] + (control_y - e[1]) * 0.92).max(e[1] + TARGETING_ARC_ENDPOINT_SNAP_LIFT);
    let c0 = [s[0] + dx * lead, c0_y, s[2] + dz * lead];
    let c1 = [e[0] - dx * lead, c1_y, e[2] - dz * lead];
    (sanitize_finite_vec3(c0), sanitize_finite_vec3(c1))
}

/// Evaluates a 3D cubic Bezier curve at parameter `t` in `0.0..=1.0`, guaranteed finite.
#[must_use]
pub fn evaluate_cubic_bezier_3d(
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    t: f32,
) -> [f32; 3] {
    let a = sanitize_world_coord(p0);
    let b = sanitize_world_coord(p1);
    let c = sanitize_world_coord(p2);
    let d = sanitize_world_coord(p3);
    let tc = sanitize_finite_f32(t, 0.0).clamp(0.0, 1.0);
    let u = 1.0 - tc;
    let w0 = u * u * u;
    let w1 = 3.0 * u * u * tc;
    let w2 = 3.0 * u * tc * tc;
    let w3 = tc * tc * tc;
    sanitize_finite_vec3([
        a[0] * w0 + b[0] * w1 + c[0] * w2 + d[0] * w3,
        a[1] * w0 + b[1] * w1 + c[1] * w2 + d[1] * w3,
        a[2] * w0 + b[2] * w1 + c[2] * w2 + d[2] * w3,
    ])
}

/// Evaluates the first derivative (tangent vector) of a 3D cubic Bezier curve at `t`.
#[must_use]
pub fn evaluate_cubic_bezier_tangent_3d(
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    t: f32,
) -> [f32; 3] {
    let a = sanitize_world_coord(p0);
    let b = sanitize_world_coord(p1);
    let c = sanitize_world_coord(p2);
    let d = sanitize_world_coord(p3);
    let tc = sanitize_finite_f32(t, 0.0).clamp(0.0, 1.0);
    let u = 1.0 - tc;
    let w0 = 3.0 * u * u;
    let w1 = 6.0 * u * tc;
    let w2 = 3.0 * tc * tc;
    sanitize_finite_vec3([
        (b[0] - a[0]) * w0 + (c[0] - b[0]) * w1 + (d[0] - c[0]) * w2,
        (b[1] - a[1]) * w0 + (c[1] - b[1]) * w1 + (d[1] - c[1]) * w2,
        (b[2] - a[2]) * w0 + (c[2] - b[2]) * w1 + (d[2] - c[2]) * w2,
    ])
}

/// Computes the two rear tip positions of an endpoint arrowhead chevron aligned with the
/// curve's arrival tangent.
#[must_use]
pub fn targeting_arc_endpoint_chevron(
    start: [f32; 3],
    end: [f32; 3],
    c0: [f32; 3],
    c1: [f32; 3],
    head_len: f32,
    half_width: f32,
) -> ([f32; 3], [f32; 3]) {
    let s = sanitize_world_coord(start);
    let e = sanitize_world_coord(end);
    let len = sanitize_finite_f32(head_len, 0.32).clamp(0.05, 2.0);
    let width = sanitize_finite_f32(half_width, 0.16).clamp(0.02, 1.0);
    let tan = evaluate_cubic_bezier_tangent_3d(s, c0, c1, e, 1.0);
    let t_norm = (tan[0] * tan[0] + tan[1] * tan[1] + tan[2] * tan[2]).sqrt();
    let dir = if t_norm > 1.0e-5 {
        [tan[0] / t_norm, tan[1] / t_norm, tan[2] / t_norm]
    } else {
        [0.0, -1.0, 0.0]
    };
    // side = dir x Y
    let side_raw = [-dir[2], 0.0, dir[0]];
    let s_norm = (side_raw[0] * side_raw[0] + side_raw[2] * side_raw[2]).sqrt();
    let side = if s_norm > 1.0e-5 {
        [side_raw[0] / s_norm, 0.0, side_raw[2] / s_norm]
    } else {
        [1.0, 0.0, 0.0]
    };
    let left = sanitize_finite_vec3([
        e[0] - dir[0] * len + side[0] * width,
        e[1] - dir[1] * len + side[1] * width,
        e[2] - dir[2] * len + side[2] * width,
    ]);
    let right = sanitize_finite_vec3([
        e[0] - dir[0] * len - side[0] * width,
        e[1] - dir[1] * len - side[1] * width,
        e[2] - dir[2] * len - side[2] * width,
    ]);
    (left, right)
}

/// Samples a complete targeting arc polyline (`segments.max(4) + 1` points).
#[must_use]
pub fn sample_targeting_arc(
    style: TargetingArcStyle,
    start: [f32; 3],
    end: [f32; 3],
    segments: usize,
) -> Vec<[f32; 3]> {
    let segs = segments.clamp(4, 256);
    let s = sanitize_world_coord(start);
    let e = sanitize_world_coord(end);
    let apex = targeting_arc_apex(style, s, e);
    let (c0, c1) = compute_targeting_arc_controls(s, e, apex);
    (0..=segs)
        .map(|i| {
            let t = (i as f32) / (segs as f32);
            evaluate_cubic_bezier_3d(s, c0, c1, e, t)
        })
        .collect()
}

/// Returns the minimum vertical clearance above `base_y` among interior polyline points
/// (excluding the exact first/last endpoints).
#[must_use]
pub fn targeting_arc_min_interior_clearance(points: &[[f32; 3]], base_y: f32) -> f32 {
    if points.len() <= 2 {
        return 0.0;
    }
    let ref_y = sanitize_finite_f32(base_y, 0.0);
    points[1..points.len() - 1]
        .iter()
        .map(|p| sanitize_finite_f32(p[1], ref_y) - ref_y)
        .fold(f32::INFINITY, f32::min)
}

/// Pure-math specification for expanding/fading combat shockwave burst rings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShockwaveRingSpec {
    /// Starting ring radius in tabletop meters.
    pub start_radius: f32,
    /// Ending ring radius in tabletop meters.
    pub end_radius: f32,
    /// Total ring duration in seconds.
    pub duration_secs: f32,
}

impl ShockwaveRingSpec {
    /// Samples `(outer_radius, outer_alpha)` at `age_secs`, settling instantly under `reduced_motion`.
    #[must_use]
    pub fn sample_outer(&self, age_secs: f32, reduced_motion: bool) -> (f32, f32) {
        let end = sanitize_finite_f32(self.end_radius, 0.0).max(0.0);
        if reduced_motion {
            return (end, 0.0);
        }
        (
            shockwave_ring_radius(self.start_radius, end, age_secs, self.duration_secs),
            shockwave_ring_alpha(age_secs, self.duration_secs),
        )
    }

    /// Samples `(inner_radius, inner_alpha)` for the trailing harmonic shockwave ring.
    #[must_use]
    pub fn sample_inner(&self, age_secs: f32, reduced_motion: bool) -> (f32, f32) {
        let end = sanitize_finite_f32(self.end_radius, 0.0).max(0.0);
        if reduced_motion {
            return ((end * 0.72).max(0.08), 0.0);
        }
        shockwave_inner_ring_sample(self.start_radius, end, age_secs, self.duration_secs)
    }
}

/// Normalized shockwave progress clamped strictly to `0.0..=1.0`.
#[must_use]
pub fn shockwave_ring_progress(age_secs: f32, duration_secs: f32) -> f32 {
    let dur = sanitize_finite_f32(duration_secs, 0.0);
    if dur <= f32::EPSILON {
        return 1.0;
    }
    let age = sanitize_dt_secs(age_secs);
    sanitize_finite_f32(age / dur, 1.0).clamp(0.0, 1.0)
}

/// Expanding shockwave outer radius driven by cubic ease-out, bounded and strictly finite.
#[must_use]
pub fn shockwave_ring_radius(
    start_radius: f32,
    end_radius: f32,
    age_secs: f32,
    duration_secs: f32,
) -> f32 {
    let start = sanitize_finite_f32(start_radius, 0.0).max(0.0);
    let end = sanitize_finite_f32(end_radius, start).max(0.0);
    let eased = ease_out_cubic(shockwave_ring_progress(age_secs, duration_secs));
    sanitize_finite_f32(start + (end - start) * eased, end).max(0.0)
}

/// Shockwave opacity tapering smoothly from [`SHOCKWAVE_MAX_ALPHA`] to `0.0`.
#[must_use]
pub fn shockwave_ring_alpha(age_secs: f32, duration_secs: f32) -> f32 {
    let p = shockwave_ring_progress(age_secs, duration_secs);
    if p >= 1.0 {
        return 0.0;
    }
    let fade = (1.0 - p).max(0.0).powf(SHOCKWAVE_ALPHA_DECAY_EXPONENT);
    sanitize_finite_f32(fade * SHOCKWAVE_MAX_ALPHA, 0.0).clamp(0.0, SHOCKWAVE_MAX_ALPHA)
}

/// Slightly trailing secondary inner harmonic ring `(radius, alpha)` for crisp impact bursts.
#[must_use]
pub fn shockwave_inner_ring_sample(
    start_radius: f32,
    end_radius: f32,
    age_secs: f32,
    duration_secs: f32,
) -> (f32, f32) {
    let outer_r = shockwave_ring_radius(start_radius, end_radius, age_secs, duration_secs);
    let outer_a = shockwave_ring_alpha(age_secs, duration_secs);
    let inner_r = sanitize_finite_f32(outer_r * 0.72, 0.08).max(0.08);
    let inner_a = sanitize_finite_f32(outer_a * 0.65, 0.0).clamp(0.0, SHOCKWAVE_MAX_ALPHA);
    (inner_r, inner_a)
}

/// Bounded deterministic sample of a Commander golden halo ring's breathing and spin state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CommanderHaloSample {
    /// Uniform XZ breathing scale multiplier in `[0.955, 1.045]`.
    pub scale_xz: f32,
    /// Wrapped Y-axis spin angle in `[0.0, TAU)`.
    pub yaw_radians: f32,
    /// Breathing emissive multiplier in `[COMMANDER_HALO_EMISSIVE_MIN, COMMANDER_HALO_EMISSIVE_MAX]`.
    pub emissive_intensity: f32,
    /// Visibility respecting `TacticalFlatOverlay`.
    pub visible: bool,
}

/// Evaluates Commander halo breathing scale, wrapped yaw, and emissive pulse.
///
/// Honors `reduced_motion` by returning a calm, static, fully legible resting pose.
#[must_use]
pub fn sample_commander_halo(
    time_secs: f32,
    elevation: f32,
    flat_mode: bool,
    reduced_motion: bool,
) -> CommanderHaloSample {
    let elev = sanitize_finite_f32(elevation, 1.0).clamp(0.0, 1.0);
    let visible = !(flat_mode && elev <= f32::EPSILON);
    if reduced_motion {
        return CommanderHaloSample {
            scale_xz: 1.0,
            yaw_radians: 0.0,
            emissive_intensity: 1.0,
            visible,
        };
    }
    let t = sanitize_dt_secs(time_secs);
    let breathe = (t * COMMANDER_HALO_BREATHE_FREQ_RAD).sin();
    let scale_xz = (1.0 + breathe * COMMANDER_HALO_PULSE_AMPLITUDE).clamp(
        1.0 - COMMANDER_HALO_PULSE_AMPLITUDE,
        1.0 + COMMANDER_HALO_PULSE_AMPLITUDE,
    );
    let emissive_norm = (breathe + 1.0) * 0.5;
    let emissive_intensity = COMMANDER_HALO_EMISSIVE_MIN
        + (COMMANDER_HALO_EMISSIVE_MAX - COMMANDER_HALO_EMISSIVE_MIN) * emissive_norm;
    let yaw_radians = wrap_phase_radians(t * COMMANDER_HALO_SPIN_RATE_RAD);
    CommanderHaloSample {
        scale_xz: sanitize_finite_f32(scale_xz, 1.0),
        yaw_radians,
        emissive_intensity: sanitize_finite_f32(emissive_intensity, 1.0)
            .clamp(COMMANDER_HALO_EMISSIVE_MIN, COMMANDER_HALO_EMISSIVE_MAX),
        visible,
    }
}

/// Bounded deterministic sample of a floating holographic crystal prism's bob and rotation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HoloCrystalSample {
    /// Elevation-scaled vertical offset in tabletop meters.
    pub height_offset: f32,
    /// Wrapped Y-axis spin angle in `[0.0, TAU)`.
    pub yaw_radians: f32,
    /// Wrapped X-axis tilt spin angle in `[0.0, TAU)`.
    pub pitch_radians: f32,
    /// Visibility respecting `TacticalFlatOverlay`.
    pub visible: bool,
}

/// Evaluates floating holographic crystal gentle bob and dual-axis rotation.
///
/// Honors `reduced_motion` by holding the crystal steady at its resting elevation with zero spin.
#[must_use]
pub fn sample_holo_crystal(
    time_secs: f32,
    bob_phase: f32,
    base_height: f32,
    elevation: f32,
    flat_mode: bool,
    reduced_motion: bool,
) -> HoloCrystalSample {
    let elev = sanitize_finite_f32(elevation, 1.0).clamp(0.0, 1.0);
    let base = sanitize_finite_f32(base_height, 0.0).clamp(0.0, 10.0);
    let visible = !(flat_mode && elev <= f32::EPSILON);
    if reduced_motion {
        return HoloCrystalSample {
            height_offset: sanitize_finite_f32(base * elev, 0.0),
            yaw_radians: 0.0,
            pitch_radians: 0.0,
            visible,
        };
    }
    let t = sanitize_dt_secs(time_secs);
    let phase = wrap_phase_radians(bob_phase);
    let bob = (t * HOLO_CRYSTAL_BOB_FREQ_RAD + phase).sin() * HOLO_CRYSTAL_BOB_AMPLITUDE;
    let clamped_bob = sanitize_finite_f32(bob, 0.0)
        .clamp(-HOLO_CRYSTAL_BOB_AMPLITUDE, HOLO_CRYSTAL_BOB_AMPLITUDE);
    let height_offset = sanitize_finite_f32((base + clamped_bob) * elev, 0.0);
    HoloCrystalSample {
        height_offset,
        yaw_radians: wrap_phase_radians(t * HOLO_CRYSTAL_SPIN_Y_RATE_RAD),
        pitch_radians: wrap_phase_radians(t * HOLO_CRYSTAL_SPIN_X_RATE_RAD),
        visible,
    }
}

/// Computes an eased 90-degree yaw tap angle (`0.0` untapped to `-FRAC_PI_2` tapped).
#[must_use]
pub fn tap_angle_eased(progress: f32) -> f32 {
    -FRAC_PI_2 * ease_in_out_cubic(progress)
}

/// Computes the logarithmic mesh count (`1..=5`) representing a token/permanent stack.
///
/// Even at `1,000,000` (or `u64::MAX`) tokens, a single stack renders at most `5` meshes:
/// - `0..=1` => `1`
/// - `2..=9` => `2`
/// - `10..=99` => `3`
/// - `100..=9_999` => `4`
/// - `10_000+` => `5`
#[must_use]
pub const fn logarithmic_token_fan_count(token_count: u64) -> usize {
    if token_count <= 1 {
        1
    } else if token_count < 10 {
        2
    } else if token_count < 100 {
        3
    } else if token_count < 10_000 {
        4
    } else {
        MAX_TOKEN_FAN_LAYERS
    }
}

/// Enforces a global mesh cap (such as [`MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M`] = `64`) across
/// all active cluster stacks while preserving at least `1` base slab per cluster when possible.
#[must_use]
pub fn enforce_global_token_fan_mesh_budget(counts: &[u64], max_total_meshes: usize) -> Vec<usize> {
    let mut alloc: Vec<usize> = counts
        .iter()
        .map(|&c| logarithmic_token_fan_count(c))
        .collect();
    let mut total: usize = alloc.iter().copied().fold(0_usize, usize::saturating_add);

    if total <= max_total_meshes {
        return alloc;
    }

    // Trim extra fan layers deterministically from smallest-count clusters first so the largest
    // stacks (such as a 1,000,000-token cluster) keep their full 5-layer logarithmic fan.
    let mut indices: Vec<usize> = (0..counts.len()).collect();
    indices.sort_by_key(|&i| (counts[i], i));
    for &idx in &indices {
        while total > max_total_meshes && alloc[idx] > 1 {
            alloc[idx] -= 1;
            total -= 1;
        }
        if total <= max_total_meshes {
            break;
        }
    }
    alloc
}

/// Local-space offset for one backing card slab in a logarithmic 3D token stack fan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TokenFanLayerOffset {
    /// Backing layer index (`1..=4`, behind the primary card slab at index `0`).
    pub layer_index: usize,
    /// Local translation `[x, y, z]` relative to the primary card slab.
    pub local_translation: [f32; 3],
    /// Subtle clockwise fan yaw splay in radians.
    pub local_yaw_radians: f32,
}

/// Returns `0..=4` backing slab offsets representing a logarithmic 3D token stack fan.
#[must_use]
pub fn compute_token_fan_offsets(token_count: u64) -> Vec<TokenFanLayerOffset> {
    let desired = logarithmic_token_fan_count(token_count);
    compute_token_fan_offsets_for_total_layers(desired)
}

/// Returns `total_layers - 1` backing slab offsets (clamped to `1..=5` total layers).
#[must_use]
pub fn compute_token_fan_offsets_for_total_layers(total_layers: usize) -> Vec<TokenFanLayerOffset> {
    let total = total_layers.clamp(1, MAX_TOKEN_FAN_LAYERS);
    let backing = total.saturating_sub(1);
    (1..=backing)
        .map(|layer_index| {
            let fi = layer_index as f32;
            TokenFanLayerOffset {
                layer_index,
                local_translation: [0.075 * fi, -0.026 * fi, -0.055 * fi],
                local_yaw_radians: -0.042 * fi,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_mana_color_classifies_all_seven_categories() {
        assert_eq!(
            StackManaColor::from_color_identity("W"),
            StackManaColor::White
        );
        assert_eq!(
            StackManaColor::from_color_identity("U"),
            StackManaColor::Blue
        );
        assert_eq!(
            StackManaColor::from_color_identity("B"),
            StackManaColor::Black
        );
        assert_eq!(
            StackManaColor::from_color_identity("R"),
            StackManaColor::Red
        );
        assert_eq!(
            StackManaColor::from_color_identity("G"),
            StackManaColor::Green
        );
        assert_eq!(
            StackManaColor::from_color_identity("WU"),
            StackManaColor::Multicolor
        );
        assert_eq!(
            StackManaColor::from_color_identity("C"),
            StackManaColor::Colorless
        );
        assert_eq!(
            StackManaColor::from_color_identity(""),
            StackManaColor::Colorless
        );
    }

    #[test]
    fn spell_stack_poses_order_lifo_and_cap_visible_slots() {
        let items: Vec<SpellStackItemSpec> = (1..=15_u64)
            .map(|id| {
                let color = match id % 5 {
                    0 => "W",
                    1 => "U",
                    2 => "B",
                    3 => "R",
                    _ => "G",
                };
                SpellStackItemSpec::new(
                    ObjectId(id),
                    format!("Spell {id}"),
                    "Instant",
                    color,
                    "",
                    0,
                )
            })
            .collect();

        let poses = compute_spell_stack_poses(&items, SPELL_STACK_ANCHOR);
        assert_eq!(poses.len(), SPELL_STACK_MAX_VISIBLE_SLOTS);
        // Top of stack is the newest spell (ObjectId(15)) with resolve_order == 1.
        let top = poses.last().expect("top pose present");
        assert_eq!(top.object_id, ObjectId(15));
        assert_eq!(top.resolve_order, 1);
        assert!(top.is_top_of_stack);

        let bottom = poses.first().expect("bottom pose present");
        assert_eq!(bottom.object_id, ObjectId(4));
        assert_eq!(bottom.resolve_order, SPELL_STACK_MAX_VISIBLE_SLOTS);
        assert!(!bottom.is_top_of_stack);
        assert!(top.position[1] > bottom.position[1]);
        assert!(top.beam_height > bottom.beam_height);
    }

    #[test]
    fn attack_and_block_lunge_arcs_peak_emit_impact_once_and_return_to_origin() {
        let mut atk =
            CombatLungeState::new(CombatLungeKind::Attack, [0.0, 0.0, 2.0], [0.0, 0.0, -2.0]);
        assert_eq!(atk.sample_offset(), [0.0, 0.0, 0.0]);
        let mut impacts = 0;
        for _ in 0..5 {
            if atk.tick(0.05) {
                impacts += 1;
            }
        }
        assert_eq!(impacts, 1, "apex impact must fire exactly once");
        let mid = atk.sample_offset();
        assert!(mid[1] > 0.5, "attack lunge should arc upward: {mid:?}");
        assert!(
            mid[2] < -1.0,
            "attack lunge should move toward target: {mid:?}"
        );

        for _ in 0..10 {
            if atk.tick(0.05) {
                impacts += 1;
            }
        }
        assert_eq!(impacts, 1);
        assert!(atk.is_finished());
        let end = atk.sample_offset();
        assert!(end[0].abs() < 1e-5 && end[1].abs() < 1e-5 && end[2].abs() < 1e-5);

        let blk = CombatLungeState::new(CombatLungeKind::Block, [0.0, 0.0, -2.0], [0.0, 0.0, 2.0]);
        assert!(blk.peak_height < atk.peak_height);
    }

    #[test]
    fn tap_angle_easing_is_smooth_and_reaches_exact_90_degrees() {
        assert!((tap_angle_eased(0.0) - 0.0).abs() < 1e-6);
        assert!((tap_angle_eased(1.0) - (-FRAC_PI_2)).abs() < 1e-6);
        assert!((tap_angle_eased(0.5) - (-FRAC_PI_2 * 0.5)).abs() < 1e-5);
        assert!(tap_angle_eased(0.2).abs() < FRAC_PI_2 * 0.2);
    }

    #[test]
    fn logarithmic_token_fan_caps_at_five_and_global_budget_stays_under_64_at_1m() {
        assert_eq!(logarithmic_token_fan_count(0), 1);
        assert_eq!(logarithmic_token_fan_count(1), 1);
        assert_eq!(logarithmic_token_fan_count(5), 2);
        assert_eq!(logarithmic_token_fan_count(50), 3);
        assert_eq!(logarithmic_token_fan_count(100), 4);
        assert_eq!(logarithmic_token_fan_count(10_000), 5);
        assert_eq!(logarithmic_token_fan_count(1_000_000), 5);
        assert_eq!(logarithmic_token_fan_count(u64::MAX), 5);

        let offsets_1m = compute_token_fan_offsets(1_000_000);
        assert_eq!(offsets_1m.len(), 4); // 1 base + 4 backing = 5 meshes total.

        // Twenty huge token stacks totaling >1M tokens must trim cleanly to <= 64 total meshes.
        let counts: Vec<u64> = (0..20)
            .map(|i| if i == 0 { 1_000_000 } else { 10_000 })
            .collect();
        let alloc = enforce_global_token_fan_mesh_budget(&counts, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
        let total: usize = alloc.iter().sum();
        assert!(total <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
        assert_eq!(alloc[0], 5, "largest 1M stack keeps full 5-layer fan");
    }
}
