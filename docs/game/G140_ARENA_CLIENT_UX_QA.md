# `ef-arena-client-ux` Flow, Banner, and Accessibility QA

Integration QA summary for `crates/ef-arena-client-ux/tests/g140_arena_client_ux_qa_tests.rs`.

## Verified Invariants

- **Deterministic end-to-end showcase**: runs `showcase_arena_client_ux()` twice, verifying identical non-zero `final_state_digest`, `all_checks_passed == true` (lobby password modal, priority modes, DFC flip, zone redaction, CR 903.9a command-zone modal), and pure-ASCII `showcase_arena_client_ux_json()`.
- **Lobby flow, error banners, and accessibility labels**: verifies protected room password prompt opening, repeated `RejectRoomPassword` banner clamping at `MAX_UX_TOASTS`, pure-ASCII toast codes/messages, pure-ASCII seat labels with `#RRGGBB` hex colors across seats `0..4`, and pure-ASCII `parse_mana_pips` tokenization.
- **Auto-pass UX banner and draw-odds bounds**: proves `evaluate_auto_pass_ux_banner` auto-passes only when enabled with zero legal actions, no full control hold, and no stack change (pure-ASCII `reason_label` in every state), and verifies `hypergeometric_at_least_bps` / `hypergeometric_exact_bps` endpoint conservation and fail-closed `InvalidPopulation` checks.
