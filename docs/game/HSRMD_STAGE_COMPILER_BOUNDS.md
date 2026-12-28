# HSR-MD Stage Compiler Act, Cue, and Line Bounds

Pure-integer, zero-Bevy module in
`crates/ef-hsrmd-stage-compiler/src/act_scene_cue_and_line_bounds.rs`.

## Guarantees

1. **Act count locks (`clamp_act_count_pure`, `validate_act_count_pure`)**:
   - Main Book play cycles clamp to `1..=5` acts.
   - Novellas strictly lock to `1` act.
2. **Monotonic `(act, scene, line)` cue order (`validate_cue_order_step_pure`)**:
   - Enforces strict lexicographic advancement across acts, scenes
     (`0..=64`), and line indices.
3. **Bounded dialogue line length (`validate_dialogue_line`)**:
   - Rejects empty/whitespace-only lines (`EmptyDialogueLine`) and lines
     exceeding `effective_dialogue_max_bytes_pure(max_bytes)` (`<= 512` bytes).
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_act_count_clamping_main_and_novella`
   - `prove_cue_order_strict_monotonic_and_line_bounds`
