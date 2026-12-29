//! Integration tests for G76 mounted crates in `ef-wasm-web-client`.

#![forbid(unsafe_code)]

use ef_wasm_web_client::{WasmArenaController, WasmCommand};

#[test]
fn g76_auto_tapper_preview_reflects_full_control() {
    let mut ctrl = WasmArenaController::new();
    let initial = ctrl.snapshot();
    assert!(!initial.auto_tapper.highlighted_source_ids.is_empty());
    assert!(!initial.auto_tapper.highlighted_labels.is_empty());
    assert!(!initial.auto_tapper.full_control);
    assert_eq!(initial.auto_tapper.digest_hex.len(), 16);

    let toggled = ctrl.handle_command(WasmCommand::ToggleFullControl);
    assert!(toggled.auto_tapper.full_control);
}

#[test]
fn g76_targeting_overlay_toggles_with_unique_svg_ids_and_no_missing_refs() {
    let mut ctrl = WasmArenaController::new();
    let off = ctrl.snapshot();
    assert!(!off.targeting_overlay.enabled);
    assert_eq!(off.targeting_overlay.arrow_count, 0);
    assert_eq!(off.targeting_overlay.duplicate_count, 0);
    assert!(off.targeting_overlay.missing_refs.is_empty());

    let on = ctrl.handle_command(WasmCommand::ToggleTargetingArrows);
    assert!(on.targeting_overlay.enabled);
    assert!(on.targeting_overlay.arrow_count > 0);
    assert_eq!(on.targeting_overlay.duplicate_count, 0);
    assert!(on.targeting_overlay.missing_refs.is_empty());
    assert!(on.targeting_overlay.svg_markup.contains("wasm-tabletop-"));
    assert!(!on.targeting_overlay.badges.is_empty());
}

#[test]
fn g76_onboarding_exposes_five_hsr_mentors_and_zero_ms_skip() {
    let mut ctrl = WasmArenaController::new();
    let snap = ctrl.snapshot();
    assert_eq!(snap.onboarding.challenge_count, 5);
    assert_eq!(snap.onboarding.challenges.len(), 5);
    let mentors: Vec<&str> = snap
        .onboarding
        .challenges
        .iter()
        .map(|c| c.mentor_name.as_str())
        .collect();
    assert_eq!(
        mentors,
        vec!["Gepard", "Dan Heng", "Kafka", "Himeko", "March 7th"]
    );
    let json = ctrl.snapshot_json().to_ascii_lowercase();
    let spoiler = ["nihi", "lux"].concat();
    assert!(!json.contains(&spoiler));

    let lesson_id = snap.onboarding.challenges[0]
        .next_lesson_id
        .clone()
        .expect("first lesson available");
    let progressed = ctrl.handle_command(WasmCommand::CompleteOnboardingLesson { lesson_id });
    assert_eq!(progressed.onboarding.completed_lessons, 1);

    let skipped = ctrl.handle_command(WasmCommand::ToggleOnboardingSkip);
    assert!(skipped.onboarding.veteran_skipped);
    assert_eq!(skipped.onboarding.skip_latency_ms, 0);
    assert!(!skipped.onboarding.unlocked_modes.is_empty());
}
