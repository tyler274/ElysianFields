# Live AI Director, Draft & Sealed Engine, and Ranked Season Operations

Architecture guide, module map, determinism guarantees, and offline verification contract uniting the G39 competitive play loop:

- **Live AI Opponent Director** ([`ef-live-ai-director`](../../crates/ef-live-ai-director/src/lib.rs)) — MCTS/beam lookahead, 5 difficulty profiles, threat attribution, and explainable decision traces.
- **8-Player Booster Draft & Sealed Engine** ([`ef-draft-sealed-engine`](../../crates/ef-draft-sealed-engine/src/lib.rs)) — deterministic 15-card booster collation, L-R-L passing, wheeled-card tracking, signal-reading/hate-drafting bots, and 6-pack Sealed deckbuilding.
- **Ranked Season Operations** ([`ef-ranked-season-ops`](../../crates/ef-ranked-season-ops/src/lib.rs)) — fixed-point integer Glicko-2/Elo ratings, `Bronze`..`Mythic` season ladder, promotion shields, soft resets, idempotent rewards, 4p Commander pod conservation, widening matchmaking queues, and offline telemetry rollups.

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [INTERACTIVE_PLAYABLE_BUILD.md](INTERACTIVE_PLAYABLE_BUILD.md)
- [CLAP_CLI_AND_PLAYABLE_SHELL.md](CLAP_CLI_AND_PLAYABLE_SHELL.md)
- [HSR_PLANAR_SETS.md](HSR_PLANAR_SETS.md)
- [RELEASE_PACKAGING_AND_28K_CATALOG.md](RELEASE_PACKAGING_AND_28K_CATALOG.md)

---

## 1. End-to-End G39 Architecture

All three G39 crates enforce `#![forbid(unsafe_code)]`, compile cleanly to `wasm32-unknown-unknown`, add zero new external dependencies, and run 100% offline with deterministic seed/integer contracts.

```mermaid
flowchart LR
    subgraph AI["ef-live-ai-director (G39.1)"]
        AI_PROF["profiles.rs\n(5 Difficulty Tiers\n& Threat Weights)"]
        AI_SRCH["search.rs\n(Bounded MCTS / Beam\nLookahead & UCB1)"]
        AI_EXP["explain.rs\n(DecisionTrace &\nCounterplay Tips)"]
        AI_REP["report.rs\n(Showcase Runner\n& JSON Export)"]
    end

    subgraph DRAFT["ef-draft-sealed-engine (G39.2)"]
        D_PACK["pack.rs\n(15-Card Collation:\n1R/M, 3U, 10C, 1L/W)"]
        D_ENG["draft.rs\n(8p x 3 Packs, L-R-L,\nWheel & Signal Bots)"]
        D_SEAL["sealed.rs\n(6-Pack 90-Card Pool\n& 40-Card Validator)"]
        D_REP["report.rs\n(Showcase Runner\n& JSON Export)"]
    end

    subgraph RANKED["ef-ranked-season-ops (G39.3)"]
        R_RAT["rating.rs\n(Integer Glicko-2/Elo,\nRD Decay & Zero-Sum Pods)"]
        R_LAD["ladder.rs\n(Bronze..Mythic, Shields,\nSoft Reset & Rewards)"]
        R_MM["matchmaker.rs\n(Widening Band/Latency,\nCooldown & Party Balance)"]
        R_TEL["telemetry.rs\n(Wait p50/p95, Mirror Rate,\nWin-Rate Bounds & Anomalies)"]
        R_REP["report.rs\n(Showcase Runner\n& JSON Export)"]
    end

    subgraph UP_AI["Tactical & Rules Bridges"]
        BOT["ef-mtg-bot-ai"]
        PLAY["ef-commander-ai-playtest"]
        RULES["ef-mtg-rules"]
        DUEL["ef-interactive-duel"]
    end

    subgraph UP_DRAFT["Catalog & Deck Bridges"]
        DECK["ef-mtg-deckbuilder"]
        CARDS["ef-mtg-cards"]
        HSR["ef-hsr-sets"]
        PLANAR["ef-hsr-planar-expansion"]
        SCALE["ef-mtg-catalog-scale"]
    end

    subgraph UP_RANKED["Progression, Shell & Sync Bridges"]
        META["ef-meta-progression"]
        CAMP["ef-campaign-meta"]
        SHELL["ef-playable-shell"]
        SYNC["ef-net-session-sync"]
    end

    AI_PROF --> AI_SRCH
    AI_SRCH --> AI_EXP
    AI_EXP --> AI_REP
    BOT --> AI_SRCH
    PLAY --> AI_REP
    RULES --> AI_SRCH
    DUEL --> AI_SRCH

    D_PACK --> D_ENG
    D_PACK --> D_SEAL
    D_ENG --> D_REP
    D_SEAL --> D_REP
    DECK --> D_SEAL
    CARDS --> D_PACK
    HSR --> D_PACK
    PLANAR --> D_PACK
    SCALE --> D_PACK

    R_RAT --> R_LAD
    R_LAD --> R_REP
    R_MM --> R_REP
    R_TEL --> R_REP
    META --> R_RAT
    META --> R_LAD
    CAMP --> R_LAD
    SHELL --> R_LAD
    SYNC --> R_MM
    SYNC --> R_RAT
```

