# Full-Card Commander Corpus, Deck Harvesting, and Game Log Oracles

Architecture overview, offline harvesting schema, cross-engine log differential oracle contract, and the deterministic 28,000-card greedy set-cover plus pairwise `t=2` Commander verification corpus uniting [`ef-commander-deck-harvester`](../../crates/ef-commander-deck-harvester/src/lib.rs), [`ef-xmage-log-oracle`](../../crates/ef-xmage-log-oracle/src/lib.rs), and [`ef-commander-full-corpus`](../../crates/ef-commander-full-corpus/src/lib.rs).

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [RELEASE_PACKAGING_AND_28K_CATALOG.md](RELEASE_PACKAGING_AND_28K_CATALOG.md)
- [TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md](TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md)
- [DIFFERENTIAL_TESTING_FRAMEWORK.md](DIFFERENTIAL_TESTING_FRAMEWORK.md)
- [MTG_IMPORTER_AND_LFS_ASSETS.md](MTG_IMPORTER_AND_LFS_ASSETS.md)

---

## 1. End-to-End Verification Pipeline

```mermaid
flowchart LR
    subgraph HARVEST["ef-commander-deck-harvester (#![forbid(unsafe_code)])"]
        MOX["Moxfield v2/v3 Parser\n(moxfield.rs)"]
        ARC["Archidekt Deck Parser\n(archidekt.rs)"]
        EDH["EDHREC Average Deck Parser\n(edhrec.rs)"]
        SPB["Commander Spellbook Linker\n(spellbook.rs)"]
        HYD["Opt-In Hydration CLI\n(hydrate_mtg_corpus.py --dry-run)"]
    end

    subgraph ORACLE["ef-xmage-log-oracle (#![forbid(unsafe_code)])"]
        XMG["XMage DSL Transpiler\n(xmage_dsl.rs)"]
        LOG["Card-Forge / MTGO / Cockatrice\nLog Parsers (logs.rs)"]
        TIR["Unified OracleTrace IR\n(ir.rs)"]
        DIF["First-Divergence Diff Engine\n(diff.rs)"]
    end

    subgraph CORPUS["ef-commander-full-corpus (#![forbid(unsafe_code)])"]
        CAT["28,000-Card Catalog Loader\n(ef-mtg-catalog-scale)"]
        COV["Greedy Set-Cover Pod Packer\n(set_cover.rs, 57 pods)"]
        PW["Pairwise t=2 Covering Array\n(pairwise.rs, 120 rows / 364 pairs)"]
        LEG["Independent Legality Auditor\n(singleton + WUBRG subset)"]
        RAT["Monotonic Ratchet Gate\n(commander-corpus-ratchet.json)"]
    end

    subgraph ANCHORS["Workspace Verification Anchors"]
        RULES["ef-mtg-full-rules-audit\n(CR 613/614/727)"]
        TOURN["ef-mtg-tournament\n(14 formats)"]
        MCRP["ef-mtg-corpus\n(40 life / 100 cards / FNV-1a)"]
        SOAK["ef-qa-corpus-extended\n(11 soak axes)"]
    end

    HYD --> MOX
    HYD --> ARC
    HYD --> EDH
    HYD --> SPB

    XMG --> TIR
    LOG --> TIR
    TIR --> DIF

    CAT --> COV
    COV --> LEG
    COV --> PW
    LEG --> RAT
    PW --> RAT

    RULES --> RAT
    TOURN --> RAT
    MCRP --> COV
    SOAK --> RAT
```

All three crates enforce `#![forbid(unsafe_code)]`, remain `wasm32-unknown-unknown` clean, introduce zero new external dependencies, and run strictly offline.

---

## 2. Offline Commander Deck Harvesting (`ef-commander-deck-harvester`)

[`ef-commander-deck-harvester`](../../crates/ef-commander-deck-harvester/src/lib.rs) normalizes real-world multiplayer Commander decklists and combo manifests into a single WUBRG-normalized schema with SHA-256 provenance digests.

