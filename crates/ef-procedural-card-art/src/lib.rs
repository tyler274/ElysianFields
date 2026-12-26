#![forbid(unsafe_code)]
//! Deterministic, pure-Rust procedural SVG card artwork generator with MTG land,
//! artifact, and spell motifs, all 9 HSR Path emblems, and 6 planetary backdrops.
//!
//! Every generated SVG targets `viewBox="0 0 320 200"` with digest-scoped `<defs>`
//! IDs so multiple cards rendered onto the same HTML/WASM page never collide.

pub mod model;
pub mod render;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use model::{
    ArtPalette, ArtSubjectKind, CardArtSpec, PlanetaryBackdrop, Rgb8, art_spec_for_card,
};
pub use render::{
    ART_VIEWBOX_HEIGHT, ART_VIEWBOX_WIDTH, MAX_SVG_BYTES, escape_xml, generate_card_art_svg,
};

/// Typed errors emitted by procedural card artwork helpers.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProceduralArtError {
    #[error("JSON serialization error: {0}")]
    Serialization(String),
}

/// Deterministic 64-bit FNV-1a hash used for name seeding and digest-scoped SVG IDs.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// One-shot helper generating a complete SVG illustration directly from card metadata.
#[must_use]
pub fn render_card_art_for_card(
    name: &str,
    typeline: &str,
    color_identity: &str,
    hsr_path: Option<&str>,
) -> String {
    let spec = art_spec_for_card(name, typeline, color_identity, hsr_path);
    generate_card_art_svg(&spec)
}

/// Per-card snapshot included in [`CardArtShowcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtShowcaseEntry {
    pub name: String,
    pub subject: ArtSubjectKind,
    pub backdrop: PlanetaryBackdrop,
    pub svg_bytes: usize,
    pub digest_fnv1a: u64,
    pub within_budget: bool,
}

/// Summary snapshot returned by [`showcase_procedural_card_art`] for CLI and MCP inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtShowcase {
    pub crate_name: String,
    pub subject_count: usize,
    pub backdrop_count: usize,
    pub entry_count: usize,
    pub entries: Vec<CardArtShowcaseEntry>,
    pub total_svg_bytes: usize,
    pub max_svg_bytes: usize,
    pub all_within_budget: bool,
    pub combined_digest_fnv1a: u64,
}

