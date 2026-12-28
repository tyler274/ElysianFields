# G144 Market, Workbench, Runner, and Draft GUI Deep Audit

Scope: `ef-currency-wars-market`, `ef-design-workbench`,
`ef-desktop-wasm-runner`, and `ef-draft-sealed-gui-ux`.

## Findings and Targeted Fixes

1. **`ef-desktop-wasm-runner/src/validation.rs` (`is_forbidden_player_id_char`)**
   - Extended forbidden invisible/format char rejection on `player_id` to
     include `U+00AD` (soft hyphen), `U+061C` (Arabic letter mark), `U+180E`
     (Mongolian vowel separator), and `U+2060..=U+2065` (word joiner and
     invisible math operators).

2. **`ef-design-workbench/src/lint.rs` (`lint_design_pack_text`)**
   - Stripped invisible/bidi formatters (`U+00AD`, `U+061C`, `U+180E`,
     `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`) when
     building `lower`, closing obfuscated bypasses against `clean_needles`,
     `spoiler_needles`, and `custom_needles`.
   - Extended the reversed-text spoiler trigger to include `U+061C` (ALM),
     `U+200F` (RLM), `U+202E` (RLO), and `U+2067` (RLI) alongside `U+202B`.

3. **Audit-clean crates**
   - `ef-currency-wars-market`: `market_order_book_and_fee_bounds` enforces
     checked `u64`/`u128` gross math, fee bps ceiling (`0..=2_000`), and exact
     `seller_net + fee == gross` conservation.
   - `ef-draft-sealed-gui-ux`: `draft_pick_timer_and_pack_bounds` enforces
     monotonic countdown clamping, pack conservation
     (`picked + remaining == pack_size`), bounded autopick fallback, and
     zero-seat-safe pass target wraparound.

## Added QA Suites

- `crates/ef-currency-wars-market/tests/g144_currency_wars_market_audit_qa.rs`
- `crates/ef-design-workbench/tests/g144_design_workbench_audit_qa.rs`
- `crates/ef-desktop-wasm-runner/tests/g144_desktop_wasm_runner_audit_qa.rs`
- `crates/ef-draft-sealed-gui-ux/tests/g144_draft_sealed_gui_audit_qa.rs`

## Verification

- `cargo fmt -p ef-currency-wars-market -p ef-design-workbench -p ef-desktop-wasm-runner -p ef-draft-sealed-gui-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-currency-wars-market -p ef-design-workbench -p ef-desktop-wasm-runner -p ef-draft-sealed-gui-ux --all-targets -- -D warnings`: PASS (0 warnings, 4.86s)
- `cargo test -j 2 --offline --locked -p ef-currency-wars-market -p ef-design-workbench -p ef-desktop-wasm-runner -p ef-draft-sealed-gui-ux --lib --tests`: PASS (157/157: `ef-currency-wars-market` 40/40, `ef-design-workbench` 36/36, `ef-desktop-wasm-runner` 34/34, `ef-draft-sealed-gui-ux` 47/47)
- `python3 scripts/check_wall.py`: PASS (4015 file(s) scanned, 0 violations)
- Clean-room and pure-ASCII scan: PASS (7 files, 0 violations)
