# Set Ingest CLI: Manifest Entry & Collector Bounds

Pure-integer bounds for manifest entry count caps, collector-number range
validation (`1..=collector_total`), and duplicate-free ingestion accounting in
`crates/ef-set-ingest-cli/src/manifest_entry_and_collector_bounds.rs`.

## Components

- **Manifest entry cap (`clamp_manifest_entry_cap_pure`)**:
  Enforces `1..=MAX_MANIFEST_ENTRIES_CAP` (`10_000`, default `1_024`) on bounded
  ingestion runs.
- **Collector-number range validation (`validate_collector_number_pure`)**:
  Strictly enforces `1 <= collector_number <= collector_total <= MAX_SET_COLLECTOR_TOTAL`
  (`2_000`), failing closed on zero or out-of-range values.
- **Duplicate-free ingestion accounting (`check_ingest_accounting_pure`, `ingest_manifest_entries_bounded`)**:
  Deduplicates both `card_id` and `collector_number` via `BTreeSet` and verifies
  exact overflow-checked conservation (`accepted + rejected + skipped == total`).

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_manifest_cap_and_collector_number_bounds`
- `proof_ingest_accounting_conservation_exact`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-set-ingest-cli -- --check`
- `cargo clippy -p ef-set-ingest-cli --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-set-ingest-cli --offline --locked -j 2`
- `cargo test -p ef-set-ingest-cli --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
