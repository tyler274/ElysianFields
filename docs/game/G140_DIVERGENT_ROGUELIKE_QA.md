# G140 Divergent Universe Roguelike Session and Equation Synergy QA

Integration QA suite added at
`crates/ef-divergent-roguelike-session/tests/g140_divergent_roguelike_qa_tests.rs`
exercising `ef-divergent-roguelike-session` public APIs.

## Verified Invariants

1. **Equation Synergy Thresholds & Path Resonance Tiers**:
   - Tests all 12 `equation_catalog()` dual-path Divergent Equations: each stays
     inactive when short by 1 primary or 1 secondary blessing and activates at
     its exact `(primary, secondary)` threshold.
   - Verifies `evaluate_path_resonances` thresholds (`2 -> None`, `3 -> Tier1`,
     `6 -> Tier2`) with non-decreasing resonance damage scaling.
2. **Full Three-Act Progression & Boss-Scaling Monotonicity**:
   - Drives a deterministic seeded 3-Act solo run to terminal phase with
     `verify_invariants()` enforced at every step (star-map DAG reachability +
     exact integer `CurrencyLedger` conservation).
   - Verifies strictly non-decreasing act progression and non-decreasing
     `ActBoss` effective HP across cleared boss encounters.
3. **Floor, HP & Curio Conservation Guards**:
   - Validates monotonic floor steps (rejecting backward and multi-floor jumps),
     fail-closed `max_hp <= 0` / `> MAX_ALLOWED_PLAYER_HP` guards with
     `[0, max_hp]` clamping, bounded curio grant conservation
     (`granted + rejected == requested`), and unique non-empty curio insertion.
