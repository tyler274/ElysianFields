//! Deterministic Wavefront `.obj` hair-card exporter and JSON groom manifest
//! serializer emitting summary metrics and checksums with zero binary blobs.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::AnyHairGroom;
use crate::cards::{HairCardMesh, LodTier};
use crate::math::fnv1a_64;

/// Errors returned while serializing manifests.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("failed to serialize groom manifest JSON: {0}")]
    Json(#[from] serde_json::Error),
}

/// Summary metrics for one exported hair-card LOD tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LodManifestEntry {
    pub lod: String,
    pub card_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
}

/// Summary metrics and checksums for the procedural multi-plane atlas maps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtlasManifestEntry {
    pub width: usize,
    pub height: usize,
    pub columns: usize,
    pub albedo_coverage: f32,
    pub albedo_alpha_fnv1a64: String,
    pub normal_flow_fnv1a64: String,
    pub strand_data_fnv1a64: String,
}

/// Compact, deterministic JSON groom manifest with zero raw binary payloads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroomManifest {
    pub schema_version: u32,
    pub master_guide_count: usize,
    pub child_strand_count: usize,
    pub flyaway_strand_count: usize,
    pub tie_group_count: usize,
    pub min_recorded_clearance: f32,
    pub scalp_bounds_min: [f32; 3],
    pub scalp_bounds_max: [f32; 3],
    pub lods: Vec<LodManifestEntry>,
    pub atlas: AtlasManifestEntry,
}

/// Exports a `HairCardMesh` to deterministic ASCII Wavefront `.obj` text.
#[must_use]
pub fn export_cards_obj(mesh: &HairCardMesh, object_name: &str) -> String {
    let mut out = String::with_capacity(mesh.vertices.len() * 64 + mesh.indices.len() * 36 + 64);
    let _ = writeln!(
        out,
        "# bevy-any-hair clean-room Wavefront OBJ ({})",
        mesh.lod.as_str()
    );
    let _ = writeln!(out, "o {object_name}");
    for v in &mesh.vertices {
        let _ = writeln!(
            out,
            "v {:.6} {:.6} {:.6}",
            v.position.x, v.position.y, v.position.z
        );
    }
    for v in &mesh.vertices {
        let _ = writeln!(out, "vt {:.6} {:.6}", v.uv[0], v.uv[1]);
    }
    for v in &mesh.vertices {
        let _ = writeln!(
            out,
            "vn {:.6} {:.6} {:.6}",
            v.normal.x, v.normal.y, v.normal.z
        );
    }
    for tri in &mesh.indices {
        let a = tri[0] + 1;
        let b = tri[1] + 1;
        let c = tri[2] + 1;
        let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
    }
    out
}

/// Builds a compact `GroomManifest` summarizing geometry, clearance, LODs, and
/// FNV-1a checksums of the baked atlas RGBA8 buffers.
#[must_use]
pub fn build_groom_manifest(groom: &AnyHairGroom) -> GroomManifest {
    let bounds = groom.scalp.bounds();
    let flyaway_count = groom
        .strands
        .child_strands
        .iter()
        .filter(|c| c.is_flyaway)
        .count();
    let mut tie_ids: Vec<u16> = groom
        .strands
        .master_guides
        .iter()
        .map(|g| g.tie_group_id)
        .filter(|&id| id != 0)
        .collect();
    tie_ids.sort_unstable();
    tie_ids.dedup();

    let mut min_clearance = f32::INFINITY;
    for g in &groom.strands.master_guides {
        for &p in &g.points {
            let sd = groom.scalp.query_clearance(p).signed_distance;
            if sd < min_clearance {
                min_clearance = sd;
            }
        }
    }
    if !min_clearance.is_finite() {
        min_clearance = 0.0;
    }

    let lod_entry = |mesh: &HairCardMesh, tier: LodTier| LodManifestEntry {
        lod: tier.as_str().to_string(),
        card_count: mesh.card_count,
        vertex_count: mesh.vertex_count(),
        triangle_count: mesh.triangle_count(),
    };

    GroomManifest {
        schema_version: 1,
        master_guide_count: groom.strands.master_guides.len(),
        child_strand_count: groom.strands.child_strands.len(),
        flyaway_strand_count: flyaway_count,
        tie_group_count: tie_ids.len(),
        min_recorded_clearance: min_clearance,
        scalp_bounds_min: bounds.min.to_array(),
        scalp_bounds_max: bounds.max.to_array(),
        lods: vec![
            lod_entry(&groom.cards.lod0, LodTier::Lod0),
            lod_entry(&groom.cards.lod1, LodTier::Lod1),
            lod_entry(&groom.cards.lod2, LodTier::Lod2),
        ],
        atlas: AtlasManifestEntry {
            width: groom.atlas.albedo_alpha.width,
            height: groom.atlas.albedo_alpha.height,
            columns: groom.config.cards.atlas_columns,
            albedo_coverage: groom.atlas.albedo_alpha.alpha_coverage(),
            albedo_alpha_fnv1a64: format!("{:016x}", fnv1a_64(&groom.atlas.albedo_alpha.pixels)),
            normal_flow_fnv1a64: format!("{:016x}", fnv1a_64(&groom.atlas.normal_flow.pixels)),
            strand_data_fnv1a64: format!("{:016x}", fnv1a_64(&groom.atlas.strand_data.pixels)),
        },
    }
}

/// Serializes the groom manifest to deterministic pretty-printed ASCII JSON.
pub fn export_groom_manifest_json(groom: &AnyHairGroom) -> Result<String, ExportError> {
    let manifest = build_groom_manifest(groom);
    Ok(serde_json::to_string_pretty(&manifest)?)
}
