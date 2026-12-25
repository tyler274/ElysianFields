---
name: ef-hair-cloth-hosiery
description: Acceptance checklist and implementation guide for 120 Hz XPBD Cosserat hair strands, panel garment cloth with IPC barrier contacts, and physically-accurate stockings, tights, and fishnets (strain-coupled Beer-Lambert transmittance, anisotropic microcylinder sheen, analytical anti-aliased fishnet SDF, knot skin bulge, indentation, tears, Denier presets, and Kani/Miri verification). Use when authoring character physics, cloth/hair solvers, or hosiery shaders.
---

# Elysian Fields Hair, Cloth & Hosiery Craft

Use this skill when building or reviewing `ef-cloth-hair-sim`, `hosiery_anisotropic.wgsl`, character rigs, or avatar rendering materials.

Hair, flowing garments, and physically accurate stockings/tights/fishnets are signature close-up quality bars in Elysian Fields (Stage3D theater, VTuber close-ups, holographic summons). Never fake them with flat unstrained alpha blends or frame-rate-dependent Euler springs.

---

## 1. Hair Simulation & Shading (`120 Hz` Fixed Step)

### Simulation (XPBD + Cosserat Rods)

- **Fixed timestep:** Step at **120 Hz** (`dt = 1/120 s`) decoupled from render FPS, with bounded substeps inside `SimulationArenaBudget`.
- **XPBD compliant constraints:** Follow **Macklin, Müller & Chentanez**, *"XPBD: Position-Based Simulation of Compliant Constrained Dynamics"* (ACM SIGGRAPH MIG 2016) so stiffness is independent of iteration count and timestep.
- **Cosserat orientation & torsion:** Track quaternion rod frames (`stretch-shear` and `bend-twist` constraints) following **Kugelstadt & Schömer**, *"Position and Orientation Based Cosserat Rods"* (ACM SIGGRAPH/Eurographics SCA 2016) for natural curl retention, ribbon alignment, and zero gimbal flip.
- **Support-zone damping & contacts:** Group strands by anatomical zone (`Head`, `Temple`, `Chest`, `Back`) with distinct compliance/damping curves; project against character head, neck, shoulder, and torso capsule/sphere SDFs with finite safety guards.
- **LOD tiers:**
  - *Desktop RT:* Guide-strand simulation driving interpolated curve/tube strands with ray-traced visibility.
  - *Mobile SoC:* Reduced guide counts driving camera-oriented ribbons.
  - *Browser WebGPU:* Card strips driven by shared fixed-step guide chains.

### Shading (Dual-Scattering Hair)

- Implement physically grounded `R`, `TT`, and `TRT` longitudinal/azimuthal lobes following **Marschner et al.** (ACM SIGGRAPH 2003) and artist-friendly dual-scattering roughness/melanin parameterization following **Chiang et al.** (ACM SIGGRAPH 2016).
- Feed exact XPBD frame-to-frame motion vectors and hair tangent vectors to denoisers (`ef-pathtrace-neural-rendering`).

---

## 2. Panel-Based Clothing Simulation (`120 Hz` Fixed Step)

- **Garment panels & seams:** Author garments as 2D rest panels joined by explicit seam constraints, armhole/waist pin sets, and physical layer thickness offsets.
- **Discrete shell bending:** Use dihedral rest-angle bending energy following **Grinspun et al.**, *"Discrete Shells"* (SCA 2003) so silk, wool, leather, and pleated skirts fold distinctly across densities.
- **Barrier-energy contact discipline:** Prevent interpenetration and tunneling using **Incremental Potential Contact (IPC)** barrier principles (**Li et al.**, ACM SIGGRAPH 2020) scaled to real-time 120 Hz budgets: positive separation floor, smooth clamped barrier repulsion, and continuous swept checks on fast skirt/sleeve motion.
- **Bounded self-collision:** Use a pre-allocated spatial-hash cell pool capped inside `SimulationArenaBudget` with fixed per-vertex neighbor limits (zero dynamic heap allocation per tick).

---

## 3. Critical Stockings, Tights & Fishnets Acceptance Checklist

Synthesized from **Sakura Rabbit's** real-time hosiery and fishnet technical art demonstrations (YouTube & 80 Level) together with woven/knitted yarn appearance literature:

- **Irawan & Marschner**, *"Specular Reflection from Woven Cloth"* (ACM TOG 2012)
- **Sadeghi et al.**, *"A Practical Microcylinder Appearance Model for Cloth Rendering"* (ACM TOG 2013)
- **Montazeri et al.**, *"A Practical Ply-Based Appearance Model of Woven Fabrics"* (ACM SIGGRAPH 2020)
- **Zhu et al.**, *"Practical Multi-Scale Appearance Modeling for Knitted Fabrics"* (ACM SIGGRAPH 2023)

Every hosiery material and shader **must** pass all eight criteria below:

### 3.1 Strain-Coupled Beer–Lambert Grazing Transmittance

Compute the 2D surface deformation gradient `F_2d` from rest UVs vs. posed mesh tangents and the area stretch ratio `λ_area = max(det(F_2d), eps)`.

```text
L = L0 / (λ_area * max(cos_theta_v, eps))
T = exp(-sigma_t * L)
```

- **Sheer stretch coupling:** Over high-tension regions (knees, thighs, calves), `λ_area > 1` reduces effective optical thickness `L`, increasing skin transmittance `T` organically.
- **Grazing rim-gloss opacity slingshot:** As viewing angle grazes toward the silhouette (`cos_theta_v → 0`), `L` grows sharply and drives darker nylon opacity and crisp rim-sheen contrast matching real stretched nylon.
- **Monotonicity invariant:** `∂T/∂λ_area >= 0`, `∂T/∂cos_theta_v >= 0`, and `T ∈ [0, 1]` finite for all valid inputs.

