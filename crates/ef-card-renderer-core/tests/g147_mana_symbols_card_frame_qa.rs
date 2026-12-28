//! G147.4 QA suite for `ef-card-renderer-core`: distinct WUBRG, multicolor
//! gold, artifact silver, and land frames, vector mana pips, unique SVG IDs,
//! finite geometry, and zero external URLs.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use ef_card_renderer_core::{
    CardFrameStyle, CardRarity, CardRenderLod, CardRenderModel, DecklistLegality, ManaColor,
    PlaneswalkerState, PowerToughnessState, render_card_svg,
};

fn base_model(title: &str, mana_cost: &str, frame_style: CardFrameStyle) -> CardRenderModel {
    CardRenderModel {
        title: title.to_string(),
        mana_cost: mana_cost.to_string(),
        color_identity: vec![ManaColor::White, ManaColor::Blue],
        frame_style,
        hsr_path_accent: None,
        typeline: "Legendary Creature - Test".to_string(),
        rarity: CardRarity::Mythic,
        set_code: "EFX".to_string(),
        collector_number: "001/250".to_string(),
        oracle_text: "Flying, vigilance. {T}: Add {C}.".to_string(),
        flavor_text: Some("Offline vector crispness.".to_string()),
        power_toughness: Some(PowerToughnessState::base(4, 4)),
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords: vec!["Flying".to_string(), "Vigilance".to_string()],
        counters: Vec::new(),
        tapped: false,
        summoning_sick: false,
        playable_aura: ef_card_renderer_core::PlayableAura::None,
        foil_sheen: true,
        token_cluster_count: 1,
        attachment_stack_count: 0,
        art_seed: 7,
        target_tag: None,
        seat_color: None,
        copy_count: 1,
        legality: DecklistLegality::Legal,
    }
}

fn collect_ids(svg: &str) -> (Vec<String>, HashSet<String>) {
    let mut all = Vec::new();
    let mut rest = svg;
    while let Some(pos) = rest.find(" id=\"") {
        let after = &rest[pos + 5..];
        if let Some(end) = after.find('"') {
            all.push(after[..end].to_string());
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    let uniq: HashSet<String> = all.iter().cloned().collect();
    (all, uniq)
}

#[test]
fn card_frames_and_vector_mana_pips_render_clean_unique_offline_svgs() {
    let styles = [
        ("Sunlit Knight", "{1}{W}{W}", CardFrameStyle::MonoW),
        ("Tidal Seer", "{2}{U}{U}", CardFrameStyle::MonoU),
        ("Eclipse Agent", "{B}{B/P}", CardFrameStyle::MonoB),
        ("Pyre Striker", "{X}{R}{R/G}", CardFrameStyle::MonoR),
        ("Arbor Warden", "{3}{G}{G/U}", CardFrameStyle::MonoG),
        (
            "Astral Sovereign",
            "{W}{U}{B}{R}{G}",
            CardFrameStyle::MulticolorGold,
        ),
        (
            "Clockwork Ring",
            "{2}{C}{S}",
            CardFrameStyle::ArtifactSilver,
        ),
        ("Starlight Spire", "", CardFrameStyle::LandPinline),
    ];

    let mut frame_digests = HashSet::new();
    for (title, cost, style) in styles {
        let model = base_model(title, cost, style);
        let svg = render_card_svg(&model, CardRenderLod::FullInspect);
        assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
        let without_xmlns = svg.replace("xmlns=\"http://www.w3.org/2000/svg\"", "");
        assert!(!without_xmlns.contains("http://") && !without_xmlns.contains("https://"));

        let (all_ids, uniq_ids) = collect_ids(&svg);
        assert_eq!(
            all_ids.len(),
            uniq_ids.len(),
            "duplicate SVG IDs found on {title}"
        );
        assert!(frame_digests.insert(svg), "duplicate frame SVG for {title}");
    }

    // Planeswalker loyalty badge check.
    let mut pw = base_model(
        "Chronos Architect",
        "{2}{U}{W}",
        CardFrameStyle::PlaneswalkerTall,
    );
    pw.typeline = "Legendary Planeswalker - Architect".to_string();
    pw.power_toughness = None;
    pw.planeswalker = Some(PlaneswalkerState {
        loyalty: 4,
        abilities: Vec::new(),
    });
    let pw_svg = render_card_svg(&pw, CardRenderLod::FullInspect);
    assert!(pw_svg.contains("loyalty") && pw_svg.contains(">4<"));
}
