# G140.190 QA Report: `ef-voice-emote-director`

- **Ticket**: `DAB-2528` (`[G140.190]`)
- **Branch**: `feat/g140-voice-emote-director-qa` (local commit only; not pushed)
- **Base**: `687a2e8f701b23a53a8be0f8f8bff85c4ac11d00` (`ef-g63-unified` HEAD)
- **Owned Files**:
  - `crates/ef-voice-emote-director/tests/g140_voice_emote_director_qa_tests.rs`
  - `docs/game/G140_VOICE_EMOTE_DIRECTOR_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| Narrator persona routing & priority hierarchy | `narrator_persona_routing_and_priority_hierarchy` | All 8 `PersonaId` values round-trip via `from_index` (mod 8) and `from_speaker_id`, plus aliases (`aha`, `aeon_aha`, `aha_frame_narrator`, `march7th`, `danheng`). `route_dynamic_narration` enforces exact thresholds (`token_count >= 100_000`, `topdeck_out_bps < 800`, `commander_tax >= 6`) and priority order (`PvpveBetrayal > TokenExplosion100k > TopdeckMiracleUnder8Pct > CommanderTaxSpike > PersonaOverlay > StandardNarrator`). |
| Cooldown, rate window, mute & preemption bounds | `emote_rate_limiter_cooldown_window_and_mute_bounds` | `clamp_emote_cooldown_ms` clamps strictly to `1_000..=60_000` ms (`0` -> `1_000`, `u64::MAX` -> `60_000`). `can_emit_emote_pure` enforces precedence (`GlobalMuteActive > SenderMuted > OnCooldown > RateWindowExceeded`). `EmoteRateLimiter` isolates all 4 seats, rejects out-of-bounds seats (`4`, `u8::MAX`), fails closed on backward timestamps (`OnCooldown`), toggles seat mutes, and saturates `next_allowed_ms` at `u64::MAX`. `VoiceEmoteDirector` handles `ActiveCuePriority` suppression, higher-priority preemption, `NoEligibleCue`, and monotonic `tick()` recovery to `BPS_SCALE` unity BGM gain. |
| Commercial narrator fallback UUID gating | `commercial_narrator_fallback_uuid_enforced_across_all_paths` | Verifies `FALLBACK_VOICE_ID == COMMERCIAL_NARRATOR_FALLBACK_UUID == "00613a3b-6460-4b4c-81df-13b06418310e"` across `canonical_voice_cues().resolve_for_profile`, `resolve_commercial_voice_route` (all 8 personas x `is_clone` in `{false, true}`), `is_commercial_route_verified`, `resolve_voice_binding`, `generate_banter_cue` (offline fallback and non-loopback endpoint fail-closed), `schedule_weather_banter_cue`, `schedule_lapidary_fanfare_cue`, and `route_table_event_cue`. |
| Speaker display-name capitalization & spoiler safety | `speaker_display_name_capitalization_and_spoiler_safety` | Verifies `"As <DisplayName> puts it:"` capitalization across both `route_dynamic_narration` and `resolve_local_llm_cue_or_fallback` for known personas (`stelle`, `STELLE`, `dan_heng`, `march_7th`, `aventurine`, `herta`, `kafka`, `firefly`) and unknown snake-case/whitespace IDs (`silver_wolf`, `topaz_and_numby`, `  jing_yuan  `, `dr_ratio`). Verifies runtime-constructed Book 5A gated spoiler tokens fail closed to `aha_narrator` without leaking and scrub cleanly before `BOOK_5A_SPOILER_GATE_CHAPTER`. |
| Deterministic digests & snapshot round-trip | `deterministic_digests_and_snapshot_round_trip` | Verifies `VoiceEmoteDirector::state_digest()` determinism, sensitivity to seed and `DistributionProfile`, JSON snapshot round-trip, `InvalidSnapshot` rejection when `target_gain_bps > BPS_SCALE`, `validate_config` bound errors, `EmoteRateLimiter::state_digest()` determinism/JSON round-trip/mute sensitivity, `showcase_voice_emote_director()` dual-profile digest stability, and `build_weather_commercial_cue_bundle` digest determinism/profile sensitivity. |

## Observed Cross-Module Behavior

- When `speaker_id.trim()` is `"aha_narrator"` under `DistributionProfile::Commercial`, both `route_dynamic_narration` (`src/dynamic_narrator.rs`) and `resolve_local_llm_cue_or_fallback` (`src/narrator_events.rs`) keep `fallback_applied == false`, bind `FALLBACK_VOICE_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`), omit the `.commercial_fallback` cue ID suffix, and preserve the unwrapped line (fixed in `feat/g140-fix-aha-self-wrap`).
- `VoiceEmoteDirector::from_snapshot_with_catalog` recovers `last_global_priority` from the bounded `history` ring; if `history` fills entirely with suppressions, `last_global_priority` becomes `None`.
- `VoiceEmoteDirector::dispatch_internal` tracks per-speaker cooldown under `chosen_raw.speaker_id` even when `Commercial` fallback rewrites the emitted cue to `aha_narrator`.

## Offline Gate Results

- `cargo fmt -p ef-voice-emote-director -- --check`: PASS
- `cargo clippy -j 2 -p ef-voice-emote-director --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-voice-emote-director --offline --locked`: PASS
- `cargo test -j 2 -p ef-voice-emote-director --offline --locked`: PASS (64/64 tests: `lib` 0, `bevy_plugin_tests` 0, `dynamic_narrator_tests` 8, `emote_cooldown_and_commercial_voice_bounds_tests` 3, `g140_voice_emote_director_qa_tests` 5, `local_llm_persona_tests` 7, `narrator_events_tests` 6, `voice_emote_director_tests` 30, `weather_and_commercial_cues_tests` 5, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3168 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