### 3.2 Anisotropic Microcylinder Sheen

- Align yarn tangent/bitangent frames to the **stretched** weave axes (`F_2d` principal stretch directions), not static unposed UVs.
- Model nylon/silk specular lobes with Sadeghi microcylinder scattering plus viewing-angle sheen color shift (cool/neutral grazing highlight contrasting against warm underlying skin transmission).
- Preserve subtle highlight breakup from woven/knitted micro-yarn geometry (Irawan & Marschner / Montazeri / Zhu guidance) without noisy per-pixel sparkle.

### 3.3 Analytical `fwidth` / Ray-Differential Anti-Aliased Fishnet SDF

- Evaluate diamond and hexagonal fishnet cord lattices analytically in rest-space UV coordinates using signed distance functions (SDFs).
- Filter cord coverage across the local screen-space footprint (`fwidth(uv)` for raster/primary rays, ray differentials for RT bounces) with a band-limited smoothstep transition.
- **Zero Moiré requirement:** Slow camera pans, zoomed-out full-body shots, DLSS-RR, FSR, XeSS, and SVGF must show zero crawling interference patterns or shimmering holes.

### 3.4 Knot Skin-Bulge Normal Offset & Cord AO

- At fishnet cord intersections (knots), perturb the **skin** normal subtly outward away from the cord centerline to simulate soft elastic compression (pillow bulge).
- Apply subtle contact ambient occlusion directly beneath elastic cords and along garter/lace trim boundaries so nets sit *into* the leg rather than floating like flat stickers.

### 3.5 Shoe-Strap & Garter Indentation

- Support obstacle-wrapping masks/SDFs for ankle/shoe straps, thigh garters, and knee-high cuffs.
- Combine soft skin indentation normal bias, subtle local AO, and elevated tension (`λ_area` boost) immediately adjacent to tight elastic bands.

### 3.6 Real-Time Tear & Ladder-Run Masks

- Provide a typed tear mask channel supporting localized snags, oval stretch holes (curled rim highlight + full skin reveal), and vertical ladder runs along knitted wales.
- Signal topology/mask edits to the temporal denoiser (`reset_history` / reactive mask in `ef-pathtrace-neural-rendering`) so torn regions never ghost closed frames.

### 3.7 Denier & Pattern Presets

Verify all 7 reference presets calibrate visually and pass transmittance monotonicity:

| Preset | Material Class | Optical Character | Primary Use |
| --- | --- | --- | --- |
| **`5D Ultra-Sheer`** | Micro-denier nylon | Nearly invisible head-on; pronounced glossy grazing silhouette | Gala/evening looks, subtle sheen |
| **`15D Sheer Silk`** | Classic sheer tights | Balanced skin warmth center-on; strong knee/thigh stretch reveal & dark rim | Signature everyday sheer tights |
| **`40D Semi-Opaque`** | Semi-opaque nylon | Deep uniform pigment with translucent bend reveal at knees | Structured uniforms & coats |
| **`80D Matte Tights`** | Heavy matte knit | Minimal center translucency; soft broad microcylinder diffuse sheen | Winter & armored silhouettes |
| **`Fishnet Fine`** | Small-cell diamond SDF | Delicate lattice demanding aggressive analytical anti-aliasing | Close-up theatrical costumes |
| **`Fishnet Wide`** | Large-cell diamond/hex SDF | Bold cords with strong knot skin-bulge normal offset & contact AO | High-contrast stage silhouettes |
| **`Lace / Garter Trim`** | Patterned elastic band | High-contrast floral/scalloped alpha edge + cuff indentation & tension rim | Thigh-high cuffs & sleeve trims |

### 3.8 Formal Verification & Memory Safety Gate

Before approving any change to `ef-cloth-hair-sim` or hosiery shading math:

- **Kani (`0.68.0`, zero `kani::assume`):** Prove zero-NaN/finite XPBD constraint projections and bit-exact Beer–Lambert monotonicity (`T ∈ [0, 1]`, monotonic in `λ_area` and `cos_theta_v`).
- **Lean 4 (`4.35.0`):** Keep real-analysis monotonicity proofs and fishnet band-limiting error bounds synchronized with the shader formula.
- **Verus:** Confirm `SimulationArenaBudget` bounds hold across arbitrary strand/panel/contact counts.
- **Miri (`-Zmiri-tree-borrows -Zmiri-strict-provenance`, leak detection ON):** Verify the pure-Rust solver core has zero UB, zero aliasing violations, and zero leaked pool allocations.
- **Zero-alloc hot loop:** Confirm steady-state 120 Hz stepping performs `0` heap allocations (`ef-perf-memory-profiling`).

---

## 4. Quick Review Sign-Off

- [ ] Fixed 120 Hz XPBD Cosserat hair + panel cloth with bounded `SimulationArenaBudget`.
- [ ] `F_2d` / `λ_area` stretch drives both Beer–Lambert transmittance and yarn tangent orientation.
- [ ] Grazing silhouette opacity slingshot verified visually at 0°, 45°, and 80° view angles.
- [ ] Fishnet diamond/hex SDF uses `fwidth` / ray-differential filtering (zero Moiré under upscalers).
- [ ] Knot skin-bulge normal offset, cord AO, garter/strap indentation, and tear/ladder masks wired.
- [ ] All 7 Denier/pattern presets validated; Kani/Lean/Verus/Miri checks pass cleanly.
