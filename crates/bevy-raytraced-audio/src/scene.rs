//! Room, slab wall, hallway, portal doorway, and outdoor ground geometry helpers.

use crate::bvh::{AcousticBvh, AcousticMesh};
use crate::material::{MaterialId, MaterialLibrary};
use crate::math::Vec3;

/// Principal axis along which a hallway extends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HallwayAxis {
    /// Corridor extends along the world X axis.
    X,
    /// Corridor extends along the world Z axis.
    Z,
}

/// Complete dynamic acoustic scene pairing a BVH with a material library.
#[derive(Debug, Clone)]
pub struct AcousticScene {
    /// Dynamic median-split BVH containing scene geometry.
    pub bvh: AcousticBvh,
    /// Material lookup table referenced by triangle material IDs.
    pub materials: MaterialLibrary,
}

impl Default for AcousticScene {
    fn default() -> Self {
        Self::empty()
    }
}

impl AcousticScene {
    /// Creates an empty scene with all nine default material presets loaded.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            bvh: AcousticBvh::default(),
            materials: MaterialLibrary::with_presets(),
        }
    }

    /// Creates a scene from a mesh and default preset library.
    #[must_use]
    pub fn from_mesh(mesh: AcousticMesh) -> Self {
        Self {
            bvh: AcousticBvh::from_mesh(mesh),
            materials: MaterialLibrary::with_presets(),
        }
    }

    /// Creates a scene from a mesh and custom material library.
    #[must_use]
    pub fn new(mesh: AcousticMesh, materials: MaterialLibrary) -> Self {
        Self {
            bvh: AcousticBvh::from_mesh(mesh),
            materials,
        }
    }

    /// Rebuilds the BVH from scratch.
    pub fn rebuild(&mut self) {
        self.bvh.rebuild();
    }

    /// Refits BVH bounding boxes after dynamic geometry motion.
    pub fn refit(&mut self) {
        self.bvh.refit();
    }

    /// Enables or disables all geometry belonging to `group_id`.
    pub fn set_group_enabled(&mut self, group_id: u32, enabled: bool) -> usize {
        self.bvh.set_group_enabled(group_id, enabled)
    }

    /// Translates all geometry belonging to `group_id` and refits the BVH.
    pub fn translate_group(&mut self, group_id: u32, delta: Vec3) -> usize {
        self.bvh.translate_group(group_id, delta)
    }
}

/// Builds a closed axis-aligned rectangular room with distinct wall, floor, and ceiling materials.
#[must_use]
pub fn build_box_room_materials(
    center: Vec3,
    size: Vec3,
    wall_mat: MaterialId,
    floor_mat: MaterialId,
    ceiling_mat: MaterialId,
    group_id: u32,
) -> AcousticMesh {
    let hx = size.x().abs() * 0.5;
    let hy = size.y().abs() * 0.5;
    let hz = size.z().abs() * 0.5;
    let (cx, cy, cz) = (center.x(), center.y(), center.z());

    let p000 = Vec3::new(cx - hx, cy - hy, cz - hz);
    let p100 = Vec3::new(cx + hx, cy - hy, cz - hz);
    let p101 = Vec3::new(cx + hx, cy - hy, cz + hz);
    let p001 = Vec3::new(cx - hx, cy - hy, cz + hz);

    let p010 = Vec3::new(cx - hx, cy + hy, cz - hz);
    let p110 = Vec3::new(cx + hx, cy + hy, cz - hz);
    let p111 = Vec3::new(cx + hx, cy + hy, cz + hz);
    let p011 = Vec3::new(cx - hx, cy + hy, cz + hz);

    let mut mesh = AcousticMesh::new();
    // Floor (+Y inward normal)
    mesh.push_quad(p000, p001, p101, p100, floor_mat, group_id);
    // Ceiling (-Y inward normal)
    mesh.push_quad(p010, p110, p111, p011, ceiling_mat, group_id);
    // -X wall (+X inward normal)
    mesh.push_quad(p000, p010, p011, p001, wall_mat, group_id);
    // +X wall (-X inward normal)
    mesh.push_quad(p100, p101, p111, p110, wall_mat, group_id);
    // -Z wall (+Z inward normal)
    mesh.push_quad(p000, p100, p110, p010, wall_mat, group_id);
    // +Z wall (-Z inward normal)
    mesh.push_quad(p001, p011, p111, p101, wall_mat, group_id);
    mesh
}

