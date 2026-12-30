# G149 Reference Conformance Gap Ledger

Clean-room analysis of the local offline reference Java test corpus scanned by
the log-oracle conformance scanner (`conformance_scan`, schema version `1`) and paired with
the Wave G149 executable parity suite in `crates/ef-mtg-scenario-dsl`.

- Files scanned: `2,468`
- `@Test` methods classified by scanner: `9,524` (raw regex count: `9,530`; delta `6` from commented/non-method annotations)
- Deterministic ledger digest (FNV-1a 64): `35e5b56d5f3498ad`
- Prior executed live conformance scenarios (G148): `110` (`56` + `54`)
- New executed parity scenarios added in G149 (`g149_reference_conformance_parity_e2e`): `64` (`328` steps, `119` assertions, digest `a43a80b242d18c62`)
- Combined executed conformance scenarios: `174`

## 1. Scanner Bucket Distribution

| Bucket | Count | Share | Category |
| --- | ---: | ---: | --- |
| `PASS` | `6,103` | `64.08%` | Structurally compatible with current clean-room IR/DSL |
| `MISSING_CARD` | `1,711` | `17.97%` | Unimplemented card definitions (future card-corpus waves) |
| `DSL_UNSUPPORTED` | `868` | `9.11%` | Java harness helpers (`assertEquals`, `makeTester`, `doTest`, etc.) |
| `MISSING_ENGINE_MECHANIC` | `679` | `7.13%` | Engine/DSL hooks needing explicit runtime wiring |
| Suspect / quirk bucket | `163` | `1.71%` | `@Ignore`, `todo`, or `broken` markers in reference suite |

## 2. Subsystem Coverage Breakdown (by test path)

| Subsystem | Files | Raw `@Test` | `@Ignore` | G149 Status |
| --- | ---: | ---: | ---: | --- |
| `lki` | `9` | `52` | `0` | Closed core parity in harness (8 executed scenarios, CR 608.2h) |
| `sba` | `13` | `53` | `2` | Closed core parity in harness (10 executed scenarios, CR 704.5) |
| `combat` | `22` | `156` | `5` | Closed core parity in harness (12 executed scenarios, CR 508-510 / CR 702) |
| `commander` | `50` | `161` | `0` | Closed core parity in harness (8 executed scenarios, CR 903.8-903.10a) |
| `mulligan` | `8` | `40` | `0` | Closed core parity in harness (8 executed scenarios, CR 103.5 / 103.5c) |
| `multiplayer` | `41` | `118` | `0` | Multi-player turn/control/free-mulligan covered; APNAP pod triggers ongoing |
| `turnmod` | `4` | `10` | `0` | Closed core parity in harness (8 executed scenarios, CR 500.7 / 614.10a / 718) |
| `rollback` | `14` | `55` | `0` | Closed core parity in harness (10 executed scenarios, CR 728) |
| `cards` | `2,193` | `8,405` | `88` | Future waves (individual card oracle implementations & edge interactions) |
| `other` | `114` | `480` | `50` | Mostly AI performance stress tests and UI/test-runner helpers |
| **Total** | **`2,468`** | **`9,530`** | **`145`** | |

## 3. Top Gaps Closed in Wave G149 (Real Rules/Engine Parity)

Added `crates/ef-mtg-scenario-dsl/src/parity_harness.rs` (re-exported via `lib.rs`)
and `crates/ef-mtg-scenario-dsl/tests/g149_reference_conformance_parity_e2e.rs`
(`64` deterministic scenarios + negative diagnostics, zero greenwashing):

1. **LKI Zone-Change Memory (CR 608.2h, 8 scenarios)**: Wired `ef_mtg_rules::state::LkiRegistry`
   directly into zone departure (`Graveyard`, `Exile`, `Hand`, `Command`), SBA destruction,
   Legend Rule departure, and combat destruction, asserting captured effective P/T,
   `+1/+1` counters, and destination zone.
2. **State-Based Actions & Legend Rule (CR 704.5, 10 scenarios)**: Wired `check_state_based_actions`,
   `apply_sba`, `select_legend_rule_survivor` (CR 704.5j, keep-first/keep-last, 3-copy duplicates,
   cross-controller immunity), zero/negative toughness (CR 704.5f), exact vs non-lethal damage
   (CR 704.5g), zero/negative life (CR 704.5a), 10 poison counters (CR 704.5c), and `+1/+1` / `-1/-1`
   counter annihilation (CR 704.5q).
3. **Combat Keywords & Multi-Blocker Legality (CR 508-510 / CR 702, 12 scenarios)**:
   Wired `resolve_multi_blocker_combat_cr509_510` covering First Strike, Double Strike,
   Trample excess, Deathtouch + Trample (1 lethal per blocker), Deathtouch trade,
   Lifelink (unblocked and blocked), Flying vs Reach rejection/acceptance, Menace 1-vs-2
   blocker rejection/acceptance, Indestructible survival, and Vigilance tap immunity.
4. **Commander Tax & Command-Zone Replacement (CR 903.8-903.10a, 8 scenarios)**:
   Wired `CommanderTracker` (+2 per cast escalation) and
   `apply_commander_hand_or_library_replacement` (CR 903.9b opt-in/decline) alongside
   death/exile replacement and 21 lethal commander combat damage SBA loss.