---

## 2. Live AI Opponent Director (`ef-live-ai-director`)

[`ef-live-ai-director`](../../crates/ef-live-ai-director/src/lib.rs) provides bounded, deterministic tactical decision-making across both 1v1 duels and 4-player political Commander pods, bridging [`ef-mtg-bot-ai`](../../crates/ef-mtg-bot-ai/src/lib.rs), [`ef-commander-ai-playtest`](../../crates/ef-commander-ai-playtest/src/lib.rs), [`ef-mtg-rules`](../../crates/ef-mtg-rules/src/lib.rs), and [`ef-interactive-duel`](../../crates/ef-interactive-duel/src/lib.rs).

| Module | Responsibility |
| --- | --- |
| [`src/error.rs`](../../crates/ef-live-ai-director/src/error.rs) | Typed `AiDirectorError` and `Result` alias |
| [`src/profiles.rs`](../../crates/ef-live-ai-director/src/profiles.rs) | `DifficultyTier` (5 tiers including `CommanderPolitician`), `AiProfile` node/depth budgets, and `ThreatWeights` |
| [`src/search.rs`](../../crates/ef-live-ai-director/src/search.rs) | `BoardSnapshot`, `CandidateAction`, `ucb1_score`, `search_best_action`, `is_lethal_action`, `choose_action_for_session`, and deterministic `fnv1a_64` state hashing |
| [`src/explain.rs`](../../crates/ef-live-ai-director/src/explain.rs) | `DecisionTrace`, `CandidateTrace`, `ThreatAttribution`, `build_decision_trace`, and `format_trace_markdown` |
| [`src/report.rs`](../../crates/ef-live-ai-director/src/report.rs) | `LiveAiDirectorReport`, `TierShowcaseEntry`, `SHOWCASE_SEED`, `run_live_ai_director_showcase()`, and `run_live_ai_director_showcase_json()` |

### Operational Guarantees

- **Bounded search budgets**: Every difficulty tier enforces an explicit node expansion ceiling (`max_nodes_budget`) and depth limit (`depth_reached`).
- **Explainability**: Every chosen line produces a structured `DecisionTrace` capturing candidate score gaps, threat attribution across seats, and counterplay tips suitable for UI overlays and replay logs.
- **Session parity**: `choose_action_for_session` plugs directly into `ef-interactive-duel::InteractiveSession` for deterministic automated playtesting and AI opponents.

---

## 3. 8-Player Booster Draft & Sealed Engine (`ef-draft-sealed-engine`)

