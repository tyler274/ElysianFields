//! Purple-team adversarial audit suite and CPU microbenchmarks for weather
//! dynamics (read-only formula mirrors, tracked under `PT-W01`) and 3D
//! ray-traced audio / binaural DSP (linked directly against real crates).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use bevy_binaural_dsp::hrtf::{HrtfProcessor, ListeningMode};
use bevy_binaural_dsp::{BinauralSpatialProcessor, EarlyTapDsp, Fdn8Reverb, SpatialDspParams};
use bevy_raytraced_audio::material::MaterialPreset;
use bevy_raytraced_audio::math::{Aabb, Ray, SplitMix64, Vec3, intersect_ray_triangle};
use bevy_raytraced_audio::scene::{AcousticScene, build_box_room};
use bevy_raytraced_audio::tracer::{
    AcousticConfig, AcousticRaytracer, EmitterPose, ListenerPose, MAX_DOPPLER_RATIO,
    MIN_DOPPLER_RATIO, compute_doppler_ratio,
};
use bevy_raytraced_audio::{AcousticBvh, AcousticTriangle};
use ef_purple_team_audit::{
    MirrorLightningMode, MirrorLightningScheduler, MirrorThunderEvent, MirrorWeatherDirector,
    MirrorWeatherParameters, MirrorWetnessOdeParams, MirrorWetnessState,
    REDUCED_MOTION_MAX_FLASH_DELTA, REDUCED_MOTION_MAX_FLASH_LEVEL, REDUCED_MOTION_MIN_COOLDOWN_S,
    WEATHER_AUDIO_KANI_HARNESS_COUNT, check_real_audio_safety_bounds, check_real_doppler_bounds,
    check_real_fdn_feedback_gain, check_reduced_motion_flash_caps, check_thunder_delay_monotone,
    check_wetness_ode_step_bounds, compute_latency_stats_us, mirror_clamp_finite,
    mirror_evaluate_face_wetness, mirror_evaluate_flash_envelope, mirror_thunder_delay_seconds,
    weather_audio_findings,
};

struct ThreadCountingAllocator;

thread_local! {
    static COUNT_CURRENT_THREAD: Cell<bool> = const { Cell::new(false) };
}

static THREAD_ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL_ALLOC: ThreadCountingAllocator = ThreadCountingAllocator;

