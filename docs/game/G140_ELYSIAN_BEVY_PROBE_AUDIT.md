# `elysian-bevy-probe` Deep Security, Bounds, and Determinism Audit

## Scope

- Crate: `crates/elysian-bevy-probe`
- Audited source files: `src/lib.rs`, `src/bevy_probe_tick_and_delta_bounds.rs`
- Existing formal harnesses preserved untouched: `kani_probe_tick_cap_and_frame_delta_bounds`, `kani_probe_cumulative_runtime_overflow_safe` (0 `kani::assume` / proof escapes).

## Findings and Fixes

1. **Unbounded transcript buffer growth (`src/lib.rs`)**:
   - `TranscriptModel::push_chunk` appended arbitrary chunks to `latest_line` without any byte cap, allowing unbounded memory growth in both `TranscriptModel` and the synced `Text` / `AccessibilityNode` components.
   - Fix: added and exported `MAX_TRANSCRIPT_BYTES` (`1024 * 1024`, 1 MiB) and capped `push_chunk` along UTF-8 character boundaries via `floor_char_boundary` so `latest_line.len() <= MAX_TRANSCRIPT_BYTES` without splitting multi-byte scalars.
2. **Route validation gaps in `is_valid_probe_route` (`src/lib.rs`)**:
   - `is_valid_probe_route` previously delegated directly to `elysian_smoke::strip_web_subpath`, which allowed ASCII control characters, whitespace, backslashes (`\`), query/fragment-terminated `..` segments, and case-insensitive percent-encoded traversal/separator sequences (`%2e%2e`, `%2f`, `%5c`).
   - Fix: hardened `is_valid_probe_route` to reject control chars, whitespace, backslashes, `%2e%2e` / `%2f` / `%5c` (case-insensitive), and `..` segments split across `/`, `?`, and `#` in addition to `strip_web_subpath`.

## Non-Blocking Observations

- `crates/elysian-smoke::strip_web_subpath` (out of scope for this crate audit) only splits on `/` and checks `== ".."`; callers relying directly on `elysian-smoke` should consider aligning it with the stricter checks above.
- `crates/elysian-bevy-probe` already enforces `#![forbid(unsafe_code)]`, pure ASCII, and overflow-safe pure-integer tick/runtime accounting.

## Verification

- `cargo fmt -p elysian-bevy-probe -- --check`: PASS
- `cargo clippy -j 2 -p elysian-bevy-probe --lib --tests --offline --locked -- -D warnings`: PASS (1.15s)
- `cargo test -j 2 -p elysian-bevy-probe --lib --tests --offline --locked`: PASS (`9/9`: 2 lib, 2 `bevy_probe_tick_and_delta_bounds_tests`, 2 `g140_elysian_bevy_probe_audit_tests`, 3 `g140_elysian_bevy_probe_qa_tests`)
- `python3 scripts/check_wall.py`: PASS (`3491` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `direct_external_deps=0`)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=3 src_checked=2 escapes=0`