[`ef-draft-sealed-engine`](../../crates/ef-draft-sealed-engine/src/lib.rs) implements deterministic Limited formats over the unified HSR combined catalog, HSR planar expansion sets, and MTG archetype pools, bridging [`ef-mtg-deckbuilder`](../../crates/ef-mtg-deckbuilder/src/lib.rs), [`ef-mtg-cards`](../../crates/ef-mtg-cards/src/lib.rs), [`ef-hsr-sets`](../../crates/ef-hsr-sets/src/lib.rs), [`ef-hsr-planar-expansion`](../../crates/ef-hsr-planar-expansion/src/lib.rs), and [`ef-mtg-catalog-scale`](../../crates/ef-mtg-catalog-scale/src/lib.rs).

| Module | Responsibility |
| --- | --- |
| [`src/error.rs`](../../crates/ef-draft-sealed-engine/src/error.rs) | Typed `DraftEngineError` covering collation, seat bounds, pick timer, and deck validation errors |
| [`src/pack.rs`](../../crates/ef-draft-sealed-engine/src/pack.rs) | Seeded 15-card `BoosterPack` collation (`1` rare/mythic, `3` uncommon, `10` common, `1` land/wildcard) with `CollationPolicy` and unique card instance UIDs |
| [`src/draft.rs`](../../crates/ef-draft-sealed-engine/src/draft.rs) | `BoosterDraftEngine` state machine: 8 seats × 3 packs × 15 picks (`360` cards total), alternating `Left`–`Right`–`Left` passing, `PickTimerState`, `WheelEvent` tracking, `SeatSignalTracker`, and signal-reading / hate-drafting `BotStrategy` seats |
| [`src/sealed.rs`](../../crates/ef-draft-sealed-engine/src/sealed.rs) | 6-pack (`90`-card) `SealedPool` generator, `suggest_basic_lands`, `build_recommended_sealed_deck`, and `validate_sealed_deck` enforcing 40-card Limited legality |
| [`src/report.rs`](../../crates/ef-draft-sealed-engine/src/report.rs) | `DraftSealedReport`, `run_draft_sealed_showcase()`, and `run_draft_sealed_showcase_json()` verifying HSR combined draft, HSR planar expansion draft, 6-pack sealed legality, and MTG archetype pack collation |

### Operational Guarantees

- **Strict card conservation**: An 8-player draft processes exactly `360` unique card instance UIDs with `0` duplicates and `0` missing cards.
- **Pass-direction fidelity**: Rounds alternate `Left` (Pack 1), `Right` (Pack 2), and `Left` (Pack 3) while recording full pick logs and wheeled-card observations.
- **Limited legality**: Auto-suggested basic lands fill recommended color curves and validate cleanly against `DeckFormat::Limited40` inside `ef-mtg-deckbuilder`.

---

## 4. Ranked Season Operations (`ef-ranked-season-ops`)

[`ef-ranked-season-ops`](../../crates/ef-ranked-season-ops/src/lib.rs) connects competitive matchmaking, rating math, seasonal progression, persistence, and offline health telemetry, bridging [`ef-meta-progression`](../../crates/ef-meta-progression/src/lib.rs), [`ef-campaign-meta`](../../crates/ef-campaign-meta/src/lib.rs), [`ef-playable-shell`](../../crates/ef-playable-shell/src/lib.rs), and [`ef-net-session-sync`](../../crates/ef-net-session-sync/src/lib.rs).