unsafe impl GlobalAlloc for ThreadCountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let count_it = COUNT_CURRENT_THREAD.try_with(Cell::get).unwrap_or(false);
        if count_it {
            let _ = THREAD_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn build_stress_bvh(tri_count: usize) -> AcousticBvh {
    let mut rng = SplitMix64::new(0x5EED_1000_2026_1114);
    let mat_id = MaterialPreset::Stone.id();
    let mut tris = Vec::with_capacity(tri_count);
    for i in 0..tri_count {
        let cx = rng.next_range_f32(-45.0, 45.0);
        let cy = rng.next_range_f32(-10.0, 25.0);
        let cz = rng.next_range_f32(-45.0, 45.0);
        let s = rng.next_range_f32(0.4, 2.2);
        let v0 = Vec3::new(cx, cy, cz);
        let v1 = Vec3::new(cx + s, cy + rng.next_range_f32(-0.5, 0.5), cz + 0.25 * s);
        let v2 = Vec3::new(
            cx + 0.2 * s,
            cy + s * 0.8,
            cz + rng.next_range_f32(0.4, 1.5),
        );
        tris.push(AcousticTriangle::new(v0, v1, v2, mat_id, (i % 64) as u32));
    }
    AcousticBvh::build(tris)
}

#[test]
fn g110_reduced_motion_respects_wcag_3hz_and_flash_caps() {
    let mut sched = MirrorLightningScheduler::new(MirrorLightningMode::ReducedMotion);
    let mut strikes = 0usize;
    let dt = 1.0_f32 / 60.0;
    let mut strike_times = Vec::new();
    let total_steps = 600; // 10 seconds at 60 FPS

    for step in 0..total_steps {
        let t = step as f32 * dt;
        let (sample, fired) = sched.step(dt, 5.0);
        if fired {
            strikes += 1;
            strike_times.push(t);
        }
        assert!(sample.normalized_intensity.is_finite());
        assert!(sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-6);
        assert!(sample.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6);
    }

    // Verify no 1-second sliding window ever exceeds 3 flashes (WCAG 2.3.1).
    for (idx, &t0) in strike_times.iter().enumerate() {
        let in_window = strike_times[idx..]
            .iter()
            .take_while(|&&t1| t1 - t0 <= 1.0)
            .count();
        assert!(
            in_window <= 3,
            "WCAG 2.3.1 violation: {in_window} strikes inside 1.0 s window at t={t0}"
        );
    }
    for pair in strike_times.windows(2) {
        let gap = pair[1] - pair[0];
        assert!(
            gap + 1.0e-4 >= REDUCED_MOTION_MIN_COOLDOWN_S,
            "reduced-motion cooldown violated: gap={gap} s"
        );
    }
    println!(
        "G110 ReducedMotion 10s @ 5 Hz request: strikes={strikes} (effective={:.2} Hz <= 3.0 Hz)",
        strikes as f32 / 10.0
    );

    // Exhaustive hostile envelope values.
    for age in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -5.0,
        0.0,
        0.05,
        0.15,
        0.35,
        100.0,
    ] {
        for prev in [
            f32::NAN,
            f32::NEG_INFINITY,
            -1.0,
            0.0,
            0.35,
            1.0,
            f32::INFINITY,
        ] {
            for strength in [f32::NAN, f32::NEG_INFINITY, -2.0, 0.0, 0.5, 1.0, 10.0] {
                assert!(check_reduced_motion_flash_caps(age, prev, strength));
            }
        }
    }

    // Document PT-W02: NaN cooldown_remaining_s bypasses trigger_strike guard.
    let mut hostile_sched = MirrorLightningScheduler::new(MirrorLightningMode::ReducedMotion);
    hostile_sched.cooldown_remaining_s = f32::NAN;
    let bypassed = hostile_sched.trigger_strike(1.0);
    assert!(
        bypassed,
        "PT-W02 witness: NaN cooldown_remaining_s currently allows trigger_strike"
    );

    // Document PT-W03: Normal mode cooldown allows 6.67 Hz (> 3 Hz).
    let mut normal_sched = MirrorLightningScheduler::new(MirrorLightningMode::Normal);
    assert!(normal_sched.trigger_strike(1.0));
    let (s_normal, _) = normal_sched.step(0.16, 0.0);
    assert!(s_normal.normalized_intensity.is_finite());
    assert!(normal_sched.trigger_strike(1.0));
    assert_eq!(normal_sched.strike_counter, 2);
}

