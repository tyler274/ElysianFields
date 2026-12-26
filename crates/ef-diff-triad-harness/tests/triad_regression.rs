//! Integration tests for the unified 3-domain differential regression runner.

use ef_diff_render::{RenderDiffThreshold, RgbaF32Frame, RgbaFrame};
use ef_diff_triad_harness::{
    DEFAULT_CLARITY_TOKEN_COUNT, DomainStatus, GameplayDomainConfig, GuiDomainConfig,
    RenderDomainConfig, TRIAD_REPORT_SCHEMA_VERSION, TriadConfig, TriadDiffReport, TriadDomainKind,
    assemble_triad_report, probe_wcag_aa_contrast, run_diff_triad, run_diff_triad_harness_showcase,
    run_diff_triad_harness_showcase_json, run_gameplay_domain, run_gui_domain, run_render_domain,
    run_rfc6901_diff_probe, verify_render_frame_against_golden,
};
use serde_json::Value;

fn fast_render_cfg() -> RenderDomainConfig {
    RenderDomainConfig {
        resolution: 16,
        ..RenderDomainConfig::default()
    }
}

fn fast_gameplay_cfg() -> GameplayDomainConfig {
    GameplayDomainConfig {
        seed_count: 2,
        steps_per_seed: 6,
        ..GameplayDomainConfig::default()
    }
}

fn fast_gui_cfg() -> GuiDomainConfig {
    GuiDomainConfig::default()
}

#[test]
fn render_domain_passes_with_zero_nan_inf_and_zero_arena_leak() {
    let report = run_render_domain(&fast_render_cfg()).expect("render domain run");
    assert_eq!(report.status, DomainStatus::Passed);
    assert_eq!(report.checks_passed, report.checks_total);
    assert_eq!(report.checks_total, 4);
    assert_eq!(report.regression_delta_count, 0);
    assert_eq!(report.scene_comparisons, 12);
    assert_eq!(report.nan_or_inf_count, 0);
    assert_eq!(report.arena_leaked_bytes, 0);
    assert!(report.arena_soak_frames >= 300);
    assert!(report.min_psnr_db >= 30.0);
    assert!(report.min_ssim >= 0.90);
    assert!(report.max_perceptual_edge_err.is_finite());
    assert!(report.failure_reasons.is_empty());
    assert_ne!(report.domain_digest, 0);
}

#[test]
fn render_domain_emits_valid_golden_diff_heatmap_png() {
    let report = run_render_domain(&fast_render_cfg()).expect("render domain run");
    assert!(report.heatmap_png_valid);
    assert!(report.heatmap_png_bytes > 8);
}

#[test]
fn render_domain_rejects_injected_psnr_drop() {
    let cfg = RenderDomainConfig {
        injected_psnr_override_db: Some(18.5),
        ..fast_render_cfg()
    };
    let report = run_render_domain(&cfg).expect("render domain run");
    assert_eq!(report.status, DomainStatus::Failed);
    assert!(report.regression_delta_count >= 1);
    assert!((report.min_psnr_db - 18.5).abs() < 1e-4);
    assert!(report.failure_reasons.iter().any(|r| r.contains("PSNR")));
}

#[test]
fn render_domain_rejects_injected_hdr_nan_and_inf() {
    let cfg = RenderDomainConfig {
        injected_nan_or_inf_count: Some(3),
        ..fast_render_cfg()
    };
    let report = run_render_domain(&cfg).expect("render domain run");
    assert_eq!(report.status, DomainStatus::Failed);
    assert_eq!(report.nan_or_inf_count, 3);
    assert!(report.regression_delta_count >= 3);
    assert!(
        report
            .failure_reasons
            .iter()
            .any(|r| r.contains("non-finite"))
    );
}

#[test]
fn render_domain_rejects_injected_vram_arena_leak() {
    let cfg = RenderDomainConfig {
        injected_arena_leaked_bytes: Some(256),
        ..fast_render_cfg()
    };
    let report = run_render_domain(&cfg).expect("render domain run");
    assert_eq!(report.status, DomainStatus::Failed);
    assert_eq!(report.arena_leaked_bytes, 256);
    assert!(report.regression_delta_count >= 1);
    assert!(
        report
            .failure_reasons
            .iter()
            .any(|r| r.contains("VRAM arena"))
    );
}

