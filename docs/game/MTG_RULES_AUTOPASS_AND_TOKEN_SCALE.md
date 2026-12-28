# MTG Rules Auto-Pass and Token Scale Guards

## Overview

`crates/ef-mtg-rules/src/autopass_and_token_scale_guards.rs` provides zero-Bevy, pure-integer, `wasm32`-clean guards for two high-scale Commander ergonomics invariants:

1. **MTG Arena Auto-Pass Priority Decision**: `decide_autopass_priority` returns `AutoPassVerdict::AutoPass` strictly when `auto_pass_enabled == true`, `querying_seat == priority_seat`, and `legal_action_count == 0`. It never auto-passes on an opponent's behalf or when any legal action exists.
2. **Large-Game Token Stack Batching**: `TokenStackLedger` batches identical tokens up to `MAX_TOKENS_PER_BUCKET` (`100,000`), `MAX_DISTINCT_TOKEN_BUCKETS` (`64`), and `MAX_TOTAL_TOKENS` (`1,000,000`) using deterministic `BTreeMap` storage. Split, merge, and destroy operations strictly conserve token counts via `split_token_count_pure` and `destroy_token_count_pure`.

## Formal Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `autopass_and_token_scale_guards.rs`:

- `prove_autopass_only_zero_actions_for_holder`: proves `decide_autopass_priority` passes strictly iff `auto_pass_enabled && querying_seat == priority_seat && legal_action_count == 0`.
- `prove_token_split_and_destroy_conserve_exact`: proves `split_token_count_pure` and `destroy_token_count_pure` obey per-bucket bounds and exact token conservation.
