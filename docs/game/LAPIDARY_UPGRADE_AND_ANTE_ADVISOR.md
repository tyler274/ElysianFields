# Lapidary Upgrade Advisor, Mana-Base Fixing, and Ante Risk Scoring

Extends `crates/ef-deck-upgrade-advisor/` (`#![forbid(unsafe_code)]`,
`wasm32-unknown-unknown`-clean, zero `Cargo.toml`/`Cargo.lock` edits) with
`lapidary_and_ante_advisor.rs`:

- **Lapidary upgrade recommender** (`recommend_lapidary_upgrades`): prioritizes
  Commander and unsocketed slots, recommends optical `GemCutTier` upgrades
  toward `PeakOptical` and `IntaglioVariant` engravings toward `EssexCrystal`,
  tracks affordability against `owned_gem_shards`, and omits already-maxed slots.
- **Multi-color mana-base fixing diagnostics** (`evaluate_mana_base_fixing`):
  compares W/U/B/R/G pip demand share vs mana-source share in basis points
  (`0..=10_000`), flagging deficits `< -800 bps` (`UnderSupported`) and excess
  `> +1_200 bps` (`OverWeighted`).
- **Ante / extraction risk scoring** (`assess_slot_ante_risk`): strictly
  enforces `loss_risk_bps == 0`, `at_risk == false`, and
  `retained_on_loss == true` for both `ProtectionClass::StarterBackup` and
  `ProtectionClass::LearnedGemDesign` regardless of heat or wager flags.
- **Deterministic digest**: combines upgrades, mana balance, and risk exposure
  via `crate::digest::Fnv1a64`.

## Zero-Escape Kani Proof Harnesses (`LAPIDARY_ANTE_ADVISOR_KANI_HARNESS_COUNT = 2`)

1. `proof_starter_backup_always_zero_loss_risk`: arbitrary heat and risk flags;
   proves starter backup slots always report `(0, false, true)`.
2. `proof_learned_gem_design_always_retained`: arbitrary heat and risk flags;
   proves learned gem designs always report `(0, false, true)`.
