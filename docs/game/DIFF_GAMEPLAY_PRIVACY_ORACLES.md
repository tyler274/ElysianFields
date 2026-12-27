# Differential Gameplay Privacy & Divergence Oracles

## Overview

Module `crates/ef-diff-gameplay/src/privacy_oracles.rs` provides pure-integer,
deterministic, `wasm32`-clean differential verification between authoritative
Rules Engine snapshots and Tabletop client projections:

1. **Canonical Seat-Redacted Snapshot Parity Oracle**
   - `project_redacted_client_view` projects an `AuthoritativeMatchSnapshot`
     for `OracleViewer::{Seat(u8), Spectator, HostValidator}` under
     `DecklistExposureMode::{Closed, CommandersOnly, Open}`.
   - `compare_seat_redacted_parity` flags hidden-hand leakage, closed-decklist
     leakage, non-commander decklist leakage under `CommandersOnly`, and
     unrevealed library top-card leakage as `CriticalPrivacyLeak`.
   - Public zone comparisons (`battlefield_ids`, `graveyard_ids`, `exile_ids`)
     use order-independent sorted FNV-1a digests reusing `crate::state_diff::Fnv1a`.
2. **Severity Classification & Fail-Closed Parity Gate**
   - `OracleMismatchSeverity` ranks mismatches monotonically:
     `CosmeticOnly < StateCountDrift < FatalRulesMismatch < CriticalPrivacyLeak`.
   - `evaluate_parity_gate` fails closed on `StateCountDrift`,
     `FatalRulesMismatch`, and `CriticalPrivacyLeak` unconditionally;
     `CosmeticOnly` blocks strict mode (`allow_cosmetic = false`).
3. **Bounded Deterministic Seed-Replay Stability Check**
   - `check_seed_replay_stability` enforces `1..=MAX_REPLAY_STEPS` (`256`),
     reuses `crate::state_diff::{SplitMix64, Fnv1a}`, runs the pure-integer
     trace twice from the same seed, and verifies digest equality with zero
     parity mismatches.
4. **Kani Proof Harnesses**
   - `kani_privacy_leak_always_blocks_gate` (zero assumption escapes).
   - `kani_replay_stability_digest_deterministic_and_bounded` (zero assumption escapes).
