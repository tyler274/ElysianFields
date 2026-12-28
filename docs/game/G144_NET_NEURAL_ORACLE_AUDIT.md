# G144 Net Sync, Neural Render Frontier, and Oracle Synthesizer Audit

Scope: `ef-net-commander`, `ef-net-session-sync`,
`ef-neural-render-frontier`, and `ef-oracle-ability-synthesizer`.

## Findings and Targeted Fixes

1. **`crates/ef-oracle-ability-synthesizer/src/parser.rs`**
   - Added `is_invisible_format_char` (`U+00AD`, `U+061C`, `U+180E`,
     `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`).
   - Hardened `collapse_spaces_per_line` to strip ASCII control characters
     and invisible/bidi format characters while continuing to collapse
     whitespace cleanly so spoofed Oracle text cannot evade keyword matching
     or propagate invisible characters into compiled IR.

2. **Audit-clean crates**
   - `ef-net-commander`: seat-authenticated command routing, bounded logs,
     `64 KiB` wire-frame caps, per-seat monotonic sequence tracking, cross-seat
     hand/library/covert-allegiance leak checks, and constant-time 32-byte
     reconnect token equality.
   - `ef-net-session-sync`: duplicate seat rejection, atomic delta seat
     validation, clamped spectator-buffer capacity, packet-flow conservation,
     strict sequence monotonicity, and hidden-zone/delta redaction audits.
   - `ef-neural-render-frontier`: zero-KV-cache `TTB-DVSM` enforcement, 8-wide
     16-byte-aligned fast-weight tile packing, finite weight/ray checks,
     checked dimension multiplication, LSS AABB overflow guards, and hosiery
     cord budget caps.

## Added QA Suites

- `crates/ef-net-commander/tests/g144_net_commander_audit_qa.rs`
- `crates/ef-net-session-sync/tests/g144_net_session_sync_audit_qa.rs`
- `crates/ef-neural-render-frontier/tests/g144_neural_render_frontier_audit_qa.rs`
- `crates/ef-oracle-ability-synthesizer/tests/g144_oracle_ability_synthesizer_audit_qa.rs`

## Verification

Offline gates (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):

- `cargo fmt -p ef-net-commander -p ef-net-session-sync -p ef-neural-render-frontier -p ef-oracle-ability-synthesizer -- --check`: PASS
- `cargo clippy --offline --locked -j 2 -p ef-net-commander -p ef-net-session-sync -p ef-neural-render-frontier -p ef-oracle-ability-synthesizer --all-targets -- -D warnings`: PASS (0 warnings, `20.10s`)
- `cargo test --offline --locked -j 2 -p ef-net-commander -p ef-net-session-sync -p ef-neural-render-frontier -p ef-oracle-ability-synthesizer --lib --tests`: PASS (`137/137`)
  - `ef-net-commander`: `26/26`
  - `ef-net-session-sync`: `28/28`
  - `ef-neural-render-frontier`: `37/37`
  - `ef-oracle-ability-synthesizer`: `46/46`
- `python3 scripts/check_wall.py`: PASS (`4083 file(s) scanned, 0 violations`)
- Clean-room and pure-ASCII scan: PASS (`6 files, 0 violations`)
