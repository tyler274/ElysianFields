# HSR Set Luofu & Penacony Bounds

Unique sequential collector-number validation (`1..=set_size`) and exact rarity
distribution conservation (`sum(rarities) == total_cards`) for
`ef-hsr-set-luofu-penacony` (`XLF` and `PNC` expansion packs).

## Invariants

- **Set size clamp**: `clamp_set_size_pure` clamps requested sizes into
  `[1, MAX_SET_COLLECTOR_SIZE (1024)]`.
- **Sequential collector numbers**: `parse_collector_number_ascii`,
  `validate_collector_number_pure`, and `validate_pack_collector_and_rarity`
  enforce strictly positive ASCII-digit collector strings in `1..=set_size`
  with zero duplicates (`BTreeSet`) and gap-free coverage `1..=28` on both
  `XLF` and `PNC`.
- **Exact rarity conservation**: `RarityDistribution` accumulates
  `CardRarity::{Common, Uncommon, Rare, Mythic}` with `u16::checked_add` and
  verifies `sum(rarities) == total_cards`.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`SET_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_collector_number_range_and_set_size_bounds`
- `kani_rarity_distribution_exact_conservation`
