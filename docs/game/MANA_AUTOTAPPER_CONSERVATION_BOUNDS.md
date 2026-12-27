# Mana Auto-Tapper Cost Conservation Bounds

`ef-mana-autotapper-ux::autotapper_cost_conservation_bounds` provides a pure-integer, zero-Bevy, `wasm32`-clean exact cost satisfaction and minimal-impact tap solver reusing `crate::digest::fnv1a_64`.

## Guarantees

- **Exact Payment & Commander Tax**: `total_cost_with_commander_tax_pure` adds `base_generic + colored_sum + explicit_colorless + 2 * min(prior_casts, 32)`. `is_exact_payment_pure` strictly rejects both under-payment and over-tapping.
- **Minimal-Impact Tap Preference**: `SourcePriorityKind` orders untapped sources strictly as `BasicOrColorless (10) < SingleNonBasic (20) < DualLand (40) < PainLand (60) < UtilityLand (80)`.
- **Zero Double-Tap Enforcement**: `try_claim_source_slot_pure` enforces unique `u32` bitmask claims across `0..32` sources and rejects already-claimed or out-of-bounds slots.
- **Fail-Closed Inputs**: Duplicate `source_id`s, `> 32` sources, and insufficient untapped mana return explicit `AutotapBoundsError` variants.

## Formal Proof Harnesses

- `kani_no_double_tap_and_mask_conservation`: proves `try_claim_source_slot_pure` never double-claims, rejects OOB slots, and increments `count_ones()` by exactly `1`.
- `kani_commander_tax_and_exact_payment_sound`: proves exact Commander tax formula and zero over-tap/under-tap payment equality.
