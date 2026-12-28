# G140 Cosmetics, Sleeves, Playmats and License Gate QA

Integration test suite in
`crates/ef-cosmetics-playmats/tests/g140_cosmetics_playmats_qa_tests.rs`
covering canonical catalog integrity, unlock ownership checks, commercial
licensing and zero-pay-to-win enforcement, loadout digest tamper detection, and
foil/VRAM budget clamping.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `catalog_unique_prefixes_commercial_fallbacks_and_pure_ascii_labels` | `CosmeticsCatalog`, `render_sleeve_svg`, `render_playmat_svg` | Unique SVG `<defs>` prefixes, valid commercial fallbacks, pure-ASCII labels, well-formed `<svg>` without `<script` |
| `unlock_ownership_and_unknown_item_checks_fail_closed` | `PlayerLoadoutStore` | Unknown IDs return `UnknownItem`; locked sleeves/playmats return `ItemLocked` until unlocked; defaults always unlocked |
| `commercial_license_gate_and_zero_pay_to_win_stats_enforced` | `evaluate_cosmetic_entitlement`, `evaluate_sleeve_license_gate` | Any non-zero gameplay stat modifier rejected; empty IDs rejected; non-commercial sleeves fall back with canonical narrator UUID |
| `loadout_digest_roundtrip_tamper_detection_and_foil_budget_bounds` | `PlayerLoadoutStore`, `resolve_match_foil_budget` | Lossless JSON round-trip preserves FNV-1a digest; tampering yields `DigestMismatch`; mobile/WebGPU and reduced-motion caps hold |