#[test]
fn g110_weather_dt_wetness_bounds_and_thunder_delay() {
    // 1. NaN/Inf/negative dt on WeatherDirector and wetness ODE.
    let base = MirrorWeatherParameters {
        rain_intensity: 0.2,
        snow_intensity: 0.0,
        ash_intensity: 0.0,
        fog_density: 0.01,
        ambient_lux: 5_000.0,
        lightning_rate_hz: 0.0,
        wetness_target: 0.4,
        drying_rate: 0.5,
    };
    let mut dir = MirrorWeatherDirector {
        current: base,
        target: MirrorWeatherParameters {
            rain_intensity: 1.0,
            snow_intensity: 0.0,
            ash_intensity: 0.0,
            fog_density: 0.03,
            ambient_lux: 900.0,
            lightning_rate_hz: 0.25,
            wetness_target: 1.0,
            drying_rate: 0.1,
        },
        crossfade_rate_hz: 1.2,
        elapsed_s: 0.0,
    };
    for bad_dt in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -10.0,
        -0.001,
        0.0,
        1.0e6,
    ] {
        dir.step(bad_dt);
        assert!(dir.current.is_finite_and_bounded());
        assert!(dir.target.is_finite_and_bounded());
    }
    // Document PT-W02: NaN duration snaps crossfade rate to max 60 Hz.
    dir.set_duration_s(f32::NAN);
    assert!((dir.crossfade_rate_hz - 60.0).abs() < 1.0e-4);

    // 2. Wetness ODE cleavage/clavicle/bodice bounds under hostile dt and initial values.
    let params = MirrorWetnessOdeParams::default();
    let hostile_init = MirrorWetnessState {
        sky_occlusion: f32::NAN,
        face_exposure_mask: 5.0,
        face_wetness: -2.0,
        shoulder_wetness: f32::INFINITY,
        upper_chest_wetness: 9.0,
        clavicle_pool: f32::NAN,
        cleavage_channel_flux: -0.5,
        bodice_wicking_level: f32::NEG_INFINITY,
        skirt_hem_wetness: 4.0,
        ground_puddle_wetness: f32::NAN,
    };
    for dt in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1.0,
        0.0,
        0.016,
        100.0,
    ] {
        let mut s = hostile_init;
        s.step(dt, f32::NAN, f32::INFINITY, &params);
        assert!(s.is_finite_and_bounded());
        assert!(check_wetness_ode_step_bounds(s, dt, 1.0, 0.2));
    }

    // Long soaking storm: verify cleavage/clavicle/bodice stay strictly in [0.0, 1.0].
    let mut soaked = MirrorWetnessState::dry();
    for _ in 0..3_600 {
        soaked.step(1.0 / 60.0, 1.0, 0.15, &params);
        assert!(soaked.is_finite_and_bounded());
    }
    assert!(soaked.clavicle_pool > 0.0 && soaked.clavicle_pool <= 1.0);
    assert!(soaked.cleavage_channel_flux > 0.0 && soaked.cleavage_channel_flux <= 1.0);
    assert!(soaked.bodice_wicking_level > 0.0 && soaked.bodice_wicking_level <= 1.0);

    // 3. 343 m/s thunder delay monotonicity & extreme distances.
    let dists = [
        f32::NEG_INFINITY,
        -100.0,
        0.0,
        1.0e-5,
        343.0,
        1_715.0,
        50_000.0,
        1.0e12,
    ];
    let mut prev_delay = 0.0_f32;
    for d in dists {
        let t = mirror_thunder_delay_seconds(d);
        assert!(t.is_finite() && t >= prev_delay);
        prev_delay = t;
    }
    assert!((mirror_thunder_delay_seconds(343.0) - 1.0).abs() < 1.0e-5);
    assert!((mirror_thunder_delay_seconds(1_715.0) - 5.0).abs() < 1.0e-4);
    assert!(mirror_thunder_delay_seconds(f32::NAN) == 0.0);
    assert!(check_thunder_delay_monotone(f32::INFINITY, 50_000.0));

    // Document PT-W02: +INFINITY strike x-coord maps to -100_000.0 (pan = -1.0!).
    let ev = MirrorThunderEvent::from_strike_positions(
        1,
        [0.0, 0.0, 0.0],
        [f32::INFINITY, 0.0, 0.0],
        1.0,
    );
    assert_eq!(
        mirror_clamp_finite(f32::INFINITY, -100_000.0, 100_000.0),
        -100_000.0
    );
    assert_eq!(
        ev.pan, -1.0,
        "PT-W02 witness: +Inf X flips strike pan hard left"
    );
    assert!(ev.delay_s.is_finite() && ev.delay_s > 145.0);

    // Document PT-W09: bevy-wesl-wetness cpu_ref direct clamp propagates NaN.
    assert!(
        mirror_evaluate_face_wetness(f32::NAN, 0.5, 0.8).is_nan(),
        "PT-W09 witness: cpu_ref direct .clamp() propagates NaN"
    );

    // Verify mirror flash sample in ReducedMotion stays within bounds for normal sweep.
    let mut prev = 0.0_f32;
    for i in 0..40 {
        let age = i as f32 * (1.0 / 60.0);
        let sample =
            mirror_evaluate_flash_envelope(age, prev, MirrorLightningMode::ReducedMotion, 1.0);
        assert!(sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-6);
        assert!(sample.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6);
        prev = sample.normalized_intensity;
    }
}

