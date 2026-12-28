# G143 Live Weather and Gem-Foil Tabletop ECS Wiring

## Scope
Wired the G142.23 pure-Rust weather/intaglio descriptors into the live Bevy `0.20.1`
tabletop runtime loop inside `crates/ef-bevy-table-3d` with zero `Cargo.toml` or
`Cargo.lock` changes.

## Changes
- `crates/ef-bevy-table-3d/src/weather_gem_bridge.rs`:
  - Added `TabletopWeatherGemState` (`Resource`) storing raw storm wetness, rain
    intensity, thunder delay, lightning flash, intaglio score/tier/reverse flags,
    `StellaronGemVariant`, `ldr_safe`, and `reduced_motion`, with `atmosphere_input`
    and `vfx_input` projections into `TabletopAtmosphereFxInput` and
    `ef_vfx_summon::WeatherGemVfxInput`.
  - Added `TabletopWeatherGemOutputs` (`Resource`) caching both bounded descriptors
    (`TabletopAtmosphereFxDescriptor` and `WeatherGemVfxDescriptor`), the effective
    reduced-motion flag, wrapped `[0.0, 1.0)` `rivulet_phase` and `puddle_ripple_phase`,
    and `tick_count`.
  - Added `sync_tabletop_weather_gem_fx` to sanitize `RuntimeTimeStep` and phase
    accumulators, merge explicit `state.reduced_motion` with the existing
    `ClarityTransitionState::transition_duration_secs <= 0.0` (or non-finite)
    reduced-motion convention, freeze animated phases under reduced motion, and
    recompute both descriptors deterministically every tick.
- `crates/ef-bevy-table-3d/src/plugin.rs`:
  - Registered `TabletopWeatherGemState` and `TabletopWeatherGemOutputs` as initialized
    resources in `Tabletop3dRuntimePlugin` and chained `sync_tabletop_weather_gem_fx`
    at the end of `Tabletop3dScheduleSet::Sync` (so outputs are current before both
    `Scene3d` and `PostSync` run).
- `crates/ef-bevy-table-3d/src/scene_3d.rs`:
  - Threaded optional `Res<TabletopWeatherGemOutputs>` into
    `animate_holo_prisms_and_towers` to additively apply clamped
    `arena_flash_emissive_rgb` to 3D prism emissives when not in
    `TacticalFlatOverlay`. Default `lightning_flash == 0.0` contributes exact zero.
- `crates/ef-bevy-table-3d/src/lib.rs`:
  - Re-exported `TabletopWeatherGemState`, `TabletopWeatherGemOutputs`, and
    `sync_tabletop_weather_gem_fx`.
- `crates/ef-bevy-table-3d/tests/g143_live_weather_gem_wiring_qa.rs`:
  - Added 3 headless Bevy ECS tests covering default resource initialization and
    phase wrap, reduced-motion freezing/capping from both `state.reduced_motion` and
    `ClarityTransitionState`, and non-finite input/dt/phase sanitization with clean
    recovery.
