# Hair, Cloth, and Hosiery Simulation & Shading Specification

Authoritative engineering and mathematical specification for the headless **`ef-cloth-hair-sim`** solver crate and its paired GPU shading contract (**`hosiery_anisotropic.wgsl`** plus hair and garment render passes). All dynamic subsystems share a deterministic **`120 Hz` fixed simulation step** (`dt = 1 / 120 s`), zero per-frame heap allocation inside fixed-size arenas, and cross-platform LOD parity spanning discrete desktop ray-tracing GPUs, mobile SoCs, and browser WebGPU.

> **Scope & Ownership Boundary**
>
> - **`ef-cloth-hair-sim`** is pure, headless Rust with zero GPU, windowing, or network dependencies. It owns deterministic simulation state, constraint projection, collision queries, deformation-gradient extraction, optical parameter evaluation, and formal verification harnesses.
> - **Rendering passes** (including `hosiery_anisotropic.wgsl`, hair dual-scattering shaders, and garment surface shaders) consume read-only extracted snapshots produced at the end of each fixed step and never mutate authoritative simulation buffers.
> - **Character secondary-motion integration** attaches to the VRM 1.0 / glTF 2.0 skeleton pipeline described in [`STAGE3D_VTUBER_BRIDGE.md`](STAGE3D_VTUBER_BRIDGE.md), decoupling bone kinematics from cosmetic cloth/hair/hosiery layers.

---

## 1. Unified `120 Hz` Pipeline & Arena Architecture

```mermaid
flowchart LR
    RIG["Animated Skeleton\n(VRM / glTF 2.0 Pose)"]
    SDF["Body Contact Proxy\nCapsules, Spheres & Shoe Straps"]
    HAIR["Hair Solver (120 Hz)\nXPBD Cosserat Guide Strands\nSupport-Zone Damping"]
    CLOTH["Panel Cloth Solver (120 Hz)\nSeams, Pins, Discrete Shells\nIPC Barrier Contact"]
    HOSE["Hosiery Optical Extractor\nF_2d, det(F_2d), Principal Strains\nTear / Ladder-Run Mask"]
    ARENA["SimulationArenaBudget\nFixed Pre-Allocated SoA Pools\nZero Per-Frame Heap Alloc"]
    EXTRACT["Read-Only Render Snapshot\nGuide Splines, Mesh Buffers,\nStrain / Run Attributes"]
    GPU["GPU Shading & RT Passes\nMarschner/Chiang Hair,\nhosiery_anisotropic.wgsl,\nDenoised Guide Buffers"]

    RIG --> SDF
    SDF --> HAIR
    SDF --> CLOTH
    RIG --> HOSE
    CLOTH --> HOSE
    ARENA --> HAIR
    ARENA --> CLOTH
    ARENA --> HOSE
    HAIR --> EXTRACT
    CLOTH --> EXTRACT
    HOSE --> EXTRACT
    EXTRACT --> GPU
```

### 1.1 Fixed Timestep & Determinism Contract

- **Canonical step rate:** `SIM_HZ = 120`, `DT = 1.0 / 120.0 s` (`8.333 ms`).
- **Substep policy:** Configurable `substeps_per_tick` (default `4` for hair/garments on Desktop RT, giving an internal compliance step of `h = DT / 4 = 2.083 ms`; `2` on Mobile; `1–2` on Browser WebGPU).
- **Accumulation clamp:** Frame delta is clamped to `MAX_ACCUM_DT = 4.0 * DT` (`33.3 ms`) to prevent spiral-of-death stalls during hitches or tab suspension.
- **Iteration order:** Constraints execute in deterministic, pre-sorted graph-colored batches with canonical index order; floating-point reductions never depend on hash-map randomization or thread scheduling.
- **Zero-allocation hot loop:** Every vertex, quaternion, rest pose, Lagrange multiplier, spatial-hash bucket, contact pair, and tear-mask texel resides in pre-allocated arenas sized up front against `SimulationArenaBudget`. If an asset exceeds its declared budget during load, validation fails closed before entering the simulation loop.

### 1.2 `SimulationArenaBudget` Reference Caps

| Tier | Hair Guide Strands | Hair Vertices | Cloth Vertices | Cloth Seam / Hinge Constraints | Self-Collision Candidate Cap / Vertex | Hosiery UV Strain Vertices | Max Arena Memory (CPU) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Desktop RT** | `2,048` | `32,768` | `16,384` | `49,152` | `16` | `8,192` | `24 MiB` |
| **Desktop Raster** | `1,024` | `16,384` | `8,192` | `24,576` | `12` | `4,096` | `12 MiB` |
| **Mobile (60 FPS)** | `256` | `4,096` | `2,048` | `6,144` | `6` | `2,048` | `4 MiB` |
| **Browser WebGPU** | `128` | `2,048` | `1,536` | `4,608` | `4` | `1,536` | `3 MiB` |

---

## 2. Hair Simulation & Shading (`120 Hz` Fixed Step)

### 2.1 XPBD Guide-Strand Solver

Hair guide strands are modeled as compliant elastic chains integrated via **Extended Position-Based Dynamics (XPBD)** following **Macklin, Müller & Chentanez** (*"XPBD: Position-Based Simulation of Compliant Constrained Dynamics"*, ACM SIGGRAPH MiG 2016). Unlike classical PBD—whose effective stiffness drifts with both timestep size and solver iteration count—XPBD maps each scalar constraint $C_j(\mathbf{x})$ to an inverse stiffness (compliance) $\alpha_j = 1 / k_j$ so authoring parameters remain invariant across substep counts and LOD tiers:

$$\tilde{\alpha}_j = \frac{\alpha_j}{h^2}, \qquad \Delta \lambda_j = \frac{-C_j(\mathbf{x}) - \tilde{\alpha}_j \lambda_j}{\nabla C_j^{\top} \mathbf{M}^{-1} \nabla C_j + \tilde{\alpha}_j}$$

$$\Delta \mathbf{x} = \mathbf{M}^{-1} \nabla C_j \, \Delta \lambda_j, \qquad \lambda_j \leftarrow \lambda_j + \Delta \lambda_j$$

Per-substep execution order:

1. **External forces & prediction:** Apply gravity, aerodynamic drag, and local-frame inertial wind impulses (clamped to avoid teleport spikes on camera cuts or bone snaps); integrate predicted positions $\tilde{\mathbf{x}}_i$ and orientations $\tilde{\mathbf{q}}_i$.
2. **Constraint multiplier reset:** Clear $\lambda_j \leftarrow 0$ at the start of each substep.
3. **Graph-colored constraint projection:** Alternate stretch-shear, bend-twist, tether/length-limit, and body-contact SDF constraints for `N_iter` Gauss–Seidel passes (`1`–`2` iterations per substep when `substeps_per_tick >= 4`).
4. **First-order velocity update:** Recover $\mathbf{v}_i \leftarrow (\mathbf{x}_i - \mathbf{x}_i^{\text{prev}}) / h$ and angular velocity $\boldsymbol{\omega}_i \leftarrow \frac{2}{h}\,\mathrm{vec}(\mathbf{q}_i \otimes (\mathbf{q}_i^{\text{prev}})^{-1})$ with sign canonicalization ($w \ge 0$ to take the shortest quaternion geodesic).
5. **Support-zone damping & sleep gate:** Apply zone-specific linear/angular drag and clamp residual micro-jitter below a deterministic velocity floor.

### 2.2 Cosserat Rod Orientation & Torsion Frames

