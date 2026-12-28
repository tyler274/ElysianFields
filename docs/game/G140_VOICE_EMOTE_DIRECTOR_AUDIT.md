# G140 Audit Report: `ef-voice-emote-director`

## Scope

- Crate: `crates/ef-voice-emote-director`
- Branch: `feat/g140-voice-emote-director-audit`
- Source files scanned and audited:
  - `crates/ef-voice-emote-director/src/lib.rs`
  - `crates/ef-voice-emote-director/src/error.rs`
  - `crates/ef-voice-emote-director/src/showcase.rs`
  - `crates/ef-voice-emote-director/src/director.rs`
  - `crates/ef-voice-emote-director/src/dynamic_narrator.rs`
  - `crates/ef-voice-emote-director/src/emote_cooldown_and_commercial_voice_bounds.rs`
  - `crates/ef-voice-emote-director/src/weather_and_commercial_cues.rs`
  - `crates/ef-voice-emote-director/src/local_llm_persona.rs` (codec, loopback URL validator, banter pipeline)
  - `crates/ef-voice-emote-director/src/narrator_events.rs` (offline JSON parse & validation)
- Added regression test:
  - `crates/ef-voice-emote-director/tests/g140_voice_emote_director_audit_tests.rs`

## Baseline Posture

- Crate root enforces `#![forbid(unsafe_code)]`.
- All 12 `src/*.rs` files are pure ASCII, zero `HashMap`/`HashSet`/`SystemTime`/`Instant`/`std::fs`/`Command::new`, zero literal gated tokens, and zero proof escapes.
- All 4 zero-escape `#[cfg(kani)]` harnesses in `emote_cooldown_and_commercial_voice_bounds.rs` and `weather_and_commercial_cues.rs` remain intact.

## Findings and Remediations

1. **HIGH - Loopback URL authority bypasses (`src/local_llm_persona.rs`)**
   - `is_loopback_endpoint_url` accepted `http://127.0.0.1:80@evil.com/v1`, `http://[::1]@evil.com/v1`, `http://[::1]evil.com/v1`, backslash authority tricks, and invalid/empty/out-of-range ports.
   - **Fix**: Split authority on `/`, `?`, and `#`, reject `@` and `\`, require valid IPv6 bracket termination with optional `:port`, and validate `port.parse::<u16>()`. Added regression test `loopback_endpoint_url_blocks_userinfo_query_fragment_and_bad_ports`.

2. **HIGH - Unbounded offline JSON decode entry points (`src/director.rs`, `src/local_llm_persona.rs`, `src/narrator_events.rs`, `src/lib.rs`)**
   - `VoiceEmoteDirector::from_json`, `LocalLlmChatRequest::from_json`, `LocalLlmChatResponse::from_json`, `generate_banter_cue` wire payload decode, and `try_parse_local_llm_response` called `serde_json::from_str` without input size caps.
   - **Fix**: Added and re-exported `MAX_DIRECTOR_JSON_BYTES = 1024 * 1024` (1 MiB) and enforced it before decoding on all five sites. Added regression test `oversized_json_payloads_fail_closed_before_decoding`.

3. **HIGH - Raw byte spoiler matcher bypassed by zero-width/confusable obfuscations (`src/dynamic_narrator.rs`)**
   - `contains_spoiler_leak` only checked raw ASCII windows rather than delegating to the canonical normalizer.
   - **Fix**: Delegated `contains_spoiler_leak` to `ef_core::spoiler_norm::contains_gated_spoiler(text, SPOILER_BOOK_5A_INDEX - 1)` and removed the redundant fragment constants. Added regression test `contains_spoiler_leak_blocks_zero_width_and_separator_obfuscations`.

4. **MEDIUM - Counter and history overflow hardening (`src/director.rs`)**
   - Switched `DirectorCounters` increments (`total_events`, `total_played`, `total_preemptions`, `total_commercial_fallbacks`, `total_suppressed`) to `saturating_add(1)` and hardened `push_history` overflow subtraction with saturating math clamped to `self.history.len()`.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-voice-emote-director -- --check`
- `cargo clippy -j 2 -p ef-voice-emote-director --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-voice-emote-director --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room and pure-ASCII scan across all scoped source, test, and doc files.
