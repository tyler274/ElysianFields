# G144 Audit: Oracle Rule Compiler, Perf Bench Suite, Purple Team Audit, and PvPvE Betrayal Engine

Scope: `[G144.86] DAB-3177` audit and targeted fixes across four crates:
1. `crates/ef-oracle-rule-compiler`
2. `crates/ef-perf-bench-suite`
3. `crates/ef-purple-team-audit`
4. `crates/ef-pvpve-betrayal-engine`

## Concrete Production Defect Fixed

1. **`crates/ef-oracle-rule-compiler/src/compiler.rs` (`tokenize_internal`)**
   - Previously pushed brace-delimited symbol token payloads (`{...}`) using only `inner.trim()`, allowing control characters (`U+0000`, `U+0085`), soft hyphen (`U+00AD`), Arabic letter mark (`U+061C`), Mongolian vowel separator (`U+180E`), zero-width/BiDi controls (`U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`), and BOM (`U+FEFF`) to survive inside `OracleToken::Symbol`.
   - Added `strip_invisible_and_control` filtering on symbol interiors while keeping strict unbalanced/nested-brace rejection intact. Covered by `g144_oracle_rule_compiler_audit_qa.rs`.

## Additional Audited Surfaces (Zero Formal Escapes, Clean)

- **Formal/unsafe escape scan**: `0` occurrences of `kani::assume`, `sorry`, `axiom`, `admit`, `unsafe`, `todo!`, or `unimplemented!` across all four crates' `src/`.
- **`ef-perf-bench-suite`**: Monotonic percentile triple validation/normalization, overflow-safe `u128` regression delta bps with zero-baseline rejection, non-finite/negative sample rejection, zero-`mean_ms` guard for `ops_per_sec`, and non-finite quantization fallback hold cleanly.
- **`ef-purple-team-audit`**: Zero-escape Kani proof models, WAV header overflow guard, pan-gain finiteness checks, Rule-0 flag precedence, and pure-ASCII weather/audio finding summaries hold cleanly.
- **`ef-pvpve-betrayal-engine`**: Constant-time secret-token verification, `u64` vault heist gold conservation, protected slot isolation (starters, banked stash, learned designs), unanimous 4-seat Ante opt-in gate, and saturating betrayer reputation penalty hold cleanly.

## New Verification Suites

- `crates/ef-oracle-rule-compiler/tests/g144_oracle_rule_compiler_audit_qa.rs`
- `crates/ef-perf-bench-suite/tests/g144_perf_bench_audit_qa.rs`
- `crates/ef-purple-team-audit/tests/g144_purple_team_audit_qa.rs`
- `crates/ef-pvpve-betrayal-engine/tests/g144_pvpve_betrayal_audit_qa.rs`
