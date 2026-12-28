# G140 Audit Report: `ef-mtg-bulk`

## Scope

Audited all 4 source files under `crates/ef-mtg-bulk/src/`:

- `lib.rs`
- `bulk_catalog_index_and_chunk_bounds.rs`
- `campaign.rs`
- `benchmark_corpus.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, zero `unsafe` blocks, zero filesystem or network I/O, and both zero-escape Kani harnesses in `bulk_catalog_index_and_chunk_bounds.rs` preserved intact.

## Findings and Remediations

1. **HIGH -- Unbounded `lane_count` OOM panic via `build_swarm_worklist` (`campaign.rs`)**
   - Issue: `run_bulk_atomic_campaign` only enforced `cfg.lane_count.max(1)` before calling `ef_mtg_importer::build_swarm_worklist`, which allocates `(0..actual_lanes).collect::<Vec<_>>()`. An adversarial or deserialized `lane_count = usize::MAX` caused an immediate OOM panic.
   - Fix: Added `MAX_BULK_SWARM_LANES = 256` and clamped `cfg.lane_count.clamp(1, MAX_BULK_SWARM_LANES)`.

2. **MEDIUM -- Unbounded `batch_size` bypassed chunk ceiling (`campaign.rs`)**
   - Issue: `run_bulk_atomic_campaign` used `cfg.batch_size.max(1)` instead of reusing `clamp_bulk_chunk_size_pure` (`1..=4_096`), allowing arbitrarily large synthesis chunks.
   - Fix: Replaced `cfg.batch_size.max(1)` with `clamp_bulk_chunk_size_pure(cfg.batch_size)`.

3. **LOW -- Unchecked tier counters and unclamped `manual_swarm_pct` (`campaign.rs`)**
   - Issue: `auto_complete_count`, `partial_assist_count`, and `manual_swarm_count` used raw `+=`, and `manual_swarm_pct` could return values above `100.0` on tampered deserialized reports.
   - Fix: Switched tier accumulations to `saturating_add` and clamped `manual_swarm_pct` to `0.0..=100.0`.

4. **LOW -- Non-ASCII literals in `benchmark_corpus.rs`**
   - Issue: 46 lines contained literal `U+2014` (em-dash), `U+2022` (bullet), or `U+2212` (minus sign) inside MTG text strings.
   - Fix: Escaped all occurrences as `\u{2014}`, `\u{2022}`, and `\u{2212}` so all 4 `src/*.rs` files are strictly pure ASCII while preserving bit-identical runtime strings and JSON output.

Note: `benchmark_corpus.rs` retains one infallible `.expect(...)` when serializing the static 100-card `AtomicCardsDoc` and `generate_synthetic_scale_corpus(count)` assumes caller-bounded benchmark counts. `campaign.rs` keeps its local `Fnv1a64` helper because `ef-mtg-bulk` does not depend on `ef-core` (`Cargo.toml` unchanged).

## Verification

Added regression suite `crates/ef-mtg-bulk/tests/g140_mtg_bulk_audit_tests.rs` (4 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
