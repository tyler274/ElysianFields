# VFX Summon Particle Budget and LOD Bounds

Pure-integer, zero-Bevy, `wasm32`-clean particle budget and LOD distance-culling invariants for `crates/ef-vfx-summon/src/particle_budget_and_lod_bounds.rs`.

## Invariants

- **Quality tier ceilings**: `Low` (`256`), `Medium` (`1024`), `High` (`2048`), `Ultra` (`4096`), with per-burst hard cap `MAX_SINGLE_BURST_PARTICLES` (`512`).
- **Distance LOD bands**: `Near` (`<= 8000 mm`, `10000 bps`), `Mid` (`<= 20000 mm`, `5000 bps`), `Far` (`<= 45000 mm`, `2500 bps`), and `Culled` (`> 45000 mm`, `0 bps`).
- **SummonPhase reuse**: `summon_phase_particle_weight_bps` scales bursts deterministically by `SummonPhase` (`Completed` culls to `0`).
- **Active cap and accounting conservation**: `allocate_particles_pure` and `retire_particles_pure` enforce `active <= cap`, `granted + dropped == requested`, and `active + total_retired == total_granted`.
- **Fail-closed guards**: zero custom cap returns `ZeroBudgetCap`, zero burst request returns `ZeroBurstRequest`, and non-culled allocation on full pool returns `BudgetExhausted`.
- **Tier downgrade trimming**: `set_tier` trims excess active particles into `total_retired` so conservation holds immediately.

## Proof Harnesses

- `kani_particle_allocation_and_retirement_invariants` (unconditional, zero assumption escapes)
- `kani_lod_culling_and_burst_clamp_bounds` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-vfx-summon -- --check`
- `cargo clippy -j 2 -p ef-vfx-summon --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-vfx-summon --offline --locked`
- `cargo test -j 2 -p ef-vfx-summon --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