| Module | Responsibility |
| --- | --- |
| [`src/error.rs`](../../crates/ef-ranked-season-ops/src/error.rs) | Typed `RankedOpsError` with conversions from `MetaProgressionError`, `CampaignMetaError`, `ShellError`, and `SyncError` |
| [`src/rating.rs`](../../crates/ef-ranked-season-ops/src/rating.rs) | Pure-integer Glicko-2/Elo rating engine (`Glicko2Profile`, `RatingConfig`, `update_1v1`, `update_commander_pod`, `apply_rd_inactivity_decay`, `g_factor_bps`, `isqrt_u64`, `zero_sum_commander_delta`) |
| [`src/ladder.rs`](../../crates/ef-ranked-season-ops/src/ladder.rs) | `SeasonStanding`, `Bronze`..`Mythic` tier progression, 3-match promotion demotion protection, soft season resets, idempotent `claim_season_rewards`, `apply_commander_pod_placements`, Mythic cohort percentiles, and `sync_standing_to_shell` |
| [`src/matchmaker.rs`](../../crates/ef-ranked-season-ops/src/matchmaker.rs) | `MatchmakerQueue` with time-widened rating bands and latency caps, anti-rematch cooldown tracking, party-size balance checks, and 4p Commander pod assembly initialized with `AuthoritativeSyncCoordinator` checkpoints |
| [`src/telemetry.rs`](../../crates/ef-ranked-season-ops/src/telemetry.rs) | Offline `rollup_season_telemetry` computing nearest-rank queue wait `p50`/`p95`, latency `p95`, mirror-match rate, per-color and per-archetype win-rate bounds, and typed `TelemetryAnomaly` flags |
| [`src/report.rs`](../../crates/ef-ranked-season-ops/src/report.rs) | `RankedSeasonOpsReport`, `run_ranked_season_ops_showcase()`, and `run_ranked_season_ops_showcase_json()` |

---

## 5. Fixed-Point Rating & Season Invariants

`ef-ranked-season-ops` uses zero `f32`/`f64` operations across all rating, percentile, and matchmaking math so outputs are bit-exact between native targets and `wasm32-unknown-unknown` with zero `NaN` states:

1. **Expected Score & Uncertainty Attenuation**: Expected scores reuse `ef_meta_progression::expected_win_bps` attenuated by integer `g_factor_bps(opponent_rd)` computed via `isqrt_u64`.
2. **Floor, Ceiling, RD, and Volatility Clamping**: Ratings stay strictly inside `[rating_floor, rating_ceiling]`, `RD` stays within `[MIN_RD, MAX_RD]` (`50..=350`), and volatility stays within `[200, 1200]` bps (`0.02..=0.12`).
3. **4–6 Player Commander Conservation**: `zero_sum_commander_delta(n, p) = (n + 1 - 2 * p) * 10` guarantees exact zero-sum totals (`sum == 0`) for 4-player (`+30, +10, -10, -30`), 5-player (`+40, +20, 0, -20, -40`), and 6-player (`+50, +30, +10, -10, -30, -50`) pods.
4. **Promotion Shields & Soft Resets**: Promoting into a new tier grants `3` demotion-protection grace matches at division floor. Rolling into the next season compresses MMR toward the anchor by `retention_bps` (`60%`), drops tier cleanly, boosts `RD` conservatively, and resets seasonal reward claims.
5. **Idempotent Reward Grants**: `SeasonStanding::claimed_reward_tiers` guarantees repeated calls to `claim_season_rewards` emit `already_claimed: true` with `0` duplicate shards, packs, or cosmetic unlocks.
6. **Checksummed Shell & Sync Bridges**: `sync_standing_to_shell` persists FNV-1a-verified `SaveProfileV1` envelopes through `ef-playable-shell` (incorporating `ef-campaign-meta` milestone shards), while `MatchmakerQueue::tick_match_commander_pod` validates initial redacted checkpoints through `ef-net-session-sync::AuthoritativeSyncCoordinator`.

---

## 6. Offline Verification

Run all G39 gates completely offline using the workspace toolchain:

```bash
export CARGO_NET_OFFLINE=true

# Formatting
cargo fmt -p ef-live-ai-director -p ef-draft-sealed-engine -p ef-ranked-season-ops -- --check

# Native & Wasm32 Clippy (zero warnings)
cargo clippy -p ef-live-ai-director -p ef-draft-sealed-engine -p ef-ranked-season-ops --all-targets --offline -- -D warnings
cargo clippy -p ef-live-ai-director -p ef-draft-sealed-engine -p ef-ranked-season-ops --target wasm32-unknown-unknown --offline -- -D warnings

# Integration & Unit Tests
cargo test --offline -p ef-live-ai-director -p ef-draft-sealed-engine -p ef-ranked-season-ops
```
