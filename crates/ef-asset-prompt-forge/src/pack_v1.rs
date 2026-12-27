#![forbid(unsafe_code)]
//! Wave-1 Clean-Room Replacement Asset Prompt Pack (50 briefs across all six
//! [`AssetDomain`] categories).
//!
//! Covers:
//! - 14 `CardArt2D` flagship commander, spell, artifact, and land briefs
//! - 10 `CharacterModel3D` orthographic turnaround + rig/bone-chain briefs
//! - 8 `GarmentMaterialPreset` briefs spanning all four real-world optical
//!   regimes plus sheer tulle sleeves, glossy crimson vinyl with rose-gold
//!   studs, scalloped floral lace cuff skindentation, and abyssal starry-void
//!   parallax limbs
//! - 6 `EnvironmentArena3D` tabletop arena vista briefs
//! - 6 `MusicStemTrack` 3-layer adaptive exploration/combat/climax briefs
//! - 6 `VoiceDesignProfile` OmniVoice commercial persona briefs (all enforcing
//!   [`COMMERCIAL_NARRATOR_FALLBACK_UUID`])

use std::fmt::Write as _;

use crate::generator::{
    BoneChainSpec, COMMERCIAL_NARRATOR_FALLBACK_UUID, CardArtPromptSpec, CharacterRigPromptSpec,
    DomainPromptSpec, EmittedPromptPack, EnvironmentArenaPromptSpec, GarmentMaterialSpec,
    GeneratorError, MusicStemPromptSpec, ReplacementBrief, StemLayerSpec, VoiceDesignPromptSpec,
    generate_prompt_pack, render_prompt_pack_markdown, sha256_hex,
};
use crate::lifecycle::{
    AssetDomain, AssetLifecycleRecord, AssetLifecycleRegistry, AssetOriginState, LifecycleError,
};
use crate::style_fusion::{StyleFusionEngine, StylePillar, StyleWeights};

/// Canonical identifier for the Wave-1 50-brief clean-room prompt pack.
pub const WAVE1_PACK_ID: &str = "wave-1-clean-room-v1";

/// Expected total count of Wave-1 clean-room replacement briefs.
pub const WAVE1_PACK_BRIEF_COUNT: usize = 50;

/// Expected per-domain brief counts for Wave-1 (`14 + 10 + 8 + 6 + 6 + 6 = 50`).
pub const WAVE1_DOMAIN_COUNTS: [(AssetDomain, usize); 6] = [
    (AssetDomain::CardArt2D, 14),
    (AssetDomain::CharacterModel3D, 10),
    (AssetDomain::GarmentMaterialPreset, 8),
    (AssetDomain::EnvironmentArena3D, 6),
    (AssetDomain::MusicStemTrack, 6),
    (AssetDomain::VoiceDesignProfile, 6),
];

/// Builds the complete 50-brief Wave-1 Clean-Room Replacement Asset Prompt Pack.
#[must_use]
pub fn wave1_replacement_briefs() -> Vec<ReplacementBrief> {
    let mut briefs = Vec::with_capacity(WAVE1_PACK_BRIEF_COUNT);
    briefs.extend(card_art_briefs());
    briefs.extend(character_rig_briefs());
    briefs.extend(garment_material_briefs());
    briefs.extend(environment_arena_briefs());
    briefs.extend(music_stem_briefs());
    briefs.extend(voice_design_briefs());
    briefs
}

/// Returns Wave-1 briefs filtered to a single [`AssetDomain`].
#[must_use]
pub fn wave1_briefs_by_domain(domain: AssetDomain) -> Vec<ReplacementBrief> {
    wave1_replacement_briefs()
        .into_iter()
        .filter(|brief| brief.domain == domain)
        .collect()
}

/// Seeds an [`AssetLifecycleRegistry`] from all 50 Wave-1 briefs.
pub fn wave1_lifecycle_registry() -> Result<AssetLifecycleRegistry, LifecycleError> {
    let mut registry = AssetLifecycleRegistry::new();
    for brief in wave1_replacement_briefs() {
        let prompt_pack_id = format!("pp-{}-v1", brief.asset_id);
        registry.register(AssetLifecycleRecord {
            asset_id: brief.asset_id,
            title: brief.title,
            domain: brief.domain,
            state: brief.initial_state,
            temporary_source_ref: brief.temporary_source_ref,
            candidate_artifact_ref: None,
            final_artifact_ref: None,
            final_sha256: None,
            prompt_pack_id,
            notes: "seeded from wave-1 clean-room replacement prompt pack".to_owned(),
        })?;
    }
    Ok(registry)
}

/// Generates and clean-room-lints all 50 Wave-1 [`EmittedPromptPack`] records.
pub fn generate_wave1_prompt_packs(
    engine: &StyleFusionEngine,
) -> Result<Vec<EmittedPromptPack>, GeneratorError> {
    wave1_replacement_briefs()
        .iter()
        .map(|brief| generate_prompt_pack(brief, engine))
        .collect()
}

/// Computes the deterministic SHA-256 hex digest covering an ordered slice of
/// emitted prompt packs (pack ID + per-pack determinism digest).
pub fn compute_wave1_pack_digest(packs: &[EmittedPromptPack]) -> Result<String, GeneratorError> {
    let entries: Vec<(&str, &str, &str)> = packs
        .iter()
        .map(|pack| {
            (
                pack.prompt_pack_id.as_str(),
                pack.domain.as_str(),
                pack.determinism_digest.as_str(),
            )
        })
        .collect();
    let payload = serde_json::to_vec(&entries)?;
    Ok(sha256_hex(&payload))
}

