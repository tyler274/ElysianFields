# G140 QA Report: `m1-text-i18n`

## Scope
Added offline QA integration tests in `crates/m1-text-i18n/tests/g140_m1_text_i18n_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering BCP-47 normalization and fallback, neutral direction fallback, cluster navigation and bidi/wrap/UTF-8 bounds, composer no-op/clamping/undo-eviction invariants, and deterministic command replay. Zero `src/` or `Cargo.toml`/`Cargo.lock` edits.

## Test Coverage
1. `locale_parsing_normalization_partition_and_font_budget_conservation`
   - Verifies whitespace, case, and underscore normalization in `Locale::parse_bcp47`.
   - Rejects empty, whitespace-only, and unknown tags preserving exact `invalid_tag()` and `Display` output.
   - Confirms `Locale::SHIPPED_UI` (12) and `Locale::SHAPING_PROBES` (5) form a disjoint partition of `Locale::ALL` (17).
   - Verifies `FontFamily::total_all_scripts_kib` equals the exact sum across `FontFamily::ALL`.
2. `direction_fallback_cluster_bounds_and_bidi_admission_extremes`
   - Confirms neutral-only strings fall back to the caller default direction in `detect_paragraph_direction`.
   - Verifies the full 2x2 `visual_to_logical` truth table.
   - Covers empty-string boundaries, CRLF single-cluster grouping, `usize::MAX` clamping in `snap_to_cluster_boundary`, and out-of-range `offset_for_line_column` clamping.
   - Exercises `validate_wrap_width`, `validate_bidi_run_cap`, `admit_bidi_runs_bounded_pure(u32::MAX, 0)` exact `u64` conservation, `BidiRunHeader::new_clamped`, and `is_utf8_char_boundary_pure` on continuation bytes and out-of-range indices.
3. `composer_noops_clamping_undo_eviction_and_replay_determinism`
   - Covers all `NoOpReason` paths (`AlreadyInState`, `EmptyInput`, `AtBoundary`, `NothingSelected`, `UndoStackEmpty`, `RedoStackEmpty`).
   - Verifies `max_undo_depth = 0` clamps to `1`, evicting earlier undo snapshots cleanly.
   - Confirms dictation skips leading auto-space for closing punctuation and `DictationSpacing::Exact`.
   - Confirms empty `ImeCommit` clears preedit without mutating text or revision.
   - Confirms `NaN`, negative, and zero viewport/soft-keyboard inputs clamp safely to finite bounds.
   - Verifies identical command sequences across two `ComposerDocument` instances yield identical outcomes, text, cursor, revision, direction, and layout snapshots.

## Observations
- No bugs requiring `src/` changes were found.
