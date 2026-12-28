# G140 `ef-engine-mcp` Strict JSON-RPC 2.0 `id` Type Validation

## Summary
Enforced strict JSON-RPC 2.0 request identifier type validation in `crates/ef-engine-mcp/src/mcp.rs` (`handle_jsonrpc_message`): when `"id"` is present, only `string`, `number`, and `null` are accepted. Boolean, array, and object identifiers are rejected immediately with `-32600` (`Invalid Request`) and `"id": null`.

## Changes
- `crates/ef-engine-mcp/src/mcp.rs`:
  - Added an early check validating `id_opt` against `Value::Null | Value::String(_) | Value::Number(_)` before `jsonrpc`, `method`, and `notifications/initialized` dispatch so invalid `id` values are never echoed back.
  - Updated `handle_jsonrpc_message` doc comment to match the enforced contract.
- `crates/ef-engine-mcp/tests/g140_engine_mcp_qa_tests.rs`:
  - Added regression assertions covering `true`, `false`, `[]`, `[1, 2]`, `{}`, and `{"nested": 1}` across `ping`, `initialize`, `tools/list`, `tools/call`, and `notifications/initialized`, plus combined invalid `jsonrpc`/`method`/`id` precedence.
