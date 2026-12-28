# 4-Player Commander Swiss Pairing, Banlist Gate & Ante Isolation

Module: `crates/ef-mtg-tournament/src/commander_swiss_and_ante_gate.rs`

Pure-Rust, zero `unsafe`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and strictly ASCII. Zero new crate dependencies added.

## 1. Pod Admission Gate

`can_join_tournament_pod(pod_ante_enabled, pod_banlist_hash, player_ante_opt_in, player_banlist_hash)` strictly requires:
- Exact Rule-0 custom banlist hash parity (`compute_tournament_banlist_hash`, order- and case-independent via `ef_core::digest::fnv1a_64`).
- Exact Ante queue isolation (`pod_ante_enabled == player_ante_opt_in`). Non-Ante players are never seated into Ante pods.

## 2. Deterministic Swiss Pairing & Starter Protection

`pair_commander_swiss_round` rejects ineligible entrants before sorting admitted players by `(match_points DESC, clamped_omw_bps DESC, clamped_game_win_bps DESC, player_id ASC)`. Groups of `4` are seated with deterministic round rotation `(round_number + pod_index) % 4`, remainder players receive byes, `starter_decks_at_risk` is unconditionally `0`, and `digest_fnv1a64` seals the pairing via `ef_core::digest::fnv1a_64`.

## 3. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `commander_swiss_and_ante_gate.rs` (no assumption escapes):

1. `kani_non_ante_player_never_seated_in_ante_pod`: proves non-Ante players can never join Ante pods (and queues never mix).
2. `kani_mismatched_banlist_hash_never_joins_pod`: proves mismatched Rule-0 banlist hashes always fail admission.
