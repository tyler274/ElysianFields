# G140.321 Audit and Fix: `ef-commander-lobby`

Pure-ASCII audit and hardening of `crates/ef-commander-lobby/src/` covering Rule-0 ban/unban precedence, `DecklistVisibility::Closed` redaction, seat caps, admin auth checks, reset safety, bounds/overflow, and pure-ASCII hygiene.

## Findings & Fixes

1. **Pure-ASCII & panic hygiene (PASS)**: Zero non-ASCII bytes, zero `unsafe`, zero `.unwrap()` / `.expect()` / `panic!` across all `crates/ef-commander-lobby/src/*.rs`.
2. **Fail-closed Rule-0 ban/allowlist precedence (FIXED)**:
   - `LobbyAdminPrivacyConfig::validate_deck_as_host` previously inserted every `custom_allowlist` entry into `effective_banlist.unbanned_cards` without checking `banlist.house_banned_cards`, contradicting the documented fail-closed precedence (`house_banned_cards` always overrides `custom_allowlist`).
   - Computed `house_norm` before building `effective_banlist` and skipped any `custom_allowlist` entry matching `house_norm` case-insensitively.
3. **Empty needle false positive in redaction check (FIXED)**:
   - `ProjectedDecklistView::exposes_card_name` previously evaluated `msg.to_ascii_lowercase().contains("") == true` for empty/whitespace needles.
   - Returned `false` immediately when `needle.is_empty()`.
4. **Stale `rule0_proposer` on leave (FIXED)**:
   - `CommanderRoom::leave` cleared `self.rule0_vetoed_by` when the vetoer departed, but left `self.rule0_proposer` pointing at a departed seat.
   - Cleared `self.rule0_proposer = None` when the proposer leaves.
5. **Note**: `CommanderRoom::event_log` grows monotonically over a room's lifetime to preserve full `events_since` catch-up packets; bounding it requires an explicit snapshot-floor truncation contract (left unchanged). Both `#[kani::proof]` harnesses remain untouched.

## Files Changed

- `crates/ef-commander-lobby/src/auto_pass_and_visibility.rs`: fail-closed `house_norm` filter before `unbanned_cards` insertion; empty needle guard in `exposes_card_name`.
- `crates/ef-commander-lobby/src/room.rs`: clear `rule0_proposer` on proposer departure in `leave`.
- `crates/ef-commander-lobby/tests/g140_commander_lobby_audit_tests.rs`: 3 focused regression tests.
- `docs/game/G140_COMMANDER_LOBBY_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-commander-lobby -- --check`: PASS
- `cargo clippy -j 2 -p ef-commander-lobby --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.41s)
- `cargo test -j 2 -p ef-commander-lobby --lib --test g140_commander_lobby_audit_tests --offline --locked`: PASS (3/3: lib 0, `g140_commander_lobby_audit_tests` 3/3 [0.00s])
- `python3 scripts/check_wall.py`: PASS (3265 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room diff scan: PASS
