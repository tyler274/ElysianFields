//! Continuous 3D scalp orientation and flow field supporting parting lines,
//! crown whorls, forehead bangs rooting, temple framing pockets, braid-wall
//! seams, and multi-ponytail gather collars.

use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

use crate::math::{Vec3, smoothstep};

/// Parting seam splitting scalp hair flow laterally to either side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PartingLine {
    pub start: Vec3,
    pub end: Vec3,
    pub width: f32,
    pub strength: f32,
}

/// Crown whorl vortex adding spiral swirl and radial splay around a center.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Whorl {
    pub center: Vec3,
    pub radius: f32,
    pub spin: f32,
    pub radial_bias: f32,
}

/// Forehead bangs rooting region steering locks smoothly forward and down.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BangsZone {
    pub forehead_center: Vec3,
    pub half_width: f32,
    pub height: f32,
    pub drop_dir: Vec3,
    pub strength: f32,
}

/// Left or right temple framing pocket sweeping strands softly past the brow.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TemplePocket {
    pub side_sign: f32,
    pub center: Vec3,
    pub radius: f32,
    pub sweep_dir: Vec3,
    pub strength: f32,
}

/// Braid-wall seam concentrating adjacent flow inward toward a plait axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BraidWallSeam {
    pub start: Vec3,
    pub end: Vec3,
    pub width: f32,
    pub strength: f32,
}

/// Ponytail/bun gather collar pulling strands inside `influence_radius` toward
/// an elastic tie anchor and tagging them with `id` (`tie_group_id`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PonytailCollar {
    pub id: u16,
    pub anchor: Vec3,
    pub gather_dir: Vec3,
    pub influence_radius: f32,
    pub collar_radius: f32,
    pub stiffness: f32,
}

/// Result of evaluating the continuous 3D hair flow field at a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlowEval {
    /// Unit flow direction at the queried position.
    pub tangent: Vec3,
    /// Assigned tie group (`0` when free-flowing, `collar.id` when gathered).
    pub tie_group_id: u16,
    /// Blend weight `[0.0, 1.0]` toward the active ponytail collar.
    pub tie_weight: f32,
    /// Active collar anchor if `tie_group_id != 0`.
    pub tie_anchor: Option<Vec3>,
    /// Active collar radius if `tie_group_id != 0`.
    pub tie_collar_radius: f32,
    /// Forehead bangs weight `[0.0, 1.0]`.
    pub bangs_weight: f32,
    /// Braid-wall seam weight `[0.0, 1.0]`.
    pub braid_seam_weight: f32,
    /// Signed side of the dominant parting line (`-1.0` left, `+1.0` right).
    pub parting_sign: f32,
}

/// Continuous 3D hair flow field combining anatomic grooming primitives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairFlowField {
    pub gravity_dir: Vec3,
    pub parting_lines: Vec<PartingLine>,
    pub whorls: Vec<Whorl>,
    pub bangs: Vec<BangsZone>,
    pub temple_pockets: Vec<TemplePocket>,
    pub braid_seams: Vec<BraidWallSeam>,
    pub ponytail_collars: Vec<PonytailCollar>,
}

impl Default for HairFlowField {
    fn default() -> Self {
        Self::center_part_layered()
    }
}

impl HairFlowField {
    /// Center-parted layered style with crown whorl, light bangs, and temple pockets.
    #[must_use]
    pub fn center_part_layered() -> Self {
        Self {
            gravity_dir: Vec3::new(0.0, -1.0, 0.0),
            parting_lines: vec![PartingLine {
                start: Vec3::new(0.0, 0.082, 0.072),
                end: Vec3::new(0.0, 0.104, -0.025),
                width: 0.055,
                strength: 1.15,
            }],
            whorls: vec![Whorl {
                center: Vec3::new(0.008, 0.098, -0.036),
                radius: 0.055,
                spin: 0.65,
                radial_bias: 0.9,
            }],
            bangs: vec![BangsZone {
                forehead_center: Vec3::new(0.0, 0.068, 0.078),
                half_width: 0.056,
                height: 0.042,
                drop_dir: Vec3::new(0.0, -0.92, 0.39),
                strength: 1.35,
            }],
            temple_pockets: vec![
                TemplePocket {
                    side_sign: -1.0,
                    center: Vec3::new(-0.074, 0.024, 0.056),
                    radius: 0.042,
                    sweep_dir: Vec3::new(-0.18, -0.96, 0.22),
                    strength: 1.0,
                },
                TemplePocket {
                    side_sign: 1.0,
                    center: Vec3::new(0.074, 0.024, 0.056),
                    radius: 0.042,
                    sweep_dir: Vec3::new(0.18, -0.96, 0.22),
                    strength: 1.0,
                },
            ],
            braid_seams: Vec::new(),
            ponytail_collars: Vec::new(),
        }
    }