#[test]
fn g111_bvh_degenerate_nan_rays_and_10k_stress() {
    let mat_id = MaterialPreset::Stone.id();
    let degenerate_tris = vec![
        // Zero-area coincident triangle.
        AcousticTriangle::new(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, mat_id, 1),
        // Zero-area collinear triangle.
        AcousticTriangle::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            mat_id,
            2,
        ),
        // NaN vertices sanitized in AcousticTriangle::new.
        AcousticTriangle::new(
            Vec3::new(f32::NAN, f32::INFINITY, 0.0),
            Vec3::new(f32::NEG_INFINITY, 1.0, 0.0),
            Vec3::new(0.0, 0.0, f32::NAN),
            mat_id,
            3,
        ),
        // Valid hit target triangle.
        AcousticTriangle::new(
            Vec3::new(-2.0, -2.0, -5.0),
            Vec3::new(2.0, -2.0, -5.0),
            Vec3::new(0.0, 2.0, -5.0),
            mat_id,
            4,
        ),
    ];

    let bvh = AcousticBvh::build(degenerate_tris);
    let forward_ray = Ray::new(Vec3::ZERO, Vec3::FORWARD);
    let hit = bvh
        .closest_hit(forward_ray, 0.001, 50.0)
        .expect("valid triangle hit");
    assert_eq!(hit.group_id, 4);

    // Direct zero-area intersection test.
    assert!(
        intersect_ray_triangle(
            forward_ray,
            Vec3::ZERO,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            0.0,
            100.0,
            true
        )
        .is_none()
    );

    // Hostile NaN/Inf rays must never panic or return non-finite hits.
    let hostile_rays = [
        Ray::new(
            Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
            Vec3::new(f32::NAN, f32::NAN, f32::NAN),
        ),
        Ray {
            origin: Vec3::new(f32::NAN, 0.0, 0.0),
            dir: Vec3::FORWARD,
        },
        Ray {
            origin: Vec3::ZERO,
            dir: Vec3::new(f32::INFINITY, 0.0, 0.0),
        },
    ];
    for ray in hostile_rays {
        assert!(bvh.closest_hit(ray, 0.0, 100.0).is_none());
        assert!(bvh.closest_hit(ray, f32::NAN, 100.0).is_none());
        assert!(bvh.closest_hit(ray, 0.0, f32::NAN).is_none());
        assert!(bvh.closest_hit(ray, 0.0, f32::INFINITY).is_none());
        assert!(bvh.all_hits_sorted(ray, 0.0, 100.0, 8).is_empty());
    }

    // PT-W04 fixed: raw Aabb holding NaN or Inf now reports is_empty() == true.
    let nan_aabb = Aabb {
        min: Vec3::new(f32::NAN, 0.0, 0.0),
        max: Vec3::new(f32::NAN, 1.0, 1.0),
    };
    assert!(
        nan_aabb.is_empty(),
        "PT-W04 regression: NaN Aabb must report is_empty() == true"
    );
    let inf_aabb = Aabb {
        min: Vec3::new(f32::NEG_INFINITY, 0.0, 0.0),
        max: Vec3::new(1.0, 1.0, 1.0),
    };
    assert!(
        inf_aabb.is_empty(),
        "PT-W04 regression: Inf Aabb must report is_empty() == true"
    );

    // 10,000-triangle stress BVH + coincident-centroid stress test.
    let stress_bvh = build_stress_bvh(10_000);
    assert_eq!(stress_bvh.triangle_count(), 10_000);
    let mut hits = 0usize;
    for i in 0..256 {
        let dir = bevy_raytraced_audio::fibonacci_sphere_dir(i, 256);
        let ray = Ray::new(Vec3::ZERO, dir);
        if let Some(h) = stress_bvh.closest_hit(ray, 0.01, 200.0) {
            assert!(h.t.is_finite() && h.t >= 0.01 && h.t <= 200.0);
            assert!(h.point.is_finite() && h.normal.is_finite());
            hits += 1;
        }
    }
    assert!(hits > 0, "10k BVH should record intersections");

    let coincident_tris: Vec<AcousticTriangle> = (0..1_024)
        .map(|i| {
            AcousticTriangle::new(
                Vec3::new(-1.0, -1.0, -4.0),
                Vec3::new(1.0, -1.0, -4.0),
                Vec3::new(0.0, 1.0, -4.0),
                mat_id,
                i as u32,
            )
        })
        .collect();
    let coincident_bvh = AcousticBvh::build(coincident_tris);
    assert!(
        coincident_bvh
            .closest_hit(forward_ray, 0.01, 20.0)
            .is_some()
    );
}

