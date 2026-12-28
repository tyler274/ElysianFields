# G140 Engine MCP JSON-RPC `id` Audit

## Summary
Audited `handle_jsonrpc_message` in `crates/ef-engine-mcp/src/mcp.rs` for
JSON-RPC 2.0 `id` handling (follow-up from `G140.211`).

## Confirmed Behavior
- **Omitted `id` (notifications)**: `obj.get("id")` returns `None`. For any
  valid `jsonrpc: "2.0"` message with a string `method`, `handle_jsonrpc_message`
  returns `None` (no response frame), including `ping`, `initialize`,
  `tools/list`, `tools/call`, and unknown methods.
- **`notifications/initialized`**: Always returns `None`, whether `id` is
  omitted, numeric, or `null`.
- **Explicit `"id": null`**: `obj.get("id")` returns `Some(Value::Null)`.
  Requests carrying `"id": null` are dispatched normally and return a response
  frame carrying `"id": null` (covering `ping`, `initialize`, `tools/list`,
  `tools/call`, and `-32601` unknown-method errors).
- **Malformed envelopes (`-32700` / `-32600`)**: Syntax errors and non-object
  inputs return `"id": null`; missing/invalid `jsonrpc` or `method` echoes the
  incoming `id` if present and `null` otherwise.

## Changes
- Clarified the doc comment on `handle_jsonrpc_message` in
  `crates/ef-engine-mcp/src/mcp.rs` without altering dispatch semantics.
- Expanded `crates/ef-engine-mcp/tests/g140_engine_mcp_qa_tests.rs` to assert
  omitted-`id` notification silence and explicit `"id": null` responses across
  `ping`, `initialize`, `tools/list`, `tools/call`, unknown method, and
  `notifications/initialized`.

## Remaining Observation
- `handle_jsonrpc_message` accepts and echoes any JSON value type for `id`
  rather than restricting non-null identifiers strictly to strings or numbers.
