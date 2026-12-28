# G140 Engine MCP QA

Integration test suite for `ef-engine-mcp` added in
`crates/ef-engine-mcp/tests/g140_engine_mcp_qa_tests.rs` (complementing
`tests/cli_and_mcp.rs`).

## Scope and Coverage

1. **MCP JSON-RPC 2.0 dispatch and tool schema integrity**
   - Verifies notifications (`notifications/initialized` with or without `id`,
     and any request omitting `id`) return `None`.
   - Verifies `initialize` returns `MCP_PROTOCOL_VERSION`, `serverInfo.name ==
     "ef-engine-mcp"`, and `capabilities.tools`.
   - Verifies `ping` returns `{}` and records that explicit `"id": null` is
     treated as a present `id` emitting a response frame.
   - Verifies every registered tool in `list_tool_definitions()` matches
     `tools/list` on the wire, has a unique non-empty name, a non-empty
     description with zero embedded `http://` or `https://` URLs, and a JSON
     Schema object (`type: "object"`, `properties` object).
   - Verifies `tools/call` accepts `arguments: null` and returns `isError:
     false` with valid JSON text for `check_arena_parity_matrix`.

2. **Unknown method, unknown tool, and invalid params handling**
   - Verifies unknown JSON-RPC methods return `-32601`.
   - Verifies unknown, empty, trailing-whitespace, and wrong-case tool names
     return `-32601` via JSON-RPC and `EngineMcpError::UnknownTool` via
     `call_tool`.
   - Verifies blank `query` in `lookup_cr_rule` and unknown
     `distribution_profile` in `audit_commercial_audio_gate` return `-32602`.
   - Verifies direct `call_tool` rejects non-object `arguments` with
     `EngineMcpError::InvalidParams`.

3. **Malformed JSON-RPC request rejection**
   - Invalid JSON syntax and empty/whitespace input return `-32700` with
     `id: null`.
   - Non-object JSON values (`null`, arrays, numbers, booleans, strings) return
     `-32600`.
   - Missing or invalid `jsonrpc` or `method` fields return `-32600` while
     echoing the request `id`.
   - Malformed `tools/call` `params`, `name`, and `arguments` return `-32602`.

4. **Offline-by-default invariants and deterministic digests**
   - Verifies `resolve_default_cr_path()` returns a local path (no URL scheme)
     ending in `DEFAULT_CR_RELATIVE_PATH`, and `EXPECTED_CR_SHA256` is 64
     characters.
   - Verifies `lookup_cr_rule` against a missing local `rules_path` fails
     locally with `isError: true` and `io error` (zero network fallback).
   - Verifies exported `ef_engine_mcp::sha256_hex` against standard empty and
     `"abc"` FIPS 180-4 vectors (no local hash helpers added).
   - Verifies `tools/list` output, its SHA-256 digest, and repeated calls to
     `check_arena_parity_matrix` and `audit_commercial_audio_gate` are
     deterministic.

## Observed Boundaries (No `src/` Changes)

- `handle_jsonrpc_message` checks `id_opt.is_none()`, so an explicit JSON
  `"id": null` is dispatched as a request rather than ignored as a
  notification.
- `crates/ef-engine-mcp/src/lib.rs` does not declare `#![forbid(unsafe_code)]`;
  the new QA integration test file declares it at crate-test root.
- Pre-existing `tests/cli_and_mcp.rs` failures on base `8cc00bfb` (5/42 failed,
  37/42 passed): `g40_formal_ratchet_4_kani30_verus54_lean84`,
  `g44_formal_ratchet_5_kani34_verus66_lean105`, and
  `g50_formal_ratchet_vi_showcase` report `ratchet_ok=false` (`kani=38`,
  `verus=76`, `lean=123`, `escapes=0`), causing
  `all_thirty_three_tools_execute_end_to_end_via_jsonrpc`,
  `ef_cli_subprocess_ci_verify_and_list_tools`,
  `g40_cloth_studio_and_fv4_tools_and_cli_work_end_to_end`,
  `g44_oracle_compiler_chaos_sim_fv5_tools_and_cli_work_end_to_end`, and
  `g50_formal_ratchet_vi_triad_and_release_gate_tools_and_cli_work_end_to_end`
  to fail independently of `g140_engine_mcp_qa_tests`.
