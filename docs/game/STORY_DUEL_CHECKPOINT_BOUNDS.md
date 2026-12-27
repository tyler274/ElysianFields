# Story Duel Encounter Script & Checkpoint Bounds

`ef-story-duel::encounter_script_and_checkpoint_bounds` provides deterministic, zero-Bevy, pure-integer, `wasm32`-clean guards for encounter script progression, tamper-evident checkpoints, and chapter-indexed spoiler-safe dialogue gating.

## Guarantees

- **Strict Monotonic Script Bounds**: `validate_script_step_bounds_pure` enforces `1..=256` total steps, and `advance_script_step_pure` permits strictly `next_step == current_step + 1` within bounds.
- **Checkpoint Integrity**: `save_encounter_checkpoint` seals all payload fields with a deterministic 64-bit mixer (`compute_checkpoint_seal`); `restore_encounter_checkpoint` fails closed on any tamper or bound violation.
- **Spoiler-Safe Dialogue Gates**: `check_dialogue_line_allowed` blocks any cue ahead of the reader's `(book, chapter)` cursor and blocks restricted late-arc aliases prior to Book 5A (`book < 5`).

## Formal Proof Harnesses

- `kani_script_step_monotonic_and_bounded`: proves strict `cur + 1 <= total <= 256` advancement semantics.
- `kani_dialogue_gate_blocks_future_and_pre_5a_spoilers`: proves zero future-chapter and zero pre-5A restricted alias leaks.
