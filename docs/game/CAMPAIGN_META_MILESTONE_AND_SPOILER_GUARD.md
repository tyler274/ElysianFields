# Campaign Meta Milestone, Spoiler, and Starter Guard

## Overview

`crates/ef-campaign-meta/src/milestone_spoiler_and_starter_guard.rs` adds a zero-Bevy, `wasm32`-clean guard layer enforcing three invariants without introducing new crate dependencies:

1. **Monotone Milestone DAG Progression**: `validate_milestone_dag` verifies non-empty DAGs, unique IDs, known prerequisites, bounded reward grants, and deterministic DFS acyclicity. `CampaignMilestoneState::advance_milestone` rejects incomplete prerequisites, book-index regressions, excess rewards, and spoiler-bearing metadata before mutating state; repeat completions are idempotent (`0` extra shards).
2. **Book 1-4B Spoiler Firewall**: `chapter_contains_gated_spoiler` and `scrub_chapter_summary` implement a pure-ASCII `\u{...}` confusable normalizer (fullwidth, math alphanumerics, enclosed Latin, Greek/Cyrillic homoglyphs, leetspeak, zero-width stripping, repeat collapse, and bidi-reversed scanning). Books `0..=4` are strictly gated; Book 5A+ (`>= 5`) unlocks.
3. **Unloseable Starter Floor & Append-Only Learned Designs**: `CampaignMilestoneState::enforce_starter_and_design_update` and `learn_designs` reuse `merge_learned_design_mask` to ensure starter decks never drop below `min_starter_floor >= 1` and permanent learned GemCAD/Intaglio design bits are strictly append-only.

## Formal Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `milestone_spoiler_and_starter_guard.rs`:

- `prove_milestone_monotone_and_reward_bounded`: proves `is_chapter_progression_monotone` and `bounded_reward_grant` enforce non-decreasing book indices and hard reward caps.
- `prove_starter_floor_and_append_only_designs`: proves `is_starter_and_design_safe` strictly enforces the starter deck floor and monotonic learned-design bitset retention.
