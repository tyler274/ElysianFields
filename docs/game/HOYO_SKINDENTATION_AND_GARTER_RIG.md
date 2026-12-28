# HoYoverse PMX Skindentation & Garter Rig Audit

Pure-integer, zero-Bevy, `wasm32`-clean garter-belt anchor tension,
skindentation depth, dissipative jiggle-spring, and commercial
replacement-prompt parity auditing in
`crates/ef-hoyo-model-catalog/src/skindentation_and_garter_rig_audit.rs`.

## Guarantees

1. **Garter Anchor Tension & Skindentation Bounds**
   - `tension_bps` in `0..=10_000` (`0%..=100%`)
   - `skindentation_um` in `0..=4_500` (`0..=4.5 mm`)
   - `strap_width_um > 0`
   - Duplicate `anchor_id` rejection via deterministic `BTreeSet`.

2. **Dissipative Jiggle Spring Energy Bounds**
   - `stiffness_bps` in `0..=10_000`, `damping_bps` in `100..=10_000`,
     `max_energy_bps` in `0..=10_000`.
   - `step_damped_spring_energy_bps` guarantees non-increasing energy on every
     discrete tick with pure integer arithmetic.

3. **Commercial Replacement-Prompt Parity**
   - Reuses `crate::pmx_commercial_and_rig_flags::PmxDistributionProfile`.
   - Under `Commercial`, requires `has_replacement_prompt == true`,
     `replacement_prompt_len >= 12`, and `uses_original_ip_mesh == false`.

4. **Deterministic Audit Digest**
   - Sorts anchors and springs by ID in `BTreeMap` and hashes with
     `ef_core::digest::fnv1a_64` (zero new local hash helpers).

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_garter_tension_and_skindentation_bounds_exact` (zero assumption escapes)
- `proof_damped_spring_energy_never_increases` (zero assumption escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-hoyo-model-catalog -- --check`
- `cargo clippy -p ef-hoyo-model-catalog --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-hoyo-model-catalog --offline --locked`
- `cargo test -p ef-hoyo-model-catalog --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
