#![forbid(unsafe_code)]
//! G146.9 end-to-end offline QA tests for `ef-hsr-character-materials`:
//! - All 15 character presets, 3 calibration variants, and reference garment presets validate
//! - `bind_extraction_to_preset` maps synthetic PMX rig extractions cleanly onto hosiery, garter,
//!   jiggle, and wet-cloth configs with finite parameters and deterministic JSON serialization
//! - Rejects invalid `secondary_hosiery_layers[*].compression_area_stretch` and out-of-range
//!   `jiggle_presets[*].node_count`

use ef_hoyo_model_catalog::{extract_rig_physics, parse_pmx};
use ef_hsr_character_materials::{
    BenchmarkCharacterId, HsrMaterialError, all_presets, all_reference_garment_presets,
    bind_extraction_to_preset, calibration_variants, preset_for,
};

fn synthetic_kafka_pmx() -> Vec<u8> {
    let mut b = Vec::new();
    let push_str = |buf: &mut Vec<u8>, s: &str| {
        buf.extend_from_slice(&(s.len() as i32).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    };
    b.extend_from_slice(b"PMX ");
    b.extend_from_slice(&2.0_f32.to_le_bytes());
    b.push(8);
    b.extend_from_slice(&[1, 0, 2, 1, 1, 1, 1, 1]);
    push_str(&mut b, "Kafka");
    push_str(&mut b, "Kafka");
    push_str(&mut b, "Synthetic hosiery garter jiggle fixture");
    push_str(&mut b, "Offline E2E");
    b.extend_from_slice(&3_i32.to_le_bytes());
    for pos in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for c in pos {
            b.extend_from_slice(&c.to_le_bytes());
        }
        for c in [0.0_f32, 0.0, 1.0] {
            b.extend_from_slice(&c.to_le_bytes());
        }
        for c in [0.0_f32, 0.0] {
            b.extend_from_slice(&c.to_le_bytes());
        }
        b.push(0);
        b.push(0);
        b.extend_from_slice(&1.0_f32.to_le_bytes());
    }
    b.extend_from_slice(&3_i32.to_le_bytes());
    for idx in [0_u16, 1, 2] {
        b.extend_from_slice(&idx.to_le_bytes());
    }
    b.extend_from_slice(&1_i32.to_le_bytes());
    push_str(&mut b, "tex/stockings.png");
    b.extend_from_slice(&1_i32.to_le_bytes());
    push_str(&mut b, "Stockings_Garter_Lace");
    push_str(&mut b, "Stockings_Garter_Lace");
    for c in [1.0_f32, 1.0, 1.0, 0.85, 0.4, 0.4, 0.4, 10.0, 0.2, 0.2, 0.2] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.push(0);
    for c in [0.0_f32, 0.0, 0.0, 1.0, 0.0] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.push(0);
    b.push(0xff);
    b.push(0);
    b.push(1);
    b.push(0);
    push_str(&mut b, "");
    b.extend_from_slice(&3_i32.to_le_bytes());
    b.extend_from_slice(&1_i32.to_le_bytes());
    push_str(&mut b, "Garter_Strap_L");
    push_str(&mut b, "Garter_Strap_L");
    for c in [0.0_f32, 0.5, 0.0] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.push(0xff);
    b.extend_from_slice(&0_i32.to_le_bytes());
    b.extend_from_slice(&0x001e_u16.to_le_bytes());
    for c in [0.0_f32, 1.0, 0.0] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    for _ in 0..4 {
        b.extend_from_slice(&0_i32.to_le_bytes());
    }
    b
}

#[test]
fn pmx_extraction_binds_deterministically_onto_preset_hosiery_garter_and_wetness() {
    let model = parse_pmx(&synthetic_kafka_pmx()).expect("parse synthetic pmx");
    let extraction = extract_rig_physics(&model);
    let preset = preset_for(BenchmarkCharacterId::Kafka);
    preset.validate().expect("kafka preset validates");

    let bundle_a = bind_extraction_to_preset(&extraction, &preset).expect("bind a");
    let bundle_b = bind_extraction_to_preset(&extraction, &preset).expect("bind b");
    let json_a = serde_json::to_string(&bundle_a).expect("serialize a");
    let json_b = serde_json::to_string(&bundle_b).expect("serialize b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    assert_eq!(bundle_a.material_slots.len(), 1);
    assert!(bundle_a.material_slots[0].hosiery_profile.is_some());
    assert!(!bundle_a.garter_strap_rigs.is_empty());
    assert!(!bundle_a.jiggle_chains.is_empty());
    assert!(bundle_a.wet_cloth_config.validate().is_ok());

    for p in all_presets() {
        p.validate().expect("preset must validate");
    }
    for v in calibration_variants() {
        v.validate().expect("calibration variant must validate");
    }
    for r in all_reference_garment_presets() {
        r.validate().expect("reference garment must validate");
    }
}

#[test]
fn preset_validation_rejects_bad_secondary_stretch_and_jiggle_node_count() {
    let mut bad_zone = preset_for(BenchmarkCharacterId::TheHerta);
    bad_zone.secondary_hosiery_layers[0].compression_area_stretch = Some(f32::NAN);
    assert!(matches!(
        bad_zone.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut neg_zone = preset_for(BenchmarkCharacterId::TheHerta);
    neg_zone.secondary_hosiery_layers[0].compression_area_stretch = Some(0.0);
    assert!(matches!(
        neg_zone.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut zero_nodes = preset_for(BenchmarkCharacterId::Kafka);
    zero_nodes.jiggle_presets[0].node_count = 0;
    assert!(matches!(
        zero_nodes.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut huge_nodes = preset_for(BenchmarkCharacterId::Kafka);
    huge_nodes.jiggle_presets[0].node_count = 65;
    assert!(matches!(
        huge_nodes.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));
}
