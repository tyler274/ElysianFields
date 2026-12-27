# G141.62 Deck Compiler & Harvester QA

Crates:
- `crates/ef-commander-deck-compiler` (`tests/g141_deck_compiler_qa.rs`)
- `crates/ef-commander-deck-harvester` (`tests/g141_deck_harvester_qa.rs`)

## Verified Invariants

### `ef-commander-deck-compiler`
1. **Partner CI union, singleton, basic-land exception, and 100-card conservation (`partner_ci_and_basic_land_bounds.rs`)**:
   - `partner_ci_union_pure` normalizes and unions 5-bit WUBRG masks cleanly.
   - `is_copy_count_legal_pure` allows unlimited basic lands and caps non-basics at `1`.
   - `conservation_total_valid_pure` requires `1` or `2` commanders and exact total `100` (overflow-safe).
   - `validate_partner_compilation_conservation` accepts valid 2-commander Partner decks and rejects missing/incompatible pairings, off-color cards (`ColorIdentityViolation`), duplicate non-basics (`NonBasicSingletonViolation`), and wrong card totals (`InvalidTotalCards`).
2. **Offline showcase determinism**:
   - `showcase_deck_compiler` is deterministic across runs and serializes to pure ASCII.

### `ef-commander-deck-harvester`
1. **Quota clamping, rate-limit bucket, key hygiene, and exact accounting (`harvester_quota_and_dedup_bounds.rs`)**:
   - `clamp_batch_quota_pure` bounds to `[1, 1024]`; `clamp_bucket_capacity_pure` bounds to `[1, 1024]`.
   - `canonical_deck_key` rejects empty strings, parent traversal (`..`), colons (including URL schemes), backslashes, whitespace, and non-ASCII characters while normalizing valid keys to lowercase ASCII.
   - `HarvesterBatchGuard` conserves `accepted + duplicate + rejected_invalid_key + rejected_rate_limit + rejected_quota == submitted`; `try_step_harvester_pure` returns `CounterOverflow` at `u32::MAX`.
2. **Malformed JSON & offline showcase**:
   - All four offline JSON parsers (`moxfield`, `archidekt`, `edhrec`, `commander_spellbook`) fail closed (`HarvesterError::Json` for invalid JSON syntax, `HarvesterError::MalformedPayload` for wrong-shape envelopes) on malformed/empty/wrong-shape inputs.
   - `run_deck_harvester_showcase` is deterministic and serializes to pure ASCII.

## Note (Zero Fabricated Claims)

Both crates are strictly offline (no HTTP client or remote URL fetcher). URL/SSRF host allowlisting applies upstream in fetcher crates; `canonical_deck_key` enforces strict key hygiene rejecting `:` and URL strings locally.

## Verification Results

- `cargo fmt -p ef-commander-deck-compiler -p ef-commander-deck-harvester -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-deck-compiler -p ef-commander-deck-harvester --all-targets -- -D warnings`: PASS (0 warnings, 0.36s)
- `cargo test -j 2 --offline --locked -p ef-commander-deck-compiler -p ef-commander-deck-harvester --lib --tests`: PASS (85/85: `ef-commander-deck-compiler` 54/54, `ef-commander-deck-harvester` 31/31)
- `python3 scripts/check_wall.py`: PASS (3583 file(s) scanned, 0 violations)