/// Renders the consolidated pure-ASCII Markdown document for all emitted
/// Wave-1 prompt packs.
pub fn render_wave1_pack_markdown(packs: &[EmittedPromptPack]) -> Result<String, GeneratorError> {
    let pack_digest = compute_wave1_pack_digest(packs)?;
    let mut out = String::new();

    let _ = writeln!(out, "# Wave-1 Clean-Room Replacement Asset Prompt Pack");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Deterministic, trademark-free replacement production briefs emitted by `ef-asset-prompt-forge` (`pack_v1.rs`)."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "## Pack Metadata");
    let _ = writeln!(out);
    let _ = writeln!(out, "- **Pack ID**: `{WAVE1_PACK_ID}`");
    let _ = writeln!(out, "- **Total Briefs**: `{}`", packs.len());
    let _ = writeln!(out, "- **Pack SHA-256 Digest**: `{pack_digest}`");
    let _ = writeln!(
        out,
        "- **Commercial Narrator Fallback UUID**: `{COMMERCIAL_NARRATOR_FALLBACK_UUID}`"
    );
    let _ = writeln!(
        out,
        "- **Clean-Room Lint Gate**: `{}`",
        if packs.iter().all(|pack| pack.clean_room_lint_passed) {
            "PASS (0 violations)"
        } else {
            "FAIL"
        }
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## Domain Coverage");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Domain | Count |");
    let _ = writeln!(out, "| --- | ---: |");
    for domain in AssetDomain::ALL {
        let count = packs.iter().filter(|pack| pack.domain == domain).count();
        let _ = writeln!(out, "| `{domain}` | {count} |");
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Aesthetic Style Pillars");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Pillar | Display Name | Visual Emphasis |");
    let _ = writeln!(out, "| --- | --- | --- |");
    for pillar in StylePillar::ALL {
        let _ = writeln!(
            out,
            "| {:?} | {} | {} |",
            pillar,
            pillar.display_name(),
            pillar.visual_descriptor()
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Brief Index");
    let _ = writeln!(out);
    let _ = writeln!(out, "| # | Asset ID | Title | Domain | Digest (12-char) |");
    let _ = writeln!(out, "| ---: | --- | --- | --- | --- |");
    for (idx, pack) in packs.iter().enumerate() {
        let short_digest = &pack.determinism_digest[..pack.determinism_digest.len().min(12)];
        let _ = writeln!(
            out,
            "| {} | `{}` | {} | `{}` | `{}` |",
            idx + 1,
            pack.asset_id,
            pack.title,
            pack.domain,
            short_digest
        );
    }
    let _ = writeln!(out);

    for (idx, pack) in packs.iter().enumerate() {
        let _ = writeln!(out, "---");
        let _ = writeln!(out);
        let _ = writeln!(out, "<!-- brief:{:02}:{} -->", idx + 1, pack.asset_id);
        let _ = writeln!(out);
        let section = render_prompt_pack_markdown(pack);
        out.push_str(&section);
        let _ = writeln!(out);
    }

    Ok(out)
}

/// Generates all 50 Wave-1 packs with the default [`StyleFusionEngine`] and
/// renders the consolidated pure-ASCII Markdown document.
pub fn build_wave1_pack_markdown() -> Result<String, GeneratorError> {
    let engine = StyleFusionEngine::default();
    let packs = generate_wave1_prompt_packs(&engine)?;
    render_wave1_pack_markdown(&packs)
}

fn card_art_briefs() -> Vec<ReplacementBrief> {
    vec![
        card_brief(
            "w1-card-cmdr-astral-marshal",
            "Orin Vesper",
            "commander celestial rail marshal",
            StyleWeights::astral_opera(),
            "poised three-quarter stride lifting a brass vernier baton across a windswept sky-rail prow",
            &[
                "brass vernier conductor baton",
                "floating orbital sextant ring",
                "tailored indigo coat with scalloped silver cuff lining",
            ],
            "elevated glass-and-brass viaduct curving through a soft cobalt nebula sea lit by lantern buoys",
            "5:7",
            [1500, 2100],
            "diagonal golden-spiral lead line rising from lower-left rail girder to upper-right baton glint",
            "lower 28% calm indigo mist apron with low micro-contrast for commander rules box",
            &[
                "cobalt midnight",
                "champagne brass",
                "porcelain ivory",
                "cyan starlight",
            ],
            "clean cel-PBR silhouette clarity over atmospheric painterly cloud depth",
        ),
        card_brief(
            "w1-card-cmdr-frost-warden",
            "Helene Kaldor",
            "commander glacial citadel warden",
            StyleWeights {
                cosmic_rail: 0.25,
                resonant_kinetic: 0.30,
                victorian_noir: 0.25,
                elemental_rift: 0.15,
                urban_tactile: 0.05,
            },
            "planted heroic guard resting a silver-inlaid halberd diagonally against a frozen parapet",
            &[
                "faceted ice-prism halberd",
                "fur-rimmed baroque clasp mantle",
                "braided frost-steel shoulder cord",
            ],
            "tiered white stone bastion lashed by pale aurora ribbons and crisp windblown snow crystals",
            "5:7",
            [1500, 2100],
            "centered triangular apex anchored on crown and shoulders with diagonal cloak counterweight",
            "lower 27% muted slate snowfall haze reserved for card rules text",
            &["glacier silver", "slate blue", "frost ivory", "aurora teal"],
            "crisp cold rim light delineating silver filigree seams against swirling snow",
        ),
        card_brief(
            "w1-card-cmdr-velvet-inquisitor",
            "Clarisse Delacroix",
            "commander baroque velvet inquisitor",
            StyleWeights::noir_baroque(),
            "composed side-turned stance adjusting a scalloped floral lace cuff while leveling a slender silver rapier",
            &[
                "filigree silver basket-hilt rapier",
                "crimson wax-sealed ledger satchel",
                "ornate pewter garter clasp peeking beneath split velvet coat",
            ],
            "moonlit vaulted cathedral colonnade framed by iron lancet arches and warm sconce reflections",
            "5:7",
            [1500, 2100],
            "dramatic chiaroscuro S-curve drawing attention from candlelit lace cuff to rapier tip",
            "lower 28% velvety charcoal floor shadow keeping rules typography crisp",
            &[
                "oxblood velvet",
                "burnished silver",
                "ivory lace",
                "obsidian shadow",
            ],
            "razor-sharp chiaroscuro moonlight separation with restrained rose-gold hardware glints",
        ),
        card_brief(
            "w1-card-cmdr-rift-swordmistress",
            "Soraia Nightglass",
            "commander abyssal rift swordmistress",
            StyleWeights::abyssal_elegy(),
            "dynamic mid-pivot lunge drawing a translucent prism blade trailing starry-void ribbon wakes",
            &[
                "refraction-edged crystal sabre",
                "layered starry-void parallax cloak",
                "matte obsidian strap harness",
            ],
            "shattered mirror causeway floating above an endless indigo-violet nebula horizon",
            "5:7",
            [1500, 2100],
            "sweeping curved slash arc framing the subject head inside clear negative sky space",
            "lower 28% calm deep-violet mist plane for rules box legibility",
            &[
                "abyssal indigo",
                "neon cyan rift",
                "pale alabaster",
                "amethyst nebula",
            ],
            "interior starry-void parallax visible across cloak linings contrasted with razor crisp rim light",
        ),
        card_brief(
            "w1-card-cmdr-gilded-sovereign",
            "Valerius Solenne",
            "commander marble dawn sovereign",
            StyleWeights {
                cosmic_rail: 0.30,
                resonant_kinetic: 0.25,
                victorian_noir: 0.15,
                elemental_rift: 0.25,
                urban_tactile: 0.05,
            },
            "ascending low-angle silhouette thrusting a winged bronze sundial standard toward breaking dawn",
            &[
                "winged bronze sundial banner",
                "sculpted travertine pauldron plates",
                "sun-bleached linen sash",
            ],
            "colossal white marble amphitheater overlooking sunlit amber valleys and pale cirrus clouds",
            "5:7",
            [1500, 2100],
            "low-horizon heroic vertical column with radiating golden cloud shafts",
            "lower 26% shaded warm travertine deck band with zero high-frequency detail",
            &[
                "warm travertine",
                "burnished sun gold",
                "dawn peach",
                "cerulean zenith",
            ],
            "luminous dawn backlighting illuminating translucent gold banner edges",
        ),
        card_brief(
            "w1-card-spell-celestial-convergence",
            "Celestial Convergence",
            "sorcery astral alignment beam",
            StyleWeights::astral_opera(),
            "three concentric orbital brass rings locking into alignment above a converging column of cyan starlight",
            &[
                "engraved astrolabe rings",
                "suspended star-glass prisms",
                "drifting brass compass needles",
            ],
            "upper stratosphere dome where twin cosmic rail lines converge on a radiant focal horizon",
            "5:7",
            [1500, 2100],
            "radial symmetry funneling bright energy cleanly into the upper-center focal point",
            "lower 30% softened navy cloud deck for clean sorcery rules layout",
            &[
                "starlight cyan",
                "antique brass",
                "deep ultramarine",
                "warm white core",
            ],
            "crisp geometric optical flares without blown-out clipping",
        ),
        card_brief(
            "w1-card-spell-resonance-fracture",
            "Resonance Fracture",
            "instant acoustic shockwave burst",
            StyleWeights::kinetic_vanguard(),
            "suspended burst of crisp harmonic frequency rings shattering suspended obsidian glass shards mid-air",
            &[
                "vibrating tuning monolith",
                "faceted obsidian shard halo",
                "taut metallic resonance cables",
            ],
            "industrial-elegance acoustic chamber lined with brass baffle louvers and slate arches",
            "5:7",
            [1500, 2100],
            "explosive foreshortened radial shatter balanced by quiet dark margins",
            "lower 28% smooth slate reverberation shadow for instant text legibility",
            &[
                "electric amber",
                "gunmetal slate",
                "obsidian glass",
                "titanium silver",
            ],
            "crisp kinetic motion trails showing clean concentric wave interference",
        ),
        card_brief(
            "w1-card-spell-lacebound-decree",
            "Lacebound Decree",
            "enchantment baroque seal writ",
            StyleWeights::noir_baroque(),
            "overhead macro tableau of an ivory vellum covenant pinned by a crimson wax crest and silver filigree scales",
            &[
                "crimson rose wax seal",
                "scalloped floral lace handkerchief",
                "balanced silver apothecary scales",
            ],
            "ebony writing desk bathed in slant window moonlight with subtle drifting candle smoke",
            "5:7",
            [1500, 2100],
            "classic Dutch still-life triangle anchored around glowing wax seal center",
            "lower 28% deep matte ebony wood grain quiet zone for enchantment text",
            &[
                "crimson lacquer",
                "aged vellum",
                "moonlight silver",
                "matte ebony",
            ],
            "tactile thread-level lace cutout shadows cast cleanly across folded parchment",
        ),
        card_brief(
            "w1-card-spell-horizon-dissolve",
            "Horizon Dissolve",
            "instant abyssal rift tear",
            StyleWeights::abyssal_elegy(),
            "vertical seam opening across a mirror-still twilight sea exposing layered starry-void nebula depth behind",
            &[
                "fractured horizon glass edge",
                "neon cyan Fresnel seam",
                "floating pale prism droplets",
            ],
            "calm dusk ocean mirror reflecting fractured violet clouds and distant solitary lighthouse beacon",
            "5:7",
            [1500, 2100],
            "rule-of-thirds vertical rift tearing open dead-center calm reflection",
            "lower 26% undisturbed mirror indigo tide plane for card text box",
            &["rift violet", "neon cyan", "mirror indigo", "silver mist"],
            "clean multi-layer parallax depth read inside the torn void opening",
        ),
        card_brief(
            "w1-card-artf-orrery-chronometer",
            "Orrery Chronometer",
            "artifact astronomical pocket watch",
            StyleWeights {
                cosmic_rail: 0.40,
                resonant_kinetic: 0.15,
                victorian_noir: 0.30,
                elemental_rift: 0.10,
                urban_tactile: 0.05,
            },
            "floating hero object study of a hinged brass astrolabe chronometer radiating faint harmonic rings",
            &[
                "openwork rose-gold escapement gears",
                "miniature sapphire planetary beads",
                "velvet braided fob chain",
            ],
            "softly blurred observatory chart table lined with crisp ink star trajectories",
            "5:7",
            [1500, 2100],
            "tight centered three-quarter product macro with generous atmospheric rim glow",
            "lower 28% shaded midnight baize cloth surface for artifact rules text",
            &[
                "rose gold",
                "satin brass",
                "sapphire glass",
                "midnight baize",
            ],
            "delicate brushed anisotropic metal highlights across bevels and watch crystal",
        ),
        card_brief(
            "w1-card-artf-porcelain-sovereign-key",
            "Porcelain Sovereign Key",
            "artifact clockwork windup relic",
            StyleWeights::noir_baroque(),
            "suspended ornate glazed ivory porcelain wind-up key encircled by scalloped black lace ribbons and silver gears",
            &[
                "glazed ivory bow shaft",
                "scalloped floral lace streamer",
                "exposed clockwork pinions",
            ],
            "quiet moonlit velvet alcove dusted with subtle silver motes and hairline shadow filigree",
            "5:7",
            [1500, 2100],
            "strong vertical emblem symmetry framed by sweeping lace ribbon figure-eight",
            "lower 28% smooth obsidian velvet drape with zero visual noise",
            &[
                "glazed porcelain",
                "plum obsidian",
                "pewter silver",
                "muted blush",
            ],
            "clearcoat ceramic specular sharpness contrasted against matte velvet drape",
        ),
        card_brief(
            "w1-card-land-meridian-viaduct",
            "Meridian Glass Viaduct",
            "land brass cosmic rail bridge",
            StyleWeights::astral_opera(),
            "sweeping wide panoramic vista of twin brass rail tracks crossing a vaulted crystal viaduct suspended in space",
            &[
                "riveted champagne-brass arches",
                "translucent cyan guide lamps",
                "distant sleek passenger carriage",
            ],
            "luminous indigo nebula basin fading into serene dawn starlight across the horizon",
            "16:9",
            [2560, 1440],
            "wide leading-line perspective guiding viewer eye from lower-left platform to distant vanishing point",
            "bottom 22% dark tranquil cloud trough and upper-left 18% quiet sky margin",
            &[
                "champagne brass",
                "indigo nebula",
                "glass cyan",
                "warm lantern amber",
            ],
            "grand architectural scale readable cleanly even at thumbnail card dimensions",
        ),
        card_brief(
            "w1-card-land-jade-sky-terrace",
            "Jade Sky Terrace",
            "land floating cloud ark garden",
            StyleWeights {
                cosmic_rail: 0.30,
                resonant_kinetic: 0.15,
                victorian_noir: 0.10,
                elemental_rift: 0.40,
                urban_tactile: 0.05,
            },
            "expansive aerial panorama of terraced celadon pavilions anchored on buoyant white cloudstone cliffs",
            &[
                "curved celadon roof ridges",
                "suspended paper sky-lantern strings",
                "cascading cloud-waterfalls",
            ],
            "layered sea of warm sunlit cumulus clouds threaded by pale jade aerial dock rings",
            "16:9",
            [2560, 1440],
            "layered atmospheric depth planes stepping from foreground stone bridge to distant ark spires",
            "bottom 22% soft sunlit mist bank reserved for land overlay typography",
            &[
                "deep jade",
                "cloudstone ivory",
                "lantern vermilion",
                "sky celadon",
            ],
            "balanced serene horizon luminescence separating architectural silhouettes cleanly",
        ),
        card_brief(
            "w1-card-land-neon-gilded-boulevard",
            "Gilded Neon Boulevard",
            "land art-deco dreamscape street",
            StyleWeights::urban_oracle(),
            "wide rain-slick night boulevard lined with art-deco brass marquee arches and subtle glowing cyan glass signage",
            &[
                "scalloped gold theater marquees",
                "wet checkered marble promenade",
                "sleek retro-futuristic streetlamps",
            ],
            "violet twilight city canyon crowned by hovering brass airship silhouettes and soft mist halos",
            "16:9",
            [2560, 1440],
            "deep symmetrical one-point boulevard perspective anchored by bright central atrium arch",
            "bottom 22% calm dark rain-reflection band keeping overlay text legible",
            &[
                "gilded brass",
                "twilight violet",
                "mint neon",
                "slick charcoal marble",
            ],
            "deliberate roughness contrast between mirror-wet puddles and matte travertine piers",
        ),
    ]
}

fn character_rig_briefs() -> Vec<ReplacementBrief> {
    vec![
        rig_brief(
            "w1-rig-baroque-duelist",
            "Isolde Verneuil",
            "baroque velvet duelist",
            StyleWeights::noir_baroque(),
            170.0,
            58_000,
            24_000,
            vec![
                bone("hair_twin_drape_l", "hair_drape", 8, 0.0012, 0.14, 6.0),
                bone("hair_twin_drape_r", "hair_drape", 8, 0.0012, 0.14, 6.0),
                bone("skirt_pleated_flare", "pleated_skirt", 12, 0.0008, 0.18, 7.0),
                bone("garter_clasp_strap_l", "garter_clasp", 4, 0.0003, 0.25, 3.0),
                bone("jiggle_cage_pelvis", "jiggle_cage", 2, 0.0005, 0.28, 4.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "burgundy_baroque_sheer_lace".to_owned(),
                fabric_class: "15D dark sheer nylon with scalloped floral lace cuff".to_owned(),
                beer_lambert_denier: Some(15),
                sheer_transmission: 0.64,
                skindentation_depth_mm: 1.5,
                sheer_sleeve_falloff: 0.55,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.24, 0.62],
                lace_alpha_cutout: true,
                metalness_range: [0.04, 0.88],
                shader_notes: "anisotropic legwear sheen, inner-knee bunching mask, silver garter buckle highlight".to_owned(),
            }],
            "composed aristocratic rest face with blink, narrowed gaze, subtle smirk, and clean visemes",
        ),
        rig_brief(
            "w1-rig-celestial-archivist",
            "Theron Halcyon",
            "celestial express archivist",
            StyleWeights::astral_opera(),
            181.0,
            56_000,
            23_000,
            vec![
                bone("hair_back_drape", "hair_drape", 6, 0.0010, 0.16, 5.5),
                bone("coat_pleated_split", "pleated_skirt", 10, 0.0007, 0.20, 8.0),
                bone("strap_thigh_clasp", "garter_clasp", 3, 0.0002, 0.26, 3.5),
                bone("jiggle_cage_shoulder_satchel", "jiggle_cage", 2, 0.0006, 0.27, 4.5),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "astral_wool_brass_trim".to_owned(),
                fabric_class: "matte navy twill with brushed champagne-brass piping".to_owned(),
                beer_lambert_denier: None,
                sheer_transmission: 0.0,
                skindentation_depth_mm: 0.0,
                sheer_sleeve_falloff: 0.0,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.22, 0.78],
                lace_alpha_cutout: false,
                metalness_range: [0.02, 0.92],
                shader_notes: "subtle weave micro-normal paired with crisp gold-trimmed cuff seams".to_owned(),
            }],
            "calm scholarly expression set with crisp brow raise, thoughtful focus, and speech visemes",
        ),
        rig_brief(
            "w1-rig-crimson-vinyl-courier",
            "Roxy Halide",
            "urban crimson vinyl courier",
            StyleWeights::urban_oracle(),
            167.0,
            60_000,
            25_000,
            vec![
                bone("hair_ponytail_drape", "hair_drape", 9, 0.0011, 0.15, 6.0),
                bone("skirt_asymmetric_pleats", "pleated_skirt", 10, 0.0007, 0.19, 6.5),
                bone("garter_rosegold_buckle", "garter_clasp", 4, 0.0002, 0.24, 3.0),
                bone("jiggle_cage_hip_pack", "jiggle_cage", 2, 0.0004, 0.28, 4.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "crimson_vinyl_matte_ripstop".to_owned(),
                fabric_class: "glossy crimson patent vinyl over matte slate ripstop".to_owned(),
                beer_lambert_denier: Some(50),
                sheer_transmission: 0.20,
                skindentation_depth_mm: 1.7,
                sheer_sleeve_falloff: 0.20,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.08, 0.84],
                lace_alpha_cutout: false,
                metalness_range: [0.06, 0.94],
                shader_notes: "high-contrast clearcoat vinyl trims, rose-gold studs, 50D high-compression cuff".to_owned(),
            }],
            "alert witty grin morphs, raised eyebrow, blink, and snappy tactical callout visemes",
        ),
        rig_brief(
            "w1-rig-glacial-valkyrie",
            "Freya Lindholm",
            "glacial citadel lancer",
            StyleWeights {
                cosmic_rail: 0.25,
                resonant_kinetic: 0.30,
                victorian_noir: 0.20,
                elemental_rift: 0.20,
                urban_tactile: 0.05,
            },
            174.0,
            62_000,
            26_000,
            vec![
                bone("hair_braid_crown_drape", "hair_drape", 8, 0.0009, 0.16, 5.5),
                bone("skirt_armored_pleat_panels", "pleated_skirt", 10, 0.0005, 0.22, 8.0),
                bone("garter_boot_strap_clasp", "garter_clasp", 4, 0.0002, 0.27, 3.5),
                bone("jiggle_cage_upper_torso", "jiggle_cage", 2, 0.0005, 0.29, 4.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "frost_ivory_inverse_knit".to_owned(),
                fabric_class: "45D chalk-ivory knit under brushed glacier-steel plates".to_owned(),
                beer_lambert_denier: Some(45),
                sheer_transmission: 0.28,
                skindentation_depth_mm: 1.1,
                sheer_sleeve_falloff: 0.30,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.18, 0.70],
                lace_alpha_cutout: true,
                metalness_range: [0.05, 0.90],
                shader_notes: "inverse-contrast ivory legwear shading paired with subtle frost specular rim".to_owned(),
            }],
            "determined noble neutrality with stern brow knit, battle shout, and crisp visemes",
        ),
        rig_brief(
            "w1-rig-abyssal-cantor",
            "Lyra Umbra",
            "abyssal rift cantor",
            StyleWeights::abyssal_elegy(),
            168.0,
            61_000,
            25_000,
            vec![
                bone("hair_veil_cascade_drape", "hair_drape", 10, 0.0014, 0.12, 6.5),
                bone("skirt_chime_pleated_veil", "pleated_skirt", 12, 0.0011, 0.15, 7.5),
                bone("garter_silver_rift_ring", "garter_clasp", 4, 0.0003, 0.25, 3.0),
                bone("jiggle_cage_lower_ribcage", "jiggle_cage", 2, 0.0005, 0.27, 4.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "abyssal_starfield_limb_wrap".to_owned(),
                fabric_class: "translucent starry-void parallax membrane with sheer tulle edge".to_owned(),
                beer_lambert_denier: Some(15),
                sheer_transmission: 0.62,
                skindentation_depth_mm: 0.7,
                sheer_sleeve_falloff: 0.80,
                abyssal_parallax_layers: 6,
                anisotropic_roughness: [0.12, 0.54],
                lace_alpha_cutout: false,
                metalness_range: [0.10, 0.80],
                shader_notes: "6-shell interior nebula parallax with cyan Fresnel edge dissolve".to_owned(),
            }],
            "serene distant gaze with iris parallax catchlights, soft sigh, and legato singing visemes",
        ),
        rig_brief(
            "w1-rig-porcelain-horologist",
            "Noemi Bellcourt",
            "porcelain clockwork horologist",
            StyleWeights::noir_baroque(),
            159.0,
            55_000,
            22_000,
            vec![
                bone("hair_spiral_twin_drape", "hair_drape", 8, 0.0009, 0.17, 5.0),
                bone("skirt_bell_pleat_crinoline", "pleated_skirt", 12, 0.0006, 0.21, 7.0),
                bone("garter_satin_bow_clasp", "garter_clasp", 4, 0.0002, 0.26, 3.0),
                bone("jiggle_cage_bustle_cushion", "jiggle_cage", 2, 0.0004, 0.30, 4.5),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "porcelain_doll_lace_25d".to_owned(),
                fabric_class: "25D colored sheer knit with ivory scalloped lace cuff".to_owned(),
                beer_lambert_denier: Some(25),
                sheer_transmission: 0.54,
                skindentation_depth_mm: 1.3,
                sheer_sleeve_falloff: 0.68,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.14, 0.68],
                lace_alpha_cutout: true,
                metalness_range: [0.02, 0.88],
                shader_notes: "clearcoat porcelain shell ball-joints paired with satin ribbon bow and lace cutout".to_owned(),
            }],
            "delicate inquisitive blink, subtle mechanical aperture pupil dial, and crisp smile visemes",
        ),
        rig_brief(
            "w1-rig-jade-cloud-diplomat",
            "Mei-Ling Qiao",
            "jade cloud ark diplomat",
            StyleWeights {
                cosmic_rail: 0.35,
                resonant_kinetic: 0.15,
                victorian_noir: 0.10,
                elemental_rift: 0.35,
                urban_tactile: 0.05,
            },
            172.0,
            57_000,
            24_000,
            vec![
                bone("hair_ribbon_pin_drape", "hair_drape", 9, 0.0013, 0.13, 6.0),
                bone("skirt_tiered_pleat_drape", "pleated_skirt", 12, 0.0009, 0.16, 7.5),
                bone("garter_jade_wrap_clasp", "garter_clasp", 4, 0.0003, 0.25, 3.0),
                bone("jiggle_cage_sleeve_anchor", "jiggle_cage", 2, 0.0005, 0.26, 4.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "celadon_tulle_silk_trim".to_owned(),
                fabric_class: "18D sheer celadon tulle sleeve over matte silk brocade".to_owned(),
                beer_lambert_denier: Some(18),
                sheer_transmission: 0.72,
                skindentation_depth_mm: 0.5,
                sheer_sleeve_falloff: 0.85,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.24, 0.74],
                lace_alpha_cutout: true,
                metalness_range: [0.02, 0.76],
                shader_notes: "gossamer Fresnel edge transparency with subtle embroidered cloud motif".to_owned(),
            }],
            "graceful calm demeanor with gentle eye crinkle, poised bow neutral, and soft visemes",
        ),
        rig_brief(
            "w1-rig-neon-jazz-vocalist",
            "Margo Vespera",
            "gilded neon dreamscape vocalist",
            StyleWeights {
                cosmic_rail: 0.25,
                resonant_kinetic: 0.15,
                victorian_noir: 0.25,
                elemental_rift: 0.10,
                urban_tactile: 0.25,
            },
            171.0,
            59_000,
            24_000,
            vec![
                bone("hair_wave_bob_drape", "hair_drape", 6, 0.0010, 0.15, 5.0),
                bone("skirt_fringe_pleat_hem", "pleated_skirt", 12, 0.0010, 0.17, 6.5),
                bone("garter_satin_strap_clasp", "garter_clasp", 4, 0.0003, 0.24, 3.0),
                bone("jiggle_cage_pelvis_sway", "jiggle_cage", 2, 0.0005, 0.27, 4.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "plum_velvet_sequin_trim".to_owned(),
                fabric_class: "25D plum sheer hosiery with brushed-gold satin trim".to_owned(),
                beer_lambert_denier: Some(25),
                sheer_transmission: 0.50,
                skindentation_depth_mm: 1.25,
                sheer_sleeve_falloff: 0.42,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.16, 0.68],
                lace_alpha_cutout: true,
                metalness_range: [0.04, 0.90],
                shader_notes: "glittering gold piping contrasting smooth satin bow and warm skin bounce".to_owned(),
            }],
            "expressive stage charisma with wink, open vowel singing shapes, and relaxed smirk",
        ),
        rig_brief(
            "w1-rig-dawn-standard-bearer",
            "Cassian Aethel",
            "marble dawn sanctuary champion",
            StyleWeights::kinetic_vanguard(),
            184.0,
            63_000,
            26_000,
            vec![
                bone("hair_swept_cape_drape", "hair_drape", 7, 0.0010, 0.16, 6.0),
                bone("skirt_surcoat_pleat_flaps", "pleated_skirt", 10, 0.0006, 0.20, 8.0),
                bone("garter_greave_harness_clasp", "garter_clasp", 4, 0.0002, 0.28, 3.5),
                bone("jiggle_cage_cloak_root", "jiggle_cage", 2, 0.0004, 0.30, 5.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "travertine_enamel_plate".to_owned(),
                fabric_class: "glazed cream ceramic plate over pleated linen surcoat".to_owned(),
                beer_lambert_denier: None,
                sheer_transmission: 0.0,
                skindentation_depth_mm: 0.0,
                sheer_sleeve_falloff: 0.0,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.16, 0.72],
                lace_alpha_cutout: false,
                metalness_range: [0.05, 0.94],
                shader_notes: "warm marble-ivory ceramic clearcoat balanced with antique bronze bevels".to_owned(),
            }],
            "steadfast resolute gaze with firm jaw line, rallying shout, and crisp dialogue visemes",
        ),
        rig_brief(
            "w1-rig-tactical-signal-hacker",
            "Juno Kestrel",
            "urban signal tactician",
            StyleWeights::urban_oracle(),
            164.0,
            56_000,
            23_000,
            vec![
                bone("hair_clipped_layers_drape", "hair_drape", 6, 0.0009, 0.16, 5.0),
                bone("skirt_tech_pleat_utility", "pleated_skirt", 10, 0.0007, 0.19, 6.5),
                bone("garter_mag_holster_clasp", "garter_clasp", 4, 0.0002, 0.25, 3.0),
                bone("jiggle_cage_hip_tether", "jiggle_cage", 2, 0.0005, 0.28, 4.0),
            ],
            vec![GarmentMaterialSpec {
                preset_name: "charcoal_50d_compression_tech".to_owned(),
                fabric_class: "50D high-compression dark cuff hosiery with matte cordura".to_owned(),
                beer_lambert_denier: Some(50),
                sheer_transmission: 0.19,
                skindentation_depth_mm: 1.8,
                sheer_sleeve_falloff: 0.22,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.16, 0.86],
                lace_alpha_cutout: false,
                metalness_range: [0.06, 0.92],
                shader_notes: "pronounced elastic cuff indentation beneath anodized magnetic thigh strap".to_owned(),
            }],
            "quick mischievous focus with half-smile, narrowed analytical brow, and rapid visemes",
        ),
    ]
}

