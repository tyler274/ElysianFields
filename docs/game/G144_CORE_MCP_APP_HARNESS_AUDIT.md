# G144 Audit: Core, Engine MCP, Game App, and Harness

Scope: `[G144.91] DAB-3182` audit and targeted fixes across four crates:
1. `crates/ef-core`
2. `crates/ef-engine-mcp`
3. `crates/ef-game-app`
4. `crates/ef-harness`

## Concrete Production Defects Fixed

1. **`crates/ef-core/src/spoiler_norm.rs` (`fold_confusable_ascii`)**
   - Previously dropped `0x00AD`, `0x0300..=0x036F`, `0x061C`, `0x200B..=0x200F`, `0x202A..=0x202E`, `0x2060`, `0x2066..=0x2069`, and `0xFEFF`, but missed Mongolian vowel separator (`0x180E`) and invisible math operators (`0x2061..=0x2065`).
   - Added `0x180E` and widened `0x2060 | 0x2066..=0x2069` to `0x2060..=0x2069` at the workspace-wide SSOT spoiler normalizer. Covered by `g144_core_audit_qa.rs`.

2. **`crates/ef-game-app/src/main.rs` (`is_forbidden_cli_label_char` and `validate_cli_label` call site)**
   - Previously rejected `ch.is_control()` plus `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, and `U+FEFF`, missing `U+00AD`, `U+061C`, `U+180E`, and `U+2060..=U+2065`, and only invoked `validate_cli_label` when `--gui`, `--host-pod`, `--connect`, or `--connect-server` was set (bypassing `--play-mode` and other CLI modes).
   - Widened rejection filter to cover `U+00AD`, `U+061C`, `U+180E`, and `U+2060..=U+2069`, and ran `validate_cli_label` unconditionally for `--name` and `--deck`. Covered by `g144_game_app_audit_qa.rs`.

## Additional Audited Surfaces (Clean)

- **`ef-core`**: `soft_knee_limit`, `constant_power_pan_gains`, `wav_from_pcm_i16_le`, `parse_wav_header`, and `SplitMix64` handle non-finite and boundary inputs deterministically.
- **`ef-engine-mcp`**: JSON-RPC 2.0 `handle_jsonrpc_message` validates JSON objects, `id` types, `jsonrpc == "2.0"`, `method`, notification omission, and `tools/call` parameter object bounds with proper error codes (`-32700`/`-32600`/`-32601`/`-32602`).
- **`ef-harness`**: Trial count clamping (`1..=10_000`), timeout budget clamping (`100 ms..=1 h`), pass/fail/skip conservation, and saturating timeout decrement hold cleanly.

## New Verification Suites

- `crates/ef-core/tests/g144_core_audit_qa.rs`
- `crates/ef-engine-mcp/tests/g144_engine_mcp_audit_qa.rs`
- `crates/ef-game-app/tests/g144_game_app_audit_qa.rs`
- `crates/ef-harness/tests/g144_harness_audit_qa.rs`
