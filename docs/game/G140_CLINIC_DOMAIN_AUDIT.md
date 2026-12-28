# G140.556 Audit Report: `ef-clinic-domain`

## Scope

Deep code, logic, security, and clean-room audit of `crates/ef-clinic-domain`:
- All 5 source files under `src/` inspected (`lib.rs`, `auth.rs`, `chat.rs`,
  `workspace.rs`, `harness_adapter.rs`).
- Pure-Rust, headless (no Bevy dependency).

## Findings and Fixes

1. **HIGH - Cross-workspace / cross-chat IDOR in `ChatEngine`** (`src/chat.rs`):
   - `handle_stop` and `handle_resume` looked up `work_item_id` without checking
     `exchange.workspace_id == payload.patient_workspace_id` or
     `exchange.chat_id == payload.chat_id`, allowing a caller scoped to one
     patient chat to stop or resume another patient's turn.
   - `handle_submit` cleared `resume`/`try_again` handles across all workspaces
     and matched `active_work_item_id` globally for `DeliveryMode::SendNext`.
   - Fix: enforce workspace and chat ownership before mutating state, minting
     run IDs, allocating event IDs, or draining follow-up queues (returning
     `ChatCommandError::NotFound` for non-disclosure); scope superseding and
     `active_work_item_id` to `(patient_workspace_id, chat_id)`.

2. **HIGH - Missing crate-root `#![forbid(unsafe_code)]`** (`src/lib.rs`):
   - Added `#![forbid(unsafe_code)]` at the crate root.

3. **MEDIUM - Empty `source_keys` skipped access check in `ReadRecordsTool`**
   (`src/harness_adapter.rs`):
   - Added an upfront `require_clinical_access` check in `ReadRecordsTool::execute`
     matching `SearchChartTool::execute`; switched capacity calculation to
     `saturating_add(1)`.

4. **MEDIUM - Permissive `EmailAddress::parse` validation** (`src/auth.rs`):
   - Required non-empty local and domain parts around a single `@` delimiter.

5. **LOW - Pure-ASCII compliance** (`src/auth.rs`, `src/chat.rs`, `src/workspace.rs`):
   - Replaced U+00A7 section symbols with `sec.` and U+2014 em-dash with `-` so
     all 5 `src/*.rs` files are 100% pure ASCII.

## Verification

- Regression tests added in `tests/g140_clinic_domain_audit_tests.rs`.
- Offline gates executed via `nix develop --offline . --no-write-lock-file`:
  `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  `scripts/check_wall.py`, `scripts/audit_dry_duplication.py`, and clean-room
  ASCII/path/attribution scan.
