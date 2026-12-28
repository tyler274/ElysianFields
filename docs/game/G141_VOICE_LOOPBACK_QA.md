# G141.82 Voice Loopback Endpoint Hardening Report

## Changes

- **`crates/ef-voice-emote-director/src/local_llm_persona.rs` (`is_loopback_endpoint_url`)**:
  - Made `localhost` matching ASCII case-insensitive (`host.eq_ignore_ascii_case("localhost")`).
  - Separated bracketed IPv6 host matching (`is_bracketed_ipv6 == true` accepts only `"::1"`) from unbracketed hosts (`"127.0.0.1"` or case-insensitive `"localhost"`).
  - Rejected non-digit port strings (`!port_str.bytes().all(|b| b.is_ascii_digit())`) before `parse::<u16>()`, blocking Rust's acceptance of signed port strings like `:+80` or `:+11434`.
- **`crates/ef-voice-emote-director/tests/g141_voice_loopback_qa.rs`** (`#![forbid(unsafe_code)]`, 3 tests): covers mixed-case `localhost`, valid IPv4/IPv6 loopback literals and ports, prefix/suffix spoofing (`localhost.evil.test`, `notlocalhost`, `evil.localhost`, `127.0.0.1.evil.test`), userinfo/backslash confusion (`@`, `\`), signed/empty/multi-colon/out-of-range ports, unbracketed/malformed IPv6, and non-HTTP(S) schemes.

## Verified URL Invariants

- Allowed schemes: lowercase `http://` and `https://` only.
- Allowed hosts: `127.0.0.1`, ASCII case-insensitive `localhost`, and bracketed `[::1]`.
- Authority delimiters: stops at `/`, `?`, or `#`; rejects empty authority and any `@` or `\`.
- Port validation: optional `:port` must be non-empty ASCII digits fitting in `u16` (`0..=65535`).

## Non-Blocking Notes

- Strict allowlist intentionally rejects uppercase schemes (`HTTP://`, `HTTPS://`), trailing FQDN dot (`localhost.`), non-`127.0.0.1` loopback addresses (`127.0.0.2`, decimal/short-form `127.1`), and expanded IPv6 forms (`[0:0:0:0:0:0:0:1]`).
- Port `0` parses as a valid `u16`; no runtime consumer binds port `0` directly.
- Existing `generate_banter_cue` additionally guards `endpoint_url` with `is_printable_ascii`.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-voice-emote-director -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-voice-emote-director --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-voice-emote-director --lib --tests`: PASS (`74/74`: lib `0`, `bevy_plugin_tests` `0`, `dynamic_narrator_tests` `8`, `emote_cooldown_and_commercial_voice_bounds_tests` `3`, `g140_voice_emote_director_audit_tests` `3`, `g140_voice_emote_director_qa_tests` `5`, `g141_voice_emote_qa` `4`, `g141_voice_loopback_qa` `3`, `local_llm_persona_tests` `7`, `narrator_events_tests` `6`, `voice_emote_director_tests` `30`, `weather_and_commercial_cues_tests` `5`)
- `python3 scripts/check_wall.py`: PASS (`3616 file(s) scanned, 0 violations`)