fn garment_material_briefs() -> Vec<ReplacementBrief> {
    vec![
        garment_brief(
            "w1-mat-15d-dark-sheer-bunching",
            "15D Obsidian Sheer & Inner-Knee Bunching",
            "15D dark sheer hosiery optical regime",
            StyleWeights::noir_baroque(),
            GarmentMaterialSpec {
                preset_name: "obsidian_15d_sheer_knee_bunch".to_owned(),
                fabric_class: "15D micro-filament dark sheer nylon hosiery".to_owned(),
                beer_lambert_denier: Some(15),
                sheer_transmission: 0.68,
                skindentation_depth_mm: 0.90,
                sheer_sleeve_falloff: 0.35,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.22, 0.58],
                lace_alpha_cutout: false,
                metalness_range: [0.00, 0.12],
                shader_notes: "Beer-Lambert 15D optical path with cool-silver lengthwise sheen [0.84, 0.88, 1.0], steep rim darkening as N dot V approaches 0, and inner-knee compression bunching darkening and micro-wrinkling normals wherever area_stretch drops below 1.0".to_owned(),
            },
            "display both straight standing cylinder and 90-degree bent knee test rig confirming bunching response",
        ),
        garment_brief(
            "w1-mat-45d-white-inverse-contrast",
            "45D Chalk-Ivory Inverse Contrast Knit",
            "45D white inverse-contrast optical regime",
            StyleWeights {
                cosmic_rail: 0.30,
                resonant_kinetic: 0.10,
                victorian_noir: 0.40,
                elemental_rift: 0.15,
                urban_tactile: 0.05,
            },
            GarmentMaterialSpec {
                preset_name: "chalk_ivory_45d_inverse_contrast".to_owned(),
                fabric_class: "45D semi-opaque white combed microfiber knit".to_owned(),
                beer_lambert_denier: Some(45),
                sheer_transmission: 0.28,
                skindentation_depth_mm: 1.10,
                sheer_sleeve_falloff: 0.20,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.34, 0.72],
                lace_alpha_cutout: false,
                metalness_range: [0.00, 0.08],
                shader_notes: "white inverse-contrast Beer-Lambert attenuation where warm skin undertone peaks gently through stretched calf centers while thicker ankle folds read crisp cool chalk-ivory".to_owned(),
            },
            "neutral studio grey backdrop plus side-lit cylinder proving inverse brightness falloff versus dark knit",
        ),
        garment_brief(
            "w1-mat-50d-high-compression-cuff",
            "50D High-Compression Charcoal Cuff",
            "50D high-compression dark cuff optical regime",
            StyleWeights::urban_oracle(),
            GarmentMaterialSpec {
                preset_name: "charcoal_50d_high_compression_cuff".to_owned(),
                fabric_class: "50D dense elastane-nylon knit with ribbed compression top band".to_owned(),
                beer_lambert_denier: Some(50),
                sheer_transmission: 0.19,
                skindentation_depth_mm: 1.85,
                sheer_sleeve_falloff: 0.15,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.30, 0.66],
                lace_alpha_cutout: false,
                metalness_range: [0.02, 0.18],
                shader_notes: "high-compression dark cuff pairing double-thickness opaque top band with volume-preserving SDF skindentation trough and adjacent outward bulge plus subtle contact AO ring".to_owned(),
            },
            "macro cuff cross-section callout confirming zero net area loss between compression trough and adjacent bulge",
        ),
        garment_brief(
            "w1-mat-25d-colored-sheer-satin-bow",
            "25D Plum-Wine Sheer & Satin Bow",
            "25D colored sheer and satin bow optical regime",
            StyleWeights::noir_baroque(),
            GarmentMaterialSpec {
                preset_name: "plum_wine_25d_sheer_satin_bow".to_owned(),
                fabric_class: "25D dyed plum-wine sheer nylon paired with duchesse satin ribbon bow".to_owned(),
                beer_lambert_denier: Some(25),
                sheer_transmission: 0.54,
                skindentation_depth_mm: 1.25,
                sheer_sleeve_falloff: 0.30,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.18, 0.62],
                lace_alpha_cutout: false,
                metalness_range: [0.02, 0.35],
                shader_notes: "colored Beer-Lambert pigment shift enriching plum chroma at grazing thickness while crisp high-anisotropy satin ribbon bow catches warm champagne specular bands".to_owned(),
            },
            "turntable swatch sheet juxtaposing matte knit sheen against taut folded satin bow specular lobe",
        ),
        garment_brief(
            "w1-mat-sheer-tulle-sleeves",
            "18D Translucent Tulle Arm Sleeves",
            "sheer tulle sleeve optical preset",
            StyleWeights {
                cosmic_rail: 0.25,
                resonant_kinetic: 0.05,
                victorian_noir: 0.45,
                elemental_rift: 0.20,
                urban_tactile: 0.05,
            },
            GarmentMaterialSpec {
                preset_name: "gossamer_18d_sheer_tulle_sleeve".to_owned(),
                fabric_class: "18D hexagonal mesh sheer tulle with picot-stitched cuff".to_owned(),
                beer_lambert_denier: Some(18),
                sheer_transmission: 0.74,
                skindentation_depth_mm: 0.40,
                sheer_sleeve_falloff: 0.86,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.26, 0.78],
                lace_alpha_cutout: true,
                metalness_range: [0.00, 0.10],
                shader_notes: "steep Fresnel sheer-sleeve falloff showing clear forearm skin straight-on while accumulating luminous cool mist opacity along silhouette rims; fwidth-filtered hex tulle micro-mesh".to_owned(),
            },
            "forearm sleeve cylinder over skin calibration swatch proving zero moire aliasing across mip distances",
        ),
        garment_brief(
            "w1-mat-glossy-crimson-vinyl-studs",
            "Glossy Crimson Vinyl & Rose-Gold Studs",
            "glossy vinyl and rose-gold hardware preset",
            StyleWeights::urban_oracle(),
            GarmentMaterialSpec {
                preset_name: "oxblood_vinyl_rosegold_studs".to_owned(),
                fabric_class: "clearcoated oxblood-crimson patent vinyl with brushed rose-gold pyramid studs".to_owned(),
                beer_lambert_denier: None,
                sheer_transmission: 0.0,
                skindentation_depth_mm: 1.40,
                sheer_sleeve_falloff: 0.0,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.06, 0.24],
                lace_alpha_cutout: false,
                metalness_range: [0.04, 0.96],
                shader_notes: "crisp dual-lobe patent clearcoat specular reflections contrasted with matte black top-stitching channels and high-metalness beveled rose-gold studs anchored along strap tension lines".to_owned(),
            },
            "three-point studio lighting bar test showing crisp unbroken clearcoat stripe across curved strap seam",
        ),
        garment_brief(
            "w1-mat-scalloped-lace-cuff-skindentation",
            "Scalloped Floral Lace Cuff & Skindentation",
            "two-zone scalloped floral lace cuff preset",
            StyleWeights::noir_baroque(),
            GarmentMaterialSpec {
                preset_name: "scalloped_floral_lace_cuff_indent".to_owned(),
                fabric_class: "two-zone scalloped floral lace band joined to 20D sheer knit legwear".to_owned(),
                beer_lambert_denier: Some(20),
                sheer_transmission: 0.58,
                skindentation_depth_mm: 1.75,
                sheer_sleeve_falloff: 0.50,
                abyssal_parallax_layers: 0,
                anisotropic_roughness: [0.28, 0.74],
                lace_alpha_cutout: true,
                metalness_range: [0.02, 0.45],
                shader_notes: "anti-moire fwidth-filtered floral scalloped alpha-cutout cuff over SDF elastic skindentation trough with capillary blood-compression SSS warmth at bulge crests and blanched contact line".to_owned(),
            },
            "dual macro zoom inset showing lace cutout edge crispness at both 10cm hero view and 3m tabletop LOD",
        ),
        garment_brief(
            "w1-mat-abyssal-parallax-limbs",
            "Multi-Layer Abyssal Starry-Void Parallax Limbs",
            "multi-layer starry-void parallax shader preset",
            StyleWeights::abyssal_elegy(),
            GarmentMaterialSpec {
                preset_name: "abyssal_void_parallax_6shell_limbs".to_owned(),
                fabric_class: "translucent cosmic-rift sleeve and legwear membrane over unlit HDR void".to_owned(),
                beer_lambert_denier: Some(15),
                sheer_transmission: 0.62,
                skindentation_depth_mm: 0.65,
                sheer_sleeve_falloff: 0.78,
                abyssal_parallax_layers: 6,
                anisotropic_roughness: [0.12, 0.52],
                lace_alpha_cutout: false,
                metalness_range: [0.10, 0.82],
                shader_notes: "six tangent-space raymarched interior shells combining Voronoi twinkle starfields and indigo-violet fBM nebula drift bounded by noise-driven edge dissolve and neon cyan Fresnel rift rim".to_owned(),
            },
            "three-angle turntable swatch confirming stable parallax motion across front, oblique, and grazing views",
        ),
    ]
}

