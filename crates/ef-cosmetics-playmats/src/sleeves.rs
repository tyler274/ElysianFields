//! 12 deterministic, self-contained procedural SVG card sleeves with unique `<defs>` ID prefixes.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{ComplianceTag, CosmeticRarity, CosmeticsError, escape_xml};

/// Number of canonical card sleeves in the default catalog.
pub const SLEEVE_COUNT: usize = 12;

/// Geometric motif rendered procedurally on the back of a card sleeve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SleeveMotif {
    AstralCompass,
    SolarSunburst,
    TidalAstrolabe,
    ObsidianLattice,
    EmberChevron,
    SylvanCanopy,
    ClockworkFiligree,
    PrismMosaic,
    AuroraWave,
    BrassCartouche,
    StellarHex,
    HorizonRings,
}

/// Complete definition of a procedural card back sleeve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleeveDefinition {
    /// Stable catalog identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Short cosmetic description.
    pub description: String,
    /// Unique prefix applied to every `<defs>` element `id` and `url(#...)` reference.
    pub defs_prefix: String,
    /// Primary background hex color.
    pub primary_hex: String,
    /// Secondary gradient hex color.
    pub secondary_hex: String,
    /// Metallic / filigree accent hex color.
    pub accent_hex: String,
    /// Geometric centerpiece motif.
    pub motif: SleeveMotif,
    /// Rarity tier.
    pub rarity: CosmeticRarity,
    /// Commercial distribution compliance metadata.
    pub compliance: ComplianceTag,
    /// Whether unlocked automatically for new players.
    pub unlocked_by_default: bool,
}