#[test]
fn render_golden_frame_probe_catches_real_corrupted_frame_psnr_drop() {
    let reference = RgbaFrame::filled(16, 16, [220, 180, 140, 255]).expect("ref frame");
    let corrupted = RgbaFrame::filled(16, 16, [20, 10, 15, 255]).expect("corrupted frame");
    let diff = verify_render_frame_against_golden(
        "injected_psnr_probe",
        &reference,
        &corrupted,
        None,
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect("frame comparison");
    assert!(!diff.passed);
    assert!(diff.metrics.psnr_db < 15.0);
    assert!(!diff.failure_reasons.is_empty());
}

#[test]
fn render_golden_frame_probe_catches_real_hdr_nan_pixel() {
    let reference = RgbaFrame::filled(8, 8, [128, 128, 128, 255]).expect("ref frame");
    let mut hdr_pixels = vec![[0.5_f32, 0.5, 0.5, 1.0]; 64];
    hdr_pixels[10] = [f32::NAN, 0.5, 0.5, 1.0];
    hdr_pixels[22] = [0.5, f32::INFINITY, 0.5, 1.0];
    let hdr = RgbaF32Frame::new(8, 8, hdr_pixels).expect("hdr frame");
    let diff = verify_render_frame_against_golden(
        "injected_nan_probe",
        &reference,
        &reference,
        Some(&hdr),
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect("frame comparison");
    assert!(!diff.passed);
    assert_eq!(diff.metrics.nan_or_inf_count, 2);
}

#[test]
fn render_domain_rejects_zero_resolution() {
    let cfg = RenderDomainConfig {
        resolution: 0,
        ..fast_render_cfg()
    };
    assert!(run_render_domain(&cfg).is_err());
}

#[test]
fn gameplay_domain_passes_all_oracles_xmage_and_loop_guard() {
    let report = run_gameplay_domain(&fast_gameplay_cfg()).expect("gameplay domain run");
    assert_eq!(report.status, DomainStatus::Passed);
    assert_eq!(report.checks_passed, report.checks_total);
    assert_eq!(report.checks_total, 5);
    assert_eq!(report.regression_delta_count, 0);
    assert_eq!(report.oracles_executed, 5);
    assert!(report.cross_log_fixtures_parsed >= 6);
    assert_eq!(report.total_divergences, 0);
    assert!(report.fuzz_steps_executed > 0);
    assert_eq!(report.rfc6901_probe_deltas, 1);
    assert!(report.replay_deterministic);
    assert!(report.loop_guard_verified);
    assert!(report.failure_reasons.is_empty());
    assert_ne!(report.domain_digest, 0);
}

#[test]
fn gameplay_rfc6901_diff_probe_pinpoints_nested_json_pointer() {
    let (ok, deltas) = run_rfc6901_diff_probe();
    assert!(ok);
    assert_eq!(deltas.len(), 1);
    assert_eq!(deltas[0].json_path, "/players/0/life");
    assert_eq!(deltas[0].expected, "40");
    assert_eq!(deltas[0].actual, "37");
}

#[test]
fn gameplay_domain_rejects_injected_replay_hash_drift() {
    let cfg = GameplayDomainConfig {
        injected_replay_hash_override: Some(0xDEAD_BEEF_CAFE_BABE),
        ..fast_gameplay_cfg()
    };
    let report = run_gameplay_domain(&cfg).expect("gameplay domain run");
    assert_eq!(report.status, DomainStatus::Failed);
    assert!(!report.replay_deterministic);
    assert!(report.regression_delta_count >= 1);
    assert!(
        report
            .failure_reasons
            .iter()
            .any(|r| r.contains("replay digest drift"))
    );
}

#[test]
fn gameplay_domain_rejects_pinned_suite_hash_drift() {
    let cfg = GameplayDomainConfig {
        expected_suite_hash: Some(0x0123_4567_89AB_CDEF),
        ..fast_gameplay_cfg()
    };
    let report = run_gameplay_domain(&cfg).expect("gameplay domain run");
    assert_eq!(report.status, DomainStatus::Failed);
    assert!(report.regression_delta_count >= 1);
    assert!(
        report
            .failure_reasons
            .iter()
            .any(|r| r.contains("gameplay digest drift"))
    );
}

#[test]
fn gameplay_domain_deterministic_replay_produces_identical_digest() {
    let cfg = fast_gameplay_cfg();
    let r1 = run_gameplay_domain(&cfg).expect("run 1");
    let r2 = run_gameplay_domain(&cfg).expect("run 2");
    assert_eq!(r1.domain_digest, r2.domain_digest);
    assert_eq!(r1.gameplay_suite_hash, r2.gameplay_suite_hash);
    assert_eq!(r1.fuzz_hash, r2.fuzz_hash);
    assert_eq!(r1.xmage_oracle_digest, r2.xmage_oracle_digest);
}

#[test]
fn gui_domain_passes_accesskit_wcag_clarity_and_instant_skip() {
    let report = run_gui_domain(&fast_gui_cfg()).expect("gui domain run");
    assert_eq!(report.status, DomainStatus::Passed);
    assert_eq!(report.checks_passed, report.checks_total);
    assert_eq!(report.checks_total, 4);
    assert_eq!(report.regression_delta_count, 0);
    assert_eq!(report.gui_scenarios_executed, 4);
    assert_eq!(report.total_a11y_violations, 0);
    assert_eq!(report.wcag_profiles_passed, 5);
    assert_eq!(report.wcag_profiles_total, 5);
    assert!(report.global_min_contrast_x100 >= 450);
    assert!(report.guidance_matrix_distinct);
    assert!(report.clarity_collapse_ok);
    assert!(report.instant_skip_zero_ms);
    assert_eq!(report.instant_skip_devices_verified, 4);
    assert_eq!(report.max_skip_latency_ms, 0);
    assert!(report.failure_reasons.is_empty());
    assert_ne!(report.domain_digest, 0);
}

#[test]
fn gui_domain_rejects_injected_wcag_aa_contrast_failure() {
    let cfg = GuiDomainConfig {
        injected_wcag_fg_hex: Some("#20242A".to_owned()),
        ..fast_gui_cfg()
    };
    let report = run_gui_domain(&cfg).expect("gui domain run");
    assert_eq!(report.status, DomainStatus::Failed);
    assert!(report.global_min_contrast_x100 < 450);
    assert!(report.regression_delta_count >= 1);
    assert!(
        report
            .failure_reasons
            .iter()
            .any(|r| r.contains("WCAG probe"))
    );
}

#[test]
fn gui_wcag_probe_passes_high_contrast_and_rejects_low_contrast() {
    let (high_ratio, high_ok) = probe_wcag_aa_contrast("#FFFFFF", "#000000").expect("high ratio");
    assert!(high_ok);
    assert_eq!(high_ratio, 2100);

    let (low_ratio, low_ok) = probe_wcag_aa_contrast("#1B1F24", "#101318").expect("low ratio");
    assert!(!low_ok);
    assert!(low_ratio < 450);
}

#[test]
fn gui_domain_rejects_injected_nonzero_skip_latency() {
    let cfg = GuiDomainConfig {
        injected_skip_latency_ms: Some(12),
        ..fast_gui_cfg()
    };
    let report = run_gui_domain(&cfg).expect("gui domain run");
    assert_eq!(report.status, DomainStatus::Failed);
    assert!(!report.instant_skip_zero_ms);
    assert_eq!(report.max_skip_latency_ms, 12);
    assert!(report.regression_delta_count >= 1);
}

#[test]
fn gui_domain_collapses_1024_tokens_within_draw_call_budget() {
    let report = run_gui_domain(&fast_gui_cfg()).expect("gui domain run");
    assert_eq!(report.clarity_token_count, DEFAULT_CLARITY_TOKEN_COUNT);
    assert!(report.clarity_collapse_ok);
    assert!(report.clarity_cluster_count < report.clarity_token_count);
    assert!(report.estimated_draw_calls <= report.draw_call_budget);
}

#[test]
fn triad_assemble_fails_closed_when_any_single_domain_fails() {
    let ok_render = run_render_domain(&fast_render_cfg()).expect("render ok");
    let ok_gameplay = run_gameplay_domain(&fast_gameplay_cfg()).expect("gameplay ok");
    let ok_gui = run_gui_domain(&fast_gui_cfg()).expect("gui ok");

    let baseline = assemble_triad_report(ok_render.clone(), ok_gameplay.clone(), ok_gui.clone());
    assert!(baseline.all_domains_passed);
    assert_eq!(baseline.total_regression_deltas, 0);

    let bad_render = run_render_domain(&RenderDomainConfig {
        injected_psnr_override_db: Some(12.0),
        ..fast_render_cfg()
    })
    .expect("bad render");
    let triad_bad_render = assemble_triad_report(bad_render, ok_gameplay.clone(), ok_gui.clone());
    assert!(!triad_bad_render.all_domains_passed);
    assert!(triad_bad_render.total_regression_deltas >= 1);
    assert_ne!(triad_bad_render.triad_digest, baseline.triad_digest);

    let bad_gameplay = run_gameplay_domain(&GameplayDomainConfig {
        injected_replay_hash_override: Some(0xBAD),
        ..fast_gameplay_cfg()
    })
    .expect("bad gameplay");
    let triad_bad_gameplay = assemble_triad_report(ok_render.clone(), bad_gameplay, ok_gui.clone());
    assert!(!triad_bad_gameplay.all_domains_passed);
    assert!(triad_bad_gameplay.total_regression_deltas >= 1);
    assert_ne!(triad_bad_gameplay.triad_digest, baseline.triad_digest);

    let bad_gui = run_gui_domain(&GuiDomainConfig {
        injected_wcag_fg_hex: Some("#181A1F".to_owned()),
        ..fast_gui_cfg()
    })
    .expect("bad gui");
    let triad_bad_gui = assemble_triad_report(ok_render, ok_gameplay, bad_gui);
    assert!(!triad_bad_gui.all_domains_passed);
    assert!(triad_bad_gui.total_regression_deltas >= 1);
    assert_ne!(triad_bad_gui.triad_digest, baseline.triad_digest);
}

#[test]
fn triad_assemble_fails_closed_when_delta_nonzero_despite_passed_status() {
    let ok_render = run_render_domain(&fast_render_cfg()).expect("render ok");
    let mut tampered_gameplay = run_gameplay_domain(&fast_gameplay_cfg()).expect("gameplay ok");
    tampered_gameplay.regression_delta_count = 1;
    let ok_gui = run_gui_domain(&fast_gui_cfg()).expect("gui ok");

    let triad = assemble_triad_report(ok_render, tampered_gameplay, ok_gui);
    assert!(!triad.all_domains_passed);
    assert_eq!(triad.total_regression_deltas, 1);
}

#[test]
fn triad_showcase_json_schema_stability_and_roundtrip() {
    let raw = run_diff_triad_harness_showcase_json().expect("showcase json");
    let value: Value = serde_json::from_str(&raw).expect("valid json");

    let expected_keys = [
        "schema_version",
        "all_domains_passed",
        "total_regression_deltas",
        "domains",
        "render",
        "gameplay",
        "gui",
        "triad_digest",
    ];
    for key in expected_keys {
        assert!(value.get(key).is_some(), "missing top-level key `{key}`");
    }
    assert_eq!(
        value["schema_version"].as_u64(),
        Some(u64::from(TRIAD_REPORT_SCHEMA_VERSION))
    );
    assert_eq!(value["all_domains_passed"].as_bool(), Some(true));
    assert_eq!(value["total_regression_deltas"].as_u64(), Some(0));

    let roundtrip: TriadDiffReport = serde_json::from_str(&raw).expect("roundtrip deserialize");
    assert_eq!(roundtrip.domains.len(), 3);
    assert_eq!(roundtrip.domains[0].domain, TriadDomainKind::Render);
    assert_eq!(roundtrip.domains[1].domain, TriadDomainKind::Gameplay);
    assert_eq!(roundtrip.domains[2].domain, TriadDomainKind::GuiA11y);
}

#[test]
fn triad_showcase_is_deterministic_across_repeated_runs() {
    let first = run_diff_triad_harness_showcase();
    let second = run_diff_triad_harness_showcase();
    assert!(first.all_domains_passed);
    assert_eq!(first, second);
    assert_eq!(first.triad_digest, second.triad_digest);

    let cfg = TriadConfig {
        render: fast_render_cfg(),
        gameplay: fast_gameplay_cfg(),
        gui: fast_gui_cfg(),
    };
    let fast_a = run_diff_triad(&cfg).expect("fast a");
    let fast_b = run_diff_triad(&cfg).expect("fast b");
    assert_eq!(fast_a.triad_digest, fast_b.triad_digest);
    assert_ne!(fast_a.triad_digest, first.triad_digest);
}
