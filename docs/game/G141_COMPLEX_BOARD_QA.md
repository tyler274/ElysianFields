# G141.10 Complex 4-Player Commander Board QA (`ef-commander-full-corpus`)

## Scope

Integration QA verification (test + doc only; zero `Cargo.toml` / `Cargo.lock`
or runtime edits) covering complex 4-player Commander board states and
fail-closed invariants in `crates/ef-commander-full-corpus`.

## Verified Scenarios (`tests/g141_complex_board_qa_tests.rs`)

1. **28-archetype differential suite** (`run_28_archetype_differential_suite`):
   - Repeated runs match identically (digest length 16 hex chars).
   - Unique archetype IDs, sequential indices, count `>= MIN_COMMANDER_ARCHETYPES`.
   - Zero missed instant-speed responses and zero snapshot divergences.
   - `observed_commander_tax == 2 * commander_casts` for every archetype.

2. **CR 613 layer dependency cycles** (`run_cr613_layer_cycle_parity`):
   - *Humility* earlier vs *Opalescence* later: cycle detected, timestamp
     fallback yields `4/4`.
   - *Opalescence* earlier vs *Humility* later: cycle detected, timestamp
     fallback yields `1/1`.
   - *Blood Moon* + *Urborg* in both timestamp orders: zero cycles, parity pass.
   - Full 7-layer stack (`1..=7d`) included and deterministic.

3. **CR 727 recursive subgames (depths `1..=4`)**
   (`run_cr727_depth_1_to_4_parity`):
   - Core subgame audit passes with non-zero case count.
   - Exact LIFO unwind order `[depth, ..., 1]`.
   - `HalveLifeRoundedUp` from 40 starting life matches `[20, 10, 5, 2]`.
   - Outer commander tax remains strictly isolated across all 4 depths.

4. **CR 903.9a commander tax, Smart Auto-Pass, and XMage 4p parity**
   (`run_cr903_commander_tax_parity`, `run_commander_parity_report_json`):
   - *Rest in Peace* vs commander redirect and prevention-shield death redirect
     pass.
   - Smart Auto-Pass parity reports zero missed responses.
   - XMage 4p cross-format parity and deliberate divergence detection both pass.
   - Serialized parity report JSON is deterministic and pure ASCII.

5. **Monotonic ratchet and negative boundary checks**:
   - Committed ratchet (`formal/commander-corpus-ratchet.json`) passes baseline
     metrics and rejects regressed coverage or excess outliers with
     `FullCorpusError::RatchetRegression`.
   - Malformed JSON and out-of-range basis points fail closed with `Json` /
     `InvalidRatchet`.
   - `ratio_bps` handles zero denominator (`0`) and saturation (`BPS_SCALE`).
   - Empty catalog fails closed with `EmptyCatalog`; oversized
     `target_card_count` does not panic.
   - `ColorMask` masks to 5 bits, renders `WUBRG` / `C`, and checks subsets.

## Observations

- `build_commander_set_cover(&[], &huge_cfg)` checks emptiness before
  `target_card_count > MAX_SET_COVER_CARD_COUNT`, returning `EmptyCatalog`
  rather than `InvalidPodConfig` when both conditions hold simultaneously.
  Non-blocking; both fail closed cleanly.

## Verification

Offline gates executed via `nix develop --offline . --no-write-lock-file`:
- `cargo fmt -p ef-commander-full-corpus -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-commander-full-corpus --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-commander-full-corpus --lib --tests`
- `python3 scripts/check_wall.py`