    /// Twin-tail gather preset with forehead bangs and dual lateral collars.
    #[must_use]
    pub fn twin_tails_with_bangs() -> Self {
        let mut field = Self::center_part_layered();
        field.ponytail_collars = vec![
            PonytailCollar {
                id: 1,
                anchor: Vec3::new(-0.105, 0.028, -0.055),
                gather_dir: Vec3::new(-0.32, -0.91, -0.25),
                influence_radius: 0.14,
                collar_radius: 0.015,
                stiffness: 0.85,
            },
            PonytailCollar {
                id: 2,
                anchor: Vec3::new(0.105, 0.028, -0.055),
                gather_dir: Vec3::new(0.32, -0.91, -0.25),
                influence_radius: 0.14,
                collar_radius: 0.015,
                stiffness: 0.85,
            },
        ];
        field
    }

    /// Side-parted braid preset with a rear braid-wall seam and collar tie.
    #[must_use]
    pub fn braided_side_part() -> Self {
        let mut field = Self::center_part_layered();
        field.parting_lines = vec![PartingLine {
            start: Vec3::new(0.028, 0.080, 0.068),
            end: Vec3::new(0.022, 0.100, -0.032),
            width: 0.060,
            strength: 1.25,
        }];
        field.braid_seams = vec![BraidWallSeam {
            start: Vec3::new(0.0, 0.060, -0.070),
            end: Vec3::new(0.0, -0.060, -0.095),
            width: 0.052,
            strength: 1.35,
        }];
        field.ponytail_collars = vec![PonytailCollar {
            id: 1,
            anchor: Vec3::new(0.0, -0.058, -0.102),
            gather_dir: Vec3::new(0.0, -0.98, -0.18),
            influence_radius: 0.11,
            collar_radius: 0.018,
            stiffness: 0.90,
        }];
        field
    }