Curly locks, bangs, braids, side tails, and ribbon-like long hair require explicit twist resistance so strands do not flatten or flip inside-out under high curvature. Each segment $e_i = (\mathbf{x}_i, \mathbf{x}_{i+1})$ carries a unit-quaternion Cosserat material frame $\mathbf{q}_i \in \mathbb{H}_1$ following **Kugelstadt & Schömer** (*"Position and Orientation Based Cosserat Rods"*, ACM SIGGRAPH/Eurographics SCA 2016), rotating reference directors $(\mathbf{e}_1, \mathbf{e}_2, \mathbf{e}_3)$ into the world-space orthonormal frame $(\mathbf{d}_1, \mathbf{d}_2, \mathbf{d}_3)$ where $\mathbf{d}_3(\mathbf{q}_i) = \mathbf{q}_i \mathbf{e}_3 \mathbf{q}_i^{-1}$ aligns with the segment tangent.

- **Stretch–shear constraint** (couples segment elongation and lateral shear to $\mathbf{d}_3$):

$$\mathbf{C}_{\text{ss},i}(\mathbf{x}_i, \mathbf{x}_{i+1}, \mathbf{q}_i) = \frac{\mathbf{x}_{i+1} - \mathbf{x}_i}{\ell_i} - \mathbf{d}_3(\mathbf{q}_i) = \mathbf{0}$$

  where $\ell_i = \|\mathbf{x}_{i+1}^0 - \mathbf{x}_i^0\|$ is the rest segment length. Linear and angular updates reduce strictly to closed-form vector additions and quaternion products—no $3\times 3$ matrix inversions or singular Euler decompositions.

- **Bend–twist constraint** (preserves rest Darboux curvature $\boldsymbol{\Omega}_i^0$ between adjacent segment frames):

$$\mathbf{C}_{\text{bt},i}(\mathbf{q}_i, \mathbf{q}_{i+1}) = \mathrm{Im}\!\left(\mathbf{q}_i^{-1} \otimes \mathbf{q}_{i+1} - \mathbf{q}_{\text{rest},i}\right) = \mathbf{0}$$

  where $\mathbf{q}_{\text{rest},i} = (\mathbf{q}_i^0)^{-1} \otimes \mathbf{q}_{i+1}^0$ captures sculpted curls, waves, ahoge loops, and braided helices. A canonical sign test ensures $\mathbf{q}_i^{-1}\otimes \mathbf{q}_{i+1}$ and $\mathbf{q}_{\text{rest},i}$ lie in the same hemisphere before computing the imaginary-part residual.

- **Anisotropic compliance diagonal:** Twist compliance $\alpha_{\text{twist}}$ is tuned separately from bending compliances $(\alpha_{\text{bend},1}, \alpha_{\text{bend},2})$, allowing flat bangs and ribbons to resist edgewise folding while flexing gracefully perpendicular to the face.

### 2.3 Support-Zone Damping & Body Contact SDFs

Hair behavior is partitioned into four anatomical **support zones**, each bound per guide vertex via an immutable enum tag (`SupportZone`) so root-to-tip stiffness and character silhouette remain clean during vigorous animation:

| Support Zone | Anatomical Region | Typical Compliance $\alpha_{\text{bend}}$ | Linear Drag $d_v$ | Angular Drag $d_\omega$ | Inertial Lag Scale | Wind Sensitivity | Primary Role |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| **`Head`** | Crown, roots, scalp halo | `1.0e-5` | `0.28` | `0.35` | `0.15` | `0.10` | Preserves hairstyle volume and eliminates floating root detachment |
| **`Temple`** | Bangs, face-framing sidelocks | `8.0e-5` | `0.20` | `0.26` | `0.35` | `0.30` | Protects facial readability and prevents eye/cheek clipping |
| **`Chest`** | Forward drapes, collar curls | `4.0e-4` | `0.14` | `0.18` | `0.65` | `0.60` | Balances collarbone sliding with lively breathing sway |
| **`Back`** | Long cascades, ponytails, capes-of-hair | `1.2e-3` | `0.08` | `0.12` | `0.85` | `0.95` | Delivers sweeping trailing arcs and dramatic combat silhouettes |

**Body contact SDF projection:** Guide vertices query a compact analytic collider rig composed of tapered capsules (neck, torso, upper/lower arms, thighs) and spheres (cranium, shoulders, cheek/jaw keep-out). For each active collider with signed distance $\phi(\mathbf{x})$ and hair radius $r_h$:

1. If $d = \phi(\mathbf{x}) - r_h < 0$, evaluate analytical unit gradient $\mathbf{n} = \nabla \phi(\mathbf{x}) / \max(\|\nabla \phi(\mathbf{x})\|, \varepsilon_{\text{grad}})$.
2. Project outward by $\Delta \mathbf{x}_{\perp} = -d\,\mathbf{n}$ with Coulomb tangential friction damping proportional to $\mu_c |d|$.
3. Temple/face keep-out colliders apply a soft outer cushion band (`2.5 * r_h`) before hard projection so bangs glide off cheeks instead of snapping through eyebrows.
4. World-space capsule transforms update monotonically per substep from interpolated skeleton pose matrices to eliminate tunneling on fast head turns.

### 2.4 Dual-Scattering Hair Shading

Rendered fibers evaluate the physically-based longitudinal/azimuthal cylinder BSDF established by **Marschner et al.** (*"Light Scattering from Human Hair Fibers"*, ACM SIGGRAPH 2003), parameterized through the artist-controllable production formulation of **Chiang et al.** (*"A Practical and Controllable Hair and Fur Model for Production Path Tracing"*, Eurographics 2016):

- **Scattering lobes:** Primary specular reflection $R$ (cuticle-shifted toward tip, crisp dielectric white highlight), transmitted lobe $TT$ (strong forward backlighting glow tinted by double internal passage through fiber pigment), and secondary internally reflected lobe $TRT$ (colored glints shifted opposite to $R$ with azimuthal caustic spread).
- **Factorized evaluation:**

$$S(\omega_i, \omega_o) = \sum_{p \in \{R, TT, TRT\}} M_p\!\left(\theta_h; \beta_{m,p}, \alpha_p\right) \cdot N_p\!\left(\phi; \beta_{n,p}, \gamma_t\right) \cdot A_p(\sigma_a, \cos\theta_d)$$

- **Chiang et al. (2016) reparameterization:** Artists specify perceptually linear **longitudinal roughness** $\beta_m \in [0, 1]$, **azimuthal roughness** $\beta_n \in [0, 1]$, **cuticle tilt scale** $\alpha_R$, and **absorption coefficient** $\sigma_a$ (derived from base RGB albedo via the energy-conserving polynomial inverse), replacing raw Marschner eccentricities and caustic widths.
- **Multiple scattering approximation:** Real-time passes combine direct single-scattering ($R, TT, TRT$) with a depth-dependent **dual-scattering** forward/local attenuation term using per-strand transmittance depth accumulated inside screen-space shadow maps (raster/mobile) or hardware ray queries (Desktop RT).

### 2.5 Cross-Platform Hair LOD Tiers

| Tier | Geometry Representation | Guide → Render Ratio | Lighting & Scattering Model | Shadow / Transmittance | Target Platform |
| --- | --- | --- | --- | --- | --- |
| **LOD 0 — Strands (Hero)** | Camera-oriented cubic curve tubes (`Catmull–Rom` tessellation) | `1 : 16`–`32` interpolated fibers | Full **Marschner/Chiang** $R + TT + TRT$ + stochastic multiple scattering | Hardware RT curve BVH / deep opacity | **Desktop RT** (close-up & duel arena hero) |
| **LOD 1 — Ribbons** | Adaptive tapered triangle strips following Cosserat $\mathbf{d}_1$ normal | `1 : 4`–`8` ribbons | Analytic **Chiang** $R + TT + TRT$ + pre-integrated dual-scattering LUT | Variance/PCF shadow + hair depth thickness | **Desktop Raster** & mid-range hero views |
| **LOD 2 — Cards** | Layered alpha-tested / alpha-to-coverage anisotropic hair cards | `1 : 1` bone/guide-driven card sheets | Simplified shifted-tangent specular + dual-scattering wrap diffuse | Filtered alpha shadow map | **Mobile** (60 FPS) & background actors |
| **LOD 3 — Shell/Cards** | Low-poly baked flow-map hair cards, capped dynamic bangs/tail | `1 : 1` (reduced segments) | Kajiya–Kay / dual-lobe shifted specular + hemispheric ambient | Single directional shadow cascade | **Browser WebGPU** (30–60 FPS) |

