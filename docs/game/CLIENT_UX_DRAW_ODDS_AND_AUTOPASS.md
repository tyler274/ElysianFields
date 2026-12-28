# Client UX Draw Odds & Auto-Pass Banner

## Overview

Module `crates/ef-arena-client-ux/src/draw_odds_and_autopass_ux.rs` provides
pure-integer, zero-float, `wasm32`-clean probability queries and auto-pass UX
state descriptors reusing `crate::digest::fnv1a_64`.

## Guarantees

1. **Exact Hypergeometric Draw Odds (`0..=10_000` bps)**:
   - `checked_comb_u128` uses iterative Euclidean GCD cancellation before every
     multiplication up to `MAX_HYPERGEOM_POPULATION = 250`.
   - `hypergeometric_exact_bps` and `hypergeometric_at_least_bps` handle all
     exact endpoints with zero floating-point drift.
2. **Auto-Pass UX Banner State Machine (`evaluate_auto_pass_ux_banner`)**:
   - Explicitly surfaces `Disabled`, `EngagedNoMoves`, `PausedLegalAction`,
     `PausedOpponentStackChange`, and `PausedFullControl`.
   - Only engages auto-pass when enabled, Full Control is not held, and zero
     legal actions remain.
3. **Kani Proof Harnesses**:
   - `kani_autopass_ux_never_passes_with_legal_moves_or_disabled` (zero assumption escapes).
   - `kani_hypergeom_endpoints_exact_and_bounded` (zero assumption escapes).