5. **Turn Modification (CR 500.7 / CR 614.10a / CR 718, 8 scenarios)**:
   Added `SkippedStepQueue` (bounded to `64` rules and `12` loop steps, supporting single-use
   and continuous skips) and wired `ExtraTurnQueue` (preserving underlying normal seat rotation
   per CR 500.7) and `TurnControlStack` (latest-wins override + EOT cleanup).
6. **London & Multiplayer Free First Mulligan (CR 103.5 / CR 103.5c, 8 scenarios)**:
   Added pure deterministic `LondonMulliganHarness` (SplitMix64 shuffle, zero new dependencies)
   verifying opening 7 keep, standard bottom-1/2/3 London mulligans, multiplayer free first
   mulligan (7 kept, 0 bottomed), subsequent bottom-1/2 mulligans, and repeated-seed determinism.
7. **Rollback & Illegal-Cast Rewind (CR 728, 10 scenarios)**:
   Wired `RollbackJournal`, `begin`, `commit`, and `rollback_last` verifying nested
   checkpoint revert, illegal-cast insufficient-mana rewind (restoring hand, stack, and
   mana spent = 0), counter/zone/commander-tax restoration, and lethal-life SBA revert.
8. **Negative Diagnostics**: Dedicated assertions prove mismatches in LKI, SBA counts,
   commander tax, empty rollback journal, illegal mulligan bottom count, and zero-use
   skip rules fail cleanly with explicit structured errors.

## 4. Remaining Gaps Deferred to Future Waves

### 4a. Top Missing Engine/DSL Hooks (`MISSING_ENGINE_MECHANIC`: `679`)

| Rank | Reference Hook | Tests | Deferred Scope |
| ---: | --- | ---: | --- |
| 1 | `addPlane` | `16` | Planechase planar deck & chaos die |
| 2 | `addCustomEffect_TargetBlink` | `13` | Temporary exile-and-return trigger chaining |
| 3 | `assertBlitzed` | `13` | Blitz delayed end-step sacrifice + card draw |
| 4 | `assertLibrary` / `initLibrary` | `13` each | Ordered library-top/bottom script DSL hook |
| 5 | `rollbackAfterActionsStart` / `End` | `13` each | Multi-action batched rollback scopes in DSL parser |
| 6 | `assertBattle` | `12` | Siege/Battle protector defeat & transform |
| 7 | `assertCounterOnExiledCardCount` | `11` | Counters tracked on exiled cards (e.g., Time/Suspend) |
| 8 | `setFlipCoinResult` | `11` | Deterministic coin-flip queue in scenario runner |
| 9 | `runManifestThenBlink` | `10` | Face-down Manifest returning face-up on blink |
| 10 | `addEmblem` | `9` | Emblem creation & passive emblem triggers in DSL |
| 11 | `assertSpeed` | `9` | Max Speed / Start Your Engines mechanic |

### 4b. Top Missing Cards (`MISSING_CARD`: `1,711`)

Top 10 by reference test frequency (full Top 100 emitted by `conformance_scan`):
`Fugitive Wizard` (8), `Kraken Hatchling` (8), `Abandoned Sarcophagus` (7),
`Anvilwrought Raptor` (7), `Battlefield Thaumaturge` (7), `Heliod, Sun-Crowned` (7),
`Sage of Lat-Nam` (7), `Soundwave, Sonic Spy` (7), `Soundwave, Superior Captain` (7),
`Su-Chi` (7).

### 4c. Reference Test-Suite Quirks & Java Harness Helpers

- **`DSL_UNSUPPORTED` (`868`)**: Java-specific test runner boilerplate (`assertEquals` 57,
  `makeTester` 56, `assertTrue` 27, `expectedPossibleTest` 26, `checkAutomaton` 21,
  `doTest` 21, `addCards` 18, `fail` 18). These are harness idioms rather than engine bugs.
- **Suspect / Quirk Bucket (`163`)**: `@Ignore`, `todo`, and `broken` reference tests,
  heavily concentrated in AI performance stress tests (`SimulationPerformanceAITest`,
  `SimulationTriggersAITest`), complex multi-layer article examples (`LayerTests`),
  and known incomplete reference cases (`MeldLeftBattlefieldTest`, `MutateTest`,
  `TargetsAreChosenTest::testRewind`). None represent clean-room parity regressions.

## 5. Offline Base-Class Profile

| Base Class | `@Test` Count |
| --- | ---: |
| `CardTestPlayerBase` | `8,111` |
| `CardTestPlayerBaseWithAIHelps` | `428` |
| `CardTestCommander4Players` | `214` |
| `CardTestMultiPlayerBase` | `165` |
| `MageTestPlayerBase` | `126` |
| `CardTestCommanderDuelBase` | `119` |
| `Unknown` | `91` |
| `CardTestPlayerBaseAI` | `65` |
| `CardTestMultiPlayerBaseWithRangeAll` | `45` |
| `MulliganTestBase` | `39` |
| `TargetsSelectionBaseTest` | `38` |
| `CardTestCommander4PlayersWithAIHelps` | `33` |
| `BattleBaseTest` | `15` |
| `ThePrismaticPiperBaseTest` | `11` |
| `CardTestCommander3PlayersFFA` | `8` |
| All others (`4` classes) | `16` |
