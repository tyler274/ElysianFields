#![cfg(feature = "bevy-plugin")]
//! Deterministic parallel ECS scheduler tests (`ComputeTaskPool`, `Query::par_iter_mut()`,
//! chunk boundary conservation, and real wall-clock CPU scaling benchmarks).

use std::time::Instant;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::tasks::{ComputeTaskPool, TaskPoolBuilder};
use ef_gpu_ecs_swarms::{
    AcousticRayWorkItem, PARALLEL_ECS_KANI_HARNESS_COUNT, ParallelAcousticRayComponent,
    ParallelEcsSchedulerPlugin, ParallelEcsSchedulerState, ParallelSchedulerConfig,
    ParallelTokenComponent, ParallelWetnessComponent, TokenSwarmWorkItem, WetnessWorkItem,
    execute_acoustic_compute_pool, execute_acoustic_serial, execute_tokens_compute_pool,
    execute_tokens_serial, execute_wetness_compute_pool, execute_wetness_serial, partition_chunks,
    reduce_ordered_digest,
};

fn ensure_compute_pool() {
    let _pool = ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(4).build());
}

fn make_tokens(count: usize) -> Vec<TokenSwarmWorkItem> {
    (0..count)
        .map(|i| {
            let f = i as f32;
            TokenSwarmWorkItem {
                // Reverse/scrambled entity IDs to stress entity-ID-ordered reduction.
                entity_id: (count - i) as u64 * 7 + 3,
                pos: [
                    (f * 0.13).sin() * 4.0,
                    0.5 + (i % 7) as f32 * 0.2,
                    (f * 0.17).cos() * 4.0,
                ],
                vel: [(f * 0.07).cos() * 1.5, 0.8, (f * 0.11).sin() * 1.5],
                power: (i % 8) as i32 + 1,
                toughness: (i % 6) as i32 + 1,
                alive: i % 11 != 0,
                tapped: i % 3 == 0,
                visible: false,
            }
        })
        .collect()
}

fn make_wetness(count: usize) -> Vec<WetnessWorkItem> {
    (0..count)
        .map(|i| WetnessWorkItem {
            entity_id: (count - i) as u64 * 5 + 1,
            sky_occlusion: (i % 5) as f32 * 0.2,
            shoulder: 0.1,
            clavicle: 0.05,
            bodice: 0.02,
            skirt: 0.01,
            mean_wetness: 0.0,
        })
        .collect()
}

fn make_acoustic_rays(count: usize) -> Vec<AcousticRayWorkItem> {
    (0..count)
        .map(|i| {
            let angle = (i as f32) * 0.013;
            AcousticRayWorkItem {
                entity_id: (count - i) as u64 * 11 + 2,
                origin: [0.0, 1.6, 0.0],
                dir: [angle.cos(), 0.15, angle.sin()],
                distance_m: 10.0 + (i % 200) as f32 * 1.5,
                band_gain: [1.0, 1.0, 1.0],
                perceptual_gain: 1.0,
            }
        })
        .collect()
}

fn percentile_us(samples: &mut [f64], p: f64) -> f64 {
    samples.sort_by(f64::total_cmp);
    if samples.is_empty() {
        return 0.0;
    }
    let idx = ((samples.len() - 1) as f64 * p).round() as usize;
    samples[idx.min(samples.len() - 1)]
}

#[test]
fn chunk_partition_conservation_and_order_invariant_reduction() {
    assert_eq!(PARALLEL_ECS_KANI_HARNESS_COUNT, 3);

    for (total, chunk) in [
        (0, 64),
        (1, 64),
        (64, 64),
        (65, 64),
        (1_000, 128),
        (10_000, 256),
    ] {
        let parts = partition_chunks(total, chunk);
        let mut cursor = 0usize;
        let mut sum = 0usize;
        for c in &parts {
            assert_eq!(c.start, cursor);
            assert!(c.end > c.start);
            assert!(c.len() <= chunk);
            cursor = c.end;
            sum += c.len();
        }
        assert_eq!(sum, total);
        assert_eq!(cursor, total);
    }

    let mut a = [(42, 0xaaaa), (7, 0x1111), (19, 0x5555), (100, 0x9999)];
    let mut b = [(100, 0x9999), (19, 0x5555), (42, 0xaaaa), (7, 0x1111)];
    assert_eq!(reduce_ordered_digest(&mut a), reduce_ordered_digest(&mut b));
}

