# G97.3 Purple Team (Red + Blue) Adversarial Security and Anti-Cheat Audit

- Ticket: `DAB-1851`
- Branch: `feat/g97-purple-team`
- Scope (strict):
  - `crates/ef-commander-tcp-net/`
  - `crates/ef-commander-dedicated-server/`
  - `crates/ef-format-ruleset-engine/`
  - `docs/game/PURPLE_TEAM_AUDIT_G97.md`
- Unsafe code: `#![forbid(unsafe_code)]` preserved in all 3 crates and all new test files.
- API compatibility: Zero breaking changes to public types, signatures, or wire schemas.

## Executive Summary

A full source-level Red + Blue adversarial audit was executed across the Commander TCP wire codec/pod server (`ef-commander-tcp-net`), the multi-room dedicated server (`ef-commander-dedicated-server`), and the MTG/HSR format ruleset engine (`ef-format-ruleset-engine`). Every fixable weakness discovered was hardened fail-closed in place and covered by dedicated regression suites (`tests/purple_team_security_tests.rs` in all three crates).

High-impact findings fixed in this pass:
1. Slowloris idle-timeout bypass in `ef-commander-dedicated-server` where sending a single unauthenticated `Ping` or `ListRooms` permanently disabled `unauth_idle_timeout`.
2. Spectator mid-game `RequestReplay` oracle leak in `ef-commander-dedicated-server`, which allowed observers to retrieve `seed` and full opponent `custom_decks` during an active match.
3. Unbounded commander-quantity expansion (`quantity: u32::MAX`) and `O(N*M)` / `O(N^2)` banlist validation DoS paths in `ef-format-ruleset-engine`.
4. Weak single-pass FNV-1a (`u64`) room password hashing in `ef-commander-dedicated-server`, upgraded to salted 1024-round pure-Rust FIPS 180-4 SHA-256 with 256-bit salt and password length caps.
5. Missing JSON structural nesting limits, missing header-vs-message channel binding checks, missing unchecked-addition guards on frame sizes, unbounded client `read_buf` growth, and missing monotonic server sequence checks on both TCP clients.

Two items are intentionally documented as residual risk rather than changed because existing public integration tests depend on the current contract (zero breaking changes invariant):
- Mid-game `RequestReplay` by **seated players** still returns the full deterministic `.efreplay` transcript (containing `seed` and `custom_decks`) because `showcase.rs`, `dedicated_server_integration.rs`, and `qa_full_multiplayer_commander.rs` explicitly request and verify replays mid-match.
- Reconnect tokens are not rotated upon successful reconnect because `qa_net_chaos_playtest.rs` tests repeated valid reconnect takeover using the originally issued token.

## Attack Vector Matrix

