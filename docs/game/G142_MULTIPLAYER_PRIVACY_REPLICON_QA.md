# Wave G142 Multiplayer Privacy and Replicon Transport QA (`DAB-3001`)

Security and QA audit of `ef-multiplayer-pod-server` and
`ef-replicon-transport` on branch `feat/g142-multiplayer-privacy-replicon-qa`
(base `68ad3511`). Zero `Cargo.toml`, `Cargo.lock`, or production crate source
files were modified; no hidden-info leakage bugs were uncovered.

## New Test Suites

1. `crates/ef-multiplayer-pod-server/tests/g142_privacy_reconnect_qa.rs`
   (`#![forbid(unsafe_code)]`, 3 tests):
   - `pod_views_isolate_hands_libraries_facedown_exile_and_tokens`: verifies
     every seat view and registered spectator view omits opponent hands, all
     libraries, opponent face-down exile cards, and all resume tokens; confirms
     unregistered spectators fail closed (`SpectatorNotFound`).
   - `out_of_turn_forged_seat_and_bad_token_rejections_and_reconnect_recovery`:
     confirms non-active seat `PassPriority`/`EndTurn`/`Delta` return
     `NotActiveSeat` without changing `audit_digest` or `sync_checksum`, forged
     seat `9` fails closed, 1-char flipped resume token returns `InvalidToken`,
     and valid reconnect catch-up matches `sync_checksum` with zero opponent
     secret leaks.
   - `cross_pod_privacy_blocks_foreign_viewers_and_enforces_owner_visibility`:
     verifies `CrossPodRejected` even for host validators under
     `FullOpenDecklists`, owner-only visibility under `HostValidationOnly`, and
     length/byte sensitivity in `ct_eq_bytes`.

2. `crates/ef-replicon-transport/tests/g142_replicon_hidden_info_qa.rs`
   (`#![forbid(unsafe_code)]`, 3 tests):
   - `streaming_try_pop_envelope_validates_partial_order_and_corrupt_headers`:
     checks partial buffering (`Ok(None)`), FIFO draining of concatenated
     frames, bad magic, unsupported protocol version, oversized declared length,
     and 1-bit payload checksum failure.
   - `transport_stats_rolling_digest_is_deterministic_and_order_sensitive`:
     verifies determinism, order sensitivity, and sensitivity to every header
     field (`direction`, `seat_id`, `channel_id`, `seq`, `payload_len`).
   - `auth_policy_and_revocation_reject_forged_and_empty_tokens`: verifies
     empty/whitespace token rejection, empty `AuthPolicy::pre_shared([])` acting
     as fail-closed deny-all allowlist, duplicate `pre_shared` `BTreeSet`
     deduplication, cross-entity sender verification, and post-revocation
     rejection of both sender verification and reconnect tokens.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-multiplayer-pod-server -p ef-replicon-transport -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-multiplayer-pod-server -p ef-replicon-transport --all-targets -- -D warnings`: pass (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-multiplayer-pod-server -p ef-replicon-transport --lib --tests`: pass (**72/72**)
  - `ef-multiplayer-pod-server`: **33/33** (0 unit + 3 g140 audit + 4 g140 qa + 3 g142 privacy + 3 isolation + 20 pod_server)
  - `ef-replicon-transport`: **39/39** (0 unit + 4 g140 4p security + 3 g140 audit + 3 g141 qa + 3 g142 hidden info + 9 loopback_tcp + 2 bounds + 15 unit_transport)
- Clean-room scan and `python3 scripts/check_wall.py`: recorded at commit time.
