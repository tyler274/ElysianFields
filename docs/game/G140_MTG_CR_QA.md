# G140 MTG Comprehensive Rules QA

Scope: `crates/ef-mtg-cr` integration test `tests/g140_mtg_cr_qa_tests.rs` (zero `src/`, `Cargo.toml`, `Cargo.lock`, or `assets/rules/MagicCompRules-20261106.txt` edits).

## Verified Invariants

1. **Section Mapping, Parsing & Bounds**:
   - `RuleSection::from_section_number` (`0`, `1..=9`, `10`, `u16::MAX`), `RuleSection::from_major` (`99`, `100..=999`, `1000`, `u16::MAX`), `RuleNumber::section`, and pure-ASCII section titles/display output.
   - `RuleNumber::from_str` rejects `u16` overflow (`RuleNumberOverflow`), below-100 three-digit majors, whitespace, uppercase, and non-ASCII suffixes (`InvalidRuleNumber`).
   - `validate_cr_section_pure`, `validate_cr_subrule_pure`, `clamp_cr_section_pure`, `clamp_cr_subrule_pure`, and `validate_rule_number_bounds_pure` match exact inclusive boundaries; `canonical_sort_key_for_rule` strictly preserves `RuleNumber` ordering across major/sub/letter boundaries and `canonical_rule_sort_key_pure` clamps out-of-range inputs deterministically.
2. **Parser Edge Cases & Keyword Index**:
   - UTF-8 BOM + CRLF normalization, TOC skipping between `Contents` and `Credits`, extended multi-letter subrule continuation and `Example:` parsing (empty examples skipped), EOF glossary flush without trailing `Credits`, trimmed case-insensitive `glossary_lookup`, `KeywordIndex` exclusion of `x.1`, lettered subrules, and blank headings, empty iterators for missing majors/sections, and `DuplicateExtendedRule` rejection.
3. **Official CR Read-Only Index Audit**:
   - Re-parsing `assets/rules/MagicCompRules-20261106.txt` is strictly deterministic.
   - Every bounded rule produces a strictly ascending `canonical_sort_key_for_rule`, and every `extended_rules` entry holds a multi-letter lowercase ASCII suffix with a numbered parent.

## Findings (No `src/` Edits in This QA Scope)

- **`MAX_CR_SUBRULE_ORDINAL` (99) vs. official CR**: `assets/rules/MagicCompRules-20261106.txt` contains standard subrules with numeric ordinal `> 99` (e.g., CR `702.100+`). `validate_rule_number_bounds_pure` rejects them with `CrBoundsError::SubruleOutOfRange` while `ComprehensiveRules::parse` indexes them normally.
- **`CrError::InvalidSectionNumber`**: `parse_section_heading` only returns single ASCII digits `1..=9`, so `InvalidSectionNumber` is currently unreachable through `ComprehensiveRules::parse`.
