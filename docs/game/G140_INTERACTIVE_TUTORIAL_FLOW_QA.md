# G140.120 Interactive Tutorial Flow QA

## Scope

Adds integration QA coverage in
`crates/ef-interactive-tutorial-flow/tests/g140_interactive_tutorial_flow_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **Chapter progression & hint ceiling** (`chapter_progression_lock_gates_and_hint_tier_ceiling_hold`):
  - Locked chapters reject `start_chapter` before prerequisite completion.
  - `request_hint()` escalates `Nudge -> Specific -> ShowExactClick` and clamps at `ShowExactClick`.
  - Wrong actions yield forgiving `MistakePaused`; `undo_last_step()` restores step `0`.
  - Replaying a completed chapter keeps `completed_chapters.len() == 1` (`20%` progress),
    increments per-chapter `completions` to `2`, and updates the 16-hex-char deterministic digest.
- **Skip/resume & onboarding idempotency** (`skip_resume_and_onboarding_completion_idempotency_hold`):
  - `skip_tutorial()` and `resume_tutorial()` toggle save state cleanly.
  - `latch_completed_step` and `model_skip_tutorial_transition` clamp out-of-bounds step indices,
    latch idempotently, and preserve completed masks.
  - `OnboardingTrackState` rejects out-of-bounds steps, returns `AlreadyCompleted` on repeats,
    updates its digest on completion, and preserves starter decks and learned gem designs on skip.
- **Determinism, save round-trip & ASCII labels** (`showcase_save_roundtrip_and_digests_are_deterministic_and_ascii`):
  - Repeated `showcase_interactive_tutorial()` calls produce identical digests at `100%` completion.
  - Malformed save JSON fails closed; valid `save_json()` / `load_save_json()` preserves progress
    and yields identical 16-hex-char digests across reloaded instances (live board state is ephemeral).
  - Chapter specs, onboarding titles/prompts/hints, and showcase JSON are pure ASCII.
