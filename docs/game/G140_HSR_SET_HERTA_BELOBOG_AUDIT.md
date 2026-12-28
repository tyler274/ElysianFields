# G140 HSR Set Herta & Belobog Audit

## Scope

Audited all source files under `crates/ef-hsr-set-herta-belobog/src/`:
- `lib.rs`
- `helpers.rs`
- `belobog.rs`
- `herta_station.rs`
- `set_collector_number_and_rarity_bounds.rs`
- `showcase.rs`

Zero edits were made to `Cargo.toml`, `Cargo.lock`, `assets/rules/`, or the two zero-escape `#[cfg(kani)]` harnesses in `set_collector_number_and_rarity_bounds.rs`.

## Findings and Fixes

1. **Zero-width / BiDi obfuscation bypass in `contains_no_gated_v4_token_pure` (`src/set_collector_number_and_rarity_bounds.rs`)**
   - Previously scanned raw contiguous ASCII bytes only, allowing zero-width-split or BiDi-reversed occurrences of the gated v4.x frame-narrator identity token to slip past the filter.
   - Upgraded to a zero-heap 7-byte stack ring buffer that strips zero-width and BiDi formatting characters (`U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, `U+FEFF`), folds ASCII case, and checks both forward and reversed byte order.

2. **Pure-ASCII source hygiene preserving exact runtime strings (`src/belobog.rs`, `src/herta_station.rs`)**
   - Replaced literal `U+2014` em-dashes in comments with ASCII `-` and escaped literal `U+2014` inside Rust string literals as `\u{2014}` (63 lines across both files). All runtime card names, rules text, flavor text, and precon references remain bit-identical while every `src/*.rs` file is now 100% pure ASCII.

## Spoiler Firewall Verification

- Zero v4.x gated narrator name leaks in any card name, rules text, flavor text, art prompt, keyword, subtype, precon, encounter, or relic across both `HSS` and `BLB` packs.
- All `Nihility` matches are standard `PathIdentity::Nihility` enum variants.

## Regression Tests

Added `crates/ef-hsr-set-herta-belobog/tests/g140_hsr_set_herta_belobog_audit_tests.rs`:
- `gated_v4_token_filter_blocks_obfuscated_and_reversed_forms`
- `both_packs_pass_spoiler_collector_rarity_and_runtime_name_checks`

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`), `set_collector_number_and_rarity_bounds.rs`, and the new audit test file.
- 100% pure ASCII across all `src/*.rs`, the audit test file, and this report.
- Zero `f32`/`f64`, zero `unsafe`, zero `.unwrap()`, zero `panic!`, zero Kani assumption escapes.
- No new duplicate hash helpers introduced.

## Deferred Notes

- `src/showcase.rs` retains two `.expect()` calls (lines 69 and 99) inside the infallible showcase builders (`showcase_herta_belobog_sets` and `showcase_herta_belobog_sets_json`) to preserve public return types.