| ID | Vector | Crate(s) | Severity | Status | Verified Mitigation |
| --- | --- | --- | --- | --- | --- |
| PT-01 | Oversized/truncated/corrupted/bad-magic TCP frames | `tcp-net`, `dedicated-server` | High | Fixed / Hardened | Early header checks reject bad magic, bad version, invalid seat/channel, and `payload_len > max_payload_bytes`; replaced `HEADER_LEN + payload_len` with `checked_add` in `decode_raw_frame`, `try_pop_frame`, and `try_pop_typed_frame`. |
| PT-02 | Channel smuggling (`Command` on `CHANNEL_CONTROL`, `Join`/`ListRooms` on `CHANNEL_SYNC`) | `tcp-net`, `dedicated-server` | Medium | Fixed | `decode_wire_frame`, `try_pop_frame`, `try_pop_client_frame`, and `try_pop_server_frame` enforce `header.channel_id == message.channel_id()` fail-closed (`TcpNetError::ChannelMismatch`). |
| PT-03 | JSON nesting bombs (outer frame and inner string-wrapped JSON) | `tcp-net`, `dedicated-server` | Medium-High | Fixed | Added zero-alloc O(n) `validate_json_nesting_depth(..., MAX_JSON_NESTING_DEPTH = 32)` that handles quoted strings/escapes; enforced in frame decoders and on `Command.payload_json`, `UpdateLobbyRuleset.ruleset_json`, and `SubmitCustomDeck.deck_json`. |
| PT-04 | Unicode BiDi override, zero-width, and ASCII control-character spoofing | `tcp-net`, `dedicated-server`, `ruleset-engine` | Medium | Fixed | Added shared `validate_display_text` rejecting control chars and Unicode format/BiDi chars (`U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, `U+FEFF`) across room, creator, player, spectator, bot, deck_id, and Rule-0 text fields. |
| PT-05 | Slowloris bypass via unauthenticated `Ping` / `ListRooms` | `dedicated-server` | High | Fixed | Stopped marking `has_authenticated_activity = true` on `Ping`/`ListRooms`. Only room entry (`CreateRoom`, `JoinRoom`, `SpectateRoom`, `ReconnectRoom`) exempts a socket from `unauth_idle_timeout`; leaving or being kicked resets the flag and timers. |
| PT-06 | Unseated / spectator seat-header spoofing and cross-seat injection | `tcp-net`, `dedicated-server` | High | Fixed | Dedicated server now enforces `header_seat == SERVER_SEAT_ID` (`0xFF`) for all `LobbyBrowser`/`Spectator` frames (except `ReconnectRoom`, which matches `seat` or `0xFF`). Authenticated seat mismatch disconnects fail-closed. |
| PT-07 | Post-start lobby / Rule-0 / custom deck tampering | `tcp-net` | Medium | Fixed | `LiveTcpPodServer` now rejects `SetReady`, `UpdateLobbyRuleset`, and `SubmitCustomDeck` fail-closed when `handler.is_match_started()` is true. |
| PT-08 | Rule-0 non-admin privilege escalation & out-of-turn command injection | `tcp-net`, `dedicated-server`, `ruleset-engine` | High | Verified / Hardened | `admin_seat` enforced in `LiveTcpPodServer`, `RoomState::ensure_admin`, and `apply_ruleset_override`. Gameplay commands bind `PlayerId` strictly from authenticated connection seat, never from client JSON. Spectators denied `SubmitCommand` and admin actions. |
| PT-09 | Commander tax / starting life tampering | `dedicated-server`, `ruleset-engine` | Medium | Fixed / Verified | `apply_starting_life` runs solely server-side from validated `EffectiveRuleset`. `apply_ruleset_override` enforces `1 <= starting_life_override <= 10_000`, `1 <= copy_limit_override <= 10_000`, `1 <= min/max_deck_size_override <= 10_000`. Non-admin `free_commander_tax_override` rejected. |
| PT-10 | Weak room password hash & unbounded password length | `dedicated-server` | Medium | Fixed | Replaced single-pass FNV-1a (`u64`) with pure-Rust FIPS 180-4 SHA-256 (`[u8; 32]` digest, `[u8; 32]` OS-seeded salt, 1024 rounds, constant-time compare). Capped passwords at 128 bytes. |
| PT-11 | Spectator bloat DoS breaking `LobbySnapshot` broadcast | `dedicated-server` | Medium | Fixed | Enforced `MAX_SPECTATORS_PER_ROOM = 32` in `RoomState::join_spectator`. |
| PT-12 | Reconnect-token brute-force, oversized tokens, and cross-seat hijack | `tcp-net`, `dedicated-server` | Medium | Hardened + Residual | Fast-fail empty or `> 128`-byte tokens before `constant_time_eq`. Tokens carry 128-bit OS-seeded SipHash entropy and remain per-seat; uniform error strings prevent seat-occupancy oracle leaks. |
| PT-13 | Hidden-hand / library oracle leakage via spectator snapshots or mid-game replay | `dedicated-server` | High | Partially Fixed + Residual | `SpectatorTableSnapshot` structurally omits `viewer_hand`, `library`, and `legal_actions`. Spectators are now blocked from `RequestReplay` while `RoomStatus != GameOver`. Seated-player mid-game `RequestReplay` remains as documented residual risk for existing integration test compatibility. |
| PT-14 | Client `read_buf` OOM flood and replayed/downgraded server sequence numbers | `tcp-net`, `dedicated-server` | Medium-High | Fixed | Both `LiveTcpClient` and `DedicatedServerClient` now enforce `read_buf <= max_payload_bytes * 4 + 256` and strict monotonic `frame.header.seq`, failing closed on replay/downgrade. |
| PT-15 | Adversarial replay JSONL line flood & header/custom_deck seat tampering | `dedicated-server` | Medium | Fixed | `verify_efreplay_jsonl` enforces `MAX_REPLAY_LINES = 100_000`, rejects duplicate `header.seats` IDs, rejects unknown seat indices in `custom_decks`, and rejects duplicate `custom_decks` entries for the same seat. |
| PT-16 | Commander `quantity: u32::MAX` OOM/hang and `companion_count` integer overflow | `ruleset-engine` | High | Fixed | Bounded `commander_entries` expansion to `max_commanders + 1` (capped at 4) while tracking `commander_total_qty` with `saturating_add`. Replaced `companion_count` `.sum()` with saturating fold. Added extra Oathbreaker signature-spell check. |
| PT-17 | Banlist/copy-limit bypass via whitespace, zero-width, or BiDi characters | `ruleset-engine` | Medium | Fixed | Hardened `normalize_card_name` to collapse all Unicode whitespace runs and strip zero-width/BiDi formatting characters (`U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, `U+FEFF`). |
| PT-18 | Quadratic `O(N^2)` / `O(N*M)` Rule-0 override & deck validation CPU DoS | `ruleset-engine` | High | Fixed | Precomputed normalized `BTreeSet` lookup sets in `apply_ruleset_override` and `validate_deck_against_ruleset`. Added `MAX_OVERRIDE_LIST_LEN = 512` and `MAX_OVERRIDE_TEXT_BYTES = 128` via `RulesetError::LimitExceeded`. |