#[test]
fn compute_task_pool_matches_serial_bit_for_bit_across_all_workloads() {
    ensure_compute_pool();
    let cfg = ParallelSchedulerConfig {
        chunk_size: 256,
        substeps: 4,
        ..ParallelSchedulerConfig::default()
    };

    for pop in [1_000usize, 4_096, 10_000] {
        // Tokens
        let mut ts = make_tokens(pop);
        let mut tp = ts.clone();
        let ds = execute_tokens_serial(&mut ts, &cfg);
        let dp = execute_tokens_compute_pool(&mut tp, &cfg);
        assert_eq!(ds.item_count, dp.item_count);
        assert_eq!(ds.active_count, dp.active_count);
        assert_eq!(ds.ordered_digest, dp.ordered_digest);
        assert_eq!(ts, tp);

        // Wetness
        let mut ws = make_wetness(pop);
        let mut wp = ws.clone();
        let ds = execute_wetness_serial(&mut ws, &cfg);
        let dp = execute_wetness_compute_pool(&mut wp, &cfg);
        assert_eq!(ds.ordered_digest, dp.ordered_digest);
        assert_eq!(ws, wp);

        // Acoustic rays
        let mut rs = make_acoustic_rays(pop);
        let mut rp = rs.clone();
        let ds = execute_acoustic_serial(&mut rs, &cfg);
        let dp = execute_acoustic_compute_pool(&mut rp, &cfg);
        assert_eq!(ds.ordered_digest, dp.ordered_digest);
        assert_eq!(rs, rp);
    }
}

#[test]
fn bevy_par_iter_mut_plugin_matches_serial_digests_end_to_end() {
    ensure_compute_pool();
    let cfg = ParallelSchedulerConfig {
        chunk_size: 128,
        substeps: 4,
        ..ParallelSchedulerConfig::default()
    };

    let mut serial_tokens = make_tokens(1_000);
    let mut serial_wetness = make_wetness(1_000);
    let mut serial_rays = make_acoustic_rays(1_000);
    let expected_tok = execute_tokens_serial(&mut serial_tokens, &cfg);
    let expected_wet = execute_wetness_serial(&mut serial_wetness, &cfg);
    let expected_ray = execute_acoustic_serial(&mut serial_rays, &cfg);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ParallelEcsSchedulerPlugin::new(cfg));

    for t in make_tokens(1_000) {
        app.world_mut().spawn(ParallelTokenComponent(t));
    }
    for w in make_wetness(1_000) {
        app.world_mut().spawn(ParallelWetnessComponent(w));
    }
    for r in make_acoustic_rays(1_000) {
        app.world_mut().spawn(ParallelAcousticRayComponent(r));
    }

    app.update();

    let state = app.world().resource::<ParallelEcsSchedulerState>();
    assert_eq!(state.tick_count, 1);
    assert_eq!(
        state.last_token_digest.ordered_digest,
        expected_tok.ordered_digest
    );
    assert_eq!(
        state.last_token_digest.active_count,
        expected_tok.active_count
    );
    assert_eq!(
        state.last_wetness_digest.ordered_digest,
        expected_wet.ordered_digest
    );
    assert_eq!(
        state.last_acoustic_digest.ordered_digest,
        expected_ray.ordered_digest
    );
}

#[test]
fn cpu_scaling_benchmark_serial_vs_compute_task_pool() {
    ensure_compute_pool();
    let cfg = ParallelSchedulerConfig {
        chunk_size: 256,
        substeps: 8,
        ..ParallelSchedulerConfig::default()
    };
    let iters = 15usize;

    for pop in [1_000usize, 4_096, 10_000] {
        let base_tokens = make_tokens(pop);
        let mut serial_us = Vec::with_capacity(iters);
        let mut parallel_us = Vec::with_capacity(iters);

        let mut last_serial_digest = 0u64;
        let mut last_parallel_digest = 0u64;

        for _ in 0..iters {
            let mut s = base_tokens.clone();
            let t0 = Instant::now();
            let ds = execute_tokens_serial(&mut s, &cfg);
            serial_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
            last_serial_digest = ds.ordered_digest;

            let mut p = base_tokens.clone();
            let t1 = Instant::now();
            let dp = execute_tokens_compute_pool(&mut p, &cfg);
            parallel_us.push(t1.elapsed().as_secs_f64() * 1_000_000.0);
            last_parallel_digest = dp.ordered_digest;
        }

        assert_eq!(last_serial_digest, last_parallel_digest);

        let s50 = percentile_us(&mut serial_us, 0.50);
        let s95 = percentile_us(&mut serial_us, 0.95);
        let s99 = percentile_us(&mut serial_us, 0.99);
        let p50 = percentile_us(&mut parallel_us, 0.50);
        let p95 = percentile_us(&mut parallel_us, 0.95);
        let p99 = percentile_us(&mut parallel_us, 0.99);
        println!(
            "BENCH tokens={pop} serial_us(p50={s50:.1},p95={s95:.1},p99={s99:.1}) parallel_us(p50={p50:.1},p95={p95:.1},p99={p99:.1}) digest=0x{last_parallel_digest:016x}"
        );
    }
}
