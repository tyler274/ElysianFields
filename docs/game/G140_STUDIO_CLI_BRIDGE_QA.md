# G140.194: `ef-studio-cli-bridge` QA Verification

## Scope
Integration QA suite in `crates/ef-studio-cli-bridge/tests/g140_studio_cli_bridge_qa_tests.rs` exercising the public API of `ef-studio-cli-bridge` with zero source edits and zero new dependencies.

## Verified Invariants
- **CLI DTO Validation, IPC Frame Caps, and Timeout Bounds**:
  - `StudioCli::command().debug_assert()` passes; `StudioCommand::ALL_NAMES` exposes 7 unique pure-ASCII subcommands; unknown subcommands fail closed on `try_parse_from`.
  - `validate_ipc_header_and_payload_pure` rejects zero header, empty payload, length overflow, oversized frames, and header/payload mismatch; `validate_timeout_ms_pure` and `is_request_timed_out_pure` enforce `[MIN_TIMEOUT_MS, MAX_TIMEOUT_MS]`.
- **Offline-By-Default Dispatch Determinism**:
  - `BRIDGED_CRATE_NAMES` lists 7 pure-ASCII sibling crates.
  - `build_default_studio_scene`, `select_card_inputs(ScopeArg::Sample)`, and `dispatch_command(InspectScene)` execute deterministically in memory with zero network or disk I/O.
- **Workflow Artifact Signature Verification and Showcase Round-Trip**:
  - `run_studio_cli_bridge_showcase()` is deterministic, reports `workflow_verified_pass == true` and `vfx_all_skip_non_blocking == true`, and matches `format_signature(manifest_digest)` with `WORKFLOW_SIGNATURE_PREFIX`.
  - `verify_workflow_artifact` accepts clean artifacts and rejects tampered `manifest_digest` values with `ManifestDigestMismatch`.
  - `run_studio_cli_bridge_showcase_json()` is byte-identical, pure ASCII, and round-trips cleanly.
