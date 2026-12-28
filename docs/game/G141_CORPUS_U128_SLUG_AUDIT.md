# Wave G141 Corpus `u128` Token Wipe and Set Slug Audit (`DAB-2981`)

Scoped hardening and audit of `ef-qa-corpus-extended` and `ef-set-ingest-cli`
on branch `feat/g141-corpus-u128-slug-audit` (base `9be6fd37`). Zero
`Cargo.toml` or `Cargo.lock` edits were made.

## 1. `ef-qa-corpus-extended`: Lossless `u128` Token Wipe Conservation

- Added `check_token_wipe_conservation_u128_pure(...) -> (u128, u128, bool)` in
  `crates/ef-qa-corpus-extended/src/complex_board_state_qa.rs` (re-exported from
  `lib.rs`). Because `2 * u64::MAX < u128::MAX`, `spawned`, `surviving`,
  `destroyed`, and `surviving + destroyed == spawned` are exact with zero
  `saturating_add` calls.
- Updated `check_token_wipe_conservation_pure(...) -> (u64, u64, bool)` to
  delegate conservation arithmetic to `check_token_wipe_conservation_u128_pure`,
  preserving the existing tuple signature for backward compatibility
  (projecting `surviving` and `destroyed` to `u64::MAX` only when returning the
  legacy `u64` tuple).
- Added `crates/ef-qa-corpus-extended/tests/g141_token_wipe_u128_qa.rs`
  (`#![forbid(unsafe_code)]`, 2 tests) exercising `u64::MAX + u64::MAX`,
  `u64::MAX + 1`, partial wipes, overkill wipes, and legacy `u64` projection
  clamping.

## 2. `ef-set-ingest-cli`: `sanitize_set_slug` Collisions & Missing Binary

- `sanitize_set_slug` in `crates/ef-set-ingest-cli/src/orchestrator.rs` is now
  `pub fn` with a doc comment explicitly recording its lossy, non-injective
  mapping (behavior unchanged).
- Documented collisions verified by
  `crates/ef-set-ingest-cli/tests/g141_set_slug_collision_qa.rs`
  (`#![forbid(unsafe_code)]`, 2 tests):
  - Punctuation replacement collapses `"A/B"`, `"A-B"`, and `"A.B"` to `"a-b"`.
  - Prefix normalization collapses `"_"` with `"set-_"`, `"-"` with `"set--"`,
    and `""` with `"set-"`.
  - ASCII case folding collapses `"HSR_01"` and `"hsr_01"` to `"hsr_01"`.
  - `MultiSetIngestPlan` deduplicates by raw trimmed `set_code`, so `"A/B"` and
    `"A-B"` both pass validation and share the `"assets/generated_cards/a-b/"`
    prefix in `build_synthetic_lfs_audit`. Under the current in-memory synthetic
    audit, `card_001.png` embeds the raw `set_code` inside its payload, producing
    distinct index hashes even though the relative path slug collides.
- Missing binary entrypoint: `crates/ef-set-ingest-cli` currently has no
  `src/main.rs` and no `[[bin]]` target in `Cargo.toml`; it operates purely as a
  library crate (`lib.rs`, `checkpoint.rs`, `orchestrator.rs`,
  `manifest_entry_and_collector_bounds.rs`).

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-qa-corpus-extended -p ef-set-ingest-cli -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-qa-corpus-extended -p ef-set-ingest-cli --all-targets -- -D warnings`: pass (0 warnings, 2.60s)
- `cargo test -j 2 --offline --locked -p ef-qa-corpus-extended -p ef-set-ingest-cli --lib --tests`: pass (**54/54**)
  - `ef-qa-corpus-extended`: **25/25** (0 unit + 2 complex_board_state + 16 extended_qa_soak + 2 g140 audit + 3 g140 qa + 2 g141 u128 qa)
  - `ef-set-ingest-cli`: **29/29** (16 unit + 3 g140 audit + 3 g140 qa + 3 g141 qa + 2 g141 slug collision qa + 2 bounds)
- Clean-room scan and `python3 scripts/check_wall.py`: recorded at commit time.
