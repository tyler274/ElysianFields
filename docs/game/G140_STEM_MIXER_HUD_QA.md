# G140 HOYO-MiX Stem Mixer HUD Gain, Mute/Solo, and ASCII Label QA

Integration QA suite added at
`crates/ef-stem-mixer-hud/tests/g140_stem_mixer_hud_qa_tests.rs` exercising
`ef-stem-mixer-hud` public APIs.

## Verified Invariants

1. **Gain Bounds & Pure-ASCII Labels**:
   - Verifies exact centi-dB bounds (`-6000..=600`), clamping on
     `i32::MIN`/`i32::MAX`, basis-point clamping (`0..=10_000`), and pure-ASCII
     output from `format_centi_db`, `CANONICAL_NARRATOR_NAME`,
     `CANONICAL_NARRATOR_FALLBACK_ID`, and all `showcase_stem_mixer_hud()`
     channel/gain labels.
2. **Mute/Solo Precedence & Channel-Index Guards**:
   - Confirms mute overrides solo, non-soloed channels silence cleanly, stray
     bits above `DEFAULT_STEM_CHANNEL_COUNT` are ignored, invalid channel
     counts/indices fail closed, and live `StemMixerHud` master-mute silences
     active solo channels.
3. **Speech Ducking, Instant Skip & Commercial Licensing Fallback**:
   - Verifies `ScenePhase::BossPhase2` instant `0 ms` skip transition, speech ducking
     lowers duckable stems (`Music`) without altering `Sfx`, `Commercial` mode
     substitutes cloned voices with `00613a3b-6460-4b4c-81df-13b06418310e`, and
     JSON round-trip preserves `snapshot().digest_hex`.