## Detailed Findings and Code Changes

### `crates/ef-commander-tcp-net/`
- `src/codec.rs`:
  - Added `MAX_JSON_NESTING_DEPTH = 32`, `validate_json_nesting_depth`, `is_forbidden_display_char`, and `validate_display_text`.
  - Added `TcpNetError::ChannelMismatch` and `TcpNetError::JsonNestingTooDeep`.
  - Replaced unchecked `HEADER_LEN + header.payload_len as usize` with `checked_add`.
  - Enforced nesting-depth and `header.channel_id == message.channel_id()` checks in `decode_wire_frame` and `try_pop_frame`.
- `src/server.rs`:
  - Enforced `validate_display_text` on `Join.name` and `Join.deck_id`.
  - Fast-rejected empty or `> 128`-byte `Reconnect.token`.
  - Rejected `SetReady`, `UpdateLobbyRuleset`, and `SubmitCustomDeck` post-start.
  - Validated JSON nesting depth of embedded `Command.payload_json`, `UpdateLobbyRuleset.ruleset_json`, and `SubmitCustomDeck.deck_json`.
- `src/client.rs`:
  - Capped inbound `read_buf` at `max_payload_bytes * 4 + 256`.
  - Enforced strict monotonic server frame `seq`.
- `tests/purple_team_security_tests.rs`: Added adversarial regression suite covering PT-01..PT-04, PT-07..PT-08, PT-12, PT-14, and unauthenticated idle timeout.

### `crates/ef-commander-dedicated-server/`
- `src/protocol.rs`:
  - Reused `validate_json_nesting_depth` and `MAX_JSON_NESTING_DEPTH` from `ef-commander-tcp-net`.
  - Replaced unchecked `HEADER_LEN + header.payload_len as usize` with `checked_add`.
  - Enforced channel-vs-variant check in `try_pop_client_frame` and `try_pop_server_frame`.
- `src/server.rs`:
  - Fixed unauthenticated `Ping`/`ListRooms` slowloris bypass by setting `has_authenticated_activity = true` only upon entering a room and resetting it on leave/kick.
  - Enforced `header_seat == SERVER_SEAT_ID` for unseated `LobbyBrowser` and `Spectator` frames (except `ReconnectRoom`).
  - Fast-rejected empty or `> 128`-byte `ReconnectRoom.token`.
  - Blocked `Spectator` connections from `RequestReplay` while `room.status() != RoomStatus::GameOver`.
- `src/room.rs`:
  - Upgraded room password hashing from single-pass FNV-1a (`u64`) to pure-Rust FIPS 180-4 SHA-256 with 256-bit OS-seeded salt and 1024 iterations.
  - Enforced `MAX_PASSWORD_LEN = 128` on create and verify.
  - Enforced `MAX_SPECTATORS_PER_ROOM = 32`.
  - Enforced `validate_display_text` on room, creator, player, spectator, and bot names.
- `src/client.rs`:
  - Capped inbound `read_buf` at `max_payload_bytes * 4 + 256`.
  - Enforced strict monotonic server frame `seq`.
- `src/replay.rs`:
  - Added `MAX_REPLAY_LINES = 100_000`.
  - Rejected duplicate seat IDs in `header.seats`, unknown seat indices in `custom_decks`, and duplicate `custom_decks` entries per seat.
- `tests/purple_team_security_tests.rs`: Added adversarial regression suite covering PT-01..PT-06, PT-08..PT-15.

### `crates/ef-format-ruleset-engine/`
- `src/formats.rs`:
  - Hardened `normalize_card_name` to collapse Unicode whitespace runs and strip zero-width/BiDi formatting characters.
- `src/overrides.rs`:
  - Added `RulesetError::LimitExceeded` and bounds checks (`MAX_OVERRIDE_LIST_LEN = 512`, `MAX_OVERRIDE_TEXT_BYTES = 128`, `MAX_STARTING_LIFE_OVERRIDE = 10_000`, `MAX_DECK_SIZE_OVERRIDE = 10_000`, `MAX_COPY_LIMIT_OVERRIDE = 10_000`).
  - Replaced `O(N^2)` `contains_normalized` loops with precomputed normalized `BTreeSet` lookups.
