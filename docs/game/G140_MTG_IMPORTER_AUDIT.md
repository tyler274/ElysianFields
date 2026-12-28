# G140 Deep Audit: `ef-mtg-importer`

## Scope
Deep code, logic, security, arithmetic, DoS, and clean-room audit of all 9 source files under `crates/ef-mtg-importer/src/`.

## Findings and Fixes

1. **`src/swarm_assist.rs`** (Critical - OOM DoS & codegen injection):
   - `build_swarm_worklist` allocated `(0..lane_count.max(1)).collect()`, causing an immediate OOM panic if `lane_count = usize::MAX`. Added `pub const MAX_SWARM_LANES: usize = 256` and clamped `lane_count` to `1..=MAX_SWARM_LANES`.
   - Added `sanitize_stub_text` stripping ASCII control chars, BiDi/zero-width/BOM chars, normalizing newlines/tabs, and neutralizing `"`/`\` inside `rust_stub`, `test_stub`, and `worker_brief`.

2. **`src/codegen.rs`** (High - comment-breakout & Trojan Source codegen injection):
   - `report.set_code`, `report.set_name`, `card.card_name`, `cite.rule_id`, and `suggested_crates` were interpolated directly into generated `//!` / `///` / `//` comments without sanitization. Applied hardened `sanitize_comment` (stripping control/BiDi/zero-width/BOM chars and neutralizing `"`/`\` so `#[ignore = "..."]` cannot break out).

3. **`src/synthesizer.rs`** (High - OOM DoS, signed-digit acceptance, & clean-room ASCII):
   - `parse_create_token` executed `vec![token_node; count as usize]` with unbounded `count` (e.g. `999999999`). Added `MAX_INLINE_TOKENS = 100` (returning `None` for `0` or `> 100` so the clause falls back cleanly to `UnresolvedClause`).
   - Restricted `parse_count_word` and `parse_tax_or_trigger` numeric parsing to non-empty ASCII digits only (rejecting `+`-prefixed tokens such as `"+2"` and `"{+1}"`).
   - Escaped literal `U+2014` em-dash in `"Choose one \u{2014} {joined}"` to preserve pure ASCII source with bit-identical runtime output.

4. **`src/lfs_pack.rs`** (High - exponential glob backtracking & unbounded recursion):
   - Replaced recursive `match_segments` (exponential time on repeated `**` wildcards) with an iterative two-pointer segment matcher.
   - Added `MAX_LFS_DIR_DEPTH = 64` guard to `collect_files_recursive` (which already avoids symlink traversal via `DirEntry::file_type()`).

5. **`src/lib.rs`** (Low - safety invariant):
   - Added crate-root `#![forbid(unsafe_code)]`.

## Proof & Clean-Room Verification
- All 9 `src/*.rs` files are strictly pure ASCII.
- Both unconditional zero-escape proof harnesses in `src/universal_import_bounds_and_sanitization.rs` remain intact.
- Added regression tests in `crates/ef-mtg-importer/tests/g140_mtg_importer_audit_tests.rs`.
