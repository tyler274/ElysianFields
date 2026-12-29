#![forbid(unsafe_code)]
//! Regression tests for the G140 audit of `ef-gpu-ecs-swarms`.

use ef_gpu_ecs_swarms::{
    ArchetypeKind, BatchedTriggerQueue, SoaTable, SpawnParams, SwarmError, TriggerKind,
};

#[test]
fn step_all_rejects_non_finite_gravity() {
    let mut table = SoaTable::new(ArchetypeKind::TokenSwarm, 4).expect("table");
    let _ = table
        .push_checked(0, SpawnParams::new([0.0, 1.0, 0.0], [0.0; 3], 5.0, 1))
        .expect("push");

    for bad_gravity in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            table.step_all(0.016, bad_gravity, 10.0),
            Err(SwarmError::InvalidTimeStep { .. })
        ));
    }
}

#[test]
fn step_all_clamps_huge_positions_without_nan_poisoning() {
    let mut table = SoaTable::new(ArchetypeKind::VfxAuraParticle, 4).expect("table");
    let _ = table
        .push_checked(0, SpawnParams::new([f32::MAX, 0.0, 0.0], [0.0; 3], 5.0, 42))
        .expect("push huge pos");
    let _ = table
        .push_checked(
            1,
            SpawnParams::new([f32::INFINITY, 1.0, 0.0], [0.0; 3], 5.0, 43),
        )
        .expect("push inf pos");

    let metrics = table.step_all(0.016, 0.0, 10.0).expect("step ok");
    assert_eq!(metrics.boundary_clamps, 2);

    let r0 = table.get_row(0).expect("row 0");
    assert!(r0.pos.iter().all(|v| v.is_finite()));
    assert!((r0.pos[0] - 10.0).abs() < 1.0e-3);

    let r1 = table.get_row(1).expect("row 1");
    assert!(r1.pos.iter().all(|v| v.is_finite()));
    assert_eq!(r1.pos, [0.0, 0.0, 0.0]);
}

#[test]
fn batched_trigger_peel_one_guards_zero_count_batch() {
    let mut queue = BatchedTriggerQueue::new();
    let _ = queue
        .enqueue_batched(TriggerKind::Landfall, 10, 0, 0, 1, 0)
        .expect("enqueue");
    let mut json_val: serde_json::Value = serde_json::to_value(&queue).expect("to_value");
    json_val["entries"][0]["trigger_count"] = serde_json::json!(0);
    let mut malformed: BatchedTriggerQueue = serde_json::from_value(json_val).expect("from_value");

    assert_eq!(malformed.peel_one(), None);
    assert!(malformed.is_empty());
}

#[test]
fn gpu_ecs_swarms_src_tree_is_pure_ascii() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(&src_dir).expect("read src dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let bytes = std::fs::read(&path).expect("read rs file");
            assert!(
                bytes.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}
