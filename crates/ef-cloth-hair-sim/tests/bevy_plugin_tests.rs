#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::time::TimeUpdateStrategy;
use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothHairSimPlugin, ClothHairSimResource, ClothHairTickStats,
    ClothHairWindEvent, ClothVertex, GarmentPanel, HairNode, HairStrand, HairSupportZone,
};

fn build_strand() -> HairStrand {
    let nodes = (0..6)
        .map(|i| {
            let y = -(i as f32) * 0.05;
            HairNode {
                pos: [0.0, y, 0.0],
                prev_pos: [0.0, y, 0.0],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            }
        })
        .collect();
    HairStrand {
        support: HairSupportZone::Head,
        segment_length: 0.05,
        stretch_compliance: 1.0e-5,
        bend_compliance: 2.0e-4,
        nodes,
    }
}

fn build_panel() -> GarmentPanel {
    let diag = (0.25_f32 * 0.25_f32 + 0.25_f32 * 0.25_f32).sqrt();
    GarmentPanel {
        id: "cape_panel".to_owned(),
        thickness: 0.002,
        rest_uv_area: 0.25 * 0.25,
        vertices: vec![
            ClothVertex {
                pos: [0.0, 0.0, 0.0],
                prev_pos: [0.0, 0.0, 0.0],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.25, 0.0, 0.0],
                prev_pos: [0.25, 0.0, 0.0],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.0, -0.25, 0.0],
                prev_pos: [0.0, -0.25, 0.0],
                inv_mass: 1.0,
            },
            ClothVertex {
                pos: [0.25, -0.25, 0.0],
                prev_pos: [0.25, -0.25, 0.0],
                inv_mass: 1.0,
            },
        ],
        triangles: vec![[0, 2, 1], [1, 2, 3]],
        edges: vec![
            ClothEdgeConstraint {
                a: 0,
                b: 1,
                rest_length: 0.25,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 2,
                b: 3,
                rest_length: 0.25,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 0,
                b: 2,
                rest_length: 0.25,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 1,
                b: 3,
                rest_length: 0.25,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 0,
                b: 3,
                rest_length: diag,
                compliance: 1.0e-5,
            },
            ClothEdgeConstraint {
                a: 1,
                b: 2,
                rest_length: diag,
                compliance: 1.0e-5,
            },
        ],
    }
}

#[test]
fn cloth_hair_plugin_steps_deterministically_at_120hz_with_wind() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ClothHairSimPlugin));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        25,
    )));

    {
        let mut sim = app.world_mut().resource_mut::<ClothHairSimResource>();
        sim.hair.add_strand(build_strand()).expect("valid strand");
        sim.cloth.add_panel(build_panel()).expect("valid panel");
        sim.capsules.push(BodyCapsule {
            center_a: [-0.2, -0.2, 0.05],
            center_b: [0.3, -0.2, 0.05],
            radius: 0.04,
        });
    }

    app.world_mut().write_message(ClothHairWindEvent {
        acceleration: [0.0, 0.0, 1.8],
    });

    for _ in 0..8 {
        app.update();
    }

    let stats = app.world().resource::<ClothHairTickStats>();
    assert!(stats.fixed_ticks >= 10);
    assert_eq!(stats.hair_node_count, 6);
    assert_eq!(stats.cloth_vertex_count, 4);
    assert!(stats.last_error.is_none());

    let sim = app.world().resource::<ClothHairSimResource>();
    assert_eq!(sim.wind, [0.0, 0.0, 1.8]);
    assert_eq!(sim.hair.strands[0].nodes[0].pos, [0.0, 0.0, 0.0]);
    assert_eq!(sim.cloth.panels[0].vertices[0].pos, [0.0, 0.0, 0.0]);
    assert!(
        sim.hair.strands[0]
            .nodes
            .iter()
            .all(|n| n.pos.iter().all(|c| c.is_finite()))
    );
    assert!(
        sim.cloth.panels[0]
            .vertices
            .iter()
            .all(|v| v.pos.iter().all(|c| c.is_finite()))
    );
}
