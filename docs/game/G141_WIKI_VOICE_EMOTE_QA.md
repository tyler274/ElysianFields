# Wave G141 Wiki Voice Catalog & Voice Emote Director QA

Targets: `crates/ef-wiki-voice-catalog` and `crates/ef-voice-emote-director` (branch `feat/g141-wiki-voice-emote-qa` off `496f9863`).
Scope: test-only and documentation additions (`#![forbid(unsafe_code)]`, zero `Cargo.toml`/`Cargo.lock` edits, zero runtime code changes).

## Added Test Suites

- `crates/ef-wiki-voice-catalog/tests/g141_wiki_voice_qa.rs` (3 tests)
  - `non_commercial_only_and_commercial_narrator_fallback_uuid_hold`: verifies `COMMERCIAL_FALLBACK_NARRATOR_UUID == "00613a3b-6460-4b4c-81df-13b06418310e"`; confirms `resolve_voice_for_profile` rejects unflagged `WikiCloned` entries, blank `design_prompt`, mismatched fallback UUID, and `Commercial` use of flagged clones; verifies `resolve_voice_with_commercial_fallback` routes to the canonical UUID; verifies `normalize_licensed_voice_entry` forces `non_commercial_only = true` for `.ogg` clips, populates default prompt and fallback UUID, scrubs Book 1-4B spoiler tokens (`concat!`), and passes `resolve_licensed_voice_route` (`16`-char hex digest) and `audit_catalog` checks.
  - `harvest_urls_keep_static_allowlisted_hosts_and_guard_inputs`: verifies all 4 `WikiFranchise` descriptors pin static HTTPS Fandom hosts (`honkai-star-rail.fandom.com`, `genshin-impact.fandom.com`, `zenless-zone-zero.fandom.com`, `wutheringwaves.fandom.com`); verifies injected userinfo `@`, loopback, metadata, and private IP tokens inside `character` are percent-encoded inside `page=` without altering URL authority; verifies offline default, `MIN_POLITE_DELAY_MS`, `MAX_PER_CHAR_LIMIT`, path traversal, control-char, and `build_ffmpeg_command` option-injection guards.
  - `sha256_deduplication_and_resolution_digests_are_deterministic`: verifies `sha256_hex`, `is_valid_sha256_hex`, `deduplicate_byte_payloads` grouping, and deterministic `resolve_licensed_voice_route` digest parity.

- `crates/ef-voice-emote-director/tests/g141_voice_emote_qa.rs` (4 tests)
  - `commercial_licensing_gate_and_fallback_uuid_across_all_personas`: verifies `FALLBACK_VOICE_ID == COMMERCIAL_NARRATOR_FALLBACK_UUID == "00613a3b-6460-4b4c-81df-13b06418310e"`, tests all 8 `PersonaId::all()` through `resolve_commercial_voice_route`, `is_commercial_route_verified`, and `resolve_voice_binding` across `Commercial` and `NonCommercial`, and verifies `EmoteRateLimiter` cooldown clamping (`[1_000, 60_000]` ms), sliding window cap (`MAX_EMOTES_PER_WINDOW == 3`), window rollover, seat mute, and global mute.
  - `ssrf_loopback_endpoint_guard_blocks_userinfo_private_ips_and_schemes`: verifies `is_loopback_endpoint_url` allows `http`/`https` loopback (`127.0.0.1`, `localhost`, `[::1]`) and blocks userinfo `@`, backslash tricks, RFC1918 private IPs (`10.0.0.1`, `172.16.0.1`, `192.168.1.1`), cloud metadata (`169.254.169.254`), `0.0.0.0`, subdomain spoofing, non-HTTP(S) schemes (`file://`, `ftp://`, `gopher://`), and out-of-range ports; confirms `generate_banter_cue` fails closed to offline fallback on unsafe `endpoint_url`.
  - `chapter_spoiler_firewall_and_weather_thunder_bounds`: verifies `contains_gated_alias`, `detect_chapter_spoilers`, `redact_chapter_spoilers`, and `scrub_spoiler_pure_ascii` across chapters `< 500` vs `>= 500` using `concat!` (plain and zero-width split); verifies `clamp_audio_duck_db`, `apply_music_intensity_delta`, and `thunder_reaction_delay_ms >= thunder_propagation_delay_ms` up to `u32::MAX`.
  - `director_emote_limiter_and_cue_bundle_digests_are_deterministic`: verifies `showcase_voice_emote_director()`, `EmoteRateLimiter::state_digest()`, `VoiceEmoteDirector` pure-ASCII JSON round-trip digest parity, and `build_weather_commercial_cue_bundle` (`digest_fnv1a`, 16-char `digest_hex`).

## Real Non-Blocking Gaps Observed

1. **`ef-wiki-voice-catalog` has no arbitrary `VoiceClipRecord::source_url` SSRF validator**:
   - Planned harvest URLs are safe by static host allowlist (`source_descriptor`) and query-component percent-encoding, and `build_ffmpeg_command` validates local paths only. Arbitrary `source_url` fields on imported `VoiceClipRecord` structs are not parsed for loopback, private IP, or userinfo `@`.
2. **`is_loopback_endpoint_url` is case-sensitive on `"localhost"`**:
   - Uppercase/mixed-case `"LOCALHOST"` returns `false` (fails closed, safe).

## Verification Results

Commands executed inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-wiki-voice-catalog -p ef-voice-emote-director -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-wiki-voice-catalog -p ef-voice-emote-director --all-targets -- -D warnings`: PASS (0 warnings, `0.38s`)
- `cargo test -j 2 --offline --locked -p ef-wiki-voice-catalog -p ef-voice-emote-director --lib --tests`: PASS (`95/95`)
  - `ef-wiki-voice-catalog`: `26/26` (`lib`: 0, `ef_wiki_voices` bin: 0, `g140_wiki_voice_catalog_audit_tests`: 3, `g140_wiki_voice_catalog_qa_tests`: 3, `g141_wiki_voice_qa`: 3, `hsr_manifest_audit_tests`: 7, `voice_licensing_and_fallback_tests`: 2, `wiki_voice_catalog_tests`: 8)
  - `ef-voice-emote-director`: `69/69` (`lib`: 0, `bevy_plugin_tests`: 0, `dynamic_narrator_tests`: 8, `emote_cooldown_and_commercial_voice_bounds_tests`: 3, `g140_voice_emote_director_audit_tests`: 3, `g140_voice_emote_director_qa_tests`: 5, `g141_voice_emote_qa`: 4, `local_llm_persona_tests`: 7, `narrator_events_tests`: 6, `voice_emote_director_tests`: 30, `weather_and_commercial_cues_tests`: 5)