**Temporal & denoiser hygiene:** Hair passes always emit exact previous-frame curve/card motion vectors and flag thin-strand pixels with a high-frequency disocclusion mask so temporal upscalers and ray-reconstruction denoisers clamp history length aggressively rather than smearing individual locks.

---

## 3. Panel-Based Clothing Simulation (`120 Hz` Fixed Step)

### 3.1 Garment Panel Architecture, Seams & Armhole Pins

Complex garments (coats, pleated skirts, sleeves, sashes, collars, ribbons) are authored as **2D sewing patterns (panels)** flattened into rest UV space, matching how real tailors construct drapery:

- **Panel UV rest frames:** Every triangle stores its exact 2D pattern-space edge matrix $\mathbf{D}_m = [\mathbf{u}_1 - \mathbf{u}_0, \;\mathbf{u}_2 - \mathbf{u}_0] \in \mathbb{R}^{2\times 2}$ and precomputed inverse $\mathbf{D}_m^{-1}$, enabling anisotropic warp (along grain) and weft (across grain) compliance without baking curvature distortion into the rest state.
- **Rest seam bindings:** Paired boundary vertices along sewn panel edges connect via stiff zero-rest-length XPBD distance constraints (`compliance ≈ 1e-6`), optionally transitioning smoothly from loose assembly spacing to zero distance during garment-fitting initialization. Seam pairs share averaged normals and continuous tangent frames for lighting continuity.
- **Armhole & waistband pins:** Kinematic attachment groups (`PinGroup`) bind armholes, shoulders, necklines, and high-waisted bands to skinned skeleton vertices via soft compliant anchor springs (preserving micro-sliding and fabric pull without tearing away from animated joints).
- **Layer thickness offsets:** Each garment layer carries an explicit monotonically ordered shell offset $t_{\text{layer}}$ measured outward along body SDF normals (skin `0.0 mm` → hosiery `0.15–0.8 mm` → innerwear `1.5 mm` → skirt/trousers `3.5 mm` → outer coat/cape `6.0 mm`). Offset hierarchy eliminates inter-layer Z-fighting and guarantees a consistent contact margin even at grazing camera angles.

### 3.2 Discrete Shell Bending

Garment creases, pleats, collars, and puffed cuffs derive their bending stiffness from the hinge-based formulation of **Grinspun, Hirani, Desbrun & Schröder** (*"Discrete Shells"*, ACM SIGGRAPH/Eurographics SCA 2003). For every interior mesh edge $e$ shared by adjacent triangles $(T_0, T_1)$ with signed dihedral angle $\theta_e$ and non-zero rest angle $\bar{\theta}_e$:

$$E_{\text{bend}}(\mathbf{x}) = \sum_{e} \frac{|\bar{e}|}{\bar{h}_e} \left(\theta_e(\mathbf{x}) - \bar{\theta}_e\right)^2$$

where $|\bar{e}|$ is the rest edge length and $\bar{h}_e = \frac{1}{3}(h_0 + h_1)$ is the mean rest altitude of the two incident triangles. Within the XPBD framework, each hinge yields a single scalar constraint $C_{\text{hinge},e}(\mathbf{x}) = \theta_e - \bar{\theta}_e$ with compliance $\alpha_{\text{bend},e}$ derived from the fabric's physical bending modulus and normalized by $|\bar{e}| / \bar{h}_e$ so behavior remains mesh-resolution independent. Non-zero $\bar{\theta}_e$ directly preserves sharp crisp pleats, folded lapels, and sculpted skirt flounces without artificial flattening springs.

### 3.3 Barrier-Energy Contact Principles & Bounded Self-Collision

High-speed combat turns, seated poses, and multi-layer skirts expose classical penalty springs to tunneling and explosive restitution. The cloth solver incorporates the smooth barrier-contact principles of **Li et al.** (*"Incremental Potential Contact: Intersection- and Inversion-free Large Deformation Dynamics"*, ACM SIGGRAPH 2020):

- **Smooth $C^2$ clamped log-barrier potential:** For any primitive pair (vertex–triangle or edge–edge) separated by unsigned distance $d > 0$ below activation threshold $\hat{d}$:

$$b(d, \hat{d}) = \begin{cases} -(d - \hat{d})^2 \ln\!\left(\dfrac{d}{\hat{d}}\right), & 0 < d < \hat{d} \\ 0, & d \ge \hat{d} \end{cases}$$

  Because $b(d, \hat{d}) \to +\infty$ smoothly as $d \to 0^+$ and vanishes with zero value, first derivative, and second derivative at $d = \hat{d}$, contact forces activate seamlessly without jitter while preventing surface penetration.

- **Real-time XPBD adaptation & CCD guard:** Rather than running unbounded global Newton solves every frame, `ef-cloth-hair-sim` enforces the IPC barrier principle inside a bounded local contact pass:
  1. **Conservative time-of-impact (TOI) clamping:** Substep displacements are capped via fast swept bounding-volume tests so no vertex crosses an opposing triangle plane within a single substep ($\alpha_{\text{toi}} \in (0, 1]$, scaled by safety slack `0.8`).
  2. **Regularized barrier projection:** Active pairs below $\hat{d} = t_{\text{layer},a} + t_{\text{layer},b} + \delta_{\text{margin}}$ enter the XPBD constraint loop with distance-stiffening compliance derived from the local barrier Hessian $b''(d, \hat{d})$, enforcing non-penetration while keeping iteration counts strictly fixed.
  3. **Smoothed Coulomb friction:** Tangential slip uses the IPC mollified friction transition below threshold velocity $\varepsilon_v$ so static drapery rests cleanly without stick–slip vibration.

- **Bounded spatial-hash self-collision budgets:**
  - Broad-phase partitions active cloth primitives into a flat, pre-allocated open-addressed spatial hash table with cell size $c_{\text{cell}} = 2 \cdot \hat{d}_{\max}$.
  - Neighbor queries inspect only the owning cell and adjacent 26-cell stencil in deterministic Morton/index order.
  - Each vertex maintains a hard `candidate_cap` (see `SimulationArenaBudget` table in §1.2). If a pathological crumple exceeds the cap, candidates are prioritized by smallest current separation distance $d$ and oldest unresolved contact flag, guaranteeing bounded worst-case frame time with zero dynamic allocation.

---

## 4. Physically-Accurate Stockings, Tights & Fishnets

Sheer hosiery, silk tights, fishnets, and lace trims sit among the hardest close-up character materials in real-time rendering: sub-pixel synthetic yarns exhibit extreme grazing-angle opacity swings, view-dependent anisotropic sheen, non-uniform biaxial stretching across bent knees and flexed thighs, physical skin indentation, and aggressive aliasing under both rasterizers and path tracers.

### 4.1 Technical Breakdown of Sakura Rabbit's Real-Time Hosiery & Fishnet Studies

Public technical-art demonstrations by **Sakura Rabbit**—featured across Sakura Rabbit's YouTube showcases and 80 Level's technical spotlight *"Pull, Stretch & Explore Realistic Stocking Physics In Unity"*—identify five coupled perceptual cues that separate convincing real-time hosiery from flat textured limbs:

