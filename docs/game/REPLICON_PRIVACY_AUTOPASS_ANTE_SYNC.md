# Replicon Zero-Leak Decklist Privacy, Auto-Pass, and Ante Escrow Sync

Extension to
[`ef-replicon-commander-sync`](../../crates/ef-replicon-commander-sync/src/lib.rs)
providing `bevy_replicon 0.45.11` zero-leak wire replication across 4-player
Commander pods plus spectators for:

1. **Lobby Admin Decklist Privacy** (`DecklistPrivacyMode` from `ef-commander-lobby`):
   `HostValidationOnly` (default), `RevealCommandersOnly`, and `FullOpenDecklists`.
2. **MTG Arena Smart Auto-Pass Priority Rotation** (`AutoPassPolicy` and
   `PriorityPassResolver` from `ef-commander-lobby`).
3. **Ante Escrow Hidden-Deal Per-Seat Redaction and `StarterDeckProtection` Status**
   (`ef-mtg-politics`).

---

## 1. Security Tier Matrix

All private components carry `#[require(SeatVisibilityFilter)]` (fail-closed
default `seat_mask = 0`) and register with
`replicate_filtered::<T, With<SeatVisibilityFilter>>()`. Spectators never carry
`ClientSeat`, so `SeatVisibilityFilter::is_visible` always returns `false` for
spectator and unauthenticated connections.

| Component | Tier | Visibility | Sensitive Data Gated |
| --- | --- | --- | --- |
| `PublicLobbyDeckPrivacyStatus` | Tier 1 | All seats + spectators | Validation bool, error count, card count only (zero card names) |
| `PublicRevealedCommanders` | Tier 1 | All seats + spectators | Spawned ONLY under `RevealCommandersOnly` (never `HostValidationOnly`) |
| `PublicOpenDecklist` | Tier 1 | All seats + spectators | Spawned ONLY under `FullOpenDecklists` |
| `PublicAutoPassStatus` | Tier 1 | All seats + spectators | Seat policy, auto-pass flag, stack revision |
| `PublicStarterDeckProtection` | Tier 1 | All seats + spectators | Boolean + protected counts only (never deck/card IDs) |
| `PublicEscrowDealSummary` | Tier 1 | All seats + spectators | Deal ID, enforcement label, referenced item count, revealed flag |
| `PrivateOwnerDecklist` | Tier 2 | `SeatVisibilityFilter::owner_only(seat)` | Full decklist cards, commander names, diagnostic messages |
| `PrivateHiddenDealTerms` | Tier 2 | `SeatVisibilityFilter::alliance(participants)` | Secret treaty summary, promised card IDs, raw gem lot IDs |

Existing `CommanderRepliconProtocolPlugin` wire protocol hashes remain untouched;
the extension exposes `PrivacyAutoPassAnteProtocolPlugin`,
`PrivacyAutoPassAnteSyncPlugin`, `build_privacy_sync_server_app`, and
`build_privacy_sync_client_app`.

---

## 2. Raw Wire-Byte Canary Audit Results

Tests run headless Bevy `0.20.1` + `bevy_replicon 0.45.11` with 4 authorized
player seats (`SEAT_0..SEAT_3`) and 1 `SpectatorClient`, draining raw outbound
`ServerMessages` byte buffers via `ServerWireCapture` and auditing every
`(viewer, canary)` pair with `audit_wire_matrix`.

| Test Scenario | Unauthorized Pairs Checked | Authorized Hits Verified | Wire Bytes Scanned | Leaked Bytes | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| `host_validation_only_leaks_zero_decklist_or_commander_bytes_on_wire` | `48` | `12` | `598` | `0` | `PASS` |
| `reveal_commanders_only_exposes_commanders_but_hides_decklist_cards` | `4` | `1` | Checked | `0` | `PASS` |
| `full_open_decklists_exposes_decklist_to_all_viewers` | `0` | `5` (all viewers) | Checked | N/A | `PASS` |
| `ante_escrow_hidden_deal_never_leaks_to_non_parties_and_syncs_starter_protection` | `8` | `2` | `270` | `0` | `PASS` |
| `autopass_priority_replication_preserves_legal_windows_in_apnap_order` | N/A | APNAP + stack interrupt | Synced | N/A | `PASS` |
| `formal_wire_privacy_models_hold_exhaustively` | Exhaustive grid | All valid combos | Pure model | `0` | `PASS` |

Verified invariants:
- Under `HostValidationOnly`, **0 bytes** of any opponent commander, decklist card,
  or validation diagnostic string appear on non-owner or spectator wire streams.
- Under `RevealCommandersOnly`, commanders replicate to all 4 seats + spectator
  while hidden 99-card decklist contents remain strictly owner-only.
- Under `AutoPassPolicy::SmartAutoPassNoLegalMoves` and `YieldUntilEndOfTurn`,
  seats with zero legal plays auto-pass in APNAP order, seats with legal actions
  retain priority, and pushing a new stack item interrupts yielded seats cleanly.
- Under `AnteEscrowSession` hidden deals, **0 bytes** of secret treaty summaries,
  promised card/gem IDs, or starter-deck IDs leak to non-participating seats or
  spectators.

---

## 3. Zero-Escape Kani Proof Harnesses

Two `#[cfg(kani)]` harnesses in
[`privacy_autopass_ante_sync.rs`](../../crates/ef-replicon-commander-sync/src/privacy_autopass_ante_sync.rs)
(`PRIVACY_AUTOPASS_ANTE_KANI_HARNESS_COUNT = 2`, zero assumption escapes):

1. `proof_decklist_wire_projection_never_leaks_hidden_cards` - proves
   `can_wire_expose_decklist_card` never grants hidden decklist visibility to
   non-owners or spectators under `HostValidationOnly` or `RevealCommandersOnly`.
2. `proof_hidden_deal_wire_projection_never_leaks_to_non_parties` - proves
   `can_wire_expose_deal_terms` never grants unrevealed deal access to
   non-participating seats or spectators across all 256 raw bitmasks.

---

## 4. Offline Verification

```bash
export CARGO_BUILD_JOBS=2
cargo metadata --offline --locked --no-deps --format-version 1 > /dev/null
cargo fmt -p ef-replicon-commander-sync -- --check
cargo clippy --offline -j 2 -p ef-replicon-commander-sync --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-replicon-commander-sync
cargo test --offline -j 2 -p ef-replicon-commander-sync -- --nocapture
python3 scripts/check_wall.py
```

Result: **45 passed, 0 failed, 0 ignored** (`33` `adversarial_zero_leak`,
`6` `g95_multiplayer_qa`, `6` `privacy_autopass_ante_sync_tests`),
`wasm32-unknown-unknown` clean, `clippy` 0 warnings, `check_wall.py` clean
(`2362` files, `0` violations), `Cargo.lock` internal dep lines only (zero new
`[[package]]` stanzas, zero external crate churn).
