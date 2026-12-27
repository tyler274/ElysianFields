# G140.266: `ef-commander-deck-harvester` Commander Validation Hardening

## Audit Findings
Previously `HarvestedCommanderDeck::validate()` (`crates/ef-commander-deck-harvester/src/schema.rs`) only checked `commander_names.len() + partner_names.len()` in `1..=2` and did not reject:
- Empty or whitespace-only entries in `commander_names`, `partner_names`, or `cards`.
- Duplicate commander names (trimmed, ASCII case-insensitive) within or across `commander_names` and `partner_names`.
- Mismatches between declared `commander_names` + `partner_names` and `HarvestedCardRole::{Commander, Partner}` entries in `cards`.

## Fix
Tightened `HarvestedCommanderDeck::validate()` using existing `HarvesterError` variants (zero breaking API changes):
- Rejects blank/whitespace commander or partner names with `HarvesterError::MalformedPayload`.
- Rejects duplicate commander/partner names (case-insensitive, trimmed) with `HarvesterError::SingletonViolation { actual_copies: 2 }`.
- Rejects blank/whitespace card entry names with `HarvesterError::MalformedPayload`.
- Enforces exact parity between declared command-zone names/counts and `Commander`/`Partner` card entries (checked after singleton, color-identity, and 100-card size checks so existing specific error precedence stays intact).

## Verification
- Added regression cases in `crates/ef-commander-deck-harvester/tests/g140_commander_deck_harvester_qa_tests.rs` covering blank commander names, duplicate commander/partner names, command-zone role mismatch, and blank card entry names.
