# G143.61 QA Report: `ef-mtg-subgames`, `ef-mtg-corpus`, `ef-mtg-tournament`

- Branch: `feat/g143-subgames-corpus-tournament-qa` (base `b9cd45d8`)
- Scope: read-only audit + additive `g143_*_qa.rs` suites (zero `Cargo.*`/runtime/rules edits).
- Blocking production defects found: **0**.

## Added QA Suites

1. `crates/ef-mtg-subgames/tests/g143_mtg_subgames_qa.rs` (2 tests):
   - Verifies CR 727 nesting depth cap enforcement (`1..=HARD_SUBGAME_DEPTH_CAP`), empty-stack pop rejection, parent checksum mismatch, and card count mismatch guards.
   - Verifies bijective ownership restoration across reordering/theft/duplication and winner-exempt half-rounded-up parent life loss.
2. `crates/ef-mtg-corpus/tests/g143_mtg_corpus_qa.rs` (2 tests):
   - Verifies all 24 4-seat permutations are bijective with distinct digests, out-of-bounds/duplicate rejection, and deterministic passing judge-scenario execution.
   - Verifies deterministic bounded corpus suite execution (`run_corpus_suite`).
3. `crates/ef-mtg-tournament/tests/g143_mtg_tournament_qa.rs` (2 tests):
   - Verifies official 33% floor (`3_300..=10_000` bps) OMW%/GW% tiebreaker clamping, odd-field bye eligibility, and repeat-opponent bitmask checks.
   - Verifies odd-round repeat-free Swiss pairing assigns at most one non-repeating bye and rejects duplicate entrants.
