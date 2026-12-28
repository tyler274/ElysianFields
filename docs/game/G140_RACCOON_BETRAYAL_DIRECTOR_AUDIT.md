# G140 Raccoon Betrayal Director Audit

Scope: `crates/ef-raccoon-betrayal-director/src/`

## Findings and Hardening Changes

1. **Atomic ordering in `call_emergency_vote` (`director.rs`)**:
   - In both the covert-reveal branch and the revealed-containment branch, gold bounty transfers previously executed before `trigger_mid_boss_heel_turn(true)?` / `session.attack_seat(...)?`. If either call returned `Err`, seat gold and `vote_penalties_paid` remained partially mutated.
   - Reordered both branches so the state-changing Heel-Turn / containment strike completes successfully before calling `transfer_gold_conserved`.

2. **Saturating accounting (`director.rs`)**:
   - Replaced unchecked subtraction in `perform_covert_skim` (`team_vault_gold -= actual`) and `transfer_gold_conserved` (`src.personal_gold -= moved`) with `saturating_sub`.
   - Replaced unchecked `.sum()` in `squad_hp` / `loyalist_squad_hp` and `no_votes += 1` with `saturating_add`.

3. **Pure-ASCII doc comments (`redaction.rs`)**:
   - Replaced 6 literal `U+2014` em-dashes in doc comments with ASCII `-` so all 10 `src/*.rs` files are 100% pure ASCII.

## Verified Clean

- Zero `unsafe` code, zero floating-point arithmetic, zero unchecked string slicing across `src/`.
- `audit_view_zero_leak` blocks traitor identity, contract ID, secret token, and exact covert suspicion leaks across all views and serialized JSON.
- Zero-escape Kani harnesses intact in `betrayal_bounty_and_truce_timer_bounds.rs`.

## Regression Tests

- `crates/ef-raccoon-betrayal-director/tests/g140_raccoon_betrayal_director_audit_tests.rs`:
  - `emergency_vote_containment_failure_leaves_gold_balances_untouched`
  - `unrevealed_views_pass_zero_leak_audit_and_reject_duplicate_ballots`
