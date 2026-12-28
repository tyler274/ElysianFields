# HSR Set DFC and Sagas Bounds

Pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-hsr-set-dfc-sagas/src/dfc_transform_and_saga_chapter_bounds.rs`.

## Invariants

- **Involutive DFC transform**: `transform_dfc_face_pure` toggles strictly between `Front` and `Back` so `transform(transform(f)) == f`. `DfcCardState::is_parity_consistent` confirms face matches `transform_count` parity.
- **Monotonic Saga progression**: `final_chapter` is bounded to `1..=6` (`MIN_SAGA_CHAPTER..=MAX_SAGA_FINAL_CHAPTER`, default `3`). `advance_saga_lore_pure` advances monotonically without exceeding `final_chapter` and flags completion at equality.
- **Fail-closed completion**: `SagaProgressState::advance_chapter` rejects invalid final chapters and further advances once `sacrificed == true`.
- **Set code reuse**: `DfcSagaBoundsError` displays `EFX_SET_CODE`.

## Proof Harnesses

- `kani_dfc_transform_involution_and_parity` (unconditional, zero assumption escapes)
- `kani_saga_chapter_monotonic_and_bounded` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-hsr-set-dfc-sagas -- --check`
- `cargo clippy -j 2 -p ef-hsr-set-dfc-sagas --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-hsr-set-dfc-sagas --offline --locked`
- `cargo test -j 2 -p ef-hsr-set-dfc-sagas --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
