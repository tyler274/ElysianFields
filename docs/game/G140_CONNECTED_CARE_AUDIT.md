# G140 Connected Care Audit (`ef-connected-care`)

## Scope

Full read-through security, authorization, bounds, overflow/underflow,
determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room audit of
`crates/ef-connected-care` (`bridge.rs`, `envelope.rs`, `error.rs`, `lib.rs`,
`types.rs`).

## Findings and Fixes

1. **`bridge.rs` (High - missing actor authorization on `AccountDeletionReplay`)**:
   - `ConnectedCareBridge::end_connection` checked `account_id` for
     `DisconnectActor::Patient` and `practice_id` for
     `DisconnectActor::PracticeMember`, but fell through `_ => {}` for
     `DisconnectActor::AccountDeletionReplay`, allowing a mismatched
     `account_id` to end another patient's connection.
   - Added an explicit authorization guard returning
     `BridgeError::UnauthorizedSender` when `account_id != conn.account_id`.

2. **`bridge.rs` (High - non-deterministic iteration across `HashMap`/`HashSet`)**:
   - `invitations`, `connections`, `transfers`, `open_counts`, and
     `verified_accounts` used `HashMap`/`HashSet`, causing non-deterministic
     ordering in `active_connections_for_account`, `delivered_transfers_for_pair`,
     `terminate_account_links`, and `audit_all_invariants`.
   - Switched all iterated collections to `BTreeMap`/`BTreeSet`.
   - Switched `next_seq`, `resend_count`, `open_counts`, `connections_ended`,
     `invitations_cancelled`, `transfers_scrubbed`, and audit `sequence`
     computations to `saturating_add(1)` and checked `u64::try_from`.

3. **`lib.rs` (Medium - crate-root `#![forbid(unsafe_code)]`)**:
   - Added `#![forbid(unsafe_code)]` at crate root.

4. **`envelope.rs` and `error.rs` (Low - pure-ASCII cleanup)**:
   - Replaced `U+00A7` glyphs in `envelope.rs` doc comments and `error.rs`
     display text with ASCII `sec.`.

## Preserved Invariants

- All public API signatures, `BridgeError` variants, and
  `VERBATIM_PART2_REDISCLOSURE_NOTICE` remain intact.
- Zero new dependencies, zero `Cargo.toml` or `Cargo.lock` modifications.

## Verification

- `crates/ef-connected-care/tests/g140_connected_care_audit_tests.rs` verifies
  mismatched `AccountDeletionReplay` rejection and deterministic ordering of
  active connections and delivered transfers.
- Gate verification results are recorded in the commit review handoff.