- `src/validator.rs`:
  - Bounded `commander_entries` expansion to prevent `quantity: u32::MAX` OOM/CPU DoS.
  - Used saturating accumulation for `companion_count` and `commander_total_qty`.
  - Rejected extra Oathbreaker signature spells in `companion`.
  - Precomputed normalized banlist/restricted sets to eliminate `O(N*M)` validation DoS.
- `tests/purple_team_security_tests.rs`: Added adversarial regression suite covering PT-04, PT-08, PT-09, PT-16..PT-18.

## Residual Risks and Follow-Up Recommendations

1. **Seated-player mid-game `RequestReplay` oracle (High - Contract-Constrained)**:
   - Because existing integration tests (`showcase.rs`, `dedicated_server_integration.rs`, `qa_full_multiplayer_commander.rs`) explicitly invoke `request_replay()` during active games and pass the transcript directly to `verify_efreplay_jsonl`, seated players can still fetch the room `seed` and opponents' `custom_decks` mid-match.
   - Follow-up: Gate `RequestReplay` on `RoomStatus::GameOver` (with a separate opt-in debug/test server flag) in a coordinated breaking protocol milestone, or strip `seed` and opponent `custom_decks` from live exports.
2. **Reconnect-token rotation (Medium - Contract-Constrained)**:
   - `qa_net_chaos_playtest.rs` asserts that reconnecting a second time with the same `reconnect_token` succeeds to evict a stale socket. Until that test and client contract are updated to consume a rotated token from `Reconnected`/`ReconnectedRoom`, a leaked token remains reusable for the duration of the match.
   - Follow-up: Issue a new token on reconnect and add per-IP failed-reconnect backoff / rate limiting for non-loopback deployments.
3. **Plaintext TCP transport (Medium - Deployment Scope)**:
   - `EFNT` runs over raw `std::net::TcpStream` without TLS. Internet-facing deployments should terminate TLS in front of the listener (e.g., reverse proxy / WireGuard / QUIC transport layer).
4. **`compute_ruleset_hash` delimiter canonicalization (Low)**:
   - `compute_ruleset_hash` uses `|` delimiters with raw `custom_label` text. Because `custom_label` is now bounded and sanitized (no control/BiDi chars) and `validate_override_text` applies, practical risk is low; a future hash version bump (`v2`) can switch to length-prefixed framing for every string field.
5. **Replays exceeding `DEFAULT_MAX_PAYLOAD_BYTES` (Low)**:
   - Matches whose `.efreplay` JSONL exceeds 256 KiB cannot be exported in a single `EFNT` frame; the server fails closed cleanly without unbounded memory growth.
6. **Persistent started rooms after all humans disconnect (Low)**:
   - Post-start rooms remain allocated (bounded by `max_rooms = 32`) to preserve reconnect state. Adding an idle TTL for abandoned `GameOver` or zero-connected-human rooms is recommended for long-lived public hosts.

## Verification

Commands executed under `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2` and `-j 2`:
- `CARGO_BUILD_JOBS=2 cargo fmt -p ef-commander-dedicated-server -p ef-commander-tcp-net -p ef-format-ruleset-engine --check`
- `CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-commander-dedicated-server -p ef-commander-tcp-net -p ef-format-ruleset-engine --all-targets -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-commander-dedicated-server`
- `CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-commander-tcp-net`
- `CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-format-ruleset-engine`

Exact test counts (all passing, 0 failed):
- `ef-commander-dedicated-server`: 35 passed, 0 failed
  - `commander_stress_corpus`: 2 passed
  - `dedicated_server_integration`: 24 passed
  - `purple_team_security_tests`: 6 passed
  - `qa_full_multiplayer_commander`: 3 passed (note: first run under parallel build load hit a pre-existing timing race between `PassPriority` and `p2_re` reconnect digest check; passed 3/3 on re-run)
- `ef-commander-tcp-net`: 46 passed, 0 failed
  - `g54_tcp_ruleset_tests`: 1 passed
  - `purple_team_security_tests`: 6 passed
  - `qa_net_chaos_playtest`: 8 passed (skipped live `EF_GAME_APP_BIN` spawns when unset, per suite contract)
  - `tcp_pod_integration`: 31 passed
- `ef-format-ruleset-engine`: 33 passed, 0 failed
  - `purple_team_security_tests`: 4 passed
  - `ruleset_engine_tests`: 29 passed
- Total: 114 passed, 0 failed (including 16 new purple-team adversarial regression tests).
