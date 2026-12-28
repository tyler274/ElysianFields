# G140.135 HSR Set DFC & Sagas QA (`ef-hsr-set-dfc-sagas`)

Status: PASS
Crate: `crates/ef-hsr-set-dfc-sagas`
Test File: `crates/ef-hsr-set-dfc-sagas/tests/g140_hsr_set_dfc_sagas_qa_tests.rs`

## Scope Verified

- **DFC pairs and transform parity**: All 48 blueprints in `efx_metadata_index()` match `efx_dfc_sagas_pack()` with strictly sorted collector numbers. The 4 `a`/`b` transform pairs share numeric prefixes and front/back mana values and carry the `dfc` synergy tag. `DfcFace` `snake_case` serde round-trips, `face_index()` bounds (`0`/`1`), and 101-step `DfcCardState` parity/JSON round-trips hold.
- **Saga chapter progression and bounds**: `DFC_SAGA_BOUNDS_KANI_HARNESS_COUNT == 2`, `clamp_saga_final_chapter_pure` clamps `0`/`u8::MAX` into `1..=6`, and `SagaProgressState` satisfies `is_conserved()` across every step for all valid `final_chapter` values (`1..=6`), rejecting post-completion advances with pure-ASCII `[EFX]` errors. All 4 authored Saga blueprints use `DEFAULT_SAGA_FINAL_CHAPTER` (`3`) chapters.
- **Spoiler firewall**: `lint_design_pack_text` passes cleanly with zero issues on `efx_dfc_sagas_pack()` under `SpoilerPolicy::default()`, all metadata `min_spoiler_book` values stay in `1..=4`, and injecting the runtime-synthesized gated v4.x token into a cloned card triggers firewall rejection (zero literal gated tokens appear in source or docs).
- **Deterministic showcase, synergy index, and exports**: `showcase_hsr_dfc_sagas()`, `showcase_hsr_dfc_sagas_json()`, `efx_synergy_counts()` (`dfc=9`: 8 `a`/`b` DFC faces plus 1 support card with `"dfc"` in `effect_tags`; `planeswalker=3`; `saga=4`; deduplicated ASCII tags), `export_precons_mtga()`, and `export_precons_moxfield()` are byte-identical across repeated calls.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-hsr-set-dfc-sagas -- --check`
- `cargo clippy -j 2 -p ef-hsr-set-dfc-sagas --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-hsr-set-dfc-sagas --offline --locked`
- `cargo test -j 2 -p ef-hsr-set-dfc-sagas --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