fn environment_arena_briefs() -> Vec<ReplacementBrief> {
    vec![
        arena_brief(
            "w1-arena-orbital-observatory",
            "Celestial Ring Observatory",
            "orbital observatory duel arena",
            StyleWeights::astral_opera(),
            "rotunda glass observatory suspended inside concentric brass armillary rings orbiting a sunlit blue-white gas giant",
            "unobstructed 18m x 12m smoked-slate star-chart floor with hairline brass grid borders",
            "cool crisp planetary bounce fill, warm brass instrument key sconces, soft zenith starfield dome",
            5,
            235_000,
            &[
                "smoked slate",
                "champagne brass",
                "orbital cyan",
                "deep void indigo",
            ],
            "42-degree elevated tabletop camera reveals ring horizon without obstructing active hand cards",
        ),
        arena_brief(
            "w1-arena-glacial-citadel",
            "Borealis Bastion Courtyard",
            "glacial citadel duel arena",
            StyleWeights {
                cosmic_rail: 0.25,
                resonant_kinetic: 0.25,
                victorian_noir: 0.25,
                elemental_rift: 0.20,
                urban_tactile: 0.05,
            },
            "octagonal snow-dusted granite fortress courtyard framed by towering carved ice buttresses and glowing braziers",
            "swept wind-cleared dark basalt duel slab centered inside frost-rimmed inlaid compass markers",
            "cold aurora teal overhead fill countered by amber iron brazier key pools and drifting ice haze",
            4,
            225_000,
            &[
                "dark basalt",
                "glacier ivory",
                "aurora teal",
                "brazier amber",
            ],
            "clear high-contrast warm-versus-cool perimeter framing keeps dark board tokens readable",
        ),
        arena_brief(
            "w1-arena-jade-cloud-ark",
            "Verdant Cloud-Strider Dock",
            "jade cloud ark duel arena",
            StyleWeights {
                cosmic_rail: 0.30,
                resonant_kinetic: 0.15,
                victorian_noir: 0.05,
                elemental_rift: 0.45,
                urban_tactile: 0.05,
            },
            "curved carved-jade ceremonial dock hovering atop sunlit cumulus oceans linked by distant arched stone bridges",
            "quiet honed celadon stone platform marked with delicate low-contrast bronze corner brackets",
            "luminous high-afternoon cloud bounce, warm vermilion lantern accents, airy cerulean zenith",
            5,
            230_000,
            &[
                "honed celadon",
                "cloud ivory",
                "aged bronze",
                "lantern vermilion",
            ],
            "gentle wind-swaying lantern strings stay strictly outside the 18m x 12m play grid",
        ),
        arena_brief(
            "w1-arena-gilded-neon-dreamscape",
            "Mirage Marquee Atrium",
            "gilded neon dreamscape duel arena",
            StyleWeights::urban_oracle(),
            "opulent art-deco glass atrium ringed by tiered velvet balconies, brass chandelier arcs, and mint-violet neon trim",
            "matte charcoal velvet-inlaid marble concourse suppressing floor reflections beneath active card frames",
            "dramatic twilight violet skylight balanced by warm marquee gold edge strips and mint neon accents",
            4,
            245_000,
            &[
                "charcoal marble",
                "gilded marquee gold",
                "mint neon",
                "velvet plum",
            ],
            "carefully clamped floor gloss keeps tabletop cards crisp while balcony silhouettes sparkle",
        ),
        arena_brief(
            "w1-arena-marble-dawn-sanctuary",
            "Helion Marble Sanctuary",
            "marble dawn sanctuary duel arena",
            StyleWeights {
                cosmic_rail: 0.35,
                resonant_kinetic: 0.25,
                victorian_noir: 0.10,
                elemental_rift: 0.25,
                urban_tactile: 0.05,
            },
            "sun-drenched circular white marble sanctuary surrounded by soaring fluted columns and colossal bronze sundial arches",
            "level warm travertine duel circle with crisp inlaid geometric zones at understated contrast",
            "low-angle golden dawn key beam casting long soft column shadows balanced by cool cerulean sky fill",
            4,
            240_000,
            &[
                "warm travertine",
                "burnished bronze",
                "dawn peach",
                "cerulean sky",
            ],
            "architectural sightline opens toward distant valley mist giving expansive heroic tabletop scale",
        ),
        arena_brief(
            "w1-arena-brass-cosmic-express",
            "Astral Brass Railcar Deck",
            "brass cosmic express duel arena",
            StyleWeights::astral_opera(),
            "open-roof luxury observation railcar gliding across luminous dual tracks suspended inside a starry twilight canyon",
            "polished dark walnut and brushed-brass recessed game table deck spanning center car floor",
            "warm Art-Nouveau cabin wall sconces contrasted against passing cool cyan nebula track glow",
            6,
            220_000,
            &[
                "dark walnut",
                "brushed brass",
                "cyan track glow",
                "twilight violet",
            ],
            "subtle parallax star-streaks along perimeter railings convey smooth forward motion without dizziness",
        ),
    ]
}

