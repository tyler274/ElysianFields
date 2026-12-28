#![forbid(unsafe_code)]

use bevy_gemcut_core::format::{GemFormatError, MAX_XML_DEPTH};
use bevy_gemcut_core::optics::{MAX_RAYTRACE_GRID_RES, MAX_SPECTRAL_SAMPLES};
use bevy_gemcut_core::{
    GemMesh, GemMetrics, critical_angle_rad, export_stl_ascii, export_stl_binary,
    fresnel_unpolarized, parse_gcs, tangent_ratio_scale_angle,
};

#[test]
fn gcs_xml_parser_rejects_deeply_nested_elements_without_stack_overflow() {
    let depth = MAX_XML_DEPTH + 20;
    let xml = format!(
        "<?xml version=\"1.0\"?>{}{}",
        "<GemDesign>".repeat(depth),
        "</GemDesign>".repeat(depth)
    );
    assert!(matches!(
        parse_gcs(&xml),
        Err(GemFormatError::XmlMalformed(_))
    ));
}

#[test]
fn optics_and_meetpoint_helpers_reject_non_finite_values() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(fresnel_unpolarized(bad, 1.5, 2.4), 1.0);
        assert_eq!(fresnel_unpolarized(0.5, bad, 2.4), 1.0);
        assert_eq!(fresnel_unpolarized(0.5, 1.5, bad), 1.0);
        assert_eq!(critical_angle_rad(bad, 1.0), 0.0);
        assert_eq!(critical_angle_rad(2.4, bad), 0.0);
        assert_eq!(tangent_ratio_scale_angle(bad, 1.5, 2.4), 0.0);
        assert_eq!(tangent_ratio_scale_angle(40.0, bad, 2.4), 0.0);
        assert_eq!(tangent_ratio_scale_angle(40.0, 1.5, bad), 0.0);
    }
    const {
        assert!(MAX_RAYTRACE_GRID_RES <= 512);
        assert!(MAX_SPECTRAL_SAMPLES <= 128);
    }
}

#[test]
fn stl_exporters_skip_out_of_bounds_triangle_indices_without_panicking() {
    let mesh = GemMesh {
        planes: Vec::new(),
        faces: Vec::new(),
        sharp_vertices: Vec::new(),
        sharp_normals: Vec::new(),
        indices: vec![0, 1, 999],
        metrics: GemMetrics {
            length_mm: 0.0,
            width_mm: 0.0,
            height_mm: 0.0,
            lw_ratio: 1.0,
            hw_ratio: 0.0,
            tw_ratio: 0.0,
            volume_mm3: 0.0,
            is_watertight: false,
            is_bounded: true,
            face_count: 0,
            vertex_count: 0,
        },
    };
    let ascii = export_stl_ascii(&mesh, "bad");
    assert!(ascii.contains("solid bad"));
    assert!(!ascii.contains("facet normal"));
    let bin = export_stl_binary(&mesh);
    assert_eq!(bin.len(), 84);
    assert_eq!(u32::from_le_bytes([bin[80], bin[81], bin[82], bin[83]]), 0);
}