/// Builds a closed axis-aligned rectangular room using a single uniform material.
#[must_use]
pub fn build_box_room(
    center: Vec3,
    size: Vec3,
    material_id: MaterialId,
    group_id: u32,
) -> AcousticMesh {
    build_box_room_materials(
        center,
        size,
        material_id,
        material_id,
        material_id,
        group_id,
    )
}

/// Builds a closed rectangular solid slab (wall, pillar, or door leaf).
#[must_use]
pub fn build_slab_wall(
    center: Vec3,
    size: Vec3,
    material_id: MaterialId,
    group_id: u32,
) -> AcousticMesh {
    build_box_room(center, size, material_id, group_id)
}

/// Builds an open-ended hallway enclosing floor, ceiling, and both side walls.
#[must_use]
pub fn build_hallway(
    center: Vec3,
    width: f32,
    height: f32,
    length: f32,
    axis: HallwayAxis,
    material_id: MaterialId,
    group_id: u32,
) -> AcousticMesh {
    let hw = width.abs() * 0.5;
    let hh = height.abs() * 0.5;
    let hl = length.abs() * 0.5;
    let (cx, cy, cz) = (center.x(), center.y(), center.z());

    let (hx, hz) = match axis {
        HallwayAxis::X => (hl, hw),
        HallwayAxis::Z => (hw, hl),
    };

    let p000 = Vec3::new(cx - hx, cy - hh, cz - hz);
    let p100 = Vec3::new(cx + hx, cy - hh, cz - hz);
    let p101 = Vec3::new(cx + hx, cy - hh, cz + hz);
    let p001 = Vec3::new(cx - hx, cy - hh, cz + hz);

    let p010 = Vec3::new(cx - hx, cy + hh, cz - hz);
    let p110 = Vec3::new(cx + hx, cy + hh, cz - hz);
    let p111 = Vec3::new(cx + hx, cy + hh, cz + hz);
    let p011 = Vec3::new(cx - hx, cy + hh, cz + hz);

    let mut mesh = AcousticMesh::new();
    // Floor and ceiling
    mesh.push_quad(p000, p001, p101, p100, material_id, group_id);
    mesh.push_quad(p010, p110, p111, p011, material_id, group_id);
    match axis {
        HallwayAxis::X => {
            // Side walls along -Z and +Z
            mesh.push_quad(p000, p100, p110, p010, material_id, group_id);
            mesh.push_quad(p001, p011, p111, p101, material_id, group_id);
        }
        HallwayAxis::Z => {
            // Side walls along -X and +X
            mesh.push_quad(p000, p010, p011, p001, material_id, group_id);
            mesh.push_quad(p100, p101, p111, p110, material_id, group_id);
        }
    }
    mesh
}

/// Configuration for [`build_wall_with_portal`].
#[derive(Debug, Clone, Copy)]
pub struct PortalWallSpec {
    /// Center of the wall bottom-to-top bounding box.
    pub center: Vec3,
    /// Total wall width along the X axis.
    pub wall_width: f32,
    /// Total wall height along the Y axis.
    pub wall_height: f32,
    /// Wall thickness along the Z axis.
    pub wall_thickness: f32,
    /// Portal horizontal offset relative to `center.x()`.
    pub portal_offset_x: f32,
    /// Width of the doorway opening.
    pub portal_width: f32,
    /// Height of the doorway opening from the bottom of the wall.
    pub portal_height: f32,
    /// Material assigned to the wall surround.
    pub wall_material: MaterialId,
    /// Group ID assigned to the wall surround.
    pub wall_group_id: u32,
    /// Optional removable door leaf filling the portal opening.
    pub door_material: Option<MaterialId>,
    /// Group ID assigned to the optional door leaf.
    pub door_group_id: u32,
}

