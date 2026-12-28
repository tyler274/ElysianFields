# G140 AI Director Timeout Guard

## Scope

- `crates/ef-live-ai-director/src/llm_persona.rs`:
  - Added `MAX_TIMEOUT_MS` (`10_000` ms) hard upper ceiling for persona turn timeouts.
  - Added `effective_persona_timeout_ms(config_timeout_ms)` clamping `timeout_ms` to
    `0..=MAX_TIMEOUT_MS` (preserving `0` so zero budgets fail closed).
  - Added `check_persona_deadline_ms(elapsed_ms, limit_ms)` returning
    `LlmBackendError::Timeout` when `limit_ms == 0 || elapsed_ms > limit_ms`.
  - Added `request_persona_directive_with_deadline(backend, config, prompt, elapsed_ms)`,
    returning `build_deterministic_directive(prompt)` without invoking `backend` when the
    deadline has elapsed and passing a clamped `timeout_ms <= MAX_TIMEOUT_MS` otherwise.
  - Delegated `request_persona_directive` to `request_persona_directive_with_deadline(..., 0)`
    while keeping its signature 100% backwards-compatible.
- `crates/ef-live-ai-director/src/lib.rs`: re-exported the new constant and helpers.
- `crates/ef-live-ai-director/tests/g140_live_ai_director_qa_tests.rs`: added
  `persona_directive_enforces_bounded_timeout_ceiling_and_deadline_guard`.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-live-ai-director -- --check`
- `cargo clippy -j 2 -p ef-live-ai-director --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-live-ai-director --offline --locked`
- `cargo test -j 2 -p ef-live-ai-director --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