#[test]
fn g111_mach_plus_doppler_and_180_deg_azimuth_jump() {
    // Mach-1+ (343..10000 m/s) and hostile NaN/Inf velocities strictly clamped to [0.5, 2.0].
    for v in [
        -1.0e9_f32,
        -1_000.0,
        -400.0,
        -343.0,
        0.0,
        343.0,
        1_000.0,
        1.0e9,
        f32::NAN,
        f32::INFINITY,
    ] {
        let r_approach = compute_doppler_ratio(
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(-v, 0.0, 0.0),
            Vec3::ZERO,
            Vec3::new(v, 0.0, 0.0),
        );
        assert!(r_approach.is_finite());
        assert!((MIN_DOPPLER_RATIO..=MAX_DOPPLER_RATIO).contains(&r_approach));
        assert!(check_real_doppler_bounds(10.0, v, -v));
    }

    // 180-degree azimuth jump click/zipper measurement on HrtfProcessor.
    let fs = 48_000.0_f32;
    let mut hrtf = HrtfProcessor::new(fs);
    hrtf.set_mode(ListeningMode::HeadphonesBinaural);
    hrtf.set_direction_immediate([-1.0, 0.0, 0.0]);

    let freq = 2_000.0_f32;
    let mut prev = [0.0_f32; 2];
    for n in 0..512 {
        let x = (2.0 * std::f32::consts::PI * freq * n as f32 / fs).sin() * 0.5;
        prev = hrtf.process_sample(x);
    }

    // Sudden 180-degree jump from hard left (-X) to hard right (+X).
    hrtf.set_direction([1.0, 0.0, 0.0]);
    let mut max_step_jump = 0.0_f32;
    let mut max_abs = 0.0_f32;
    for n in 512..1_024 {
        let x = (2.0 * std::f32::consts::PI * freq * n as f32 / fs).sin() * 0.5;
        let out = hrtf.process_sample(x);
        assert!(out[0].is_finite() && out[1].is_finite());
        let jump_l = (out[0] - prev[0]).abs();
        let jump_r = (out[1] - prev[1]).abs();
        max_step_jump = max_step_jump.max(jump_l).max(jump_r);
        max_abs = max_abs.max(out[0].abs()).max(out[1].abs());
        prev = out;
    }
    println!(
        "G111 180-deg azimuth jump @ 2 kHz (0.5 amp): max_abs={max_abs:.4}, max_sample_jump={max_step_jump:.4}"
    );
    assert!(max_abs < 1.5, "output amplitude runaway on 180-deg flip");
    assert!(
        max_step_jump < 1.0,
        "severe hard clip discontinuity on 180-deg flip: {max_step_jump}"
    );

    // PT-W05 fixed: approaching source starting at 0 propagation delay produces genuine
    // upward pitch shift via centered Doppler headroom, and receding shifts downward.
    let measure_freq_hz = |ratio: f32, start: usize, end: usize| -> f32 {
        let mut proc = BinauralSpatialProcessor::new(48_000).expect("48 kHz");
        let p = SpatialDspParams {
            propagation_delay_s: 0.0,
            doppler_ratio: ratio,
            outdoor_factor: 1.0,
            ..SpatialDspParams::default()
        };
        proc.set_params_immediate(&p);
        let frames = 4_096usize;
        let tone: Vec<f32> = (0..frames)
            .map(|n| (2.0 * std::f32::consts::PI * 1_000.0 * n as f32 / fs).sin() * 0.4)
            .collect();
        let mut out = vec![[0.0_f32; 2]; frames];
        proc.process_block(&tone, &mut out);
        for &[l, r] in &out {
            assert!(l.is_finite() && r.is_finite());
        }
        let win = &out[start..end];
        let mut crossings = 0usize;
        for pair in win.windows(2) {
            if pair[0][0] <= 0.0 && pair[1][0] > 0.0 {
                crossings += 1;
            }
        }
        let duration_s = (win.len() - 1) as f32 / fs;
        crossings as f32 / duration_s
    };
    // Measure strictly after delay-line warm-up and before edge-taper onset.
    let freq_app = measure_freq_hz(1.5, 1_500, 2_500);
    let freq_stat = measure_freq_hz(1.0, 2_100, 3_500);
    let freq_rec = measure_freq_hz(0.75, 2_700, 3_600);
    println!(
        "G111 PT-W05 Doppler freq (1 kHz in): approach(1.5)={freq_app:.1} Hz, stationary(1.0)={freq_stat:.1} Hz, recede(0.75)={freq_rec:.1} Hz"
    );
    assert!(
        (1_440.0..=1_560.0).contains(&freq_app),
        "expected approaching upward pitch shift near 1500 Hz, got {freq_app}"
    );
    assert!(
        (960.0..=1_040.0).contains(&freq_stat),
        "expected stationary pitch near 1000 Hz, got {freq_stat}"
    );
    assert!(
        (700.0..=800.0).contains(&freq_rec),
        "expected receding downward pitch shift near 750 Hz, got {freq_rec}"
    );

    // PT-W08 fixed: smooth crossfade when crossing the 0.43 * sample_rate LPF bypass threshold.
    let mut lpf_proc = BinauralSpatialProcessor::new(48_000).expect("48 kHz");
    let mut lpf_params = SpatialDspParams {
        muffle_cutoff_hz: 20_000.0,
        outdoor_factor: 1.0,
        ..SpatialDspParams::default()
    };
    lpf_proc.set_params_immediate(&lpf_params);
    let hf_tone: Vec<f32> = (0..512)
        .map(|n| (2.0 * std::f32::consts::PI * 4_000.0 * n as f32 / fs).sin() * 0.4)
        .collect();
    let mut lpf_out = vec![[0.0_f32; 2]; 512];
    lpf_proc.process_block(&hf_tone, &mut lpf_out);
    let prev_end = lpf_out[511];
    lpf_params.muffle_cutoff_hz = 1_000.0;
    lpf_proc.set_params(&lpf_params);
    let mut lpf_out_2 = vec![[0.0_f32; 2]; 512];
    lpf_proc.process_block(&hf_tone, &mut lpf_out_2);
    let boundary_jump = (lpf_out_2[0][0] - prev_end[0])
        .abs()
        .max((lpf_out_2[0][1] - prev_end[1]).abs());
    println!("G111 PT-W08 LPF bypass-to-1kHz boundary jump @ 4 kHz: {boundary_jump:.4}");
    assert!(boundary_jump.is_finite() && boundary_jump < 0.35);
}

