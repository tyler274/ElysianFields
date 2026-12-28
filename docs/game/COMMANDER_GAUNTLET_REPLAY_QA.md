# 4-Player Rules-Enforced Commander Gauntlet Replay QA

Pure-ASCII QA report and architectural summary for
`crates/ef-replay-match-theater/src/commander_gauntlet_replay.rs`. The crate
enforces `#![forbid(unsafe_code)]`, runs with default features (zero Bevy
dependency), and compiles cleanly for `wasm32-unknown-unknown`.

## 1. Pipeline Overview

1. **Authoritative Match Driver (`run_and_verify_commander_gauntlet`)**
   - Instantiates a real 4-player `CommanderLiveSession` using the four
     validated 100-card starter decks (`AstralExpress`, `BelobogCitadel`,
     `XianzhouLuofu`, `PenaconyReverie`).
   - Drives legal commands exclusively through `snapshot_for(seat).legal_actions`
     (mulligan keeps, land drops, commander casts, spells, attackers, blockers,
     priority passes) and records every `ReplayCommandRecord` with live
     `session.replay_digest()`.
   - Exports the match to wire-compatible `.efreplay` JSONL via
     `export_efreplay_jsonl`.

2. **Deterministic Re-Simulation Proof (`ReplayIntegrityProof`)**
   - Re-parses and independently re-simulates the exported `.efreplay` JSONL
     via `ReplayTheaterPlayer::from_efreplay_jsonl`.
   - Verifies bit-identical match between `recorded_final_digest` and
     `resimulated_final_digest`, records `analytics_digest`
     (`compute_analytics_digest`) and `jsonl_fnv1a_digest`
     (`ef_commander_live_session::fnv1a_64`).
   - `verify_commander_gauntlet_archive` fails closed with
     `ReplayTheaterError::DigestMismatch` on any tampered digest.

3. **Per-Seat & Spectator Fog-of-War Audit (`audit_fog_of_war`)**
   - Samples `0..=max_frame` (always including `max_frame`) and compares every
     seat perspective (`Seat(0..4)`) and `SpectatorPublic` against the
     `Omniscient` ground-truth frame.
   - Verifies zero opponent hand object IDs and zero library object IDs (from
     any seat, including the viewer's own) appear in either redacted fields or
     `visible_object_ids`.

4. **Extended Highlight Bookmarker (`build_gauntlet_highlights`)**
   - Combines core `HighlightMarker` bookmarks (`CommanderCast`, `BoardWipe`,
     `CounterspellWar`, `LethalCombat`, `PlayerEliminated`, `RaccoonBetrayal`,
     `Rule0Override`) with auto-detected `HighStackChain` (`stack_len >= 2`),
     `AnteWagerLock`, and `WeatherThunderCue` events.

5. **Formal Verification (`#[cfg(kani)]`)**
   - `verify_fog_of_war_mask_never_leaks_hidden_zones`: proves
     `model_frame_exposes_zone` never exposes opponent hands or any library for
     seated players and hides all hands and libraries for `SpectatorPublic`.
   - `verify_replay_integrity_proof_fails_closed_on_mismatch`: proves
     `model_verify_replay_integrity` rejects any digest or command-count
     mismatch.

## 2. Measured 4-Player Gauntlet Replay Verification

Executed via `cargo test --offline -j 2 -p ef-replay-match-theater -- --nocapture`
(seed `0xDEAD_BEEF_CAFE_2026`, room `gauntlet-4p-01`, `max_steps = 180`,
`fog_audit_stride = 1`):

| Metric | Measured Value |
| --- | --- |
| Pod size | `4` seats (`AstralExpress`, `BelobogCitadel`, `XianzhouLuofu`, `PenaconyReverie`) |
| Recorded & re-simulated commands | `180` |
| Turns reached | `5` |
| Frames audited | `181` (every frame `0..=180`) |
| `(frame, perspective)` views checked | `905` (`4` seats + `1` spectator per frame) |
| Fog-of-War leakage violations | **`0`** |
| Recorded / re-simulated final digest | **`0x4bf70e74deb39a1b`** (bit-identical) |
| Exported `.efreplay` JSONL FNV-1a digest | `0x601f8f0aa3d705dc` |
| Post-game analytics digest | `0xf50e5791a17cee95` |
| Extended highlights emitted | `2` (`AnteWagerLock`, `WeatherThunderCue`) |
| Total crate tests passing | **`34 passed, 0 failed, 0 ignored`** |

## 3. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-replay-match-theater -- --check
cargo clippy --offline -j 2 -p ef-replay-match-theater --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-replay-match-theater
cargo test --offline -j 2 -p ef-replay-match-theater -- --nocapture
python3 scripts/check_wall.py
```