fn music_stem_briefs() -> Vec<ReplacementBrief> {
    vec![
        music_brief(
            "w1-music-orbital-overture",
            "Glass Dome Nocturne",
            "orbital observatory theme",
            StyleWeights::astral_opera(),
            108,
            "C# minor",
            "4/4",
            64,
            9,
            64,
            layer(
                "exploration",
                &[
                    "celesta arpeggios",
                    "solo alto flute",
                    "warm string harmonics",
                ],
                -18.5,
                "airy weightless texture suited for opening draws",
                "crossfade over 2 bars on combat phase entry",
            ),
            layer(
                "combat",
                &[
                    "pulsing chamber strings",
                    "brushed snare ostinato",
                    "low harp bass",
                ],
                -14.5,
                "forward momentum preserving crisp midrange for SFX",
                "quantized bar switch when stack depth exceeds one",
            ),
            layer(
                "climax",
                &[
                    "soaring French horn choir",
                    "sweeping legato violins",
                    "deep concert bass drum",
                ],
                -11.5,
                "luminous orbital swell capped cleanly at -1.0 dBTP",
                "decay reverb tail into bar 9 seam",
            ),
        ),
        music_brief(
            "w1-music-glacial-citadel-march",
            "Iron Frost Processional",
            "glacial citadel theme",
            StyleWeights::kinetic_vanguard(),
            132,
            "E minor",
            "4/4",
            64,
            9,
            64,
            layer(
                "exploration",
                &[
                    "frozen glockenspiel",
                    "muted cello drone",
                    "distant wind choir",
                ],
                -18.0,
                "stoic icy poise leaving quiet headroom between turns",
                "enter combat layer cleanly on next measure downbeat",
            ),
            layer(
                "combat",
                &[
                    "tight spiccato violas",
                    "field drum march",
                    "low trombone swells",
                ],
                -14.0,
                "disciplined military pulse framing tactical combat",
                "lift to climax on commander cast or lethal attack",
            ),
            layer(
                "climax",
                &[
                    "full brass fanfare",
                    "anvil chime hits",
                    "wordless low SATB choir",
                ],
                -11.0,
                "commanding citadel climax with tight sub-bass control",
                "clean tail release looping back to bar 9",
            ),
        ),
        music_brief(
            "w1-music-jade-cloud-waltz",
            "Sails Over White Cloud",
            "jade cloud ark theme",
            StyleWeights {
                cosmic_rail: 0.30,
                resonant_kinetic: 0.15,
                victorian_noir: 0.05,
                elemental_rift: 0.45,
                urban_tactile: 0.05,
            },
            92,
            "A pentatonic",
            "3/4",
            48,
            5,
            48,
            layer(
                "exploration",
                &["plucked zither", "bamboo flute melody", "soft silk shaker"],
                -19.0,
                "serene floating waltz above sunlit cloud horizons",
                "2-bar crescendo swell into combat stem",
            ),
            layer(
                "combat",
                &[
                    "staccato bowed strings",
                    "wooden clapper ostinato",
                    "frame drum pulse",
                ],
                -15.0,
                "agile graceful tension avoiding harsh transient masking",
                "align climax cue to next 4-bar phrase boundary",
            ),
            layer(
                "climax",
                &[
                    "soaring lead fiddle",
                    "resonant bronze gongs",
                    "full symphonic strings",
                ],
                -12.0,
                "expansive aerial bloom maintaining clear stereo depth",
                "fade bronze tail smoothly over bar 5 pickup",
            ),
        ),
        music_brief(
            "w1-music-gilded-neon-swing",
            "Velvet Marquee Pulse",
            "gilded neon dreamscape theme",
            StyleWeights::urban_oracle(),
            124,
            "Bb minor",
            "4/4",
            64,
            9,
            64,
            layer(
                "exploration",
                &[
                    "walking upright bass",
                    "rhodes electric chords",
                    "brush hi-hat groove",
                ],
                -18.0,
                "sleek late-night lounge sophistication for lobby and mulligans",
                "snap percussion accent into combat stem",
            ),
            layer(
                "combat",
                &[
                    "tight breakbeat kit",
                    "muted trumpet stabs",
                    "analog synth bassline",
                ],
                -14.0,
                "syncopated urban drive balancing brass punch and dialogue space",
                "drop into climax brass break on major spell resolution",
            ),
            layer(
                "climax",
                &[
                    "big-band horn ensemble",
                    "driving rimshot snare",
                    "shimmering synth arpeggio",
                ],
                -11.5,
                "gleaming neon finale without master bus pumping",
                "clean 1-bar turnaround looping into bar 9",
            ),
        ),
        music_brief(
            "w1-music-marble-dawn-hymn",
            "Hymn of First Light",
            "marble dawn sanctuary theme",
            StyleWeights {
                cosmic_rail: 0.35,
                resonant_kinetic: 0.30,
                victorian_noir: 0.10,
                elemental_rift: 0.20,
                urban_tactile: 0.05,
            },
            140,
            "D Lydian",
            "6/8",
            72,
            9,
            72,
            layer(
                "exploration",
                &[
                    "solo concert harp",
                    "warm solo horn",
                    "sustained pipe organ fifths",
                ],
                -18.5,
                "radiant ceremonial stillness evoking sunlit marble arches",
                "crossfade over 2 bars on combat engagement",
            ),
            layer(
                "combat",
                &[
                    "galloping 6/8 strings",
                    "orchestral tom pattern",
                    "syncopated brass ostinato",
                ],
                -14.0,
                "heroic forward surge with crisp rhythmic articulation",
                "trigger climax choir at final life-total threshold",
            ),
            layer(
                "climax",
                &[
                    "full heroic brass choir",
                    "soaring soprano descant",
                    "taiko and timpani accents",
                ],
                -11.0,
                "bright triumphant Lydian peak kept free of clipping",
                "resolve cadence cleanly into bar 9 loop seam",
            ),
        ),
        music_brief(
            "w1-music-brass-express-drive",
            "Viaduct at Full Steam",
            "brass cosmic express theme",
            StyleWeights::astral_opera(),
            148,
            "G minor",
            "4/4",
            64,
            5,
            64,
            layer(
                "exploration",
                &[
                    "ticking clockwork shaker",
                    "warm piano ostinato",
                    "low pizzicato pulse",
                ],
                -18.0,
                "gentle railcar motion bed supporting card reads",
                "lock tempo transition on next full bar",
            ),
            layer(
                "combat",
                &[
                    "propulsive string chugs",
                    "metallic rail percussion",
                    "sharp brass hits",
                ],
                -14.0,
                "kinetic transit urgency leaving upper frequencies airy",
                "trigger climax key-lift motif on high-value combo",
            ),
            layer(
                "climax",
                &[
                    "full symphonic orchestra",
                    "clockwork bell tower chimes",
                    "driving snare cadence",
                ],
                -11.2,
                "thrilling viaduct climax capped at -1.0 dBTP true peak",
                "clean whistle-like harmonic decay into bar 5",
            ),
        ),
    ]
}

