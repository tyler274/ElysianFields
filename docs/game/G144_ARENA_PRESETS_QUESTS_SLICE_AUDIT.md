# G144 Arena Presets, Onboarding Quests, Telemetry HUD, and Playable Slice Audit

## Scope

Audited four Arena UX, onboarding, telemetry, and playable-slice crates for
preset budget caps, quest progress and starter-safety invariants, non-finite
telemetry clamping, and deterministic slice replay:

1. `crates/ef-arena-board-presets`
2. `crates/ef-arena-onboarding-quests`
3. `crates/ef-arena-telemetry-hud`
4. `crates/ef-arena-playable-slice`

## Findings

Zero blocking production defects found across all four crates.

### Verified Invariants

- **`ef-arena-board-presets`**: `RuntimeVramTier` caps ascend monotonically
  (`Mobile <= WasmWeb <= Desktop`); `parse_palette_id_strict` fails closed on
  IDs outside `1..=3`; `BoardPresetBudgetSpec::clamped` satisfies tier
  compatibility unconditionally; `apply_reduced_motion_pure(true, ..)` zeroes
  parallax, shake, flash opacity, and slash wipe duration.
- **`ef-arena-onboarding-quests`**: `skip_tutorial` grants all 5 starter decks
  at `0 ms` latency; `validate` rejects tampered `skip_latency_ms`, unknown
  IDs, unearned rewards, and inconsistent challenge counts;
  `record_lesson_completion` and `claim_reward` are idempotent; commercial
  voice fallback resolves to `FRAME_NARRATOR_ID`.
- **`ef-arena-telemetry-hud`**: `TelemetryRingWindow` clamps capacity into
  `1..=512` and preserves `min <= p50 <= p95 <= p99 <= max`;
  `classify_frame_budget_alert_pure` is monotonic and capped at `Critical`;
  `clarity_transition_secs` is finite and showcase digests are deterministic.
- **`ef-arena-playable-slice`**: `validate_slice_turn_pure`,
  `validate_legal_action_index_pure`, `apply_life_delta_clamped_pure`, and
  `validate_hand_size_pure` fail closed and clamp idempotently;
  `run_playable_arena_slice_showcase` produces identical results across runs.

## New QA Suites

- `crates/ef-arena-board-presets/tests/g144_board_presets_audit_qa.rs`
- `crates/ef-arena-onboarding-quests/tests/g144_onboarding_quests_audit_qa.rs`
- `crates/ef-arena-telemetry-hud/tests/g144_telemetry_hud_audit_qa.rs`
- `crates/ef-arena-playable-slice/tests/g144_playable_slice_audit_qa.rs`
