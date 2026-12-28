# G144 HSR Early Sets and Planar Expansion Audit

## Scope

Audited four HSR card-set crates for Book 1-4B Spoiler Firewall gating, stat /
mana / collector-number / rarity bounds, DFC/Saga invariants, deterministic
digests, and control/bidi obfuscation defense:

1. `crates/ef-hsr-planar-expansion`
2. `crates/ef-hsr-set-amphoreus-cosmos`
3. `crates/ef-hsr-set-dfc-sagas`
4. `crates/ef-hsr-set-herta-belobog`

## Findings and Fixes

### Fixed Defects

1. **`crates/ef-hsr-set-herta-belobog/src/set_collector_number_and_rarity_bounds.rs` (`contains_no_gated_v4_token_pure`)**
   - Previously skipped only `U+200B..=U+200F`, `U+202A..=U+202E`,
     `U+2066..=U+2069`, and `U+FEFF`, allowing ASCII/Unicode control chars
     (`char::is_control()`), soft hyphen (`U+00AD`), Arabic letter mark
     (`U+061C`), Mongolian vowel separator (`U+180E`), and word joiner /
     invisible math operators (`U+2060..=U+2065`) to split and bypass the
     gated v4.x token check.
   - Fixed by skipping `ch.is_control()`, `U+00AD`, `U+061C`, `U+180E`, and
     widening `U+2066..=U+2069` to `U+2060..=U+2069`.

### Verified Invariants (No Blocking Defects Found)

- **`ef-hsr-planar-expansion`**: zero literal v4.x token leaks across source
  files; `audit_planar_expansion_catalog` enforces unique IDs/names, set prefix
  matching, ASCII purity, bounded mana value (`<= 20`), valid book gates
  (`1..=4`), 5-bit WUBRG masks, and order-independent FNV-1a digests.
- **`ef-hsr-set-amphoreus-cosmos`**: collector number validation enforces
  `1..=set_size` uniqueness/completeness; rarity distribution checks use
  checked `u32` addition; showcase output is deterministic.
- **`ef-hsr-set-dfc-sagas`**: DFC transform is an involution with tracked flip
  parity; Saga chapter progression clamps `final_chapter` into `1..=6` and
  fails closed once completed; showcase output is deterministic.

## New QA Suites

- `crates/ef-hsr-planar-expansion/tests/g144_hsr_planar_audit_qa.rs`
- `crates/ef-hsr-set-amphoreus-cosmos/tests/g144_amphoreus_cosmos_audit_qa.rs`
- `crates/ef-hsr-set-dfc-sagas/tests/g144_dfc_sagas_audit_qa.rs`
- `crates/ef-hsr-set-herta-belobog/tests/g144_herta_belobog_audit_qa.rs`
