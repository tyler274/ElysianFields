# Board Clarity Governor: Token Stack Grouping & Cap Bounds

Bounded pure-integer token-stack grouping, visible stack capping, overflow badge
clamping, and exact multiplicity conservation in
`crates/ef-board-clarity-governor/src/token_stack_grouping_and_cap_bounds.rs`.

## Components

- **Exact splitting & clamping (`split_visible_and_overflow_pure`, `clamp_badge_display_pure`, `check_stack_conservation_pure`)**:
  Guarantees `visible + overflow == total`, `badge <= max_display`, and
  `badge + excess == count` with overflow-checked `u64` conservation.
- **Deterministic token stack grouping (`group_token_stacks_bounded`)**:
  Groups inputs by `(stack_key, power, toughness, tapped)` in a `BTreeMap`,
  prioritizes largest stacks first with deterministic tie-breaks, caps visible
  stacks at `max_visible_stacks` (default `MAX_VISIBLE_TOKEN_STACKS = 16`), rolls
  all remainder groups/counts into `overflow_group_count` / `overflow_token_count`
  with zero dropped tokens, clamps display badges at `MAX_DISPLAY_BADGE_MULTIPLICITY = 999`,
  reuses `MIN_SWARM_CLUSTER_THRESHOLD` and `crate::hash_digest`.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_visible_overflow_split_and_badge_conserved`
- `proof_group_sum_conservation_no_dropped_tokens`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-board-clarity-governor -- --check`
- `cargo clippy -p ef-board-clarity-governor --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-board-clarity-governor --offline --locked -j 2`
- `cargo test -p ef-board-clarity-governor --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