#[test]
fn g111_fdn8_60s_stability_and_zero_dc_drift() {
    let sample_rate = 48_000_usize;
    let total_samples = sample_rate * 60; // 2,880,000 samples = 60 full seconds
    let mut reverb = Fdn8Reverb::new(sample_rate as f32);
    // Long cathedral RT60 stress setting.
    reverb.update_params_immediate([8.0, 6.0, 4.0], 8_000.0, 0.0);

    // 1. Impulse + 5 seconds sustained balanced tone + 55 seconds silence tail.
    let mut peak = 0.0_f32;
    let mut tail_peak = 0.0_f32;
    let mut dc_acc_l = 0.0_f64;
    let mut dc_acc_r = 0.0_f64;
    let mut tail_count = 0_usize;

    for n in 0..total_samples {
        let input = if n == 0 {
            1.0_f32
        } else if n < sample_rate * 5 {
            // Alternating zero-mean tone burst with occasional non-finite spike.
            if n == sample_rate * 2 {
                f32::NAN
            } else if n == sample_rate * 3 {
                f32::INFINITY
            } else {
                0.25 * (2.0 * std::f32::consts::PI * 440.0 * n as f32 / sample_rate as f32).sin()
            }
        } else {
            0.0_f32
        };

        let out = reverb.process_sample(input);
        assert!(out[0].is_finite() && out[1].is_finite());
        peak = peak.max(out[0].abs()).max(out[1].abs());
        if n >= sample_rate * 55 {
            tail_peak = tail_peak.max(out[0].abs()).max(out[1].abs());
            dc_acc_l += f64::from(out[0]);
            dc_acc_r += f64::from(out[1]);
            tail_count += 1;
        }
    }

    let dc_l = (dc_acc_l / tail_count as f64).abs();
    let dc_r = (dc_acc_r / tail_count as f64).abs();
    println!(
        "G111 FDN-8 60s @ 48 kHz (2.88M samples): peak={peak:.6}, last5s_peak={tail_peak:.8}, dc_l={dc_l:.10}, dc_r={dc_r:.10}"
    );
    assert!(peak.is_finite() && peak < 2.0, "FDN-8 blew up: peak={peak}");
    assert!(
        tail_peak < 1.0e-3,
        "FDN-8 failed to decay after 50s silence: tail_peak={tail_peak}"
    );
    assert!(
        dc_l < 1.0e-5 && dc_r < 1.0e-5,
        "FDN-8 DC drift exceeded tolerance: l={dc_l} r={dc_r}"
    );

    // Kani helper sweep.
    for d in [f32::NAN, -1.0, 0.0, 0.001, 0.05, 1.0, f32::INFINITY] {
        for rt in [f32::NAN, -1.0, 0.0, 0.05, 12.0, 100.0, f32::INFINITY] {
            assert!(check_real_fdn_feedback_gain(d, rt));
        }
    }
    assert!(check_real_audio_safety_bounds(
        f32::NAN,
        f32::INFINITY,
        f32::NAN,
        1.0,
        99.0
    ));
}

