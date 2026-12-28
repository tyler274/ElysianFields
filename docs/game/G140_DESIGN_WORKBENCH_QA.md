# G140 Design Workbench QA

Scope: `crates/ef-design-workbench` integration test `tests/g140_design_workbench_qa_tests.rs` (zero `src/`, `Cargo.toml`, or `Cargo.lock` edits).

## Verified Invariants

1. **Balance, Curve & Card-ID Bounds**:
   - `sum_curve_buckets_pure` and `validate_curve_conservation_pure` conserve exact sums across `MAX_CURVE_BUCKETS` (7), reject mismatches with `CurveSumMismatch`, and catch `u32` overflow with `CounterOverflow`.
   - `validate_mana_curve_stats` detects both mismatches and `u32` overflow on `ManaCurveStats`.
   - `clamp_balance_bps_pure`, `color_share_bps_pure`, and `clamp_color_pie_shares_bps` clamp shares to `[0, BPS_MAX]`, reject zero denominators with `ZeroColorTotal`, and preserve deterministic BTreeMap key order.
   - `validate_unique_pack_card_ids` trims whitespace and rejects empty/whitespace-only and duplicate `card_id` values.
2. **Spoiler-Firewall & Clean-Room Lint Policy**:
   - `max_allowed_book == 0` disables book-gated spoiler checks and ignores blank `custom_blocked_terms`.
   - `max_allowed_book == 4` emits `Error("spoiler_firewall_leak")` for late-arc tokens and `Warning("spoiler_book_gate_exceeded")` when `min_spoiler_book > max_allowed_book`.
   - `max_allowed_book == 5` clears book-gated checks while trimmed case-insensitive `custom_blocked_terms` continue to fail closed.
3. **Deterministic Serialization & Digest**:
   - `showcase_design_workbench` and `showcase_design_workbench_json` are strictly repeatable, pure ASCII, free of host/temp paths, and round-trip cleanly through `serde_json`.
   - `fnv1a_64` is deterministic and input-sensitive.
