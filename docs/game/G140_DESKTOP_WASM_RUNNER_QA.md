# G140 Desktop and WASM Runner QA

Integration QA report for `crates/ef-desktop-wasm-runner`, implemented in
`crates/ef-desktop-wasm-runner/tests/g140_desktop_wasm_runner_qa_tests.rs`.

## Scope

1. **Profile defaults, CLI/env precedence, and fail-closed validation**:
   - Validates all 5 `LaunchProfileKind::ALL` slugs, labels, default configs,
     and `EF_*` environment overrides yielding to CLI flags.
   - Verifies fail-closed rejection on unknown flags, unknown `EF_*` env keys,
     conflicting profile selectors, argument overflow past `MAX_CLI_ARGS`,
     out-of-bounds resolutions, frame caps, upload budgets, non-zero
     `skip_latency_ms`, and blank `player_id`.
2. **Backend/platform parity and incompatibility guards**:
   - Verifies valid native pairings (`Linux` + `X11`/`Wayland`, `MacOs` +
     `AppKit`, `Windows` + `Win32`) and `WebAssembly` + `WebCanvas`.
   - Verifies mismatched platform/backend pairs, headless native windows,
     native-on-Wasm targets, and subpaths on non-Wasm profiles fail closed with
     `RunnerError::IncompatibleConfig`.
3. **Offline `/elysianfields` subpath security checks**:
   - Confirms canonical `/elysianfields`, trailing-slash normalization, and
     nested paths pass while traversal (`.`, `..`), duplicate slashes,
     backslashes, queries, fragments, percent encoding, whitespace, and control
     characters fail closed with `RunnerError::UnsafeSubpath`.
4. **Deterministic startup state, receipts, and canvas/frame-step bounds**:
   - Runs every launch profile twice and verifies identical receipts, zero-ms
     instant skip, keyboard parity, streaming budget conservation, and
     deterministic `run_desktop_wasm_runner_showcase()` digests.
   - Checks `default_desktop_canvas_metrics()` and pure-integer clamping /
     fail-closed validation for canvas dimensions, DPR bps, and frame-step us.
