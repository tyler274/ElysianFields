# G144 TCP Net, Multiplayer Pod Server, and Extended QA Corpus Audit

Scope: deep offline audit and targeted fixes across three crates:

- `crates/ef-commander-tcp-net`
- `crates/ef-multiplayer-pod-server`
- `crates/ef-qa-corpus-extended`

## Production Fix

- `crates/ef-commander-tcp-net/src/codec.rs` (`is_forbidden_display_char`):
  - Extended forbidden Unicode invisible/format character coverage to include `\u{00AD}` (soft hyphen), `\u{061C}` (Arabic letter mark), `\u{180E}` (Mongolian vowel separator), and `\u{2060}..=\u{2065}` (word joiner and invisible math operators), preventing spoofing in TCP player names and deck IDs validated by `validate_display_text`.

## Audit-Clean Crates

- `crates/ef-multiplayer-pod-server`: zero blocking production defects found. `ct_eq_bytes` performs length-safe constant-time comparison; `validate_pod_command_scope` rejects zero/cross-pod/duplicate-seat/unknown-seat/bad-token envelopes; `redact_pod_seat_snapshot` fails closed on cross-pod views and keeps hands and library top owner-only even under `FullOpenDecklists`; `PodReplayCursor` enforces a 64-slot anti-replay window with Kani proofs; `evaluate_four_seat_ante_consensus` fails closed unless all four seats opt in while keeping starter decks and learned designs protected.
- `crates/ef-qa-corpus-extended`: zero blocking production defects found. `compute_release_readiness_scorecard` fails closed on empty/mismatched/duplicate/missing axes and zero-check axes; `check_token_wipe_conservation_u128_pure` evaluates conservation losslessly in `u128`; `run_extended_qa_soak` and `run_complex_board_state_qa_suite` are deterministic across repeated runs.

## Added QA Suites

All new integration test files use `#![forbid(unsafe_code)]`, pure ASCII, and zero forbidden test prefixes:

- `crates/ef-commander-tcp-net/tests/g144_tcp_codec_keepalive_qa.rs` (2 tests)
- `crates/ef-multiplayer-pod-server/tests/g144_pod_cross_isolation_qa.rs` (2 tests)
- `crates/ef-qa-corpus-extended/tests/g144_qa_corpus_extended_audit_qa.rs` (2 tests)

## Offline Verification Gates

Run under `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-tcp-net -p ef-multiplayer-pod-server -p ef-qa-corpus-extended -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-tcp-net -p ef-multiplayer-pod-server -p ef-qa-corpus-extended --all-targets -- -D warnings`: PASS (0 warnings, `11.73s`)
- `cargo test -j 2 --offline --locked -p ef-commander-tcp-net -p ef-multiplayer-pod-server -p ef-qa-corpus-extended --lib --tests`: PASS (`128/128`, build `2m 14s`)
  - `ef-commander-tcp-net`: `58/58` (`lib` 0, `cloud_run_keepalive_tests` 3, `g140_commander_tcp_net_audit_tests` 3, `g140_commander_tcp_net_qa_tests` 3, `g144_tcp_codec_keepalive_qa` 2, `g144_tcp_net_addr_frame_qa` 1, `g54_tcp_ruleset_tests` 1, `purple_team_security_tests` 6, `qa_net_chaos_playtest` 8, `tcp_pod_integration` 31)
  - `ef-multiplayer-pod-server`: `38/38` (`lib` 0, `g140_multiplayer_pod_server_audit_tests` 3, `g140_multiplayer_pod_server_qa_tests` 4, `g142_privacy_reconnect_qa` 3, `g143_multiplayer_pod_server_qa` 2, `g144_pod_cross_isolation_qa` 2, `g144_pod_server_endpoint_audit_qa` 1, `pod_isolation_and_replay_tests` 3, `pod_server_tests` 20)
  - `ef-qa-corpus-extended`: `32/32` (`lib` 0, `complex_board_state_qa_tests` 2, `extended_qa_soak` 16, `g140_qa_corpus_extended_audit_tests` 2, `g140_qa_corpus_extended_qa_tests` 3, `g141_qa_corpus_ext_qa` 3, `g141_token_wipe_u128_qa` 2, `g143_qa_corpus_extended_qa` 2, `g144_qa_corpus_extended_audit_qa` 2)
- `python3 scripts/check_wall.py`: PASS (`3967 file(s) scanned, 0 violations`)
