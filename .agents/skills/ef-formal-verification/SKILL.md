---
name: ef-formal-verification
description: Applies the mandatory 4-tool formal verification matrix (Loom, Verus, Kani, Lean 4) plus Miri to Elysian Fields headless rules, concurrency queues, physics solvers, rendering arenas, and hosiery shading math. Use when verifying invariants, writing proofs, running concurrency or UB checks, or gating critical crates before merge.
---

# Elysian Fields Formal Verification

Use this skill whenever implementing or auditing safety-critical code in Elysian Fields: rules evaluation, hidden-information redaction, lock-free queues, arena allocators, physics constraints, path-tracing resampling math, and anisotropic hosiery transmittance.

Every critical property must be matched to the strongest tool that can prove it **without weakening assumptions**. Testing finds bugs; formal verification rules out entire failure classes.

---

## 1. Mandatory 4-Tool Decision Matrix + Miri

Choose the verification tool from the property class -- never substitute a weaker check for a required proof.

| Tool (Pinned Target) | Proof Scope | What It Proves | Mandatory Game-Engine Targets | Non-Negotiable Rules |
| --- | --- | --- | --- | --- |
| **Loom** (`0.7`) | Exhaustive weak-memory interleavings | Absence of data races, lost wakeups, ABA bugs, and torn reads under C++20/Rust atomics | Asset streaming queues, render-thread/sim-thread SPSC/MPMC ring buffers, network packet handoff, parallel XPBD/physics worker pools | Model every `Acquire`/`Release`/`AcqRel`/`SeqCst`/`Relaxed` ordering under `#[cfg(loom)]`; never swap in `SeqCst` just to pass Loom |
| **Verus** | Unbounded inductive proofs (`forall N`) | Conservation laws, bounds safety, and state-machine invariants across arbitrary input sizes and frame counts | BLAS/TLAS scratch and instance arena conservation, card-zone object conservation (no duplicated or vanished `ObjectId`), Commander damage monotonicity and `>= 21` lethal invariants, `SimulationArenaBudget` upper bounds | Explicit loop invariants and `decreases` clauses; zero unproved `admit()` or `assume()` axioms on reachable paths |
| **Kani** (`0.68.0`) | Bounded bit-exact model checking over compiled Rust | Absence of panics, integer overflow, out-of-bounds indexing, `NaN`/`Inf` propagation, and bit-exact contract violations | CR rule parser (`ef-mtg-cr`), XPBD zero-NaN constraint projection (`ef-cloth-hair-sim`), Beer–Lambert hosiery transmittance monotonicity (`[0, 1]` + edge clamping), mana solver overflow (`ef-mtg-rules`), fog-of-war packet redaction bounds (`ef-mtg-politics`, `ef-net-commander`) | **Zero `kani::assume`!** Use total input sanitization, constructive generators, or bounded types instead of assuming invariants away |
| **Lean 4** (`4.35.0`) | Mechanized mathematical proofs | Continuous real-analysis theorems, unbiasedness, variance bounds, and spectral band-limiting guarantees | Beer–Lambert optical transmittance monotonicity (`∂T/∂λ_area >= 0`, `∂T/∂cos θ_v >= 0`), ReSTIR DI/GI/PT unbiasedness and MIS weight normalization conditions, analytical fishnet lattice band-limiting bounds (Nyquist/anti-aliasing error bounds) | Zero `sorry`, zero ad-hoc `axiom` declarations; keep Lean definitions structurally mirrored to the Rust/WGSL reference formulas |
| **Miri** (nightly toolchain) | Dynamic interpreter for Rust Abstract Machine | Undefined behavior, Stacked/Tree Borrows aliasing violations, strict provenance errors, uninitialized reads, and memory leaks | All pure-Rust headless crates (`ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-tutorial`, `ef-mtg-politics`, `ef-mtg-cards`, `ef-hsr-sets`, `ef-roguelike-core`, `ef-currency-wars`, `ef-stage3d-core`, `ef-arena-ux`, `ef-cloth-hair-sim` core solver) | Mandatory flags: **`-Zmiri-tree-borrows -Zmiri-strict-provenance`** with **leak detection ON** (never pass `-Zmiri-ignore-leaks`) |

---

## 2. Why Zero `kani::assume` Is Non-Negotiable

`kani::assume(cond)` silently discards every counterexample where `cond` is false. In a card engine, network server, or physics kernel, an unsound assumption hides real crashes and security leaks while reporting green verification.

Apply these constructive replacements instead:

1. **Parse into refined types.** Construct `NonZeroU32`, bounded indices, finite normalized floats (`UnitInterval`), or exhaustive enums at the boundary and verify the total constructor directly.
2. **Branch explicitly on invalid domains.** Return a typed `Err(...)` or clamp safely inside the function under proof, then prove that all inputs (`kani::any()`) either reject cleanly or preserve every postcondition.
3. **Document `unwind` bounds explicitly.** Bound loops with `#[kani::unwind(N)]` where `N` exceeds the domain cap (for example, max hand/deck size, XPBD iteration cap, or parser token limit) and assert unwinding never truncates a reachable path.

---

## 3. Target-by-Target Verification Playbook

### 3.1 Concurrency & Lock-Free Pipelines (`Loom 0.7`)

Use Loom whenever multiple threads coordinate via atomics:

