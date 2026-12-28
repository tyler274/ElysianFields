# Card Search Query Bounds & Color-Identity Filter Guards

Bounded, deterministic MTG Arena / Scryfall-style query parser and Commander
color-identity subset filter implemented in `crates/ef-card-search-filter/src/arena_query_parser_and_filter_bounds.rs`.

## Supported Clauses

| Clause | Semantics | Bounds |
| --- | --- | --- |
| `c:<val>` | Color match: WUBRG mask (`c:wu`), colorless (`c:c`), or multicolor (`c:m` / `c:multicolor`). | Value `<= 64` bytes |
| `id<=<val>` | Color-identity subset check (`card_ci & !allowed_ci == 0`) reusing `card_matches_commander_ci_checked`. | 5-bit WUBRG mask (`0..=0x1F`) |
| `mv<=<n>` | Mana value ceiling (`card.mana_value <= n`). | Integer `0..=99` |
| `t:<text>` | Case-insensitive ASCII substring match against `type_line` (supports `"quoted phrases"`). | Value `<= 64` bytes |
| `o:<text>` | Case-insensitive ASCII substring match against `oracle_text` (supports `"quoted phrases"`). | Value `<= 64` bytes |
| `r:<rarity>` | Exact rarity match reusing `Rarity::parse_token`. | `c`/`common`, `u`/`uncommon`, `r`/`rare`, `m`/`mythic` |
| `f:commander` | Commander format scope validating 5-bit WUBRG color-identity soundness (banlist checks remain outside `SearchCard`). | Literal `commander` only |

## Hard Bounds

- `MAX_QUERY_BYTES = 512` (reused from `query_bounds_and_ci_soundness`)
- `MAX_ARENA_QUERY_CLAUSES = 16`
- `MAX_ARENA_CLAUSE_VALUE_BYTES = 64`
- `MAX_MANA_VALUE_FILTER = 99`
- Pure ASCII input enforced; zero `unsafe`, zero floats, zero unordered maps, zero wall-clock APIs, zero PRNG.
- Reuses `compute_sorted_result_digest_hex` for order-independent 16-hex FNV-1a result digests.

## Formal Kani Harnesses

Unconditional, zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_arena_clause_limits_exact` - verifies exact byte, clause-count, and value-length bounds.
- `proof_arena_ci_subset_and_mv_cap_exact` - verifies reserved-bit rejection above `0x1F`, exact WUBRG subset matching, and exact mana-value ceiling behavior.

## Verification

Offline checks (zero network, `--offline --locked`, `-j 2`):

- `cargo fmt -p ef-card-search-filter -- --check`
- `cargo clippy -p ef-card-search-filter --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-card-search-filter --offline --locked -j 2`
- `cargo test -p ef-card-search-filter --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
