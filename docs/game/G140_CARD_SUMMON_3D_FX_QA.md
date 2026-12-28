# G140.103: `ef-card-summon-3d-fx` QA Verification

## Scope
Integration QA suite in `crates/ef-card-summon-3d-fx/tests/g140_card_summon_3d_fx_qa_tests.rs` exercising the public API of `ef-card-summon-3d-fx` with zero source edits and zero new dependencies.

## Verified Invariants
- **Timeline Duration, Monotonic Phases, and Instant Skip**:
  - `clamp_summon_duration_ms_pure` bounds durations into `[MIN_SUMMON_DURATION_MS, MAX_SUMMON_DURATION_MS]`.
  - `advance_summon_timeline_pure` holds steady at `dt_ms = 0`, advances monotonically through `Intro -> Manifest -> Peak -> Settle -> Complete` with non-decreasing `timeline_progress_permille_pure`, and saturates cleanly at `Complete` on `u32::MAX` instant skip.
  - Live `SummonChoreographer::tick_ms(0)` retains active timelines and clock while `tick_ms(MAX_SUMMON_DURATION_MS)` retires finished timelines within budget.
- **Reduced-Motion Flash Ceilings**:
  - `clamp_flash_envelope_pure` enforces `REDUCED_MOTION_MAX_FLASH_PERMILLE` and `REDUCED_MOTION_MAX_FLASH_HZ` ceilings when reduced motion is enabled, never exceeding the standard envelope.
- **Emitter/Timeline Caps, Mode Demotion, and Fail-Closed Validation**:
  - `clamp_emitter_cap_pure` enforces `[MIN_FX_EMITTER_CAP, MAX_FX_EMITTER_CAP]`.
  - `reserve_emitters_bounded_pure` preserves `active_after <= cap` and `granted + rejected == requested`; `release_emitters_bounded_pure` saturates at `0`.
  - `select_clamped_mode_for_emitter_budget_pure` demotes `FullCinematic -> StandardHologram -> MicroFlash -> BatchedBanner` as headroom narrows, and `SummonTimeline::demote_mode` clears camera tracks by `MicroFlash` and collapses duration to `MIN_SUMMON_DURATION_MS` at `BatchedBanner`.
  - `ClarityThrottlePolicy::validate` rejects zero frame/emitter/concurrent-timeline budgets; choreographer submissions reject empty card names and zero token/storm counts.
- **Determinism, Showcase Budgets, Pure ASCII, and Serde Round-Trip**:
  - Replaying identical commander, token batch, storm, and combat sequences yields identical frame snapshots, telemetry, and FNV-1a digests.
  - `showcase_card_summon_3d_fx()` satisfies frame-cost, active-emitter, token-cluster, and storm-batch budgets with non-zero digest and audio cue triggers.
  - Serialized `FrameSnapshot`, active-cluster and empty-cluster `SummonChoreographer`, and `ShowcaseReport` JSON payloads are pure ASCII and round-trip cleanly with identical telemetry, frame snapshots, and digests.

## Resolved Findings
- **Active `token_clusters` JSON Serde**: `SummonChoreographer::token_clusters` remains `BTreeMap<TokenClusterKey, TokenCluster>`, now backed by a custom `serde_token_clusters` module that serializes sorted `[key, value]` entry pairs instead of struct object keys. `choreographer_determinism_showcase_budget_ascii_and_serde_round_trip` verifies active-cluster JSON round-trip and post-restore tick parity.
