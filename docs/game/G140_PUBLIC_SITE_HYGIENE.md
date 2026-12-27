# G140 Public Site Hygiene

## Scope

- `crates/ef-public-site/src/lib.rs`: added `#![forbid(unsafe_code)]`.
- `crates/ef-public-site/src/main.rs`: added `#![forbid(unsafe_code)]`.
- `crates/ef-public-site/src/router.rs`: replaced all 6 pre-existing `U+2014` em dashes with
  pure-ASCII `-` hyphens.

## Follow-Up Note

- `crates/ef-public-site/src/dei.rs` still contains 4 pre-existing `U+2014` em dashes (lines
  672, 691, 767, 780), left untouched here to keep edits strictly scoped.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-public-site -- --check`
- `cargo clippy -j 2 -p ef-public-site --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown --lib -p ef-public-site --offline --locked`
- `cargo test -j 2 -p ef-public-site --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