fn voice_design_briefs() -> Vec<ReplacementBrief> {
    vec![
        voice_brief(
            "w1-voice-astral-chronicler",
            "Orin Vesper (Voice)",
            "celestial rail chronicler",
            StyleWeights::astral_opera(),
            "measured reassuring conductor chronicling impossible voyages",
            "early to late 30s",
            &[
                "warm baritone",
                "resonant chest tone",
                "crisp theatrical diction",
                "calm authority",
            ],
            132,
            "refined neutral mid-Atlantic cadence with unhurried phrase endings",
            "Original warm baritone male voice, mid thirties, smooth resonant chest warmth, measured poised phrasing like an astronomical conductor, crisp studio close-mic neutrality, subtle wry kindness.",
        ),
        voice_brief(
            "w1-voice-baroque-inquisitor",
            "Clarisse Delacroix (Voice)",
            "baroque velvet inquisitor",
            StyleWeights::noir_baroque(),
            "composed aristocratic strategist masking sharp wit behind silken courtesy",
            "late 20s to mid 30s",
            &[
                "silken contralto",
                "velvet dark timbre",
                "precise consonant attack",
                "restrained poise",
            ],
            122,
            "polished European-neutral aristocratic cadence with crisp soft vowels",
            "Original silken contralto female voice, early thirties, dark velvet sheen, deliberate unhurried cadence, razor-sharp articulation, dry intimate condenser recording, poised understated menace.",
        ),
        voice_brief(
            "w1-voice-glacial-warden",
            "Helene Kaldor (Voice)",
            "glacial citadel warden",
            StyleWeights::kinetic_vanguard(),
            "steadfast northern field commander balancing duty and dry warmth",
            "mid 20s to early 30s",
            &[
                "clear alto",
                "disciplined breath support",
                "cool resonant edge",
                "firm cadence",
            ],
            138,
            "crisp Nordic-tinted neutral cadence with decisive downward inflections",
            "Original clear alto female voice, late twenties, steady composed strength, disciplined military pacing, clean open studio tone, zero theatrical melodrama, calm protective resolve.",
        ),
        voice_brief(
            "w1-voice-abyssal-cantor",
            "Lyra Umbra (Voice)",
            "abyssal rift cantor",
            StyleWeights::abyssal_elegy(),
            "hushed otherworldly seer listening to echoes beyond broken horizons",
            "early to mid 20s",
            &[
                "ethereal mezzo-soprano",
                "crystalline whisper edge",
                "airy head voice",
                "calm stillness",
            ],
            114,
            "lilting gentle neutral inflection with long reflective pauses",
            "Original ethereal mezzo-soprano female voice, early twenties, hushed crystalline clarity, spacious contemplative phrasing, delicate breath control, clean dry studio mic ready for reverb buses.",
        ),
        voice_brief(
            "w1-voice-gilded-showrunner",
            "Margo Vespera (Voice)",
            "gilded neon jazz host",
            StyleWeights {
                cosmic_rail: 0.20,
                resonant_kinetic: 0.15,
                victorian_noir: 0.25,
                elemental_rift: 0.10,
                urban_tactile: 0.30,
            },
            "charismatic late-night atrium vocalist greeting high-stakes duelists",
            "late 20s to early 30s",
            &[
                "smoky velvet mezzo",
                "musical swing rhythm",
                "warm brassy glow",
                "playful charm",
            ],
            146,
            "breezy classic lounge cadence with smooth elastic vowel timing",
            "Original smoky velvet mezzo female voice, late twenties, warm lounge charisma, buoyant musical timing, effortless smile in tone, crisp broadcast condenser polish, inviting confident warmth.",
        ),
        voice_brief(
            "w1-voice-tactical-courier",
            "Roxy Halide (Voice)",
            "urban crimson vinyl courier",
            StyleWeights::urban_oracle(),
            "energetic streetwise tactical courier cracking deadpan jokes under pressure",
            "early 20s",
            &[
                "bright agile mezzo",
                "crisp plosive attack",
                "dry amused spark",
                "forward energy",
            ],
            162,
            "contemporary brisk urban inflection with punchy clipped endings",
            "Original bright agile mezzo female voice, early twenties, fast alert conversational pace, understated wry humor, crisp studio clarity, confident energetic callouts without shrill brightness.",
        ),
    ]
}

