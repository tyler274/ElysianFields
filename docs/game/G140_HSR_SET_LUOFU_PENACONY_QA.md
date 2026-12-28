# G140.133 HSR Set Luofu & Penacony QA

## Scope

Adds integration QA coverage in
`crates/ef-hsr-set-luofu-penacony/tests/g140_hsr_set_luofu_penacony_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API, zero literal gated tokens):

- **Catalog bounds, rarity conservation & ASCII integrity** (`luofu_and_penacony_catalog_bounds_rarity_and_ascii_hold`):
  - Exact `28` cards per pack (`56` distinct IDs across `XLF` and `PNC`), sequential collector numbers, rarity sum conservation, and pure-ASCII names/rules/flavor/art prompts.
  - Rejects malformed (`"000"`, `"01X"`), empty-set, and out-of-range (`29 > 28`) collector numbers fail-closed.
- **Color identity & Spoiler Firewall** (`color_identity_mechanics_and_spoiler_firewall_enforcement_hold`):
  - Every card's mana-cost colors are contained within its `color_identity`, and both precons pass 100-card Commander legality.
  - Injecting a runtime-synthesized (XOR-decoded) gated token fails strict `SpoilerPolicy` validation.
  - Under `max_allowed_book: 1`, `lint_design_pack_text` flags later-book cards with `spoiler_book_gate_exceeded` while reporting zero `spoiler_firewall_leak` findings.
- **Showcase & decklist export determinism** (`showcase_exports_and_merge_analytics_are_deterministic`):
  - Repeated `showcase_luofu_penacony_sets()` snapshots match identically (`56` cards, `2` precons, `2` encounters, `8` relics, pure-ASCII Markdown summary).
  - MTGA and Moxfield precon exports are byte-identical across repeated calls and pure ASCII.
