# Commander Politics Deal, Goad & Monarch Bounds

`ef-commander-politics-hud::deal_escrow_and_monarch_bounds` adds pure-integer, zero-Bevy, `wasm32`-clean guards for political deal expiration, goad targeting, and Monarch/Initiative single-holder conservation atop `crate::hash_digest` and `SpecialTrackersState`.

## Guarantees

- **Bounded Deal Duration & Expiry**: `validate_deal_duration_pure` enforces `1..=12` turns. `BoundedDealRecord::new` rejects self-deals and out-of-bounds seats. `purge_expired_deals` removes elapsed deals using overflow-safe `is_deal_expired_pure`.
- **Goad Targeting & Expiry**: `validate_goad_cast_pure` disallows self-goad and out-of-bounds seats. `is_goaded_attack_legal_pure` requires attacking a non-goader whenever one exists. `clear_expired_goads` removes expired bindings cleanly.
- **Monarch / Initiative Conservation**: `assign_crown_exclusive_pure` and `transfer_crown_on_damage_pure` preserve `count_ones() <= 1` unconditionally and fail closed (`0`) on corrupted multi-holder masks. `verify_trackers_crown_conservation` validates `SpecialTrackersState`.

## Formal Proof Harnesses

- `kani_deal_expiration_and_self_goad_rejected`: proves duration range, self-goad rejection, and overflow-safe expiration semantics.
- `kani_crown_holder_conservation_at_most_one`: proves `count_ones() <= 1` across arbitrary masks, seats, and damage values.