#[test]
fn g111_steady_state_dsp_zero_heap_allocs_per_thread() {
    let mut proc = BinauralSpatialProcessor::new(48_000).expect("valid sample rate");
    let taps: Vec<EarlyTapDsp> = (0..16)
        .map(|i| EarlyTapDsp {
            delay_s: 0.008 + i as f32 * 0.007,
            direction_local: [(i as f32 * 0.6).sin(), 0.15, -(i as f32 * 0.6).cos()],
            gain: [0.25, 0.2, 0.15],
        })
        .collect();
    let mut params = SpatialDspParams {
        direction_local: [0.4, 0.1, -0.9],
        direct_gain: [0.95, 0.9, 0.85],
        muffle_cutoff_hz: 5_500.0,
        propagation_delay_s: 0.015,
        doppler_ratio: 1.03,
        early_taps: taps,
        rt60_s: [1.1, 0.85, 0.6],
        room_volume_m3: 320.0,
        outdoor_factor: 0.0,
    };
    proc.set_params_immediate(&params);

    let mono = vec![0.2_f32; 256];
    let mut stereo = vec![[0.0_f32; 2]; 256];
    // Warm up processor and thread-local storage before arming counter.
    proc.process_block(&mono, &mut stereo);
    COUNT_CURRENT_THREAD.with(|flag| flag.set(false));
    THREAD_ALLOC_COUNT.store(0, Ordering::SeqCst);

    COUNT_CURRENT_THREAD.with(|flag| flag.set(true));
    for step in 0..128 {
        let a = step as f32 * 0.09;
        params.direction_local = [a.sin(), 0.1 * a.cos(), -a.cos()];
        proc.set_params(&params);
        proc.process_block(&mono, &mut stereo);
    }
    COUNT_CURRENT_THREAD.with(|flag| flag.set(false));

    let allocs = THREAD_ALLOC_COUNT.load(Ordering::SeqCst);
    println!("G111 steady-state set_params + process_block (128x256 @ 48 kHz): allocs={allocs}");
    assert_eq!(allocs, 0, "unexpected heap allocations in DSP hot path");
}

