//! Transform gizmo math with grid snapping, unit-quaternion normalization, and reversible commands.

use serde::{Deserialize, Serialize};

use crate::SceneStudioError;
use crate::history::SceneEditCommand;
use crate::scene_doc::{EfSceneDoc, Transform3D};

/// Minimum allowed component value for scale edits produced by [`compute_gizmo_edit`].
pub const MIN_GIZMO_SCALE: f32 = 1e-4;

/// Active transform manipulation mode for a viewport gizmo drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GizmoMode {
    /// Adds delta along the selected axis mask to `translation`.
    Translate,
    /// Rotates around the selected axis by `delta` degrees in local space.
    Rotate,
    /// Adds delta along the selected axis mask to `scale`, clamped to `>= MIN_GIZMO_SCALE`.
    Scale,
}

/// Axis constraint mask applied during a gizmo drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GizmoAxis {
    /// Local X axis.
    X,
    /// Local Y axis.
    Y,
    /// Local Z axis.
    Z,
    /// Local XY plane.
    XY,
    /// Local XZ plane.
    XZ,
    /// Local YZ plane.
    YZ,
    /// Uniform XYZ axes.
    Uniform,
}

impl GizmoAxis {
    const fn mask(self) -> [f32; 3] {
        match self {
            Self::X => [1.0, 0.0, 0.0],
            Self::Y => [0.0, 1.0, 0.0],
            Self::Z => [0.0, 0.0, 1.0],
            Self::XY => [1.0, 1.0, 0.0],
            Self::XZ => [1.0, 0.0, 1.0],
            Self::YZ => [0.0, 1.0, 1.0],
            Self::Uniform => [1.0, 1.0, 1.0],
        }
    }

    fn unit_axis(self) -> [f32; 3] {
        let [x, y, z] = self.mask();
        let len = (x * x + y * y + z * z).sqrt();
        [x / len, y / len, z / len]
    }
}

/// Snapping policy for gizmo drag deltas.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum SnapMode {
    /// Applies raw continuous drag deltas.
    #[default]
    Disabled,
    /// Rounds drag deltas to the nearest multiple of the active step size.
    Grid,
}

/// Grid step configuration used when [`SnapMode::Grid`] is active.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnapSettings {
    /// Translation snap increment in scene units.
    pub translate_step: f32,
    /// Rotation snap increment in degrees.
    pub rotate_step_deg: f32,
    /// Scale snap increment.
    pub scale_step: f32,
    /// Active snapping policy.
    pub mode: SnapMode,
}

impl Default for SnapSettings {
    fn default() -> Self {
        Self {
            translate_step: 0.25,
            rotate_step_deg: 15.0,
            scale_step: 0.1,
            mode: SnapMode::Disabled,
        }
    }
}

/// Input parameters describing a single gizmo drag operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GizmoDragInput {
    /// Target node identifier inside an [`EfSceneDoc`].
    pub node_id: String,
    /// Transform manipulation mode.
    pub mode: GizmoMode,
    /// Constrained axis or plane.
    pub axis: GizmoAxis,
    /// Signed drag magnitude (units for Translate/Scale, degrees for Rotate).
    pub delta: f32,
    /// Snapping policy and step configuration.
    pub snap: SnapSettings,
}

/// Computed gizmo transform delta and corresponding reversible edit command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GizmoDragResult {
    /// Target node identifier.
    pub node_id: String,
    /// Node transform before the drag.
    pub before: Transform3D,
    /// Resulting validated node transform after the drag.
    pub after: Transform3D,
    /// Reversible [`SceneEditCommand::SetTransform`] ready for `apply_edit`.
    pub command: SceneEditCommand,
}

