# G140.200 QA Report: `ef-live-ai-director`

- **Ticket**: `DAB-2538` (`[G140.200]`)
- **Branch**: `feat/g140-live-ai-director-qa` (local commit only; not pushed)
- **Base**: `03140b87` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-live-ai-director/tests/g140_live_ai_director_qa_tests.rs`
  - `docs/game/G140_LIVE_AI_DIRECTOR_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| Prompt, config & latency budget bounds | `prompt_config_and_latency_budget_bounds` | `LocalLlmConfig::default()` is offline (`enabled: false`, `endpoint_url: None`). `validate()` rejects empty/non-ASCII `model_id`, `max_tokens == 0`, `timeout_ms == 0`, `temperature_bps > 10_000`, and non-loopback URLs while accepting `127.0.0.1`, `localhost`, and `[::1]`. `PersonaTurnPrompt::validate()` rejects blank/spoiler summaries. `PersonaDirective::validate()` enforces bracketed OmniVoice cues and `stem_intensity_hint <= 10_000`. `BanterBudgetGuard` enforces `cooldown_ticks`, monotonic ticks, `1..=240` line length, and `max_emits_per_pod`. |
| Persona routing & event promotion | `persona_routing_and_event_promotion` | All 10 `HsrPersonaId` entries have unique slugs, ASCII display names/TTS styles, and baseline intensities `<= 10_000`. `PersonaGameEvent::resolve_effective` promotes `StandardTurn` at exact boundaries (`outs_bps < 1_000`, `token_count >= 100_000`). All 50 persona x event deterministic directives validate cleanly. `LazyOddsCache` clamps capacity `1..=256`, evicts oldest entry, invalidates per-library/all, and `hypergeom_hit_bps_pure` satisfies exact zero/certainty endpoints. |
| Commercial narrator fallback UUID & spoiler privacy | `commercial_narrator_fallback_uuid_and_spoiler_privacy` | `DIRECTOR_COMMERCIAL_FALLBACK_UUID == "00613a3b-6460-4b4c-81df-13b06418310e"`. `score_public_threat_bps` strictly ignores hidden hand and private decklist threat terms when `decklists_visible == false` and clamps to `10_000`. `build_director_reaction_cue` unconditionally uses `DIRECTOR_COMMERCIAL_FALLBACK_UUID` under `Commercial` mode and scrubs gated Book 5A spoilers before `DIRECTOR_SPOILER_BOOK_5A_INDEX`. `BanterBudgetGuard::try_emit` reroutes `voice_non_commercial_only == true` under `Commercial` to the fallback UUID while preserving cleared commercial UUIDs. |
| Offline fallback when local LLM absent/failing | `offline_fallback_when_local_llm_absent_or_failing` | Disabled config, invalid endpoint config, and invalid spoiler prompt return `build_deterministic_directive` with zero backend invocations. Backend `Timeout`, `Unavailable`, malformed JSON, non-ASCII JSON escape, and spoiler JSON fail closed to deterministic fallback (`used_fallback == true`). Valid backend output returns `used_fallback == false`. `DeterministicPersonaFallback` operates offline end-to-end. |
| Deterministic digests & showcase report | `deterministic_digests_and_showcase_report` | `build_director_reaction_cue` emits stable 16-hex FNV-1a `digest_u64`/`digest_hex` sensitive to weather changes. `director_thunder_reaction_timestamp_ms` stays `>= flash_ts_ms + propagation_ms` and saturates at `u64::MAX`. `run_live_ai_director_showcase()` is deterministic (`all_checks_passed == true`, 5 tiers, `nodes_expanded <= max_nodes_budget`). |

## Observed Behavior Notes (No `src/` Edits)

- `build_director_reaction_cue` (`src/weather_reactions_and_privacy.rs`) intentionally ignores `is_non_commercial_clone` under `DirectorDistributionMode::Commercial`, always routing to `DIRECTOR_COMMERCIAL_FALLBACK_UUID` (`commercial_fallback_used == true`). By contrast, `BanterBudgetGuard::try_emit` checks both `Commercial` mode and `req.voice_non_commercial_only`.
- `request_persona_directive` (`src/llm_persona.rs`) passes `config.timeout_ms` to the backend and fails closed on `Err(LlmBackendError::Timeout { .. })`, without wrapping the call in a wall-clock timer (keeping the crate `wasm32`-clean and `std::time`-free).
- `request_persona_directive` sets `used_fallback = false` for any valid JSON reply returned by a `LocalLlmBackend`, including `DeterministicPersonaFallback`.

## Offline Gate Results

- `cargo fmt -p ef-live-ai-director -- --check`: PASS
- `cargo clippy -j 2 -p ef-live-ai-director --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-live-ai-director --offline --locked`: PASS
- `cargo test -j 2 -p ef-live-ai-director --offline --locked`: PASS (37/37: `lib` 0, `g140_live_ai_director_qa_tests` 5, `lazy_odds_cache_and_banter_budget_tests` 2, `live_ai_director_tests` 18, `llm_persona_tests` 8, `weather_reactions_and_privacy_tests` 4, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3179 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
