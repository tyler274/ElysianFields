#![forbid(unsafe_code)]

use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind};
use ef_vrm_summon_rig_bridge::{
    GarmentDepthGrid, StageSlot, build_summon_choreography_plan, validate_summon_choreography_plan,
};

#[test]
fn garment_depth_grid_ignores_non_finite_triangles() {
    let mut grid = GarmentDepthGrid::new();
    let sample = [0.0, 1.0, 0.0];
    let baseline = grid.depth(sample);

    grid.add_triangle([[f32::NAN, 1.0, 0.0], [0.1, 1.1, 0.0], [-0.1, 1.1, 0.0]]);
    grid.add_triangle([[f32::INFINITY, 1.0, 0.0], [0.1, 1.1, 0.0], [-0.1, 1.1, 0.0]]);
    grid.add_triangle([
        [0.0, 1.0, f32::NEG_INFINITY],
        [0.1, 1.1, 0.0],
        [-0.1, 1.1, 0.0],
    ]);

    assert_eq!(grid.depth(sample).to_bits(), baseline.to_bits());
}

#[test]
fn summon_choreography_plan_beats_partition_and_seal_cleanly() {
    for &kind in &ChoreographyKind::ALL {
        for &mode in &AnimationPaceMode::ALL {
            let plan =
                build_summon_choreography_plan("hero_stelle", 42, StageSlot::Center, kind, mode)
                    .expect("plan should build");
            assert!(validate_summon_choreography_plan(&plan).is_ok());

            let total_from_beats: u64 = plan.beats.iter().map(|b| b.duration_ms).sum();
            assert_eq!(total_from_beats, plan.total_duration_ms);
        }
    }
}
