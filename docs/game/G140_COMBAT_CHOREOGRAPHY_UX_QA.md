# G140 Combat Choreography UX QA

Integration QA suite `crates/ef-combat-choreography-ux/tests/g140_combat_choreography_ux_qa_tests.rs`
validates three contracts strictly through the public API of `ef-combat-choreography-ux`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **Attack/block staging and illegal declaration guards**:
   Verifies structural rejections on unknown creatures, self-attacks, unknown defenders,
   own-creature blocking, and blocking with an attacker; confirms flying violations surface
   via `predict_combat_outcomes` and removing an attacker clears assigned blockers.
2. **Kinetic juice bounds, `ReducedMotion` accessibility, and `343 m/s` thunder sync**:
   Checks hit-stop frame caps (`<= 12` Standard, `<= 2` ReducedMotion), slash curve clamping
   inside `0..=10_000` BPS, exact `343 m/s` thunder delay and ceiling clamping, photosensitive
   flash luminance/cooldown caps, zeroed camera shake under `ReducedMotion`, and sidechain
   audio-ducking gain floor bounds. Note: this crate bounds hit-stop duration to `<= 2` frames
   and zeroes camera shake under `ReducedMotion`; instant `0 ms` animation skipping is handled
   by higher-level input/shell crates.
3. **CR 510 damage conservation and showcase determinism**:
   Checks ordered assignment conservation across Deathtouch, Trample, Lifelink, and
   Indestructible, fail-closed manual validation errors, blocker cap enforcement, Double
   Strike Commander-lethal splitting, and repeat determinism of `showcase_combat_choreography_ux()`.
