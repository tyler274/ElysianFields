# G143.23 QA Report: Collection Manager, Live Match Spectator HUD, and Synergy Graph

## Scope

Verified three pure-Rust crates on branch `feat/g143-collection-spectator-synergy-qa` (off `2373f757`):

1. `crates/ef-deck-collection-manager`
2. `crates/ef-live-match-spectator-hud`
3. `crates/ef-commander-synergy-graph`

Zero production defects required modification across these three crates. Three targeted G143 integration test suites (`#![forbid(unsafe_code)]`) were added to complement the existing `g143_collection_vault_qa.rs` and `g143_synergy_graph_qa.rs` suites and close the G143 coverage gap on `ef-live-match-spectator-hud`.

## Added Test Suites

- `crates/ef-deck-collection-manager/tests/g143_collection_starter_retention_qa.rs` (3 tests)
  - `g143_starter_vault_is_immutable_and_idempotent`: case-insensitive idempotent registration, `meets_playable_floor()`, and unconditional `StarterVaultImmutable` rejection on removal.
  - `g143_permanent_design_registry_append_only_and_cosmetic_only`: append-only blueprint retention and forced `affects_competitive_stats == false`.
  - `g143_raid_checkout_preserves_starters_designs_and_banked_stash`: `Succeeded`/`Failed`/`Betrayed` satchel checkout conservation, Ante eligibility gates (`BlockedPermanentDesign`, `BlockedSoulboundStarter`, `BlockedStarterFloor`, `Eligible`), case-insensitive `owned_qty`, and sticky `SoulboundStarter` provenance (cannot downgrade to `EarnedTradable`).
- `crates/ef-live-match-spectator-hud/tests/g143_spectator_hud_qa.rs` (3 tests)
  - `g143_anti_ghost_ring_bounds_and_hidden_zone_zero_leak`: delay/capacity bounds, non-monotonic tick rejection, ring eviction counter, delay withholding (`379` vs `380`), hidden-zone stripping under `PublicDelayed`, and always-empty `visible_library_order` even for `CasterLive`.
  - `g143_hud_caster_override_degrades_fail_closed_and_roundtrips`: `CasterLive` degrades fail-closed to `PublicDelayed` when `caster_live_override == false`, `PublicLiveRedacted` keeps `includes_private_hand == false` and `in_hand_count == None`, and JSON round-trip preserves `fnv1a_64_digest()`.
  - `g143_zone_matrix_odds_bounds_and_spoiler_scrub`: exhaustive `ZoneVisibilityClass::ALL` matrix, `hypergeometric_at_least_one_bps` edge bounds, `normalize_4seat_win_prob_bps` zero/sum-to-`10_000` invariants, and `scrub_spoiler_text` redaction of gated future-arc tokens.
- `crates/ef-commander-synergy-graph/tests/g143_synergy_determinism_qa.rs` (2 tests)
  - `g143_diamond_dag_ordering_and_node_edge_caps`: insertion-order-independent diamond DAG topological ordering/digest, `cycle_free`, `max_combo_score_bps <= MAX_SYNERGY_BPS`, and hard `NodeLimitExceeded` / `EdgeLimitExceeded` enforcement.
  - `g143_synergy_showcase_json_and_digest_tamper_fail_closed`: `verify_report_digest` accepts valid report and rejects 1-bit tampered digest; deterministic pure-ASCII JSON output.

## Verified Offline Gate Results

All checks executed offline inside `nix develop` with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-deck-collection-manager -p ef-live-match-spectator-hud -p ef-commander-synergy-graph -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-deck-collection-manager -p ef-live-match-spectator-hud -p ef-commander-synergy-graph --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-deck-collection-manager -p ef-live-match-spectator-hud -p ef-commander-synergy-graph --lib --tests`: **140 passed, 0 failed**
  - `ef-deck-collection-manager`: **51 passed, 0 failed** (lib 0, `collection_wildcard_and_filter_bounds_tests` 2, `g140_deck_collection_manager_audit_tests` 3, `g140_deck_collection_manager_qa_tests` 3, `g141_deck_collection_qa` 3, `g143_collection_starter_retention_qa` 3, `g143_collection_vault_qa` 2, `integration` 30, `provenance_floor_tests` 2, `starter_vault_and_lapidary_stash_tests` 3)
  - `ef-live-match-spectator-hud`: **48 passed, 0 failed** (lib 0, `ascii_hud_snapshot_tests` 2, `bevy_plugin_tests` 0, `commander_fow_and_ticker_tests` 5, `delay_buffer_and_fow_projection_tests` 2, `g140_live_match_spectator_hud_audit_tests` 2, `g140_live_match_spectator_hud_qa_tests` 5, `g143_spectator_hud_qa` 3, `spectator_hud_tests` 29)
  - `ef-commander-synergy-graph`: **41 passed, 0 failed** (lib 0, `bounds_and_cycle_audit_tests` 3, `g140_commander_synergy_graph_audit_tests` 2, `g140_commander_synergy_graph_qa_tests` 4, `g143_synergy_determinism_qa` 2, `g143_synergy_graph_qa` 2, `synergy_tests` 28)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3750 file(s) scanned, 0 violations.`

## Audit Notes

- `ef-live-match-spectator-hud::AntiSnipeRingBuffer::push` permits non-monotonic frame ticks while keeping `current_tick` monotonic via `.max(tick)`, whereas `AntiGhostDelayRing::push` strictly rejects non-monotonic ticks (`NonMonotonicTick`). Both enforce monotonic `public_cutoff_tick`.
- `ef-live-match-spectator-hud::BroadcastSpectatorHud::effective_mode` fails closed by degrading `CasterLive` to `PublicDelayed` whenever `caster_live_override` is `false`.
- All three crates preserve `#![forbid(unsafe_code)]`, deterministic outputs, and strict hidden-zone / spoiler redaction.