1. **Anisotropic silk/nylon micro-fiber sheen & viewing-angle color shift:** Smooth synthetic filament yarns produce tight, elongated specular bands running perpendicular to the yarn axis, accompanied by a characteristic chroma shift between head-on transmission (warm skin tone modulated by dye extinction) and grazing angles (cool, desaturated charcoal/black or iridescent pearl-white sheen). Static isotropic PBR roughness cannot reproduce this split.
2. **Dynamic mechanical tension/stretch coupling to transparency and weave opening:** Pulling a stocking across the thigh, flexing the knee, or pinching the cuff visibly thins the yarn coverage and widens inter-loop pores. Opacity must respond locally to live surface area strain rather than a static mask painted in rest pose.
3. **Diamond/hexagonal fishnet lattice deformation under biaxial thigh/calf strain:** Real fishnets are knotted elastic cords forming rhombic or hexagonal cells. Under circumferential tension along the thigh or calf, cells elongate horizontally into wide ovals while shrinking vertically; under bending near the knee crease, cells compress axially. A rigid UV overlay looks pasted-on unless its lattice metric transforms under the local 2D deformation gradient.
4. **Knee/ankle micro-wrinkles, shoe-strap obstacle wrapping & elastic skin indentation:** Slack zones behind the knee and above the ankle accumulate fine parallel micro-folds oriented perpendicular to compressive strain. Where rigid obstacles (shoe straps, garter clasps, welt bands) press across stretched hosiery or bare skin, the outer surface deflects smoothly around the strap while soft flesh bulges subtly along both borders—paired with narrow contact occlusion and elastic cord impressions beneath fishnet knots.
5. **Real-time tear / ladder-run mask states:** Nylon knits fail asymmetrically: a snag initiates a local hole that propagates rapidly along vertical wale columns (a **ladder run**), leaving frayed darker borders, relaxed elastic recoil around the opening, and bright exposed skin inside the tear. Tracking tear masks in a persistent UV mask texture enables interactive damage without remeshing.

### 4.2 Fabric & Yarn-Level Appearance Literature

The shading model in `hosiery_anisotropic.wgsl` synthesizes five complementary pillars of physically-based textile rendering:

| Work | Venue & Year | Core Contribution Applied to Hosiery |
| --- | --- | --- |
| **Irawan & Marschner**, *"Specular Reflection from Woven Cloth"* | *ACM TOG*, 2012 | Procedural fiber/yarn geometry linking microscopic filament alignment and cross-section to macroscopic anisotropic sheen and sliding specular highlights across curved limbs. |
| **Sadeghi, Bisker, De Deken & Jensen**, *"A Practical Microcylinder Appearance Model for Cloth Rendering"* | *ACM TOG*, 2013 | Compact closed-form microcylinder scattering model separating tangent-aligned surface reflection from diffuse/transmitted scattering—forms the analytical backbone of our real-time sheen lobe. |
| **Montazeri, Gammelmark, Zhao & Jensen**, *"A Practical Ply-Based Appearance Model of Woven Fabrics"* | *ACM SIGGRAPH / TOG*, 2020 | Ply-level twist and core-shadowing formulation guiding dual-lobe specular + internal fiber shadowing for tighter matte tights and elastic welt bands. |
| **Montazeri, Gammelmark, Jensen & Zhao**, *"A Practical Ply-Based Appearance Modeling for Knitted Fabrics"* | *EGSR / CGF*, 2021 | Loop-level knitted yarn optics modeling interlocking jersey stitches (the actual physical topology of sheer stockings and opaque tights), informing wale/course anisotropic roughness asymmetry. |
| **Zhu, Jarabo, Aliaga, Yan & Chiang**, *"A Realistic Surface-based Cloth Rendering Model"* | *ACM SIGGRAPH / TOG*, 2023 | Multi-scale surface-based cloth representation enabling consistent sheen and translucency from macro close-ups to filtered silhouettes at roughly an order-of-magnitude lower runtime cost than fiber tracing. |
| **Zhu, Montazeri, Aubry, Yan & Weidlich**, *"A Practical and Hierarchical Yarn-based Shading Model for Cloth"* | *EGSR / CGF*, 2023 | Hierarchical level-of-detail yarn shading informing our analytical transition between resolved fishnet cords and band-limited average coverage as pixel footprint grows. |

#### Neural Cloth Appearance Compression Models (Optional Desktop RT Tier)

Recent neural appearance compression research demonstrates dramatic reductions in BTF/fiber-BSDF memory and runtime ray-tracing cost:

- **Soh & Montazeri**, *"Neural Appearance Model for Cloth Rendering"* (*EGSR / CGF*, 2024): compresses internal multi-fiber scattering paths into compact neural BSDF evaluators while preserving ply-level highlights.
- **Dai, Chen & Song**, *"Shared Neural Representation for Real-Time Fabric Rendering"* (*Computers & Graphics*): decouples spatial multi-scale feature grids from dual-branch angular decoders so a single lightweight MLP represents diverse woven and knitted patterns at real-time frame rates.
- **NVIDIA Research**, *"Real-Time Neural Appearance Models"* (*ACM TOG / SIGGRAPH*): maps compact latent-feature decoders onto hardware tensor/cooperative-matrix instructions inside real-time path tracers.

**Runtime MLP Budget & Tiering Guardrail:** Neural decoding is strictly optional and **never** required for visual correctness on Mobile or Browser WebGPU:

| Parameter | Desktop RT (Neural Tier) | Analytic Tier (Raster / Mobile / WebGPU) |
| --- | --- | --- |
| Decoder topology | `3` hidden layers × `32` channels (`LeakyReLU`/`ReLU`, FP16) | Closed-form analytic shader (zero MLP) |
| Latent texel encoding | `8`-channel BC6H / FP16 feature atlas (`≤ 4 MiB` / garment set) | Standard packed material param uniform (`64 B` / preset) |
| Weight footprint | `≤ 24 KiB` resident in shader constants / L1 cache | `0 B` |
| Per-pixel eval budget | `≤ 0.18 ms` @ 1440p (tensor / cooperative-matrix fast path) | `≤ 0.08 ms` @ 1080p |
| Fallback contract | Exact match to analytic `hosiery_anisotropic.wgsl` preset parameters | Native execution path |

### 4.3 Explicit Mathematical Formulation (`ef-cloth-hair-sim` & `hosiery_anisotropic.wgsl`)

All equations below form the canonical contract shared verbatim between the headless CPU evaluator in `ef-cloth-hair-sim` (used by unit tests, formal proofs, and soak validation) and the GPU fragment/closest-hit kernel in `hosiery_anisotropic.wgsl`.

#### 4.3.1 2D Surface Deformation Gradient $\mathbf{F}_{2d}$ & Area Stretch $\lambda_{\text{area}}$

For each skinned/simulated hosiery triangle with rest pattern coordinates $(\mathbf{u}_0, \mathbf{u}_1, \mathbf{u}_2) \in \mathbb{R}^2$ and deformed world-space vertices $(\mathbf{p}_0, \mathbf{p}_1, \mathbf{p}_2) \in \mathbb{R}^3$, construct an orthonormal tangent basis $(\hat{\mathbf{e}}_1, \hat{\mathbf{e}}_2)$ lying in the deformed triangle plane:

$$\mathbf{d}_1 = \mathbf{p}_1 - \mathbf{p}_0, \qquad \mathbf{d}_2 = \mathbf{p}_2 - \mathbf{p}_0, \qquad \hat{\mathbf{e}}_1 = \frac{\mathbf{d}_1}{\|\mathbf{d}_1\|}, \qquad \hat{\mathbf{n}} = \frac{\mathbf{d}_1 \times \mathbf{d}_2}{\|\mathbf{d}_1 \times \mathbf{d}_2\|}, \qquad \hat{\mathbf{e}}_2 = \hat{\mathbf{n}} \times \hat{\mathbf{e}}_1$$