- **Asset streaming queues:** Verify producer push / consumer pop visibility of decoded texture/mesh handles and clean shutdown drain without lost wakeups.
- **Render-thread / sim-thread ring buffers:** Verify single-producer / single-consumer frame snapshots never expose half-written transforms, stale camera matrices, or overwritten in-flight buffers.
- **Network packet handoff:** Verify inbound/outbound command queues preserve FIFO ordering per seat and release ownership cleanly on disconnect.
- **Parallel physics pools:** Verify job-stealing or barrier counters used in 120 Hz XPBD batching synchronize constraint read/write phases with zero data races.

### 3.2 Unbounded Engine & Domain Invariants (`Verus`)

Express conservation and safety properties for **all** entity counts, deck sizes, and step counts:

- **Card-zone conservation:** Across every state transition in `ef-mtg-rules`, the multiset of `ObjectId`s across `Library`, `Hand`, `Battlefield`, `Graveyard`, `Stack`, `Exile`, and `Command` is preserved unless a typed token-creation or token-removal rule explicitly fires.
- **Commander damage invariants:** Per-commander combat damage is monotonically non-decreasing, never overflows `u32`, and triggers the CR 704.5 lethal state-based action whenever `damage >= 21`.
- **BLAS/TLAS arena conservation:** Every sub-allocation inside acceleration-structure scratch and instance arenas stays strictly within capacity, free + live bytes equal total arena bytes, and double-free is impossible.
- **`SimulationArenaBudget`:** Every hair strand buffer, cloth panel buffer, spatial-hash bucket pool, and contact buffer stays strictly inside its compile-time/init-time byte budget for arbitrary valid entity counts `N`.

### 3.3 Bit-Exact Rust Safety (`Kani 0.68.0`)

Write focused `#[kani::proof]` harnesses under `#[cfg(kani)]`:

- **CR rule parser (`ef-mtg-cr`):** Any bounded byte slice (UTF-8, BOM, CRLF, malformed rule numbers) terminates without panic, out-of-bounds slicing, or infinite loops.
- **Mana solver (`ef-mtg-rules`):** Pip payment and generic spending never overflow, underflow, or produce negative pool balances across arbitrary `ManaPool` and `ManaCost` combinations.
- **Packet redaction bounds (`ef-mtg-politics`, `ef-net-commander`):** For every seat and spectator role, redacted views contain zero opaque `Library` order bytes, zero hidden opponent `Hand` card IDs, and zero covert role leaks prior to overt reveal.
- **XPBD zero-NaN constraint math (`ef-cloth-hair-sim`):** Given arbitrary finite float inputs within physical bounds (plus degenerate zero-length edges and collinear triangles), distance, bending, Cosserat stretch-shear, and SDF projection steps never return `NaN` or `Inf` and respect damping bounds.
- **Beer–Lambert hosiery transmittance:** For finite positive thickness `L0 >= 0`, extinction `sigma_t >= 0`, area stretch `lambda_area >= eps`, and cosine `cos_theta_v in [0, 1]`:
  - Output transmittance `T` satisfies `0.0 <= T <= 1.0` and `T.is_finite()`.
  - Monotonicity checks hold across ordered float pairs (`lambda_2 >= lambda_1 => T(lambda_2) >= T(lambda_1)` and `c_2 >= c_1 => T(c_2) >= T(c_1)`), accounting for IEEE-754 rounding tolerance only when formally justified.

### 3.4 Mathematical Foundations (`Lean 4.35.0`)

Prove real-valued theorems that bounded bit-vectors cannot express universally:

- **Beer–Lambert transmittance monotonicity & rim-gloss limits:** Prove over `ℝ` that `T(λ, c) = exp(-σ_t * L_0 / (λ * max(c, ε)))` satisfies `T ∈ (0, 1]`, `∂T/∂λ >= 0`, `∂T/∂c >= 0`, and approaches `0` as `c → 0⁺` for `σ_t * L_0 > 0`.
- **ReSTIR unbiasedness conditions:** Prove reservoir target-density resampling with canonical pairwise MIS weights yields an unbiased estimator when proposal PDFs cover the nonzero support of the integrand and shift mappings are bijective with valid Jacobians.
- **Fishnet band-limiting bounds:** Prove analytical box/smoothstep prefiltering against the local screen-space footprint (`fwidth` / ray differential) bounds high-frequency harmonic energy above the pixel Nyquist limit.

### 3.5 Memory Safety, Aliasing & Leak Freedom (`Miri`)

Run Miri on pure-Rust crates without GPU or OS bindings:

```sh
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" \
  cargo +nightly miri test --offline -p ef-mtg-rules
```

Checklist:

1. Enable **both** `-Zmiri-tree-borrows` and `-Zmiri-strict-provenance`.
2. Keep leak detection **ON** -- any leaked allocation in caches, pools, arenas, or test fixtures fails the check.
3. Cover parser edge cases, snapshot round-trips, redaction projections, arena push/pop/reset cycles, and XPBD constraint kernels (with small deterministic fixture sizes so Miri runs fast).
4. Escalate any pointer provenance or aliasing diagnostic immediately -- never suppress it with `#[allow]` or relaxed flags.

---

## 4. Verification Gate Workflow

1. **Fast local baseline first:** Run `scripts/dev-check.sh --tier touched` (or `--tier full`) to clear formatting, Clippy (`-D warnings` on native + `wasm32`), and unit/integration tests.
2. **Select tools by touched module:** Consult the matrix in §1 and execute every applicable prover/interpreter for the invariants modified.
3. **Record reproducible commands:** Verify every proof offline with deterministic seeds and zero network access.
4. **Fail closed:** A failing Loom schedule, Verus obligation, Kani counterexample, Lean `sorry`, or Miri UB/leak report blocks merge identically to a failing unit test.