/// Returns the 12 canonical procedural card sleeves.
#[must_use]
pub fn default_sleeves() -> Vec<SleeveDefinition> {
    vec![
        SleeveDefinition {
            id: "sleeve.astral_compass".to_string(),
            name: "Astral Compass".to_string(),
            description:
                "Navy starfield framed by brass compass arcs and an eight-point cardinal star."
                    .to_string(),
            defs_prefix: "slv-astral".to_string(),
            primary_hex: "#0d1630".to_string(),
            secondary_hex: "#1c2d5c".to_string(),
            accent_hex: "#d9b45b".to_string(),
            motif: SleeveMotif::AstralCompass,
            rarity: CosmeticRarity::Common,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: true,
        },
        SleeveDefinition {
            id: "sleeve.solaris_gold".to_string(),
            name: "Solaris Sunburst".to_string(),
            description: "Warm ivory sunburst rays anchored behind a radiant geometric seal."
                .to_string(),
            defs_prefix: "slv-solaris".to_string(),
            primary_hex: "#2d2415".to_string(),
            secondary_hex: "#735828".to_string(),
            accent_hex: "#f7e39c".to_string(),
            motif: SleeveMotif::SolarSunburst,
            rarity: CosmeticRarity::Common,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: true,
        },
        SleeveDefinition {
            id: "sleeve.pelagic_astrolabe".to_string(),
            name: "Pelagic Astrolabe".to_string(),
            description: "Deep sea sapphire dial with nested silver meridian rings.".to_string(),
            defs_prefix: "slv-pelagic".to_string(),
            primary_hex: "#09213a".to_string(),
            secondary_hex: "#15517a".to_string(),
            accent_hex: "#7ed6f5".to_string(),
            motif: SleeveMotif::TidalAstrolabe,
            rarity: CosmeticRarity::Uncommon,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: true,
        },
        SleeveDefinition {
            id: "sleeve.obsidian_lattice".to_string(),
            name: "Obsidian Lattice".to_string(),
            description: "Matte charcoal weave etched with pale amethyst diamond seams."
                .to_string(),
            defs_prefix: "slv-obsidian".to_string(),
            primary_hex: "#14101c".to_string(),
            secondary_hex: "#2b203f".to_string(),
            accent_hex: "#b589f2".to_string(),
            motif: SleeveMotif::ObsidianLattice,
            rarity: CosmeticRarity::Uncommon,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.ember_chevron".to_string(),
            name: "Ember Chevron".to_string(),
            description: "Forged crimson plates layered in sharp copper-trimmed chevrons."
                .to_string(),
            defs_prefix: "slv-ember".to_string(),
            primary_hex: "#2a0e0e".to_string(),
            secondary_hex: "#7b261c".to_string(),
            accent_hex: "#ff9b54".to_string(),
            motif: SleeveMotif::EmberChevron,
            rarity: CosmeticRarity::Uncommon,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.sylvan_canopy".to_string(),
            name: "Sylvan Canopy".to_string(),
            description: "Moss-emerald layered arches evoking sunlit forest vaults.".to_string(),
            defs_prefix: "slv-sylvan".to_string(),
            primary_hex: "#0d261a".to_string(),
            secondary_hex: "#1f593b".to_string(),
            accent_hex: "#95e0a8".to_string(),
            motif: SleeveMotif::SylvanCanopy,
            rarity: CosmeticRarity::Uncommon,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.clockwork_filigree".to_string(),
            name: "Clockwork Filigree".to_string(),
            description: "Burnished bronze escutcheon framed by interlocking gear arcs."
                .to_string(),
            defs_prefix: "slv-clockwork".to_string(),
            primary_hex: "#241911".to_string(),
            secondary_hex: "#5d3e24".to_string(),
            accent_hex: "#f0c879".to_string(),
            motif: SleeveMotif::ClockworkFiligree,
            rarity: CosmeticRarity::Rare,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.prism_mosaic".to_string(),
            name: "Prism Mosaic".to_string(),
            description: "Faceted dream-glass polygons refracting cyan, rose, and gold."
                .to_string(),
            defs_prefix: "slv-prism".to_string(),
            primary_hex: "#1b1433".to_string(),
            secondary_hex: "#4b2c70".to_string(),
            accent_hex: "#ff8fd4".to_string(),
            motif: SleeveMotif::PrismMosaic,
            rarity: CosmeticRarity::Rare,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.aurora_glacial".to_string(),
            name: "Glacial Aurora".to_string(),
            description: "Frosted slate field crossed by undulating polar light ribbons."
                .to_string(),
            defs_prefix: "slv-aurora".to_string(),
            primary_hex: "#101e2b".to_string(),
            secondary_hex: "#244963".to_string(),
            accent_hex: "#8ef7e4".to_string(),
            motif: SleeveMotif::AuroraWave,
            rarity: CosmeticRarity::Rare,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.jade_cartouche".to_string(),
            name: "Jade Cartouche".to_string(),
            description: "Lacquered celadon border enclosing stamped brass medallion geometry."
                .to_string(),
            defs_prefix: "slv-jade".to_string(),
            primary_hex: "#0d2624".to_string(),
            secondary_hex: "#205952".to_string(),
            accent_hex: "#e3c57b".to_string(),
            motif: SleeveMotif::BrassCartouche,
            rarity: CosmeticRarity::Mythic,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.marble_hex".to_string(),
            name: "Marble Hexagon".to_string(),
            description:
                "Alabaster-and-terracotta hexagonal frieze inspired by classical observatories."
                    .to_string(),
            defs_prefix: "slv-marble".to_string(),
            primary_hex: "#2c2824".to_string(),
            secondary_hex: "#6b5f52".to_string(),
            accent_hex: "#f5dec0".to_string(),
            motif: SleeveMotif::StellarHex,
            rarity: CosmeticRarity::Mythic,
            compliance: ComplianceTag::commercial("sleeve.astral_compass"),
            unlocked_by_default: false,
        },
        SleeveDefinition {
            id: "sleeve.astral_promo_nc".to_string(),
            name: "Community Horizon Preview".to_string(),
            description: "Non-commercial fan preview sleeve showcasing concentric orbital rings."
                .to_string(),
            defs_prefix: "slv-horizon-nc".to_string(),
            primary_hex: "#121024".to_string(),
            secondary_hex: "#3a295e".to_string(),
            accent_hex: "#6ef0ff".to_string(),
            motif: SleeveMotif::HorizonRings,
            rarity: CosmeticRarity::Signature,
            compliance: ComplianceTag::non_commercial(
                "sleeve.astral_compass",
                "Community preview art treatment restricted to non-commercial profiles.",
            ),
            unlocked_by_default: false,
        },
    ]
}