    /// Evaluates the continuous flow field at world/head-local `point` with
    /// local outward scalp normal `scalp_normal`.
    #[must_use]
    pub fn evaluate(&self, point: Vec3, scalp_normal: Vec3) -> FlowEval {
        let n = scalp_normal.normalized_or(Vec3::UNIT_Y);
        let gravity = self.gravity_dir.normalized_or(Vec3::new(0.0, -1.0, 0.0));
        // Base tangent follows gravity projected onto scalp surface.
        let mut flow = gravity
            .project_onto_plane(n)
            .normalized_or(Vec3::new(0.0, -1.0, 0.0));

        // 1. Parting lines split hair laterally away from the seam.
        let mut parting_sign = if point.x >= 0.0 { 1.0 } else { -1.0 };
        for part in &self.parting_lines {
            let (closest, ab) = closest_on_segment(point, part.start, part.end);
            let axis = ab.normalized_or(Vec3::UNIT_Z);
            let offset = point.sub(closest);
            let dist = offset.len();
            if dist <= part.width && part.width > 1.0e-5 {
                let w = (1.0 - smoothstep(0.0, part.width, dist)) * part.strength;
                let lateral = axis.cross(n).normalized_or(Vec3::UNIT_X);
                let side = if offset.dot(lateral) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                parting_sign = side;
                flow = flow.add(lateral.scale(side * w));
            }
        }

        // 2. Crown whorls add radial splay plus tangential swirl.
        for whorl in &self.whorls {
            let offset = point.sub(whorl.center).project_onto_plane(n);
            let dist = offset.len();
            if dist <= whorl.radius && whorl.radius > 1.0e-5 {
                let w = 1.0 - smoothstep(0.0, whorl.radius, dist);
                let radial = offset.normalized_or(Vec3::UNIT_X);
                let swirl = n.cross(radial).normalized_or(Vec3::UNIT_Z);
                flow = flow
                    .add(radial.scale(whorl.radial_bias * w))
                    .add(swirl.scale(whorl.spin * w));
            }
        }

        // 3. Forehead bangs zone redirects forward hairline locks downward.
        let mut bangs_weight = 0.0_f32;
        for zone in &self.bangs {
            let dx = (point.x - zone.forehead_center.x).abs();
            let dy = (point.y - zone.forehead_center.y).abs();
            let dz = point.z - (zone.forehead_center.z - 0.045);
            if dx <= zone.half_width && dy <= zone.height && dz >= 0.0 {
                let wx = 1.0 - smoothstep(0.0, zone.half_width, dx);
                let wy = 1.0 - smoothstep(0.0, zone.height, dy);
                let w = (wx * wy).clamp(0.0, 1.0);
                bangs_weight = bangs_weight.max(w);
                let dir = zone.drop_dir.normalized_or(Vec3::new(0.0, -0.92, 0.39));
                flow = flow.add(dir.scale(w * zone.strength));
            }
        }

        // 4. Temple pockets shape cheek-framing locks.
        for pocket in &self.temple_pockets {
            if point.x * pocket.side_sign < -0.01 {
                continue;
            }
            let dist = point.dist(pocket.center);
            if dist <= pocket.radius && pocket.radius > 1.0e-5 {
                let w = (1.0 - smoothstep(0.0, pocket.radius, dist)) * pocket.strength;
                let dir = pocket.sweep_dir.normalized_or(gravity);
                flow = flow.add(dir.scale(w));
            }
        }

        // 5. Braid-wall seams draw flow smoothly toward the seam axis.
        let mut braid_seam_weight = 0.0_f32;
        for seam in &self.braid_seams {
            let (closest, ab) = closest_on_segment(point, seam.start, seam.end);
            let to_seam = closest.sub(point);
            let dist = to_seam.len();
            if dist <= seam.width && seam.width > 1.0e-5 {
                let w = 1.0 - smoothstep(0.0, seam.width, dist);
                braid_seam_weight = braid_seam_weight.max(w);
                let axis = ab.normalized_or(gravity);
                let inward = to_seam.normalized_or(axis);
                flow = flow
                    .add(inward.scale(0.55 * w * seam.strength))
                    .add(axis.scale(0.65 * w * seam.strength));
            }
        }

        // 6. Multi-ponytail gather collars attract nearby strands toward tie rings.
        let mut best_collar: Option<PonytailCollar> = None;
        let mut best_weight = 0.0_f32;
        for &collar in &self.ponytail_collars {
            // Do not pull forehead bangs backward into rear collars.
            if bangs_weight > 0.65 {
                continue;
            }
            let dist = point.dist(collar.anchor);
            if dist <= collar.influence_radius && collar.influence_radius > 1.0e-5 {
                let w = (1.0 - smoothstep(0.0, collar.influence_radius, dist)) * collar.stiffness;
                if w > best_weight {
                    best_weight = w;
                    best_collar = Some(collar);
                }
            }
        }

        let (tie_group_id, tie_anchor, tie_collar_radius) = if let Some(collar) = best_collar {
            let to_anchor = collar.anchor.sub(point).normalized_or(collar.gather_dir);
            let g_dir = collar.gather_dir.normalized_or(gravity);
            let blend = best_weight.clamp(0.0, 1.0);
            flow = flow.lerp(to_anchor.lerp(g_dir, 0.25), blend * 0.82);
            (collar.id, Some(collar.anchor), collar.collar_radius)
        } else {
            (0, None, 0.0)
        };

        FlowEval {
            tangent: flow.normalized_or(gravity),
            tie_group_id,
            tie_weight: best_weight.clamp(0.0, 1.0),
            tie_anchor,
            tie_collar_radius,
            bangs_weight: bangs_weight.clamp(0.0, 1.0),
            braid_seam_weight: braid_seam_weight.clamp(0.0, 1.0),
            parting_sign,
        }
    }
}

fn closest_on_segment(p: Vec3, a: Vec3, b: Vec3) -> (Vec3, Vec3) {
    let ab = b.sub(a);
    let len_sq = ab.len_sq();
    if len_sq <= 1.0e-12 {
        return (a, Vec3::UNIT_Z);
    }
    let t = (p.sub(a).dot(ab) / len_sq).clamp(0.0, 1.0);
    (a.add(ab.scale(t)), ab)
}