| Module | Responsibility |
| --- | --- |
| [`src/schema.rs`](../../crates/ef-commander-deck-harvester/src/schema.rs) | Normalized `HarvestedCommanderDeck`, `HarvestedCardEntry`, `HarvestSource`, `HarvestedCardRole`, WUBRG bitmask/subset helpers, singleton and basic-land exemptions |
| [`src/moxfield.rs`](../../crates/ef-commander-deck-harvester/src/moxfield.rs) | Offline parser for Moxfield v2 `boards.*` and v3 partner-commander payloads (`parse_moxfield_deck_json`) |
| [`src/archidekt.rs`](../../crates/ef-commander-deck-harvester/src/archidekt.rs) | Offline parser for Archidekt `/api/decks/<id>/` JSON payloads, filtering excluded and non-maindeck boards (`parse_archidekt_deck_json`) |
| [`src/edhrec.rs`](../../crates/ef-commander-deck-harvester/src/edhrec.rs) | Offline parser for EDHREC average decks across both `cardlists` and plain-text `deck` formats (`parse_edhrec_average_deck_json`) |
| [`src/spellbook.rs`](../../crates/ef-commander-deck-harvester/src/spellbook.rs) | Offline parser for Commander Spellbook combo variants and deck-to-combo linkage (`parse_spellbook_variants_json`, `link_combos_to_deck`) |
| [`src/fixtures.rs`](../../crates/ef-commander-deck-harvester/src/fixtures.rs) | Embedded offline fixtures covering Moxfield v2/v3 partners, Archidekt, EDHREC, and Spellbook variants |
| [`src/report.rs`](../../crates/ef-commander-deck-harvester/src/report.rs) | Consolidated `run_deck_harvester_showcase()` and `run_deck_harvester_showcase_json()` |
| [`src/error.rs`](../../crates/ef-commander-deck-harvester/src/error.rs) | Typed fail-closed `HarvesterError` |

Companion opt-in hydration CLI: [`scripts/hydrate_mtg_corpus.py`](../../scripts/hydrate_mtg_corpus.py) plans endpoint fetches with `--dry-run`, writes deterministic SHA-256 manifests, and performs zero network access unless `--fetch` is explicitly passed.

---

## 3. XMage DSL & Multi-Engine Game Log Oracles (`ef-xmage-log-oracle`)

[`ef-xmage-log-oracle`](../../crates/ef-xmage-log-oracle/src/lib.rs) transpiles XMage Java test snippets into executable scenario builders and compares game logs across Card-Forge, MTGO/MORT, and Cockatrice against a single canonical trace IR.

| Module | Responsibility |
| --- | --- |
| [`src/ir.rs`](../../crates/ef-xmage-log-oracle/src/ir.rs) | Canonical `OracleTrace`, `TraceEvent`, `TraceAssertion`, `TracePhase`, `TraceZone`, `TraceSnapshot`, deterministic FNV-1a hashing, and `to_scenario_builder()` bridge into [`ef-mtg-scenario-dsl`](../../crates/ef-mtg-scenario-dsl/src/lib.rs) |
| [`src/xmage_dsl.rs`](../../crates/ef-xmage-log-oracle/src/xmage_dsl.rs) | Transpiler for XMage `CardTestPlayerBase` and `CardTestMultiPlayerBase` tests (`addCard`, `castSpell`, `activateAbility`, `setChoice`, `addTarget`, `attack`, `block`, `setStopAt`, life/zone/P/T/counter assertions) |
| [`src/logs.rs`](../../crates/ef-xmage-log-oracle/src/logs.rs) | Text game log parsers for Card-Forge, MTGO/MORT, and Cockatrice plus the fail-closed `parse_game_log` dispatcher |
| [`src/diff.rs`](../../crates/ef-xmage-log-oracle/src/diff.rs) | Cross-engine `compare_traces`, `compare_snapshots`, and `verify_trace_assertions` emitting exact first-divergence diagnostics across life totals, zone counts, counters, P/T, eliminations, and winners |
| [`src/fixtures.rs`](../../crates/ef-xmage-log-oracle/src/fixtures.rs) | Embedded offline 1v1 and 4-player Commander fixtures across XMage, Card-Forge, MTGO/MORT, and Cockatrice, including a controlled divergent trace |
| [`src/report.rs`](../../crates/ef-xmage-log-oracle/src/report.rs) | Consolidated `run_xmage_log_oracle_showcase()`, `run_xmage_log_oracle_showcase_result()`, and `run_xmage_log_oracle_showcase_json()` |
| [`src/error.rs`](../../crates/ef-xmage-log-oracle/src/error.rs) | Typed `XmageOracleError` preserving parse error sources |

