# Deckbuilder Format Legality & Opening-Hand Odds Explainer

Module: `crates/ef-arena-deckbuilder-ui/src/format_legality_explainer.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean diagnostic cards and
exact opening-hand odds summaries for the deckbuilder UI.

## Deliverables

1. **WUBRG Color-Identity Violation Cards**: `offending_wubrg_mask_pure` and
   `explain_wubrg_violation` name every offending pip in canonical
   `W, U, B, R, G` order.
2. **Standard Banlist vs. Lobby-Admin Override Badges**: `resolve_banlist_kind_pure`
   and `resolve_banlist_badge` cleanly separate `LEGAL`, `STD BANNED`,
   `ADMIN UNBAN`, and `ADMIN BAN` standings with deterministic precedence.
3. **Exact Mana-Curve & Opening-Hand Odds**: `build_mana_curve_and_odds` uses
   `u128` GCD-cancelled hypergeometric ratios (`0..=10_000` bps) up to deck size
   `120` and seals a deterministic 16-hex digest via `crate::fnv1a_64`.

## Formal Proof Harnesses

- `proof_offending_wubrg_mask_sound` (zero escape primitives)
- `proof_banlist_precedence_and_curve_bucket_bounded` (zero escape primitives)
