# G125 Formal Proof Ratchet & DRY Gate Report

Baseline commit: `b903a62` (`feat/g125-formal-dry-gate`, read-only on all crates,
zero `Cargo.toml`/`Cargo.lock` edits).

## Formal Proof Ratchet (`formal/proof-ratchet.json`)

| Metric | Previous Floor | Verified Count | New Floor | Delta | Status |
| --- | --- | --- | --- | --- | --- |
| `kani_harnesses` | `195` | `225` | `225` | `+30` | PASS |
| `verus_proof_fns` | `76` | `76` | `76` | `0` | PASS |
| `lean_theorems` | `123` | `123` | `123` | `0` | PASS |
| `forbid_unsafe_game_crates` | `146` (TCB floor) | `178` | `146` (unchanged) | `+32` headroom | PASS |

Verified via `python3 scripts/check_proof_ratchet.py` (`ok: true`).

## DRY & Subcrate Architecture Audit (`formal/dry-ratchet.json`)

Result: **`DRY Ratchet: PASS`** (`python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`).

- Workspace size: `249` crates, `2145` Rust files, `1023371` Rust LOC
- `direct_external_deps_count`: `0` (cap `0`)
- `merge_candidate_count`: `2` (cap `2`: `elysian-smoke`, `elysian-bevy-probe`)

| Pattern | Hits | Unique Files | Ratchet Cap | Status |
| --- | --- | --- | --- | --- |
| `decklist_visibility_enum` | `2` | `2` | `2` | PASS |
| `encode_wav_fn` | `2` | `2` | `2` | PASS |
| `fnv1a_fn` | `93` | `67` | `93` | PASS |
| `math_struct` | `7` | `6` | `7` | PASS |
| `sha256_fn` | `17` | `11` | `17` | PASS |
| `splitmix64_struct` | `9` | `9` | `9` | PASS |
| `xorshift_struct` | `0` | `0` | `0` | PASS |

## Clean-Room Wall Check

- `python3 scripts/check_wall.py`: **`2477` file(s) scanned, `0` violations**.