/// Builds a deterministic showcase summary covering staple lands, Sol Ring, spells,
/// all 9 HSR Paths, and all 6 planetary backdrops.
#[must_use]
pub fn showcase_procedural_card_art() -> CardArtShowcase {
    let samples: [(&str, &str, &str, Option<&str>); 21] = [
        ("Plains", "Basic Land — Plains", "W", None),
        ("Island", "Basic Land — Island", "U", None),
        ("Swamp", "Basic Land — Swamp", "B", None),
        ("Mountain", "Basic Land — Mountain", "R", None),
        ("Forest", "Basic Land — Forest", "G", None),
        ("Command Tower", "Land", "WUBRG", None),
        ("Hallowed Fountain", "Land — Plains Island", "WU", None),
        ("Sol Ring", "Artifact", "C", None),
        ("Starlight Volley", "Instant", "U", None),
        ("Astral Convergence", "Sorcery", "UB", None),
        ("Cloud-Piercer Lance", "Artifact — Equipment", "W", None),
        ("Amber Covenant", "Enchantment — Aura", "W", None),
        (
            "Gepard, Shield of Belobog",
            "Legendary Creature — Guard",
            "W",
            Some("Preservation"),
        ),
        (
            "Jingliu, Lunar Edge",
            "Legendary Creature — Warrior",
            "BR",
            Some("Destruction"),
        ),
        (
            "Seele, Quantum Surge",
            "Legendary Creature — Rogue",
            "UG",
            Some("Hunt"),
        ),
        (
            "Herta, Station Genius",
            "Legendary Creature — Artificer",
            "U",
            Some("Erudition"),
        ),
        (
            "Robin, Reverie Voice",
            "Legendary Creature — Bard",
            "WU",
            Some("Harmony"),
        ),
        (
            "Acheron, Horizon Drift",
            "Legendary Creature — Ronin",
            "B",
            Some("Nihility"),
        ),
        (
            "Luocha, Arbor Physician",
            "Legendary Creature — Cleric",
            "WG",
            Some("Abundance"),
        ),
        (
            "Black Swan, Memory Weaver",
            "Legendary Creature — Seer",
            "UB",
            Some("Remembrance"),
        ),
        (
            "Sparkle, Masked Trickster",
            "Legendary Creature — Fool",
            "RB",
            Some("Elation"),
        ),
    ];

    let mut entries = Vec::with_capacity(samples.len());
    let mut total_svg_bytes = 0usize;
    let mut max_svg_bytes = 0usize;
    let mut combined_bytes = Vec::with_capacity(samples.len() * 8);

    for (name, typeline, colors, path) in samples {
        let spec = art_spec_for_card(name, typeline, colors, path);
        let svg = generate_card_art_svg(&spec);
        let len = svg.len();
        total_svg_bytes += len;
        if len > max_svg_bytes {
            max_svg_bytes = len;
        }
        combined_bytes.extend_from_slice(&spec.digest_fnv1a.to_le_bytes());
        entries.push(CardArtShowcaseEntry {
            name: spec.name,
            subject: spec.subject,
            backdrop: spec.backdrop,
            svg_bytes: len,
            digest_fnv1a: spec.digest_fnv1a,
            within_budget: len <= MAX_SVG_BYTES,
        });
    }

    let all_within_budget = entries.iter().all(|e| e.within_budget);

    CardArtShowcase {
        crate_name: "ef-procedural-card-art".to_string(),
        subject_count: ArtSubjectKind::ALL.len(),
        backdrop_count: PlanetaryBackdrop::ALL.len(),
        entry_count: entries.len(),
        entries,
        total_svg_bytes,
        max_svg_bytes,
        all_within_budget,
        combined_digest_fnv1a: fnv1a_64(&combined_bytes),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn extract_defs_ids(svg: &str) -> HashSet<String> {
        let start = svg.find("<defs>").expect("SVG missing <defs>");
        let end = svg.find("</defs>").expect("SVG missing </defs>");
        let defs = &svg[start..end];
        let mut ids = HashSet::new();
        let mut rest = defs;
        while let Some(pos) = rest.find("id=\"") {
            let after = &rest[pos + 4..];
            let quote = after.find('"').expect("unterminated id attribute");
            ids.insert(after[..quote].to_string());
            rest = &after[quote + 1..];
        }
        ids
    }

    fn extract_url_refs(svg: &str) -> HashSet<String> {
        let mut refs = HashSet::new();
        let mut rest = svg;
        while let Some(pos) = rest.find("url(#") {
            let after = &rest[pos + 5..];
            let close = after.find(')').expect("unterminated url(#...)");
            refs.insert(after[..close].to_string());
            rest = &after[close + 1..];
        }
        refs
    }

    fn assert_valid_svg_envelope(svg: &str, spec: &CardArtSpec) {
        assert!(
            svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 320 200\"")
        );
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("<title>") && svg.contains("</title>"));
        assert!(svg.contains("<defs>") && svg.contains("</defs>"));
        assert!(svg.contains(&format!("data-subject=\"{}\"", spec.subject.key())));
        assert!(svg.contains(&format!("data-backdrop=\"{}\"", spec.backdrop.key())));
        assert!(svg.contains(&format!("data-digest=\"{:016x}\"", spec.digest_fnv1a)));
        assert!(
            svg.len() <= MAX_SVG_BYTES,
            "SVG for {} ({}/{}) exceeded {} bytes: {}",
            spec.name,
            spec.subject.key(),
            spec.backdrop.key(),
            MAX_SVG_BYTES,
            svg.len()
        );
        let defs_ids = extract_defs_ids(svg);
        assert!(!defs_ids.is_empty(), "expected non-empty <defs> IDs");
        for r in extract_url_refs(svg) {
            assert!(
                defs_ids.contains(&r),
                "SVG url(#{r}) missing from <defs> IDs {defs_ids:?}"
            );
        }
    }

    // --- Basic & Staple Lands ---

    #[test]
    fn plains_resolves_and_renders() {
        let spec = art_spec_for_card("Plains", "Basic Land — Plains", "W", None);
        assert_eq!(spec.subject, ArtSubjectKind::Plains);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn island_resolves_and_renders() {
        let spec = art_spec_for_card("Island", "Basic Land — Island", "U", None);
        assert_eq!(spec.subject, ArtSubjectKind::Island);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn swamp_resolves_and_renders() {
        let spec = art_spec_for_card("Swamp", "Basic Land — Swamp", "B", None);
        assert_eq!(spec.subject, ArtSubjectKind::Swamp);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn mountain_resolves_and_renders() {
        let spec = art_spec_for_card("Mountain", "Basic Land — Mountain", "R", None);
        assert_eq!(spec.subject, ArtSubjectKind::Mountain);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn forest_resolves_and_renders() {
        let spec = art_spec_for_card("Forest", "Basic Land — Forest", "G", None);
        assert_eq!(spec.subject, ArtSubjectKind::Forest);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn command_tower_resolves_and_renders() {
        let spec = art_spec_for_card("Command Tower", "Land", "WUBRG", None);
        assert_eq!(spec.subject, ArtSubjectKind::CommandTower);
        assert_eq!(spec.backdrop, PlanetaryBackdrop::AstralCosmos);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn dual_and_sanctuary_land_resolves() {
        let spec = art_spec_for_card("Hallowed Fountain", "Land — Plains Island", "WU", None);
        assert_eq!(spec.subject, ArtSubjectKind::DualOrSanctuaryLand);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    // --- Iconic Artifacts & Spells ---

    #[test]
    fn sol_ring_and_mana_rocks_resolve() {
        let sol = art_spec_for_card("Sol Ring", "Artifact", "C", None);
        assert_eq!(sol.subject, ArtSubjectKind::SolRing);
        assert_valid_svg_envelope(&generate_card_art_svg(&sol), &sol);

        let signet = art_spec_for_card("Arcane Signet", "Artifact", "C", None);
        assert_eq!(signet.subject, ArtSubjectKind::SolRing);
        assert_ne!(sol.digest_fnv1a, signet.digest_fnv1a);
    }

    #[test]
    fn instant_sorcery_equipment_enchantment_motifs_resolve() {
        let instant = art_spec_for_card("Starlight Volley", "Instant", "U", None);
        assert_eq!(instant.subject, ArtSubjectKind::InstantBurst);
        assert_valid_svg_envelope(&generate_card_art_svg(&instant), &instant);

        let sorcery = art_spec_for_card("Stellar Convergence", "Sorcery", "UB", None);
        assert_eq!(sorcery.subject, ArtSubjectKind::SorceryRitual);
        assert_valid_svg_envelope(&generate_card_art_svg(&sorcery), &sorcery);

        let equip = art_spec_for_card("Dawn Blade", "Artifact — Equipment", "W", None);
        assert_eq!(equip.subject, ArtSubjectKind::EquipmentSword);
        assert_valid_svg_envelope(&generate_card_art_svg(&equip), &equip);

        let aura = art_spec_for_card("Prism Bond", "Enchantment — Aura", "WU", None);
        assert_eq!(aura.subject, ArtSubjectKind::EnchantmentAura);
        assert_valid_svg_envelope(&generate_card_art_svg(&aura), &aura);
    }

    // --- All 9 HSR Path Motifs ---

    #[test]
    fn hsr_path_preservation_renders() {
        let spec = art_spec_for_card(
            "Belobog Aegis",
            "Legendary Creature",
            "W",
            Some("Preservation"),
        );
        assert_eq!(spec.subject, ArtSubjectKind::Preservation);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_destruction_renders() {
        let spec = art_spec_for_card(
            "Cinder Breaker",
            "Legendary Creature",
            "R",
            Some("Destruction"),
        );
        assert_eq!(spec.subject, ArtSubjectKind::Destruction);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_hunt_renders() {
        let spec = art_spec_for_card("Azure Bow", "Legendary Creature", "G", Some("The Hunt"));
        assert_eq!(spec.subject, ArtSubjectKind::Hunt);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_erudition_renders() {
        let spec = art_spec_for_card("Logic Savant", "Legendary Creature", "U", Some("Erudition"));
        assert_eq!(spec.subject, ArtSubjectKind::Erudition);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_harmony_renders() {
        let spec = art_spec_for_card("Chord Bearer", "Legendary Creature", "W", Some("Harmony"));
        assert_eq!(spec.subject, ArtSubjectKind::Harmony);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_nihility_renders() {
        let spec = art_spec_for_card(
            "Horizon Drifter",
            "Legendary Creature",
            "B",
            Some("Nihility"),
        );
        assert_eq!(spec.subject, ArtSubjectKind::Nihility);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_abundance_renders() {
        let spec = art_spec_for_card("Lotus Keeper", "Legendary Creature", "G", Some("Abundance"));
        assert_eq!(spec.subject, ArtSubjectKind::Abundance);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_remembrance_renders() {
        let spec = art_spec_for_card(
            "Frost Archivist",
            "Legendary Creature",
            "U",
            Some("Remembrance"),
        );
        assert_eq!(spec.subject, ArtSubjectKind::Remembrance);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    #[test]
    fn hsr_path_elation_renders() {
        let spec = art_spec_for_card("Fool of Masks", "Legendary Creature", "RB", Some("Elation"));
        assert_eq!(spec.subject, ArtSubjectKind::Elation);
        assert_valid_svg_envelope(&generate_card_art_svg(&spec), &spec);
    }

    // --- All 6 Planetary Backdrops ---

    #[test]
    fn all_six_planetary_backdrops_render_distinctly() {
        let mut svgs = HashSet::new();
        for backdrop in PlanetaryBackdrop::ALL {
            let spec = CardArtSpec::from_parts(
                "Planetary Test",
                "Creature",
                "U",
                None,
                ArtSubjectKind::CommandTower,
                backdrop,
                1337,
            );
            let svg = generate_card_art_svg(&spec);
            assert_valid_svg_envelope(&svg, &spec);
            assert!(
                svgs.insert(svg),
                "duplicate SVG for backdrop {:?}",
                backdrop
            );
        }
        assert_eq!(svgs.len(), 6);
    }

    #[test]
    fn backdrop_keyword_inference_hits_all_six_worlds() {
        let cases = [
            ("Herta Curio Vault", PlanetaryBackdrop::HertaSpaceStation),
            ("Belobog Citadel", PlanetaryBackdrop::BelobogJarilo),
            ("Xianzhou Ambrosial Gate", PlanetaryBackdrop::XianzhouLuofu),
            ("Penacony Dream Stage", PlanetaryBackdrop::PenaconyReverie),
            ("Amphoreus Titan Hearth", PlanetaryBackdrop::AmphoreusFlame),
            ("Astral Express Caboose", PlanetaryBackdrop::AstralCosmos),
        ];
        for (name, expected) in cases {
            let spec = art_spec_for_card(name, "Land", "C", None);
            assert_eq!(spec.backdrop, expected, "unexpected backdrop for {name}");
        }
    }

    // --- Determinism, Collision Safety, XML Escaping, Budget & Serde ---

    #[test]
    fn twenty_unique_cards_produce_distinct_deterministic_svgs() {
        let cards = [
            ("Plains", "Basic Land — Plains", "W", None),
            ("Island", "Basic Land — Island", "U", None),
            ("Swamp", "Basic Land — Swamp", "B", None),
            ("Mountain", "Basic Land — Mountain", "R", None),
            ("Forest", "Basic Land — Forest", "G", None),
            ("Command Tower", "Land", "WUBRG", None),
            ("Sol Ring", "Artifact", "C", None),
            ("Arcane Signet", "Artifact", "C", None),
            ("Silvermane Bastion", "Land — Plains", "W", None),
            ("Tidal Archive", "Land — Island", "U", None),
            ("Starfall Bolt", "Instant", "R", None),
            ("Quantum Shift", "Sorcery", "U", None),
            ("Astral Halberd", "Artifact — Equipment", "W", None),
            ("Echoing Vow", "Enchantment — Aura", "WU", None),
            ("March of Ice", "Creature", "W", Some("Preservation")),
            ("Blade of Ruin", "Creature", "BR", Some("Destruction")),
            ("Arrow of Lan", "Creature", "G", Some("Hunt")),
            ("Prime Calculator", "Creature", "U", Some("Erudition")),
            ("Resonant Choir", "Creature", "W", Some("Harmony")),
            ("Empty Zenith", "Creature", "B", Some("Nihility")),
        ];
        let mut digests = HashSet::new();
        let mut svgs = HashSet::new();
        for (name, typeline, color, path) in cards {
            let s1 = art_spec_for_card(name, typeline, color, path);
            let s2 = art_spec_for_card(name, typeline, color, path);
            assert_eq!(s1, s2);
            let svg1 = generate_card_art_svg(&s1);
            let svg2 = generate_card_art_svg(&s2);
            assert_eq!(svg1, svg2);
            assert_valid_svg_envelope(&svg1, &s1);
            assert!(digests.insert(s1.digest_fnv1a));
            assert!(svgs.insert(svg1));
        }
        assert_eq!(digests.len(), 20);
        assert_eq!(svgs.len(), 20);
    }

    #[test]
    fn zero_defs_id_collisions_between_two_cards() {
        let a = render_card_art_for_card("Sol Ring", "Artifact", "C", None);
        let b = render_card_art_for_card("Command Tower", "Land", "WUBRG", None);
        let ids_a = extract_defs_ids(&a);
        let ids_b = extract_defs_ids(&b);
        assert!(ids_a.len() >= 4);
        assert!(ids_b.len() >= 4);
        let overlap: HashSet<_> = ids_a.intersection(&ids_b).collect();
        assert!(
            overlap.is_empty(),
            "unexpected <defs> ID overlap: {overlap:?}"
        );
    }

    #[test]
    fn xml_special_characters_are_escaped() {
        let nasty = "Sword <of> Fire & \"Ice\" 'Now'";
        let spec = art_spec_for_card(nasty, "Artifact — Equipment", "UR", None);
        let svg = generate_card_art_svg(&spec);
        assert_valid_svg_envelope(&svg, &spec);
        let title_start = svg.find("<title>").unwrap() + 7;
        let title_end = svg.find("</title>").unwrap();
        let title = &svg[title_start..title_end];
        assert_eq!(
            title,
            "Sword &lt;of&gt; Fire &amp; &quot;Ice&quot; &apos;Now&apos;"
        );
        assert!(!title.contains('<') && !title.contains('>'));
    }

    #[test]
    fn all_126_subject_backdrop_combinations_stay_within_budget() {
        for subject in ArtSubjectKind::ALL {
            for backdrop in PlanetaryBackdrop::ALL {
                let spec = CardArtSpec::from_parts(
                    subject.label(),
                    "Card",
                    "WUBRG",
                    None,
                    subject,
                    backdrop,
                    fnv1a_64(format!("{}:{}", subject.key(), backdrop.key()).as_bytes()),
                );
                let svg = generate_card_art_svg(&spec);
                assert_valid_svg_envelope(&svg, &spec);
            }
        }
    }

    #[test]
    fn fnv1a_64_matches_standard_offset_and_vector() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn json_round_trip_and_showcase_summary() {
        let spec = art_spec_for_card(
            "Astral Trailblazer",
            "Legendary Creature",
            "WU",
            Some("Preservation"),
        );
        let json = serde_json::to_string(&spec).expect("serialize spec");
        let back: CardArtSpec = serde_json::from_str(&json).expect("deserialize spec");
        assert_eq!(spec, back);

        let showcase = showcase_procedural_card_art();
        assert_eq!(showcase.crate_name, "ef-procedural-card-art");
        assert_eq!(showcase.subject_count, 21);
        assert_eq!(showcase.backdrop_count, 6);
        assert_eq!(showcase.entry_count, 21);
        assert!(showcase.all_within_budget);
        assert!(showcase.max_svg_bytes <= MAX_SVG_BYTES);
        assert!(showcase.total_svg_bytes > 10_000);

        let sc_json = serde_json::to_string(&showcase).expect("serialize showcase");
        let sc_back: CardArtShowcase =
            serde_json::from_str(&sc_json).expect("deserialize showcase");
        assert_eq!(showcase, sc_back);
    }
}