/// Computes a snapped, validated, reversible transform edit for a gizmo drag on `doc`.
pub fn compute_gizmo_edit(
    doc: &EfSceneDoc,
    input: &GizmoDragInput,
) -> Result<GizmoDragResult, SceneStudioError> {
    let Some(node) = doc.find_node(&input.node_id) else {
        return Err(SceneStudioError::NodeNotFound {
            node_id: input.node_id.clone(),
        });
    };

    if !input.delta.is_finite() {
        return Err(SceneStudioError::InvalidTransform {
            node_id: input.node_id.clone(),
            reason: "gizmo delta must be finite".to_owned(),
        });
    }

    let before = node.transform;
    before
        .validate()
        .map_err(|reason| SceneStudioError::InvalidTransform {
            node_id: input.node_id.clone(),
            reason,
        })?;

    let active_step = match input.mode {
        GizmoMode::Translate => input.snap.translate_step,
        GizmoMode::Rotate => input.snap.rotate_step_deg,
        GizmoMode::Scale => input.snap.scale_step,
    };

    if input.snap.mode == SnapMode::Grid && (!active_step.is_finite() || active_step < 0.0) {
        return Err(SceneStudioError::InvalidTransform {
            node_id: input.node_id.clone(),
            reason: "snap step must be finite and non-negative".to_owned(),
        });
    }

    let effective_delta = snap_value(input.delta, active_step, input.snap.mode);
    if !effective_delta.is_finite() {
        return Err(SceneStudioError::InvalidTransform {
            node_id: input.node_id.clone(),
            reason: "snapped gizmo delta is not finite".to_owned(),
        });
    }

    let mut after = before;
    match input.mode {
        GizmoMode::Translate => {
            let mask = input.axis.mask();
            for (dst, m) in after.translation.iter_mut().zip(mask) {
                *dst = normalize_zero(*dst + m * effective_delta);
            }
        }
        GizmoMode::Rotate => {
            let axis = input.axis.unit_axis();
            let half_rad = effective_delta.to_radians() * 0.5;
            let (sin_half, cos_half) = half_rad.sin_cos();
            let delta_quat = [
                axis[0] * sin_half,
                axis[1] * sin_half,
                axis[2] * sin_half,
                cos_half,
            ];
            let composed = quat_mul(before.rotation_xyzw, delta_quat);
            after.rotation_xyzw = normalize_quat(composed, &input.node_id)?;
        }
        GizmoMode::Scale => {
            let mask = input.axis.mask();
            for (dst, m) in after.scale.iter_mut().zip(mask) {
                let candidate = *dst + m * effective_delta;
                if !candidate.is_finite() {
                    return Err(SceneStudioError::InvalidTransform {
                        node_id: input.node_id.clone(),
                        reason: "scaled component is not finite".to_owned(),
                    });
                }
                *dst = normalize_zero(candidate.max(MIN_GIZMO_SCALE));
            }
        }
    }

    after
        .validate()
        .map_err(|reason| SceneStudioError::InvalidTransform {
            node_id: input.node_id.clone(),
            reason,
        })?;

    let command = SceneEditCommand::SetTransform {
        node_id: input.node_id.clone(),
        transform: after,
    };

    Ok(GizmoDragResult {
        node_id: input.node_id.clone(),
        before,
        after,
        command,
    })
}

fn snap_value(value: f32, step: f32, mode: SnapMode) -> f32 {
    match mode {
        SnapMode::Disabled => value,
        SnapMode::Grid => {
            if step <= 0.0 {
                value
            } else {
                (value / step).round() * step
            }
        }
    }
}

fn quat_mul(lhs: [f32; 4], rhs: [f32; 4]) -> [f32; 4] {
    let [lx, ly, lz, lw] = lhs;
    let [rx, ry, rz, rw] = rhs;
    [
        lw * rx + lx * rw + ly * rz - lz * ry,
        lw * ry - lx * rz + ly * rw + lz * rx,
        lw * rz + lx * ry - ly * rx + lz * rw,
        lw * rw - lx * rx - ly * ry - lz * rz,
    ]
}

fn normalize_quat(q: [f32; 4], node_id: &str) -> Result<[f32; 4], SceneStudioError> {
    let norm_sq: f32 = q.iter().map(|v| v * v).sum();
    let norm = norm_sq.sqrt();
    if !norm.is_finite() || norm <= f32::EPSILON {
        return Err(SceneStudioError::InvalidTransform {
            node_id: node_id.to_owned(),
            reason: "rotation quaternion collapsed to zero or non-finite norm".to_owned(),
        });
    }
    Ok([
        normalize_zero(q[0] / norm),
        normalize_zero(q[1] / norm),
        normalize_zero(q[2] / norm),
        normalize_zero(q[3] / norm),
    ])
}

fn normalize_zero(v: f32) -> f32 {
    if v == 0.0 { 0.0 } else { v }
}