---

## 4. 28,000-Card Greedy Set-Cover & Pairwise `t=2` Corpus (`ef-commander-full-corpus`)

[`ef-commander-full-corpus`](../../crates/ef-commander-full-corpus/src/lib.rs) proves that every single card emitted by the [`ef-mtg-catalog-scale`](../../crates/ef-mtg-catalog-scale/src/lib.rs) 28,000-card catalog can be packed into legal 4-player singleton, color-identity-aware Commander pods while guaranteeing 100% pairwise (`t=2`) cross-factor interaction coverage.

| Module | Responsibility |
| --- | --- |
| [`src/set_cover.rs`](../../crates/ef-commander-full-corpus/src/set_cover.rs) | Deterministic `ColorMask` bitmask model, 12-family mechanic classifier, chunked loader over `ef-mtg-catalog-scale`, O(N) cursor-indexed greedy set-cover pod packer, balanced variant-companion distribution (`emblem`, `scheme`, `plane`, `phenomenon`, `conspiracy`, `vanguard`), uncovered outlier diagnostics, and independent `verify_set_cover_legality` audit |
| [`src/pairwise.rs`](../../crates/ef-commander-full-corpus/src/pairwise.rs) | Deterministic greedy `t=2` covering-array generator across 4 orthogonal factors (`12` mechanic families × `10` Commander archetype pairs × `4` seat-order rotations × `6` political modes = `364` cross-factor pairs) plus independent `verify_pairwise_t2_coverage` proof check |
| [`src/ratchet.rs`](../../crates/ef-commander-full-corpus/src/ratchet.rs) | Embedded monotonic ratchet (`formal/commander-corpus-ratchet.json`) enforcing fail-closed regression checks across unique card coverage, pod count, pairwise pair count, layout count, family count, basis-point coverage floors, and uncovered outlier cap |
| [`src/report.rs`](../../crates/ef-commander-full-corpus/src/report.rs) | Consolidated `FullCardCommanderCorpusReport` via `run_full_card_commander_corpus_showcase()` and `run_full_card_commander_corpus_showcase_json()`, bridging [`ef-mtg-corpus`](../../crates/ef-mtg-corpus/src/lib.rs), [`ef-mtg-tournament`](../../crates/ef-mtg-tournament/src/lib.rs), [`ef-mtg-full-rules-audit`](../../crates/ef-mtg-full-rules-audit/src/lib.rs), and [`ef-qa-corpus-extended`](../../crates/ef-qa-corpus-extended/src/lib.rs) |
| [`src/error.rs`](../../crates/ef-commander-full-corpus/src/error.rs) | Typed fail-closed `FullCorpusError` |
| [`tests/commander_full_corpus_tests.rs`](../../crates/ef-commander-full-corpus/tests/commander_full_corpus_tests.rs) | 20 integration tests covering 28k set-cover speed (`<5s` debug), legality invariants, duplicate-name singleton handling, restricted-catalog outlier reporting, pairwise `t=2` completeness, determinism/FNV-1a stability, ratchet regressions, and showcase JSON round-trips |

### Verified 28,000-Card Set-Cover & Pairwise Metrics