#[test]
fn g110_g111_cpu_microbenchmarks_and_findings_catalog() {
    // Confirm structured findings catalog and Kani harness count.
    let findings = weather_audio_findings();
    assert_eq!(findings.len(), 9);
    assert_eq!(WEATHER_AUDIO_KANI_HARNESS_COUNT, 6);
    assert_eq!(findings[0].id, "PT-W01");

    // 1. BVH acoustic raycast CPU microbenchmark (10,000 triangles, 2,000 queries).
    let bvh = build_stress_bvh(10_000);
    let mut bvh_ns = Vec::with_capacity(2_000);
    for i in 0..2_000 {
        let dir = bevy_raytraced_audio::fibonacci_sphere_dir(i, 2_000);
        let ray = Ray::new(Vec3::new(0.0, 2.0, 0.0), dir);
        let t0 = Instant::now();
        let hit = bvh.closest_hit(black_box(ray), 0.01, 200.0);
        let dt = t0.elapsed().as_nanos();
        black_box(hit);
        bvh_ns.push(dt);
    }
    let bvh_stats = compute_latency_stats_us(bvh_ns);

    // 2. Full AcousticRaytracer::trace_emitter CPU microbenchmark on box room.
    let room_mesh = build_box_room(
        Vec3::new(0.0, 2.0, 0.0),
        Vec3::new(12.0, 4.0, 10.0),
        MaterialPreset::Stone.id(),
        1,
    );
    let scene = AcousticScene::from_mesh(room_mesh);
    let tracer = AcousticRaytracer::new(AcousticConfig::default()).expect("default config");
    let listener = ListenerPose::default();
    let emitter = EmitterPose::new(1, Vec3::new(4.0, 1.5, -3.5));
    let mut trace_ns = Vec::with_capacity(200);
    for _ in 0..200 {
        let t0 = Instant::now();
        let res = tracer.trace_emitter(black_box(&scene), listener, emitter);
        let dt = t0.elapsed().as_nanos();
        black_box(res);
        trace_ns.push(dt);
    }
    let trace_stats = compute_latency_stats_us(trace_ns);

    // 3. Woodworth binaural + 16 early taps + FDN-8 block (256 samples @ 48 kHz) CPU microbenchmark.
    let mut proc = BinauralSpatialProcessor::new(48_000).expect("48 kHz");
    let taps: Vec<EarlyTapDsp> = (0..16)
        .map(|i| EarlyTapDsp {
            delay_s: 0.006 + i as f32 * 0.006,
            direction_local: [(i as f32 * 0.5).sin(), 0.1, -(i as f32 * 0.5).cos()],
            gain: [0.22, 0.18, 0.14],
        })
        .collect();
    let params = SpatialDspParams {
        direction_local: [0.7, 0.1, -0.7],
        direct_gain: [0.95, 0.9, 0.85],
        muffle_cutoff_hz: 6_000.0,
        propagation_delay_s: 0.02,
        doppler_ratio: 1.0,
        early_taps: taps,
        rt60_s: [1.0, 0.8, 0.5],
        room_volume_m3: 280.0,
        outdoor_factor: 0.0,
    };
    proc.set_params_immediate(&params);
    let mono = vec![0.25_f32; 256];
    let mut stereo = vec![[0.0_f32; 2]; 256];
    proc.process_block(&mono, &mut stereo);
    let mut dsp_ns = Vec::with_capacity(500);
    for _ in 0..500 {
        let t0 = Instant::now();
        proc.process_block(black_box(&mono), black_box(&mut stereo));
        let dt = t0.elapsed().as_nanos();
        black_box(stereo[0]);
        dsp_ns.push(dt);
    }
    let dsp_stats = compute_latency_stats_us(dsp_ns);

    // 4. Wetness ODE step CPU microbenchmark (single entity step at 60 Hz dt).
    let ode_params = MirrorWetnessOdeParams::default();
    let mut wetness = MirrorWetnessState::dry();
    let mut ode_ns = Vec::with_capacity(2_000);
    for _ in 0..2_000 {
        let t0 = Instant::now();
        wetness.step(black_box(1.0 / 60.0), 0.85, 0.25, &ode_params);
        let dt = t0.elapsed().as_nanos();
        black_box(wetness.bodice_wicking_level);
        ode_ns.push(dt);
    }
    let ode_stats = compute_latency_stats_us(ode_ns);

    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!(
        "CPU_BENCH[{profile}] bvh_10k_closest_hit_us: n={} min={:.3} p50={:.3} p95={:.3} p99={:.3} max={:.3} mean={:.3}",
        bvh_stats.samples,
        bvh_stats.min_us,
        bvh_stats.p50_us,
        bvh_stats.p95_us,
        bvh_stats.p99_us,
        bvh_stats.max_us,
        bvh_stats.mean_us
    );
    println!(
        "CPU_BENCH[{profile}] trace_emitter_box_room_us: n={} min={:.3} p50={:.3} p95={:.3} p99={:.3} max={:.3} mean={:.3}",
        trace_stats.samples,
        trace_stats.min_us,
        trace_stats.p50_us,
        trace_stats.p95_us,
        trace_stats.p99_us,
        trace_stats.max_us,
        trace_stats.mean_us
    );
    println!(
        "CPU_BENCH[{profile}] binaural_block_256_16tap_fdn8_us: n={} min={:.3} p50={:.3} p95={:.3} p99={:.3} max={:.3} mean={:.3}",
        dsp_stats.samples,
        dsp_stats.min_us,
        dsp_stats.p50_us,
        dsp_stats.p95_us,
        dsp_stats.p99_us,
        dsp_stats.max_us,
        dsp_stats.mean_us
    );
    println!(
        "CPU_BENCH[{profile}] wetness_ode_step_60hz_us: n={} min={:.3} p50={:.3} p95={:.3} p99={:.3} max={:.3} mean={:.3}",
        ode_stats.samples,
        ode_stats.min_us,
        ode_stats.p50_us,
        ode_stats.p95_us,
        ode_stats.p99_us,
        ode_stats.max_us,
        ode_stats.mean_us
    );
}