/// Builds a wall aligned perpendicular to Z with a doorway portal cutout and an
/// optional toggleable door leaf slab filling the opening.
#[must_use]
pub fn build_wall_with_portal(spec: PortalWallSpec) -> AcousticMesh {
    let mut mesh = AcousticMesh::new();
    let half_w = spec.wall_width.abs() * 0.5;
    let half_h = spec.wall_height.abs() * 0.5;
    let thick = spec.wall_thickness.abs().max(0.02);

    let min_x = spec.center.x() - half_w;
    let max_x = spec.center.x() + half_w;
    let min_y = spec.center.y() - half_h;
    let max_y = spec.center.y() + half_h;

    let portal_cx = spec.center.x() + spec.portal_offset_x;
    let portal_hw = spec.portal_width.abs() * 0.5;
    let portal_min_x = (portal_cx - portal_hw).clamp(min_x, max_x);
    let portal_max_x = (portal_cx + portal_hw).clamp(min_x, max_x);
    let portal_top_y = (min_y + spec.portal_height.abs()).clamp(min_y, max_y);

    // Left jamb
    let left_w = portal_min_x - min_x;
    if left_w > 0.01 {
        mesh.append(build_slab_wall(
            Vec3::new(min_x + left_w * 0.5, spec.center.y(), spec.center.z()),
            Vec3::new(left_w, spec.wall_height.abs(), thick),
            spec.wall_material,
            spec.wall_group_id,
        ));
    }

    // Right jamb
    let right_w = max_x - portal_max_x;
    if right_w > 0.01 {
        mesh.append(build_slab_wall(
            Vec3::new(
                portal_max_x + right_w * 0.5,
                spec.center.y(),
                spec.center.z(),
            ),
            Vec3::new(right_w, spec.wall_height.abs(), thick),
            spec.wall_material,
            spec.wall_group_id,
        ));
    }

    // Lintel above doorway
    let lintel_h = max_y - portal_top_y;
    let opening_w = portal_max_x - portal_min_x;
    if lintel_h > 0.01 && opening_w > 0.01 {
        mesh.append(build_slab_wall(
            Vec3::new(
                portal_min_x + opening_w * 0.5,
                portal_top_y + lintel_h * 0.5,
                spec.center.z(),
            ),
            Vec3::new(opening_w, lintel_h, thick),
            spec.wall_material,
            spec.wall_group_id,
        ));
    }

    // Optional toggleable door slab
    if let Some(door_mat) = spec.door_material
        && opening_w > 0.01
        && portal_top_y - min_y > 0.01
    {
        let door_h = portal_top_y - min_y;
        mesh.append(build_slab_wall(
            Vec3::new(
                portal_min_x + opening_w * 0.5,
                min_y + door_h * 0.5,
                spec.center.z(),
            ),
            Vec3::new(opening_w, door_h, thick.min(0.12)),
            door_mat,
            spec.door_group_id,
        ));
    }

    mesh
}

/// Builds a horizontal ground plane centered at `center`.
#[must_use]
pub fn build_ground_plane(
    center: Vec3,
    half_extent_x: f32,
    half_extent_z: f32,
    material_id: MaterialId,
    group_id: u32,
) -> AcousticMesh {
    let hx = half_extent_x.abs();
    let hz = half_extent_z.abs();
    let y = center.y();
    let mut mesh = AcousticMesh::new();
    mesh.push_quad(
        Vec3::new(center.x() - hx, y, center.z() - hz),
        Vec3::new(center.x() - hx, y, center.z() + hz),
        Vec3::new(center.x() + hx, y, center.z() + hz),
        Vec3::new(center.x() + hx, y, center.z() - hz),
        material_id,
        group_id,
    );
    mesh
}