Project deformed edges into the local 2D plane to form $\mathbf{D}_s$ and multiply by the precomputed rest inverse $\mathbf{D}_m^{-1}$:

$$\mathbf{D}_s = \begin{bmatrix} \mathbf{d}_1 \cdot \hat{\mathbf{e}}_1 & \mathbf{d}_2 \cdot \hat{\mathbf{e}}_1 \\ 0 & \mathbf{d}_2 \cdot \hat{\mathbf{e}}_2 \end{bmatrix}, \qquad \mathbf{D}_m = \begin{bmatrix} \mathbf{u}_1 - \mathbf{u}_0 & \mathbf{u}_2 - \mathbf{u}_0 \end{bmatrix}, \qquad \mathbf{F}_{2d} = \mathbf{D}_s \mathbf{D}_m^{-1} \in \mathbb{R}^{2\times 2}$$

- **Area stretch ratio (clamped for numerical safety):**

$$\lambda_{\text{area}} = \operatorname{clamp}\!\left(\det(\mathbf{F}_{2d}),\; \lambda_{\min},\; \lambda_{\max}\right), \qquad \lambda_{\min} = 0.45,\quad \lambda_{\max} = 4.0$$

  Values $\lambda_{\text{area}} > 1$ correspond to tension (stretched thigh, bent knee front); values $\lambda_{\text{area}} < 1$ correspond to axial compression (micro-wrinkle slack behind the knee or above the ankle).

- **Principal stretches $(\sigma_1, \sigma_2)$** (via closed-form $2\times 2$ symmetric eigendecomposition of the right Cauchy–Green tensor $\mathbf{C}_{2d} = \mathbf{F}_{2d}^{\top} \mathbf{F}_{2d}$):

$$\sigma_{1,2} = \sqrt{\max\!\left(\frac{\operatorname{tr}(\mathbf{C}_{2d}) \pm \sqrt{\max\!\left(\operatorname{tr}(\mathbf{C}_{2d})^2 - 4\det(\mathbf{C}_{2d}),\; 0\right)}}{2},\; \varepsilon_{\sigma}\right)}$$

  $\sigma_1 \ge \sigma_2 > 0$ drive directional pore opening, micro-wrinkle amplitude ($\max(0, 1 - \sigma_2)$), elastic skin indentation, and tear-initiation thresholds ($\sigma_1 > \sigma_{\text{yield}}$).

#### 4.3.2 Strain-Coupled Beer–Lambert Grazing Transmittance & Rim-Gloss Opacity Slingshot

Under incompressible radial/biaxial filament stretching, yarn cross-sectional thickness scales inversely with the surface area stretch ratio $\lambda_{\text{area}}$. Combining thickness thinning with the oblique ray path through the knitted shell at viewing angle cosine $\cos\theta_v = \operatorname{clamp}(\mathbf{n} \cdot \mathbf{v}, 0, 1)$ yields the **effective optical path length** $L$ and **spectral transmittance** $\mathbf{T}$:

$$L(\lambda_{\text{area}}, \cos\theta_v) = \frac{L_0}{\lambda_{\text{area}} \cdot \max(\cos\theta_v,\; \varepsilon)}, \qquad \mathbf{T}(\lambda_{\text{area}}, \cos\theta_v) = \exp\!\left(-\boldsymbol{\sigma}_t \cdot L\right)$$

where:

- $L_0 > 0$ is the rest-state effective fabric thickness (meters or dimensionless normalized thickness matched to $\boldsymbol{\sigma}_t$),
- $\boldsymbol{\sigma}_t = (\sigma_{t,r}, \sigma_{t,g}, \sigma_{t,b}) \ge \mathbf{0}$ is the per-channel dye/filament extinction coefficient (warmer red bleed-through on dark silk occurs naturally when $\sigma_{t,r} < \sigma_{t,g} \le \sigma_{t,b}$),
- $\varepsilon > 0$ (default `0.06`) prevents division-by-zero and bounds grazing optical depth smoothly without NaN/Inf.

**Rim-gloss opacity slingshot:** Because $\cos\theta_v$ enters the denominator of $L$:

1. **Head-on (`cos θ_v → 1`, stretched thigh `λ_area > 1`):** Optical path length $L$ drops to its minimum, driving $T$ high so warm subsurface-scattered skin tone glows clearly through the dyed nylon veil.
2. **Grazing limb silhouette (`cos θ_v → ε+`):** Optical path length $L$ spikes rapidly while Fresnel surface reflection $F_s(\cos\theta_v)$ simultaneously rises. Transmittance plunges toward zero (`1 - T → 1`), snapping the limb contour from sheer translucent skin into an opaque, deep charcoal/silk rim highlighted by crisp anisotropic sheen—the defining optical signature of sheer tights.

**Composited hosiery radiance:**

$$\mathbf{L}_o(\mathbf{v}, \mathbf{l}) = (1 - F_s(\cos\theta_v)) \cdot \mathbf{T} \odot \mathbf{L}_{\text{skin}}(\mathbf{v}, \mathbf{l}) + \left(1 - \mathbf{T}\right) \odot \mathbf{L}_{\text{fabric,diff}}(\mathbf{v}, \mathbf{l}) + \mathbf{L}_{\text{sheen}}(\mathbf{v}, \mathbf{l})$$

Here $\mathbf{L}_{\text{skin}}$ is the underlying skin layer shaded with normal-perturbed cavity AO and elastic indentation, $\mathbf{L}_{\text{fabric,diff}}$ is the absorbed/multiple-scattered dyed fiber body term (dominant in matte `80D` tights), and $\mathbf{L}_{\text{sheen}}$ is the tangent-aligned microcylinder specular term described next.

#### 4.3.3 Anisotropic Microcylinder Tangent/Bitangent Sheen

We deform the rest knit wale tangent $\mathbf{t}_0$ and course bitangent $\mathbf{b}_0$ by $\mathbf{F}_{2d}$ in world space and re-orthonormalize against the perturbed shading normal $\mathbf{n}_s$:

$$\mathbf{t}' = \operatorname{normalize}\!\left(\mathbf{J}_{3\times 2}\,\mathbf{F}_{2d}\,\mathbf{t}_0 - \mathbf{n}_s(\mathbf{n}_s \cdot (\mathbf{J}_{3\times 2}\,\mathbf{F}_{2d}\,\mathbf{t}_0))\right), \qquad \mathbf{b}' = \operatorname{normalize}(\mathbf{n}_s \times \mathbf{t}')$$

Following **Sadeghi et al. (2013)** and **Irawan & Marschner (2012)**, the microcylinder sheen combines two orthogonally weighted yarn orientations (wale filaments along $\mathbf{t}'$, interlocking course loops along $\mathbf{b}'$):

$$D_{\text{micro}}(\mathbf{h}; \mathbf{t}', \mathbf{b}') = w_t \, \mathcal{G}_{\text{norm}}\!\left(\mathbf{t}' \cdot \mathbf{h}; \alpha_t\right) + w_b \, \mathcal{G}_{\text{norm}}\!\left(\mathbf{b}' \cdot \mathbf{h}; \alpha_b\right)$$

with normalized longitudinal-Gaussian microcylinder kernel (shifted smoothly by filament twist angle $\psi_{\text{shift}}$ for dual-tone nylon/silk color shift):

$$\mathcal{G}_{\text{norm}}(u; \alpha) = \frac{1}{\alpha \sqrt{2\pi}} \exp\!\left(-\frac{u^2}{2\alpha^2}\right) \cdot \max\!\left(1 - u^2,\; \varepsilon_g\right)^{-1/2}$$

- Tight longitudinal roughness ($\alpha_t \approx 0.14\text{–}0.24$) paired with broader azimuthal spread ($\alpha_b \approx 0.35\text{–}0.60$) produces long satin sheen bands sweeping vertically along calves and thighs while rolling naturally around leg curvature.
- A secondary broader lobe ($2.2\times \alpha_t$) tinted slightly toward the dye albedo reproduces the subtle pearlized silk viewing-angle shift seen in `15D` sheer silk stockings.
- **Stretch-coupled sheen:** Stretching increases fiber alignment along $\sigma_1$, tightening the effective specular roughness along the principal stretch direction by $\alpha_{\text{eff}} = \alpha / \sqrt{\lambda_{\text{area}}}$ (clamped to `[0.06, 1.0]`).

#### 4.3.4 Analytical `fwidth` / Ray-Differential Band-Limited Diamond & Hex Fishnet SDF

Conventional alpha-tested fishnet textures produce severe Moiré shimmering, pixel popping, and temporal boiling under rasterizers, hardware path tracers, **DLSS Ray Reconstruction**, **AMD FSR**, and **Intel XeSS**. We replace texture sampling with an **exact analytical SDF** band-limited to the active pixel or ray footprint width $w_{\text{fp}}$:

**Footprint width computation (unified across raster & path tracing):**

- **Raster / G-buffer pass:** $w_{\text{fp}} = \max\!\left(\operatorname{length}(\mathrm{fwidth}(\mathbf{u}_{\text{cell}})),\; 10^{-4}\right)$
- **Path tracer / RT closest-hit pass:** Derive UV ray differentials $(\Delta\mathbf{u}_x, \Delta\mathbf{u}_y)$ from ray cone / pixel differentials $(\partial\mathbf{p}/\partial x, \partial\mathbf{p}/\partial y)$ projected onto the triangle inverse Jacobian, setting $w_{\text{fp}} = \max\!\left(\max(\|\Delta\mathbf{u}_x\|, \|\Delta\mathbf{u}_y\|),\; 10^{-4}\right)$

**Diamond lattice SDF** (cell frequency $(f_u, f_v)$, cord half-radius $r_c$):

$$\mathbf{p} = \operatorname{fract}\!\left(\mathbf{u} \cdot (f_u, f_v)\right) - 0.5, \qquad d_{\text{diamond}}(\mathbf{p}) = \left|\,|\mathbf{p}_x| + |\mathbf{p}_y| - 0.5\,\right| - r_c$$

A smooth knot-junction fillet adds radius $r_k = 1.65\,r_c$ at the four diamond vertices:

$$d_{\text{knot,dia}}(\mathbf{p}) = \min\!\left(\|\mathbf{p} - (\pm 0.5, 0)\|,\; \|\mathbf{p} - (0, \pm 0.5)\|\right) - r_k$$

$$d_{\text{dia}}(\mathbf{p}) = \operatorname{smin}\!\left(d_{\text{diamond}}(\mathbf{p}),\; d_{\text{knot,dia}}(\mathbf{p}),\; k_{\text{fillet}}\right)$$

**Hexagonal lattice SDF** (aspect-corrected honeycomb tiling with $\mathbf{s} = (1, \sqrt{3})$):

$$\mathbf{p}_a = \operatorname{mod}(\mathbf{q}, \mathbf{s}) - 0.5\,\mathbf{s}, \qquad \mathbf{p}_b = \operatorname{mod}(\mathbf{q} + 0.5\,\mathbf{s}, \mathbf{s}) - 0.5\,\mathbf{s}$$

$$\mathbf{h} = (\|\mathbf{p}_a\| < \|\mathbf{p}_b\|)\ ?\ \mathbf{p}_a : \mathbf{p}_b, \qquad d_{\text{edge,hex}}(\mathbf{h}) = \left|\,\max\!\left(\mathbf{h}_x \cdot 0.5 + |\mathbf{h}_y| \cdot \frac{\sqrt{3}}{2},\; |\mathbf{h}_x|\right) - 0.5\,\right| - r_c$$

**Strain-coupled cord thinning:** Cord half-radius scales conservatively as $r_c' = r_c / \sqrt{\max(\sigma_1, 0.5)}$ while the UV metric stretches physically under $\mathbf{F}_{2d}^{-1}$, keeping individual cord volume constant as holes expand across the thigh.

**Energy-conserving analytical anti-aliasing & Moiré elimination:**

Let $c_0 \in (0, 1)$ denote the exact analytic rest-pose cord coverage fraction of one repeating cell (for the diamond SDF $\big||p_x| + |p_y| - 0.5\big| \le r_c'$ on $[-\tfrac{1}{2}, \tfrac{1}{2}]^2$ with $0 \le r_c' \le \tfrac{1}{2}$, the exact base-cord area is $c_0(r_c') = 4 r_c' (1 - r_c')$, matching `0` at $r_c' = 0$ and `1` at $r_c' = 0.5$, before adding any optional knot fillet term). Define the smooth resolution-fade weight:

$$m(w_{\text{fp}}) = \operatorname{smoothstep}(0.25,\; 0.75,\; w_{\text{fp}})$$

$$c_{\text{local}}(d, w_{\text{fp}}) = 1 - \operatorname{smoothstep}(-0.5\,w_{\text{fp}},\; +0.5\,w_{\text{fp}},\; d)$$

$$c_{\text{filtered}} = \operatorname{mix}\!\left(c_{\text{local}}(d, w_{\text{fp}}),\; c_0,\; m(w_{\text{fp}})\right)$$

- **Near field ($w_{\text{fp}} \le 0.25$):** Razor-sharp anti-aliased individual cords, knot fillets, normal bumps, and skin bulge.
- **Mid/far field ($w_{\text{fp}} \ge 0.75$):** Seamless analytical convergence to the exact DC-preserving mean coverage $c_0$—eliminating high-frequency aliasing, shimmering, and darkening artifacts across **DLSS-RR**, **AMD FSR**, **Intel XeSS**, and stochastic path tracers with **zero brightness shift**.
- **Denoiser guide buffers:** Emit un-multiplied demodulated cord/skin diffuse albedo, specular color, roughness, surface normal (blended via $1 - m(w_{\text{fp}})$ so far-field normals settle cleanly to the macro limb normal), and exact mesh motion vectors.

#### 4.3.5 Skin-Bulge Normal Perturbation & Cavity Occlusion

Where tight elastic fishnet cords, garter bands, lace trim, or shoe straps compress soft skin, two secondary micro-relief cues produce unmistakable tactile weight without requiring dense mesh tessellation:

- **Elastic indentation & bulge height field:**

$$h_{\text{skin}}(d, \kappa) = \kappa \cdot \left[ -w_{\text{indent}} \cdot \operatorname{smoothstep}(r_c',\; 0,\; d + r_c') + w_{\text{bulge}} \cdot \exp\!\left(-\frac{(d - r_{\text{peak}})^2}{2 s_b^2}\right) \right]$$

  where tension factor $\kappa = \operatorname{clamp}(\alpha_{\text{elastic}} \cdot (\lambda_{\text{area}} - 0.85), 0, 1)$ scales bulge depth continuously with local stretch (strongest along upper thighs under garter bands and beneath taut fishnet knots; minimal on slack calves).

- **Analytical normal perturbation:** Compute height gradients $(\partial h_{\text{skin}}/\partial u, \partial h_{\text{skin}}/\partial v)$ directly via the SDF gradient $\nabla_{\mathbf{u}} d$ (faded by $1 - m(w_{\text{fp}})$ to preserve Moiré freedom), projecting into tangent space around $\mathbf{n}_s$.
- **Subtle cord & knot ambient occlusion:**

$$A_{\text{knot}}(d, d_{\text{knot}}) = 1 - \kappa \cdot \left[ a_{\text{cord}} \cdot \exp\!\left(-\frac{\max(d, 0)}{s_{\text{ao}}}\right) + a_{\text{knot}} \cdot \exp\!\left(-\frac{\max(d_{\text{knot}}, 0)}{0.7\,s_{\text{ao}}}\right) \right]$$

  applied strictly to diffuse/indirect skin terms (never crushing specular highlights on synthetic cords).

#### 4.3.6 Real-Time Tear / Ladder-Run Mask State

An optional persistent single-channel/two-channel mask (`tear_mask`: `R` = hole alpha, `G` = frayed rim wear) drives dynamic snags without remeshing:

- **Initiation:** When local principal tension exceeds preset yield ($\sigma_1 > \sigma_{\text{yield}}$) combined with an impact/snag event, seed a circular hole kernel at the hit UV coordinate.
- **Orthotropic ladder propagation:** Every `120 Hz` tick, advance active run fronts preferentially along vertical wale columns ($v_{\text{wale}} \gg v_{\text{course}}$) in proportion to $(\sigma_1 - \sigma_{\text{elastic\_floor}})_+$, clamping total run velocity so tears unfold readably.
- **Edge shading:** Pixels inside `R > 0.5` drop fabric coverage to zero (revealing unoccluded skin), while narrow collar pixels (`0.1 < G <= 1.0`) darken slightly, boost roughness, and add subtle outward-curled normal offset mimicking snapped elastic filaments.

### 4.4 Reference WGSL Kernel Layout (`hosiery_anisotropic.wgsl`)

```wgsl
struct HosieryMaterialParams {
    extinction_rgb_l0: vec4<f32>,    // xyz: sigma_t (RGB), w: rest thickness L0
    roughness_aniso_eps: vec4<f32>,  // x: alpha_t, y: alpha_b, z: shift_angle, w: min_cos_eps
    pattern_cfg: vec4<f32>,          // x: pattern_id (0=knit, 1=dia, 2=hex, 3=lace), y: freq_u, z: freq_v, w: cord_radius
    indent_ao_cfg: vec4<f32>,        // x: bulge_amp, y: knot_ao, z: cord_ao, w: rest_coverage_c0
    fabric_albedo_f0: vec4<f32>,     // xyz: dyed fabric diffuse albedo, w: dielectric F0
    sheen_tint_yield: vec4<f32>,     // xyz: grazing sheen tint, w: elastic tension scale
};

fn beer_lambert_transmittance(
    sigma_t: vec3<f32>,
    l0: f32,
    lambda_area: f32,
    cos_theta_v: f32,
    eps: f32,
) -> vec3<f32> {
    let denom = max(lambda_area, 0.45) * max(cos_theta_v, eps);
    let optical_path = max(l0, 0.0) / denom;
    return exp(-max(sigma_t, vec3<f32>(0.0)) * optical_path);
}

fn band_limited_coverage(sdf: f32, footprint_w: f32, rest_coverage_c0: f32) -> f32 {
    let w = max(footprint_w, 1e-4);
    let local_cov = 1.0 - smoothstep(-0.5 * w, 0.5 * w, sdf);
    let fade = smoothstep(0.25, 0.75, w);
    return mix(local_cov, rest_coverage_c0, fade);
}
```

> Both CPU (`ef-cloth-hair-sim`) and GPU (`hosiery_anisotropic.wgsl`) share identical parameter packing, clamp constants (`lambda_min = 0.45`, `lambda_max = 4.0`, `eps = 0.06`), and coverage fade thresholds (`0.25`, `0.75`) so offline verification matches on-screen rendering bit-for-semantics.

---

## 5. Denier & Pattern Presets Table

All numeric defaults below represent canonical starting presets in `ef-cloth-hair-sim` (calibrated for dark-charcoal/noir base dye unless overridden by character tint multipliers). Optical thickness $L_0$ is normalized so $L_0 = 1.0$ maps to nominal single-layer medium knit.

| Preset Name | Denier | Pattern Kind | $L_0$ | Extinction $\boldsymbol{\sigma}_t$ (R, G, B) | Roughness ($\alpha_t / \alpha_b$) | Aniso Ratio | Coverage $c_0$ | Compliance $\alpha$ | Stretch Yield $\sigma_{\text{yield}}$ | Indent Depth (mm) | Typical Surface Role |
| --- | ---: | --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| **`5D Ultra-Sheer`** | `5D` | Continuous Knit | `0.18` | `(1.65, 2.05, 2.30)` | `0.13 / 0.42` | `3.2×` | `1.00` (sheer) | `4.5e-4` | `1.55` | `0.05` | Cosmetic gossamer evening veil; vivid skin bleed-through, razor grazing rim |
| **`15D Sheer Silk`** | `15D` | Continuous Knit | `0.36` | `(2.10, 2.55, 2.80)` | `0.16 / 0.46` | `2.9×` | `1.00` (sheer) | `3.4e-4` | `1.70` | `0.10` | Signature silky thigh-highs & tights; strong rim-gloss opacity slingshot |
| **`40D Semi-Opaque`** | `40D` | Continuous Knit | `0.82` | `(2.85, 3.15, 3.35)` | `0.26 / 0.52` | `2.0×` | `1.00` (semi) | `2.2e-4` | `1.95` | `0.18` | Everyday opaque-leaning tights; subtle knee/thigh skin warmth under flexion |
| **`80D Matte Tights`** | `80D` | Continuous Knit | `1.55` | `(4.20, 4.35, 4.45)` | `0.48 / 0.64` | `1.3×` | `1.00` (matte) | `1.5e-4` | `2.20` | `0.24` | Heavy winter velvet/matte tights; diffuse body dominates, minimal bleed |
| **`Fishnet Fine`** | `~20D` cord | Diamond SDF (`f = 180×150`) | `0.65` | `(5.20, 5.20, 5.30)` | `0.22 / 0.40` | `1.8×` | `0.28` | `2.8e-4` | `2.10` | `0.42` | Fine micro-mesh stockings; rapid smooth band-limiting eliminates Moiré |
| **`Fishnet Wide`** | `~40D` cord | Diamond / Hex SDF (`f = 68×56`) | `0.95` | `(6.00, 6.00, 6.10)` | `0.24 / 0.38` | `1.6×` | `0.18` | `3.0e-4` | `2.35` | `0.78` | Bold statement fishnets; prominent elastic skin bulge & knot cavity AO |
| **`Lace / Garter Trim`** | `~50D` lace | Mask + Hex SDF (`f = 96×96`) | `1.10` | `(4.80, 4.95, 5.10)` | `0.30 / 0.50` | `1.7×` | `0.46` | `1.1e-4` | `2.05` | `1.05` | Elastic stay-up welt, garter straps, floral borders with crisp skin indentation |

---

## 6. Formal Verification & Safety Targets

`ef-cloth-hair-sim` treats optical monotonicity, numerical finiteness, and bounded memory as machine-checked invariants rather than informal comments.

| Tool | Target Domain | Mandatory Properties Proven / Checked |
| --- | --- | --- |
| **Lean 4** (`4.35.0`) | Continuous mathematical model | 1. **Beer–Lambert stretch monotonicity:** $\forall L_0 > 0, \sigma_t \ge 0, \varepsilon > 0, \lambda > 0, c \in [0, 1]$, $\dfrac{\partial T}{\partial \lambda_{\text{area}}} = \dfrac{\sigma_t L_0}{\lambda_{\text{area}}^2 \max(c, \varepsilon)} T \ge 0$.<br>2. **Grazing-angle monotonicity:** $\dfrac{\partial T}{\partial \cos\theta_v} = \dfrac{\sigma_t L_0}{\lambda_{\text{area}} \cos^2\theta_v} T \ge 0$ for $\cos\theta_v > \varepsilon$ and $0$ for $\cos\theta_v < \varepsilon$ (continuous at $\cos\theta_v = \varepsilon$).<br>3. **Physical range:** $0 < T \le 1$ across the entire domain.<br>4. **Band-limited coverage convergence:** $\lim_{w_{\text{fp}} \to \infty} c_{\text{filtered}}(d, w_{\text{fp}}) = c_0$ uniformly in $d$ (zero DC brightness drift). |
| **Kani** (`0.68.0`, zero `kani::assume`) | Bounded bit-exact Rust harnesses | 1. **Discrete monotonicity:** IEEE-754 finite inputs satisfying $\lambda_2 \ge \lambda_1 > 0$ yield `T(lambda_2) >= T(lambda_1)` (and analogously for $\cos\theta_v$).<br>2. **Zero-NaN XPBD projection:** Degenerate zero-length edges, collinear hinges, zero inverse-mass anchors, and coincident particles produce strictly finite output positions and unit-norm quaternions (`|\|q\| - 1| <= 1e-5`).<br>3. **Bounded SDF coverage:** `band_limited_coverage` outputs finite values inside `[0.0, 1.0]` for all finite inputs.<br>4. **Strict arena upper bounds:** Enqueue/step paths return typed errors instead of panicking or growing past `SimulationArenaBudget`. |
| **Verus** | Unbounded inductive invariants (`∀ N`) | Particle/constraint index validity, seam partner symmetry ($\text{seam}(a) = b \iff \text{seam}(b) = a$), and total arena slot conservation across arbitrary entity counts $N$. |
| **Miri** (`-Zmiri-tree-borrows -Zmiri-strict-provenance`, leak detection ON) | Pure-Rust `ef-cloth-hair-sim` suite | Zero undefined behavior, zero aliasing violations, zero strict-provenance errors, and zero leaked allocations across full multi-hundred-tick headless soaks. |
| **Loom** (`0.7`) | Concurrent handoff queues | Weak-memory race-freedom on the single-producer/single-consumer ring buffer transferring read-only extraction snapshots from the `120 Hz` physics thread to render extraction. |

### 6.1 Acceptance Test Checklist

Before any preset, shader revision, or solver change promotes to release:

- **Headless `ef-cloth-hair-sim` soak:** `10,000` ticks at `120 Hz` across all 7 hosiery presets, 4 hair support zones, and crowded skirt self-collision stress poses with zero `NaN`/`Inf`, zero heap allocations post-initialization, and deterministic state-hash match across repeated runs.
- **Rim-gloss & stretch validation:** Verify monotonic luminance increase under axial stretch ($\lambda_{\text{area}} = 1.0 \to 1.8$) and monotonic opacity increase from normal incidence ($\cos\theta_v = 1.0$) to limb silhouette ($\cos\theta_v = 0.06$).
- **Moiré & denoiser sweep:** Inspect `Fishnet Fine` and `Fishnet Wide` from `0.3 m` close-up through `15 m` distance across hardware path tracing, DLSS-RR, FSR, and XeSS—confirm zero sparkling, zero temporal boiling, and stable mean brightness across the LOD transition band $w_{\text{fp}} \in [0.25, 0.75]$.
- **Contact & tear checks:** Confirm zero scalp/cheek clipping on `Temple` bangs, zero skirt/thigh interpenetration during extreme lunge poses, smooth shoe-strap indentation, and directional wale-dominant ladder-run propagation above $\sigma_{\text{yield}}$.

---

## 7. Bibliography

1. **Chiang, M. J.-Y., Bitterli, B., Tappan, C., & Burley, B.** (2016). *A Practical and Controllable Hair and Fur Model for Production Path Tracing*. Eurographics Symposium on Rendering / *Computer Graphics Forum*.
2. **Dai, M., Chen, Y., & Song, Y.** *Shared Neural Representation for Real-Time Fabric Rendering*. *Computers & Graphics*.
3. **Grinspun, E., Hirani, A. N., Desbrun, M., & Schröder, P.** (2003). *Discrete Shells*. Proceedings of the ACM SIGGRAPH / Eurographics Symposium on Computer Animation (SCA).
4. **Irawan, P., & Marschner, S.** (2012). *Specular Reflection from Woven Cloth*. *ACM Transactions on Graphics (TOG)*, Vol. 31, No. 1, Article 11.
5. **Kugelstadt, T., & Schömer, E.** (2016). *Position and Orientation Based Cosserat Rods*. Proceedings of the ACM SIGGRAPH / Eurographics Symposium on Computer Animation (SCA).
6. **Li, M., Ferguson, Z., Schneider, T., Langlois, T., Zorin, D., Panozzo, D., Jiang, C., & Kaufman, D. M.** (2020). *Incremental Potential Contact: Intersection- and Inversion-free Large Deformation Dynamics*. *ACM Transactions on Graphics (SIGGRAPH 2020)*, Vol. 39, No. 4, Article 49.
7. **Macklin, M., Müller, M., & Chentanez, N.** (2016). *XPBD: Position-Based Simulation of Compliant Constrained Dynamics*. Proceedings of the 9th International Conference on Motion in Games (ACM SIGGRAPH MiG).
8. **Marschner, S. R., Jensen, H. W., Cammarano, M., Worley, S., & Hanrahan, P.** (2003). *Light Scattering from Human Hair Fibers*. *ACM Transactions on Graphics (SIGGRAPH 2003)*.
9. **Montazeri, Z., Gammelmark, S. B., Jensen, H. W., & Zhao, S.** (2021). *A Practical Ply-Based Appearance Modeling for Knitted Fabrics*. Eurographics Symposium on Rendering (EGSR) / *Computer Graphics Forum*.
10. **Montazeri, Z., Gammelmark, S. B., Zhao, S., & Jensen, H. W.** (2020). *A Practical Ply-Based Appearance Model of Woven Fabrics*. *ACM Transactions on Graphics (SIGGRAPH 2020)*.
11. **NVIDIA Research.** *Real-Time Neural Appearance Models*. *ACM Transactions on Graphics (SIGGRAPH)*.
12. **Sadeghi, I., Bisker, O., De Deken, J., & Jensen, H. W.** (2013). *A Practical Microcylinder Appearance Model for Cloth Rendering*. *ACM Transactions on Graphics (TOG)*.
13. **Sakura Rabbit.** *Real-Time Stocking, Tights, Silk Micro-Fiber Sheen & Interactive Fabric Physics Demonstrations* (YouTube technical showcases; profiled in *80 Level*, *"Pull, Stretch & Explore Realistic Stocking Physics In Unity"*).
14. **Soh, G. Y., & Montazeri, Z.** (2024). *Neural Appearance Model for Cloth Rendering*. Eurographics Symposium on Rendering (EGSR) / *Computer Graphics Forum*.
15. **Zhu, J., Jarabo, A., Aliaga, C., Yan, L.-Q., & Chiang, M. J.-Y.** (2023). *A Realistic Surface-based Cloth Rendering Model*. *ACM Transactions on Graphics (SIGGRAPH 2023)*.
16. **Zhu, J., Montazeri, Z., Aubry, J.-M., Yan, L.-Q., & Weidlich, A.** (2023). *A Practical and Hierarchical Yarn-based Shading Model for Cloth*. Eurographics Symposium on Rendering (EGSR) / *Computer Graphics Forum* (Best Paper Award).
