# Commercial Asset Replacement Parity Audit

Module: `crates/ef-asset-prompt-forge/src/commercial_replacement_parity_audit.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean Commercial replacement
prompt coverage audit spanning `Art2D`, `Model3D`, `MusicStem`, and `VoiceCast`.

## Guarantees

1. **Fail-Closed Placeholder Gate**: Every placeholder asset must carry an
   original, non-empty, printable-ASCII replacement prompt (`<= 512` bytes) that
   passes both `lint_text_clean_room` and the Book 1-4B spoiler firewall.
2. **Non-Commercial Exclusion**: Any record tagged `non_commercial_only == true`
   fails closed before Commercial release.
3. **Order-Independent Coverage & Digest**: `BTreeMap`/`BTreeSet` canonical
   ordering produces deterministic integer BPS (`0..=10_000`) and a 16-hex
   digest reusing `ef_core::digest::fnv1a_64`.

## Formal Proof Harnesses

- `proof_coverage_bps_bounded_and_exact_endpoints` (zero escape primitives)
- `proof_commercial_parity_gate_fails_closed` (zero escape primitives)
