#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::time::TimeUpdateStrategy;
use ef_holo_summon_director::{
    ActiveHoloSummons, CameraSafeZone, HoloSummonDirectorPlugin, HoloSummonRigEntity,
    HoloSummonSkipEvent, HoloSummonSpawnEvent, PaceMode, StageSlotHook, SummonRequest, SummonTier,
    compile_holo_summon,
};

#[test]
fn holo_summon_plugin_spawns_ticks_fixed_update_and_skips_bit_exact() {
    let req = SummonRequest::canonical(
        "holo-test-01",
        "cocolia",
        42,
        SummonTier::BossPhase2,
        PaceMode::Cinematic,
        StageSlotHook::Upstage,
    );
    let expected_digest = compile_holo_summon(&req, &CameraSafeZone::tabletop_default())
        .expect("valid boss phase 2 request")
        .final_board_digest;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, HoloSummonDirectorPlugin));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        50,
    )));

    app.world_mut()
        .write_message(HoloSummonSpawnEvent { request: req });

    app.update();
    app.update();
    app.update();

    {
        let active = app.world().resource::<ActiveHoloSummons>();
        assert!(active.rejected_requests.is_empty());
        assert_eq!(active.len(), 1);
        assert!(active.fixed_ticks >= 1);
        assert!(active.latest_camera_pose.is_some());

        let mut q = app.world_mut().query::<(
            &HoloSummonRigEntity,
            &bevy::transform::components::Transform,
        )>();
        let (rig, tf) = q.iter(app.world()).next().expect("rig entity spawned");
        assert_eq!(rig.summon_id, "holo-test-01");
        assert!(tf.translation.is_finite());
    }

    // Trigger guaranteed 0 ms instant tactical skip -> exact final board digest.
    app.world_mut().write_message(HoloSummonSkipEvent {
        summon_id: Some("holo-test-01".to_owned()),
    });
    app.update();

    let active = app.world().resource::<ActiveHoloSummons>();
    assert!(active.is_empty());
    assert_eq!(active.skipped_count, 1);
    assert_eq!(
        active.completed_board_digests,
        vec![("holo-test-01".to_owned(), expected_digest)]
    );
}