/// Validates that all sleeve `<defs>` prefixes are non-empty and globally unique.
pub fn validate_unique_defs_prefixes(prefixes: &[&str]) -> Result<(), CosmeticsError> {
    let mut seen = BTreeSet::new();
    for prefix in prefixes {
        if prefix.trim().is_empty() || !seen.insert(*prefix) {
            return Err(CosmeticsError::DuplicateDefsPrefix((*prefix).to_string()));
        }
    }
    Ok(())
}

/// Extracts all `id="..."` attributes declared inside an SVG `<defs>...</defs>` block.
#[must_use]
pub fn extract_svg_defs_ids(svg: &str) -> Vec<String> {
    let Some(start) = svg.find("<defs>") else {
        return Vec::new();
    };
    let rest = &svg[start + "<defs>".len()..];
    let Some(end) = rest.find("</defs>") else {
        return Vec::new();
    };
    let defs_block = &rest[..end];
    let mut ids = Vec::new();
    let mut cursor = defs_block;
    while let Some(pos) = cursor.find("id=\"") {
        let after = &cursor[pos + 4..];
        if let Some(close) = after.find('"') {
            ids.push(after[..close].to_string());
            cursor = &after[close + 1..];
        } else {
            break;
        }
    }
    ids
}

/// Renders a self-contained procedural SVG card sleeve using only its unique `defs_prefix`.
#[must_use]
pub fn render_sleeve_svg(sleeve: &SleeveDefinition, width: u32, height: u32) -> String {
    let w = width.clamp(100, crate::MAX_SVG_DIM);
    let h = height.clamp(140, crate::MAX_SVG_DIM);
    let p = escape_xml(&sleeve.defs_prefix);
    let id_esc = escape_xml(&sleeve.id);
    let name_esc = escape_xml(&sleeve.name);
    let primary = escape_xml(&sleeve.primary_hex);
    let secondary = escape_xml(&sleeve.secondary_hex);
    let accent = escape_xml(&sleeve.accent_hex);

    let cx = w / 2;
    let cy = h / 2;
    let min_dim = w.min(h);
    let outer_r = min_dim * 34 / 100;
    let inner_r = min_dim * 22 / 100;
    let pad = (min_dim * 5 / 100).max(4);
    let inner_pad = (min_dim * 9 / 100).max(8);

    let mut svg = String::with_capacity(2048);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-sleeve=\"{id_esc}\" data-defs-prefix=\"{p}\">"
    );
    let _ = writeln!(svg, "  <title>{name_esc}</title>");
    let _ = writeln!(svg, "  <defs>");
    let _ = writeln!(
        svg,
        "    <linearGradient id=\"{p}-bg\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
    );
    let _ = writeln!(svg, "      <stop offset=\"0%\" stop-color=\"{primary}\"/>");
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"{secondary}\"/>"
    );
    let _ = writeln!(svg, "    </linearGradient>");
    let _ = writeln!(
        svg,
        "    <radialGradient id=\"{p}-glow\" cx=\"50%\" cy=\"50%\" r=\"55%\">"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"0%\" stop-color=\"{accent}\" stop-opacity=\"0.45\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"{primary}\" stop-opacity=\"0\"/>"
    );
    let _ = writeln!(svg, "    </radialGradient>");
    let _ = writeln!(
        svg,
        "    <pattern id=\"{p}-grid\" width=\"20\" height=\"20\" patternUnits=\"userSpaceOnUse\">"
    );
    let _ = writeln!(
        svg,
        "      <path d=\"M 20 0 L 0 0 0 20\" fill=\"none\" stroke=\"{accent}\" stroke-opacity=\"0.12\" stroke-width=\"1\"/>"
    );
    let _ = writeln!(svg, "    </pattern>");
    let _ = writeln!(svg, "    <clipPath id=\"{p}-card-clip\">");
    let _ = writeln!(
        svg,
        "      <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" rx=\"14\" ry=\"14\"/>"
    );
    let _ = writeln!(svg, "    </clipPath>");
    let _ = writeln!(svg, "  </defs>");

    let _ = writeln!(svg, "  <g clip-path=\"url(#{p}-card-clip)\">");
    let _ = writeln!(
        svg,
        "    <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"url(#{p}-bg)\"/>"
    );
    let _ = writeln!(
        svg,
        "    <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"url(#{p}-grid)\"/>"
    );
    let _ = writeln!(
        svg,
        "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{outer_r}\" fill=\"url(#{p}-glow)\"/>"
    );
    let _ = writeln!(
        svg,
        "    <rect x=\"{pad}\" y=\"{pad}\" width=\"{}\" height=\"{}\" rx=\"10\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.5\" stroke-opacity=\"0.85\"/>",
        w - pad * 2,
        h - pad * 2
    );
    let _ = writeln!(
        svg,
        "    <rect x=\"{inner_pad}\" y=\"{inner_pad}\" width=\"{}\" height=\"{}\" rx=\"6\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1\" stroke-opacity=\"0.45\"/>",
        w - inner_pad * 2,
        h - inner_pad * 2
    );

    render_motif(
        &mut svg,
        sleeve.motif,
        cx,
        cy,
        outer_r,
        inner_r,
        &accent,
        &p,
    );

    let _ = writeln!(svg, "  </g>");
    let _ = writeln!(svg, "</svg>");
    svg
}

#[allow(clippy::too_many_arguments)]
fn render_motif(
    svg: &mut String,
    motif: SleeveMotif,
    cx: u32,
    cy: u32,
    outer_r: u32,
    inner_r: u32,
    accent: &str,
    prefix: &str,
) {
    let half = outer_r / 2;
    let quarter = outer_r / 4;
    match motif {
        SleeveMotif::AstralCompass => {
            let _ = writeln!(
                svg,
                "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{outer_r}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.8\"/>"
            );
            let _ = writeln!(
                svg,
                "    <polygon points=\"{cx},{y_top} {x_r},{cy} {cx},{y_bot} {x_l},{cy}\" fill=\"{accent}\" fill-opacity=\"0.3\" stroke=\"{accent}\" stroke-width=\"1.5\"/>",
                y_top = cy - outer_r,
                x_r = cx + half,
                y_bot = cy + outer_r,
                x_l = cx - half
            );
            let _ = writeln!(
                svg,
                "    <polygon points=\"{cx},{y_top} {x_r},{cy} {cx},{y_bot} {x_l},{cy}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.2\"/>",
                y_top = cy - inner_r,
                x_r = cx + inner_r,
                y_bot = cy + inner_r,
                x_l = cx - inner_r
            );
        }
        SleeveMotif::SolarSunburst => {
            for idx in 0..8u32 {
                let angle = f64::from(idx) * std::f64::consts::FRAC_PI_4;
                let x2 = f64::from(cx) + f64::from(outer_r) * angle.cos();
                let y2 = f64::from(cy) + f64::from(outer_r) * angle.sin();
                let _ = writeln!(
                    svg,
                    "    <line x1=\"{cx}\" y1=\"{cy}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{accent}\" stroke-width=\"2\"/>"
                );
            }
            let _ = writeln!(
                svg,
                "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{inner_r}\" fill=\"{accent}\" fill-opacity=\"0.28\" stroke=\"{accent}\" stroke-width=\"2\"/>"
            );
        }
        SleeveMotif::TidalAstrolabe => {
            let _ = writeln!(
                svg,
                "    <ellipse cx=\"{cx}\" cy=\"{cy}\" rx=\"{outer_r}\" ry=\"{inner_r}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.6\"/>"
            );
            let _ = writeln!(
                svg,
                "    <ellipse cx=\"{cx}\" cy=\"{cy}\" rx=\"{inner_r}\" ry=\"{outer_r}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.6\"/>"
            );
            let _ = writeln!(
                svg,
                "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{quarter}\" fill=\"{accent}\" fill-opacity=\"0.55\"/>"
            );
        }
        SleeveMotif::ObsidianLattice => {
            let _ = writeln!(
                svg,
                "    <polygon points=\"{cx},{} {},{cy} {cx},{} {},{cy}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2\"/>",
                cy - outer_r,
                cx + outer_r,
                cy + outer_r,
                cx - outer_r
            );
            let _ = writeln!(
                svg,
                "    <polygon points=\"{cx},{} {},{cy} {cx},{} {},{cy}\" fill=\"{accent}\" fill-opacity=\"0.22\" stroke=\"{accent}\" stroke-width=\"1.4\"/>",
                cy - inner_r,
                cx + inner_r,
                cy + inner_r,
                cx - inner_r
            );
        }
        SleeveMotif::EmberChevron => {
            for offset in [-(outer_r as i32) / 2, 0, outer_r as i32 / 2] {
                let y = (cy as i32 + offset) as u32;
                let _ = writeln!(
                    svg,
                    "    <polyline points=\"{},{} {cx},{} {},{}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"3\" stroke-linecap=\"round\"/>",
                    cx - outer_r,
                    y + quarter,
                    y - quarter,
                    cx + outer_r,
                    y + quarter
                );
            }
        }
        SleeveMotif::SylvanCanopy => {
            let _ = writeln!(
                svg,
                "    <path d=\"M {} {} Q {cx} {} {} {}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.2\"/>",
                cx - outer_r,
                cy + half,
                cy - outer_r,
                cx + outer_r,
                cy + half
            );
            let _ = writeln!(
                svg,
                "    <path d=\"M {} {} Q {cx} {} {} {}\" fill=\"{accent}\" fill-opacity=\"0.2\" stroke=\"{accent}\" stroke-width=\"1.5\"/>",
                cx - inner_r,
                cy + half,
                cy - inner_r,
                cx + inner_r,
                cy + half
            );
        }
        SleeveMotif::ClockworkFiligree => {
            let _ = writeln!(
                svg,
                "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{outer_r}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2\" stroke-dasharray=\"8 5\"/>"
            );
            let _ = writeln!(
                svg,
                "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{inner_r}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.8\"/>"
            );
            let _ = writeln!(
                svg,
                "    <line x1=\"{}\" y1=\"{cy}\" x2=\"{}\" y2=\"{cy}\" stroke=\"{accent}\" stroke-width=\"1.4\"/>",
                cx - outer_r,
                cx + outer_r
            );
        }
        SleeveMotif::PrismMosaic => {
            let _ = writeln!(
                svg,
                "    <polygon points=\"{cx},{} {},{} {},{}\" fill=\"{accent}\" fill-opacity=\"0.26\" stroke=\"{accent}\" stroke-width=\"1.8\"/>",
                cy - outer_r,
                cx + outer_r,
                cy + half,
                cx - outer_r,
                cy + half
            );
            let _ = writeln!(
                svg,
                "    <polygon points=\"{cx},{} {},{} {},{}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.4\"/>",
                cy + outer_r,
                cx + outer_r,
                cy - half,
                cx - outer_r,
                cy - half
            );
        }
        SleeveMotif::AuroraWave => {
            for dy in [-(half as i32), 0, half as i32] {
                let y = (cy as i32 + dy) as u32;
                let _ = writeln!(
                    svg,
                    "    <path d=\"M {} {y} C {} {}, {} {}, {} {y}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2.2\" stroke-opacity=\"0.75\"/>",
                    cx - outer_r,
                    cx - half,
                    y - quarter,
                    cx + half,
                    y + quarter,
                    cx + outer_r
                );
            }
        }
        SleeveMotif::BrassCartouche => {
            let _ = writeln!(
                svg,
                "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{half}\" fill=\"url(#{prefix}-glow)\" stroke=\"{accent}\" stroke-width=\"2.4\"/>",
                cx - half,
                cy - outer_r,
                outer_r,
                outer_r * 2
            );
            let _ = writeln!(
                svg,
                "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{quarter}\" fill=\"{accent}\" fill-opacity=\"0.7\"/>"
            );
        }
        SleeveMotif::StellarHex => {
            let mut pts = String::new();
            for idx in 0..6u32 {
                let angle =
                    f64::from(idx) * (std::f64::consts::PI / 3.0) - std::f64::consts::FRAC_PI_6;
                let x = f64::from(cx) + f64::from(outer_r) * angle.cos();
                let y = f64::from(cy) + f64::from(outer_r) * angle.sin();
                if idx > 0 {
                    pts.push(' ');
                }
                let _ = write!(pts, "{x:.1},{y:.1}");
            }
            let _ = writeln!(
                svg,
                "    <polygon points=\"{pts}\" fill=\"{accent}\" fill-opacity=\"0.18\" stroke=\"{accent}\" stroke-width=\"2\"/>"
            );
        }
        SleeveMotif::HorizonRings => {
            for r in [outer_r, inner_r, quarter] {
                let _ = writeln!(
                    svg,
                    "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{r}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.6\"/>"
                );
            }
        }
    }
}
