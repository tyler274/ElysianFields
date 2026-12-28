//! Wavefront `.obj` and ASCII/binary `.stl` exporters for [`GemMesh`].

use crate::geometry::{GemMesh, GemVec3Ext};

/// Exports `mesh` as a sharp-normal Wavefront `.obj` text document.
#[must_use]
pub fn export_obj(mesh: &GemMesh, object_name: &str) -> String {
    let mut out = String::new();
    out.push_str("# Exported by bevy-gemcut-core\n");
    let safe_name = if object_name.trim().is_empty() {
        "gemstone"
    } else {
        object_name.trim()
    };
    out.push_str(&format!("o {safe_name}\n"));

    for v in &mesh.sharp_vertices {
        out.push_str(&format!("v {:.6} {:.6} {:.6}\n", v.x, v.y, v.z));
    }
    for n in &mesh.sharp_normals {
        out.push_str(&format!("vn {:.6} {:.6} {:.6}\n", n.x, n.y, n.z));
    }
    for &[i0, i1, i2] in mesh.indices.as_chunks::<3>().0 {
        let a = i0 + 1;
        let b = i1 + 1;
        let c = i2 + 1;
        out.push_str(&format!("f {a}//{a} {b}//{b} {c}//{c}\n"));
    }
    out
}

/// Exports `mesh` as an ASCII STL text document.
#[must_use]
pub fn export_stl_ascii(mesh: &GemMesh, solid_name: &str) -> String {
    let safe_name = if solid_name.trim().is_empty() {
        "gemstone"
    } else {
        solid_name.trim()
    };
    let mut out = String::new();
    out.push_str(&format!("solid {safe_name}\n"));
    for &[i0, i1, i2] in mesh.indices.as_chunks::<3>().0 {
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            mesh.sharp_vertices.get(i0 as usize),
            mesh.sharp_vertices.get(i1 as usize),
            mesh.sharp_vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let n = (v1 - v0).cross(v2 - v0).normalized();
        out.push_str(&format!(
            "  facet normal {:.6} {:.6} {:.6}\n",
            n.x, n.y, n.z
        ));
        out.push_str("    outer loop\n");
        out.push_str(&format!(
            "      vertex {:.6} {:.6} {:.6}\n",
            v0.x, v0.y, v0.z
        ));
        out.push_str(&format!(
            "      vertex {:.6} {:.6} {:.6}\n",
            v1.x, v1.y, v1.z
        ));
        out.push_str(&format!(
            "      vertex {:.6} {:.6} {:.6}\n",
            v2.x, v2.y, v2.z
        ));
        out.push_str("    endloop\n");
        out.push_str("  endfacet\n");
    }
    out.push_str(&format!("endsolid {safe_name}\n"));
    out
}

/// Exports `mesh` as a little-endian binary STL byte buffer.
#[must_use]
pub fn export_stl_binary(mesh: &GemMesh) -> Vec<u8> {
    let max_tris = mesh.indices.len() / 3;
    let mut out = Vec::with_capacity(84 + max_tris * 50);

    let mut header = [0u8; 80];
    let title = b"bevy-gemcut-core binary STL";
    header[..title.len()].copy_from_slice(title);
    out.extend_from_slice(&header);
    out.extend_from_slice(&0u32.to_le_bytes());

    let mut emitted_tris: u32 = 0;
    for &[i0, i1, i2] in mesh.indices.as_chunks::<3>().0 {
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            mesh.sharp_vertices.get(i0 as usize),
            mesh.sharp_vertices.get(i1 as usize),
            mesh.sharp_vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let n = (v1 - v0).cross(v2 - v0).normalized();
        for vec in [n, v0, v1, v2] {
            out.extend_from_slice(&(vec.x as f32).to_le_bytes());
            out.extend_from_slice(&(vec.y as f32).to_le_bytes());
            out.extend_from_slice(&(vec.z as f32).to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
        emitted_tris = emitted_tris.saturating_add(1);
    }
    out[80..84].copy_from_slice(&emitted_tris.to_le_bytes());
    out
}
