# G144 Diff GUI, Render, Gameplay, and Triad Harness Audit

## Scope

Audited the four differential verification crates for PSNR/luminance finiteness,
invisible/bidi/control leak sanitization, deterministic replay seeding, and
bounded parity accounting:

1. `crates/ef-diff-gui`
2. `crates/ef-diff-render`
3. `crates/ef-diff-gameplay`
4. `crates/ef-diff-triad-harness`

## Findings and Fixes

### Fixed Defects

1. **`crates/ef-diff-gui/src/a11y_audit.rs` (`audit_gui_snapshot_a11y`)**
   - Previously stripped invisible formatting and bidi override/isolate chars
     (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`,
     `U+2060..=U+2069`, `U+FEFF`), but did not strip ASCII/Unicode control chars
     (`char::is_control()`), allowing control-byte obfuscated tokens to bypass
     `dormant_clinic_leak` detection.
   - Fixed by adding `!ch.is_control()` inside the normalization filter.

### Verified Invariants (No Blocking Defects Found)

- **`ef-diff-render`**: `compare_frames` validates finite thresholds, caps
  identical PSNR at `MAX_FINITE_PSNR_DB` (`100.0` dB), flags HDR `NaN`/`Inf`
  channels fail-closed, and `evaluate_frame_pixel_bounds` enforces overflow-free
  pixel conservation and `u128` BPS error budgets.
- **`ef-diff-gameplay`**: `escape_json_pointer_token` follows RFC 6901;
  `fnv1a_json_hash` and `diff_json_values` are key-order independent;
  `run_cross_seed_replay_oracle` is deterministic.
- **`ef-diff-triad-harness`**: `evaluate_triad_parity_pure` and
  `evaluate_domain_checks_strict` fail closed on zero budget, oversized budget,
  accounting overflow/mismatch, and any non-zero mismatch under strict mode.

## New QA Suites

- `crates/ef-diff-gui/tests/g144_diff_gui_audit_qa.rs`
- `crates/ef-diff-render/tests/g144_diff_render_audit_qa.rs`
- `crates/ef-diff-gameplay/tests/g144_diff_gameplay_audit_qa.rs`
- `crates/ef-diff-triad-harness/tests/g144_triad_harness_audit_qa.rs`
