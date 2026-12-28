# 4-Player Commander Priority, APNAP, and Auto-Pass Tutorial Scenarios

Headless, pure-integer, `wasm32`-clean tutorial scenario deck in
`crates/ef-mtg-tutorial/src/commander_priority_scenarios.rs`.

## Scenarios (4 Tracks x 3 Steps = 12 Steps)

1. **`ApnapFourSeatOrdering`**: clockwise 4-seat APNAP trigger ordering starting at
   `active_seat % 4`, turn-pass rotation, and LIFO hold-priority check.
2. **`SmartAutoPassAndInterruptHold`**: empty-stack auto-pass, hold-priority activation,
   and stack-interrupt resolution.
3. **`CommanderTaxAndColorIdentity`**: `+2` generic mana tax per prior command-zone cast,
   subset Color Identity acceptance, and off-color rejection.
4. **`Rule0PrivacyAndAnteSafety`**: closing decklist visibility for surprise pods,
   blocking starter decks from Ante escrow, and confirming permanent learned gem designs.

## Deterministic Evaluator & Digest

- `CommanderScenarioDeckState` tracks a 12-bit `completed_steps_mask`, `active_seat`,
  and `mistake_count` with coaching hints on incorrect actions.
- Completion ratios use pure integer basis points (`0..=10_000`).
- Emits a deterministic 64-bit FNV-1a digest (`digest_fnv1a`, `digest_hex`).

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_apnap_order_cycles_four_distinct_seats`: proves `apnap_seating_order(active_seat)`
  starts at `active_seat % 4` and cycles through four distinct seats in `0..4`.
- `verify_completion_ratio_bps_clamped`: proves `compute_completion_ratio_bps` stays
  strictly in `0..=10_000` with exact empty and full boundary values.