| Metric | Verified Value | Ratchet Policy (`commander-corpus-ratchet.json`) |
| --- | ---: | --- |
| `total_catalog_cards` | `28,000` | Input from [`ef-mtg-catalog-scale`](../../crates/ef-mtg-catalog-scale/src/lib.rs) |
| `total_unique_cards_covered` | `28,000` (`100.00%` / `10,000` bps) | `>= 28,000` (`min_unique_coverage_bps == 10,000`) |
| `pods_generated` | `57` | `>= 57` (4 seats × 100 singleton cards per pod) |
| `total_deck_slots_assigned` | `22,800` | `57 × 400` legal maindeck slots |
| `overlap_deck_slots` | `581` (`2.54%` / `254` bps) | Filler cards reused only to keep every deck at 100 singleton cards |
| `total_companion_slots_assigned` | `5,580` | Evenly distributed across all `57` pods (`97`–`98` per pod) |
| `singleton_violations` | `0` | Verified by `verify_set_cover_legality` |
| `color_identity_violations` | `0` | Verified by WUBRG `ColorMask::is_subset_of` |
| `deck_size_violations` | `0` | Every seat deck holds exactly `100` cards |
| `pod_seat_violations` | `0` | Every pod seats exactly `4` players |
| `uncovered_outliers` | `0` | `<= 0` (`max_uncovered_outliers == 0`) |
| `layouts_covered` | `23` | `== 23` official card layouts |
| `families_covered` | `12` | `== 12` mechanic binding families |
| `pairwise_cases_generated` | `120` | Matches theoretical lower bound (`12 × 10 = 120`) vs `2,880` Cartesian product |
| `pairwise_pairs_covered` | `364 / 364` (`100.00%` / `10,000` bps) | `>= 364` (`min_pairwise_coverage_bps == 10,000`) |

Committed monotonic ratchet: [`formal/commander-corpus-ratchet.json`](../../formal/commander-corpus-ratchet.json).

Deterministic FNV-1a digests emitted by `run_full_card_commander_corpus_showcase()`:

- `set_cover_digest_hex`: `1539d21298ac4d07`
- `pairwise_digest_hex`: `9511328ec10d324d`
- `report_digest_hex`: `f1b87937a78e4396`

### Pairwise `t=2` Factor Space

| Factor | Levels | Values |
| --- | ---: | --- |
| `MechanicFamily` | `12` | `trigger`, `mana_ability`, `tap_ability`, `planeswalker_loyalty`, `saga_chapter`, `battle_siege`, `mdfc_or_tdfc`, `aura_or_equipment`, `alt_cost`, `replacement_effect`, `continuous_layer`, `subgame` |
| `CommanderArchetypePair` | `10` | `combo_vs_control`, `aggro_vs_midrange`, `stax_vs_combo`, `voltron_vs_tokens`, `aristocrats_vs_ramp`, `group_hug_vs_control`, `tokens_vs_aggro`, `ramp_vs_stax`, `midrange_vs_aristocrats`, `group_hug_vs_voltron` |
| `SeatOrder` | `4` | `clockwise_0123`, `rotated_1230`, `rotated_2301`, `rotated_3012` |
| `PoliticalMode` | `6` | `free_for_all_neutral`, `temporary_truce`, `kingmaker_endgame`, `goad_and_forced_combat`, `voting_and_council`, `threat_assessment_archenemy` |

Total distinct cross-factor pairs: `(12 × 10) + (12 × 4) + (12 × 6) + (10 × 4) + (10 × 6) + (4 × 6) = 364`.

---

## 5. Offline Verification Commands

All checks run completely offline (`CARGO_NET_OFFLINE=true`, Rust `1.99.1` prepended to `PATH` so `/etc/profiles/per-user/luluco/bin/cc` remains available on NixOS):

```sh
# Formatting, host Clippy, wasm32 Clippy, and full-corpus integration tests
CARGO_NET_OFFLINE=true cargo fmt -p ef-commander-full-corpus -- --check
CARGO_NET_OFFLINE=true cargo clippy -p ef-commander-full-corpus --all-targets --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo clippy -p ef-commander-full-corpus --target wasm32-unknown-unknown --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo test --offline -p ef-commander-full-corpus

# Companion harvester and log-oracle crates
CARGO_NET_OFFLINE=true cargo test --offline -p ef-commander-deck-harvester
CARGO_NET_OFFLINE=true cargo test --offline -p ef-xmage-log-oracle

# Opt-in hydration CLI dry-run (no network access)
python3 scripts/hydrate_mtg_corpus.py --dry-run

# Clean-room wall check
python3 scripts/check_wall.py
```
