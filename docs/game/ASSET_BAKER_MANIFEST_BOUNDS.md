# Asset Baker Hash & LOD Manifest Bounds

`ef-asset-baker::asset_hash_and_lod_manifest_bounds` provides pure-integer, zero-Bevy, `wasm32`-clean guards for SHA-256 digest syntax, monotonic LOD triangle reduction, and overflow-safe manifest byte accounting reusing `ef_core::digest::fnv1a_64`.

## Guarantees

- **Strict SHA-256 Lowercase Hex Format**: `validate_sha256_lower_hex` requires exactly `64` lowercase ASCII hex bytes (`0-9`, `a-f`), rejecting uppercase, whitespace, non-hex, and wrong lengths fail-closed.
- **Monotonic LOD Triangle Chain**: `validate_lod_tris_chain` enforces `1..=5` LOD levels, `<= 250_000` triangles per level, and non-increasing budgets (`lod_{i+1} <= lod_i`).
- **Overflow-Safe Manifest Byte Accounting**: `checked_accumulate_bytes_pure` and `validate_manifest_entries` enforce `u64` overflow safety and `<= min(cap, 512 MiB)`.

## Formal Proof Harnesses

- `kani_lower_hex_and_lod_chain_monotonic`: proves exact lowercase-hex rejection of uppercase/non-hex bytes and monotonic LOD ceiling check.
- `kani_manifest_byte_accumulation_overflow_safe`: proves overflow-free exact byte accumulation against effective cap.
