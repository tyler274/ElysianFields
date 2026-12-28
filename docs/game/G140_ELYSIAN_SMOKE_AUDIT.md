# G140 Elysian Smoke Audit (`elysian-smoke`)

## Scope

Full read-through security, bounds, overflow/underflow, `#![no_std]` /
`wasm32` determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room
audit of `crates/elysian-smoke` (`lib.rs`, `smoke_probe_and_latency_bounds.rs`,
and existing integration tests).

## Findings and Fixes

1. **`lib.rs` (High - subpath traversal and smuggling bypasses)**:
   - `strip_web_subpath` previously checked only `suffix.split('/')` for `".."`.
   - Routes containing backslashes (`\`), `..` bounded by `?`/`#`, or
     case-insensitive percent-encoded traversal/separators (`%2e%2e`, `.%2e`,
     `%2e.`, `%2f`, `%5c`) bypassed the check, and ASCII control characters /
     whitespace (CRLF, NUL, spaces) were accepted.
   - Added `no_std`, zero-allocation `contains_ascii_ci` and
     `has_encoded_traversal_or_separator` helpers, rejected control chars and
     whitespace with `SubpathError::OutsideMountPrefix`, and rejected
     backslashes, `..` segments across `['/', '\\', '?', '#', '=', '&']`, and encoded
     traversal/separator sequences with `SubpathError::ParentTraversal`.

## Preserved Invariants

- `#![no_std]` and `#![forbid(unsafe_code)]` remain active at crate root.
- `SubpathError` public variants are unchanged (no breaking API change).
- `smoke_probe_and_latency_bounds.rs` and both zero-escape `#[cfg(kani)]`
  harnesses are untouched.
- Zero new dependencies, zero `Cargo.toml` or `Cargo.lock` modifications.

## Verification

- `crates/elysian-smoke/tests/g140_elysian_smoke_audit_tests.rs` verifies
  backslash, percent-encoded traversal/separator, query/fragment `..`, control,
  and whitespace rejections alongside valid route preservation.
- Gate verification results are recorded in the commit review handoff.
