# G141.42 QA Report: Dedicated Server & Commander Lobby

## Scope

- Crates inspected and tested:
  - `crates/ef-commander-dedicated-server` (`tests/g141_dedicated_server_qa.rs`)
  - `crates/ef-commander-lobby` (`tests/g141_lobby_qa.rs`)
- Zero `Cargo.toml`, `Cargo.lock`, or runtime source edits.

## Verified Invariants

### `ef-commander-dedicated-server`

- **Rule-0 banlist hash determinism**: `compute_admission_banlist_hash` is order- and case-insensitive and distinguishes differing ban/unban sets.
- **Decklist visibility & per-seat projection isolation**: under `DecklistVisibility::Closed`, `can_expose_admission_decklist` and `project_seat_decklist_view` expose full deck names and lists only to the owning seat and `HostValidator`, redacting them for opposing seats and spectators; `Open` exposes them to all viewers.
- **Pod admission, Ante consensus & determinism**: `validate_pod_admission` enforces unique 4-seat bounds, Rule-0 banlist parity, unanimous Ante opt-in fail-closed (`starter_decks_at_risk == 0`, `learned_designs_at_risk == 0`), zero secret-canary leaks for spectators/opponents, and identical `digest_fnv1a64` across repeated evaluations.
- **Anti-replay & wire framing bounds**: `AntiReplaySeqWindow` rejects zero, duplicate, out-of-window jump, and stale sequence numbers across the `MAX_SEQ_WINDOW` sliding window; `decode_client_frame` enforces payload-size caps and FNV-1a frame checksum integrity.

### `ef-commander-lobby`

- **Host authority & visibility toggles**: `LobbyLaunchGuardState` restricts `set_visibility`, `mark_deck_validated`, `lock_ready_check`, and `verify_launch_ready` to `host_seat`, enforces `2..=4` seat bounds, locks visibility edits once ready check is locked, and produces deterministic `state_digest()` values.
- **4-seat Ante consensus handshake**: `evaluate_handshake_readiness` fails closed when any seat lacks Ante opt-in while `ante_enabled == true`, and produces deterministic `handshake_digest_hex`.
- **Hidden-zone isolation & delayed spectator buffer**: `redact_for_viewer` reveals `own_hand` strictly to the owning seat and never exposes `library_order` or `exile_face_down` to any viewer; `SpectatorFeed::new(u32::MAX)` bounds pre-allocation while preserving configured delay semantics.
- **Emote rate-limit & payload bounds**: `EmoteWheel` rejects blank and over-length custom emotes (`> MAX_CUSTOM_EMOTE_LEN`), enforces per-sender cooldown windows, and `simulate_commander_lobby_session` reproduces identically with verified redaction and delay gating.

## Gaps Observed

- **Resolved (`showcase_dedicated_server()` loopback determinism race)**:
  - Previously, `crates/ef-commander-dedicated-server/tests/g140_commander_dedicated_server_qa_tests.rs::anti_replay_seq_window_and_dedicated_server_showcase_determinism` failed on repeated loopback runs due to a `120 ms` sleep and unbarriered Mulligan/auto-yield timing (`replay_commands_recorded`: `24` vs `20` / `16`).
  - Fixed in `crates/ef-commander-dedicated-server/src/showcase.rs` using explicit zero-sleep protocol barriers: disable `auto_pass_no_moves` on both human seats before `start_match`, wait for host and both bots (`2`, `3`) to finish Mulligan before `guest_re` keeps hand, wait for `ActiveGame` priority on `host`, trigger `PassUntilEndStep`, and wait for priority to stop deterministically on the connected human guest seat before calling `request_replay()`.
  - Verified with 5/5 consecutive passes of `anti_replay_seq_window_and_dedicated_server_showcase_determinism` and 57/57 passing tests in `ef-commander-dedicated-server`.
- Zero failures in the G141.42 QA suites (`g141_dedicated_server_qa`: 4/4, `g141_lobby_qa`: 4/4).

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-commander-dedicated-server -p ef-commander-lobby -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-commander-dedicated-server -p ef-commander-lobby --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-commander-dedicated-server -p ef-commander-lobby --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 3 added files.