#[allow(clippy::too_many_arguments)]
fn card_brief(
    asset_id: &str,
    title: &str,
    archetype_tag: &str,
    style_weights: StyleWeights,
    subject_pose: &str,
    focal_props: &[&str],
    background_scene: &str,
    aspect_ratio: &str,
    resolution_px: [u32; 2],
    composition_rule: &str,
    typography_safe_zone: &str,
    palette_anchors: &[&str],
    extra_positive: &str,
) -> ReplacementBrief {
    ReplacementBrief {
        asset_id: asset_id.to_owned(),
        title: title.to_owned(),
        archetype_tag: archetype_tag.to_owned(),
        domain: AssetDomain::CardArt2D,
        initial_state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some(format!("mirror://dev/wave1/cards/{asset_id}")),
        style_weights,
        spec: DomainPromptSpec::CardArt2D(CardArtPromptSpec {
            subject_pose: subject_pose.to_owned(),
            focal_props: focal_props.iter().map(|s| (*s).to_owned()).collect(),
            background_scene: background_scene.to_owned(),
            aspect_ratio: aspect_ratio.to_owned(),
            resolution_px,
            composition_rule: composition_rule.to_owned(),
            typography_safe_zone: typography_safe_zone.to_owned(),
            palette_anchors: palette_anchors.iter().map(|s| (*s).to_owned()).collect(),
        }),
        extra_positive_clauses: vec![extra_positive.to_owned()],
        extra_negative_clauses: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn rig_brief(
    asset_id: &str,
    title: &str,
    archetype_tag: &str,
    style_weights: StyleWeights,
    height_cm: f32,
    target_lod0_tris: u32,
    target_lod1_tris: u32,
    bone_chains: Vec<BoneChainSpec>,
    garment_materials: Vec<GarmentMaterialSpec>,
    facial_morph_notes: &str,
) -> ReplacementBrief {
    ReplacementBrief {
        asset_id: asset_id.to_owned(),
        title: title.to_owned(),
        archetype_tag: archetype_tag.to_owned(),
        domain: AssetDomain::CharacterModel3D,
        initial_state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some(format!("mirror://dev/wave1/models/{asset_id}")),
        style_weights,
        spec: DomainPromptSpec::CharacterModel3D(CharacterRigPromptSpec {
            orthographic_turnaround: "front, side, back, and 3/4 neutral T-pose orthographic turnaround on flat mid-gray studio backdrop, symmetrical A/T joint alignment".to_owned(),
            height_cm,
            target_lod0_tris,
            target_lod1_tris,
            uv_atlas_resolution: 4096,
            texel_density_px_per_m: 1024,
            bone_chains,
            garment_materials,
            facial_morph_notes: facial_morph_notes.to_owned(),
        }),
        extra_positive_clauses: vec![
            "clean quad edge loops around shoulders, elbows, hips, and knees with separated secondary-motion bone cages".to_owned(),
        ],
        extra_negative_clauses: Vec::new(),
    }
}

fn bone(
    chain_name: &str,
    region: &str,
    bone_count: u8,
    compliance_hint: f32,
    damping_hint: f32,
    collider_clearance_mm: f32,
) -> BoneChainSpec {
    BoneChainSpec {
        chain_name: chain_name.to_owned(),
        region: region.to_owned(),
        bone_count,
        compliance_hint,
        damping_hint,
        collider_clearance_mm,
    }
}

fn garment_brief(
    asset_id: &str,
    title: &str,
    archetype_tag: &str,
    style_weights: StyleWeights,
    spec: GarmentMaterialSpec,
    extra_positive: &str,
) -> ReplacementBrief {
    ReplacementBrief {
        asset_id: asset_id.to_owned(),
        title: title.to_owned(),
        archetype_tag: archetype_tag.to_owned(),
        domain: AssetDomain::GarmentMaterialPreset,
        initial_state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some(format!("mirror://dev/wave1/materials/{asset_id}")),
        style_weights,
        spec: DomainPromptSpec::GarmentMaterialPreset(spec),
        extra_positive_clauses: vec![extra_positive.to_owned()],
        extra_negative_clauses: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn arena_brief(
    asset_id: &str,
    title: &str,
    archetype_tag: &str,
    style_weights: StyleWeights,
    vista_summary: &str,
    playmat_center_clearance: &str,
    lighting_rig: &str,
    parallax_skybox_layers: u8,
    triangle_budget: u32,
    palette_anchors: &[&str],
    extra_positive: &str,
) -> ReplacementBrief {
    ReplacementBrief {
        asset_id: asset_id.to_owned(),
        title: title.to_owned(),
        archetype_tag: archetype_tag.to_owned(),
        domain: AssetDomain::EnvironmentArena3D,
        initial_state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some(format!("mirror://dev/wave1/arenas/{asset_id}")),
        style_weights,
        spec: DomainPromptSpec::EnvironmentArena3D(EnvironmentArenaPromptSpec {
            vista_summary: vista_summary.to_owned(),
            playmat_center_clearance: playmat_center_clearance.to_owned(),
            lighting_rig: lighting_rig.to_owned(),
            parallax_skybox_layers,
            triangle_budget,
            lod_tiers: vec![
                "LOD0_hero".to_owned(),
                "LOD1_mid".to_owned(),
                "LOD2_vista".to_owned(),
            ],
            palette_anchors: palette_anchors.iter().map(|s| (*s).to_owned()).collect(),
        }),
        extra_positive_clauses: vec![extra_positive.to_owned()],
        extra_negative_clauses: Vec::new(),
    }
}

fn layer(
    layer_name: &str,
    instrumentation: &[&str],
    target_lufs: f32,
    mix_notes: &str,
    transition_cue: &str,
) -> StemLayerSpec {
    StemLayerSpec {
        layer_name: layer_name.to_owned(),
        instrumentation: instrumentation.iter().map(|s| (*s).to_owned()).collect(),
        target_lufs,
        mix_notes: mix_notes.to_owned(),
        transition_cue: transition_cue.to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn music_brief(
    asset_id: &str,
    title: &str,
    archetype_tag: &str,
    style_weights: StyleWeights,
    bpm: u16,
    musical_key: &str,
    time_signature: &str,
    duration_bars: u16,
    loop_start_bar: u16,
    loop_end_bar: u16,
    exploration_layer: StemLayerSpec,
    combat_layer: StemLayerSpec,
    climax_layer: StemLayerSpec,
) -> ReplacementBrief {
    ReplacementBrief {
        asset_id: asset_id.to_owned(),
        title: title.to_owned(),
        archetype_tag: archetype_tag.to_owned(),
        domain: AssetDomain::MusicStemTrack,
        initial_state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some(format!("mirror://dev/wave1/audio/{asset_id}")),
        style_weights,
        spec: DomainPromptSpec::MusicStemTrack(MusicStemPromptSpec {
            bpm,
            musical_key: musical_key.to_owned(),
            time_signature: time_signature.to_owned(),
            duration_bars,
            loop_start_bar,
            loop_end_bar,
            exploration_layer,
            combat_layer,
            climax_layer,
        }),
        extra_positive_clauses: vec![
            "48 kHz 24-bit WAV stem deliverables with sample-accurate bar loop markers and shared core motif".to_owned(),
        ],
        extra_negative_clauses: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn voice_brief(
    asset_id: &str,
    title: &str,
    archetype_tag: &str,
    style_weights: StyleWeights,
    character_archetype: &str,
    perceived_age_range: &str,
    timbre_keywords: &[&str],
    cadence_wpm: u16,
    accent_texture: &str,
    omnivoice_design_prompt: &str,
) -> ReplacementBrief {
    ReplacementBrief {
        asset_id: asset_id.to_owned(),
        title: title.to_owned(),
        archetype_tag: archetype_tag.to_owned(),
        domain: AssetDomain::VoiceDesignProfile,
        initial_state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some(format!("mirror://dev/wave1/voices/{asset_id}")),
        style_weights,
        spec: DomainPromptSpec::VoiceDesignProfile(VoiceDesignPromptSpec {
            character_archetype: character_archetype.to_owned(),
            perceived_age_range: perceived_age_range.to_owned(),
            timbre_keywords: timbre_keywords.iter().map(|s| (*s).to_owned()).collect(),
            cadence_wpm,
            accent_texture: accent_texture.to_owned(),
            omnivoice_design_prompt: omnivoice_design_prompt.to_owned(),
            commercial_narrator_fallback_uuid: COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned(),
            non_commercial_clone_allowed: false,
        }),
        extra_positive_clauses: vec![
            "consistent studio loudness profile suitable for dialogue ducking and spatial reverb buses".to_owned(),
        ],
        extra_negative_clauses: Vec::new(),
    }
}
