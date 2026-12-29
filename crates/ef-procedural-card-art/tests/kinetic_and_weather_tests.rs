// SPDX-License-Identifier: MIT
//! Integration tests for rarity frames, iridescent foil micro-masks, clean-room
//! geometric mana glyphs and keyword badges, kinetic UI overlays, tileable
//! weather textures, and `ef-art-pipeline-manifest` Commercial gate integration.

use std::collections::HashSet;

use ef_art_pipeline_manifest::{
    AssetSlotKind, DistributionProfile, LfsManifestV1, LicenseTier, evaluate_distribution_gate,
};
use ef_procedural_card_art::{
    CardRarity, DEFAULT_KINETIC_HEIGHT, DEFAULT_KINETIC_WIDTH, HalftoneConfig, HalftoneGradient,
    JaggedMaskConfig, KEYWORD_BADGE_HEIGHT, KEYWORD_BADGE_WIDTH, KeywordBadgeKind,
    KineticSlashConfig, LIGHTNING_SHEET_COLS, LIGHTNING_SHEET_ROWS, MANA_GLYPH_SIZE, ManaGlyphKind,
    PROCEDURAL_SYNTHESIS_PROVENANCE_PREFIX, ProceduralAssetProvenance, RARITY_FRAME_HEIGHT,
    RARITY_FRAME_WIDTH, WEATHER_TEXTURE_SIZE, generate_procedural_asset_pack, rarity_frame_palette,
    register_generated_pack_in_manifest, render_halftone_dot_screen_rgba8,
    render_halftone_dot_screen_svg, render_iridescent_foil_micromask_rgba8,
    render_jagged_panel_mask_rgba8, render_jagged_panel_mask_svg, render_keyword_badge_rgba8,
    render_keyword_badge_svg, render_kinetic_slash_banner_rgba8, render_kinetic_slash_banner_svg,
    render_lightning_sprite_sheet_rgba8, render_mana_glyph_rgba8, render_mana_glyph_svg,
    render_rain_rivulet_normal_flow_rgba8, render_rarity_card_frame_rgba8,
    render_rarity_card_frame_svg, render_wet_cobblestone_puddle_rgba8,
};

fn assert_svg_envelope(svg: &str) {
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.ends_with("</svg>"));
    assert!(svg.contains("<title>") && svg.contains("</title>"));
    assert!(svg.is_ascii(), "generated SVG must remain pure ASCII");
}

fn mean_channel_alpha(pixels: &[u8]) -> f32 {
    let mut sum = 0u64;
    let count = pixels.len() / 4;
    for chunk in pixels.as_chunks::<4>().0 {
        sum += u64::from(chunk[3]);
    }
    sum as f32 / count.max(1) as f32
}

fn mean_seam_delta(width: u32, height: u32, pixels: &[u8]) -> f32 {
    let mut total = 0u64;
    let mut samples = 0u64;
    // Left vs right edge wrap continuity.
    for y in 0..height {
        let li = ((y * width) * 4) as usize;
        let ri = ((y * width + (width - 1)) * 4) as usize;
        for c in 0..4 {
            total += u64::from(pixels[li + c].abs_diff(pixels[ri + c]));
            samples += 1;
        }
    }
    // Top vs bottom edge wrap continuity.
    for x in 0..width {
        let ti = (x * 4) as usize;
        let bi = (((height - 1) * width + x) * 4) as usize;
        for c in 0..4 {
            total += u64::from(pixels[ti + c].abs_diff(pixels[bi + c]));
            samples += 1;
        }
    }
    total as f32 / samples.max(1) as f32
}

#[test]
fn rarity_frames_and_foil_masks_are_distinct_and_deterministic() {
    let seed = 0x1234_5678_9abc_def0;
    let mut frame_digests = HashSet::new();
    let mut svg_set = HashSet::new();
    let mut foil_alphas = Vec::new();

    for rarity in CardRarity::ALL {
        let pal = rarity_frame_palette(rarity);
        assert_ne!(pal.outer, pal.inner);

        let f1 =
            render_rarity_card_frame_rgba8(rarity, RARITY_FRAME_WIDTH, RARITY_FRAME_HEIGHT, seed);
        let f2 =
            render_rarity_card_frame_rgba8(rarity, RARITY_FRAME_WIDTH, RARITY_FRAME_HEIGHT, seed);
        assert_eq!(f1, f2);
        assert_eq!(f1.width, RARITY_FRAME_WIDTH);
        assert_eq!(f1.height, RARITY_FRAME_HEIGHT);
        // Center art window must be transparent so card art shows cleanly through.
        assert_eq!(
            f1.get_pixel(RARITY_FRAME_WIDTH / 2, RARITY_FRAME_HEIGHT / 2)[3],
            0,
            "frame {:?} center cutout must be transparent",
            rarity
        );
        // Border pixel must be opaque.
        assert!(f1.get_pixel(4, RARITY_FRAME_HEIGHT / 2)[3] > 200);
        assert!(frame_digests.insert(f1.digest_fnv1a()));

        let svg =
            render_rarity_card_frame_svg(rarity, RARITY_FRAME_WIDTH, RARITY_FRAME_HEIGHT, seed);
        assert_svg_envelope(&svg);
        assert!(svg.contains(&format!("data-rarity=\"{}\"", rarity.key())));
        assert!(svg_set.insert(svg));

        let foil = render_iridescent_foil_micromask_rgba8(
            rarity,
            RARITY_FRAME_WIDTH,
            RARITY_FRAME_HEIGHT,
            seed,
        );
        let foil2 = render_iridescent_foil_micromask_rgba8(
            rarity,
            RARITY_FRAME_WIDTH,
            RARITY_FRAME_HEIGHT,
            seed,
        );
        assert_eq!(foil, foil2);
        foil_alphas.push(mean_channel_alpha(&foil.pixels));
    }

    assert_eq!(frame_digests.len(), 5);
    assert_eq!(svg_set.len(), 5);
    // Foil alpha must increase strictly across rarity tiers (Common == 0).
    assert_eq!(foil_alphas[0], 0.0);
    for pair in foil_alphas.windows(2) {
        assert!(
            pair[1] > pair[0],
            "expected monotonically increasing foil intensity: {foil_alphas:?}"
        );
    }
}

#[test]
fn clean_room_mana_glyphs_cover_wubrgc_distinctly() {
    let mut svg_set = HashSet::new();
    let mut rgba_digests = HashSet::new();

    for kind in ManaGlyphKind::ALL {
        assert_eq!(ManaGlyphKind::from_code(kind.code()), Some(kind));
        assert_eq!(
            ManaGlyphKind::from_code(&kind.code().to_ascii_lowercase()),
            Some(kind)
        );
        let svg = render_mana_glyph_svg(kind, MANA_GLYPH_SIZE);
        assert_svg_envelope(&svg);
        assert!(svg.contains(&format!("data-mana-code=\"{}\"", kind.code())));
        assert!(svg_set.insert(svg));

        let buf = render_mana_glyph_rgba8(kind, MANA_GLYPH_SIZE);
        let buf2 = render_mana_glyph_rgba8(kind, MANA_GLYPH_SIZE);
        assert_eq!(buf, buf2);
        assert_eq!(buf.width, MANA_GLYPH_SIZE);
        assert_eq!(buf.height, MANA_GLYPH_SIZE);
        // Corner outside bezel disc stays transparent.
        assert_eq!(buf.get_pixel(0, 0)[3], 0);
        // Center is opaque.
        assert_eq!(
            buf.get_pixel(MANA_GLYPH_SIZE / 2, MANA_GLYPH_SIZE / 2)[3],
            255
        );
        assert!(rgba_digests.insert(buf.digest_fnv1a()));
    }
    assert_eq!(ManaGlyphKind::from_code("Z"), None);
    assert_eq!(svg_set.len(), 6);
    assert_eq!(rgba_digests.len(), 6);
}

#[test]
fn keyword_badges_render_distinct_svgs_and_rgba8_buffers() {
    let mut svg_set = HashSet::new();
    let mut rgba_digests = HashSet::new();

    for kind in KeywordBadgeKind::ALL {
        let svg = render_keyword_badge_svg(kind, KEYWORD_BADGE_WIDTH, KEYWORD_BADGE_HEIGHT);
        assert_svg_envelope(&svg);
        assert!(svg.contains(&format!("data-keyword=\"{}\"", kind.key())));
        assert!(svg.contains(kind.short_tag()));
        assert!(svg_set.insert(svg));

        let buf = render_keyword_badge_rgba8(kind, KEYWORD_BADGE_WIDTH, KEYWORD_BADGE_HEIGHT);
        assert_eq!(buf.width, KEYWORD_BADGE_WIDTH);
        assert_eq!(buf.height, KEYWORD_BADGE_HEIGHT);
        assert!(buf.get_pixel(KEYWORD_BADGE_WIDTH / 2, KEYWORD_BADGE_HEIGHT / 2)[3] > 200);
        assert!(rgba_digests.insert(buf.digest_fnv1a()));
    }
    assert_eq!(svg_set.len(), 8);
    assert_eq!(rgba_digests.len(), 8);
}

#[test]
fn kinetic_ui_overlays_produce_high_contrast_masks() {
    let slash_cfg = KineticSlashConfig::default();
    let slash = render_kinetic_slash_banner_rgba8(&slash_cfg);
    let slash2 = render_kinetic_slash_banner_rgba8(&slash_cfg);
    assert_eq!(slash, slash2);
    assert_eq!(slash.width, DEFAULT_KINETIC_WIDTH);
    assert_eq!(slash.height, DEFAULT_KINETIC_HEIGHT);
    assert!(slash.get_pixel(DEFAULT_KINETIC_WIDTH / 2, DEFAULT_KINETIC_HEIGHT / 2)[3] > 200);
    // Off-axis corners remain transparent while the angled slash cuts across the frame.
    assert_eq!(slash.get_pixel(2, DEFAULT_KINETIC_HEIGHT - 3)[3], 0);
    assert_eq!(slash.get_pixel(DEFAULT_KINETIC_WIDTH - 3, 2)[3], 0);
    let slash_svg = render_kinetic_slash_banner_svg(&slash_cfg);
    assert_svg_envelope(&slash_svg);
    assert!(slash_svg.contains("data-overlay=\"kinetic_slash\""));

    let mut ht_digests = HashSet::new();
    for grad in [
        HalftoneGradient::LeftToRight,
        HalftoneGradient::TopToBottom,
        HalftoneGradient::Diagonal,
        HalftoneGradient::Radial,
    ] {
        let cfg = HalftoneConfig {
            gradient: grad,
            ..HalftoneConfig::default()
        };
        let ht = render_halftone_dot_screen_rgba8(&cfg);
        assert_eq!(ht.width, DEFAULT_KINETIC_WIDTH);
        assert_eq!(ht.height, DEFAULT_KINETIC_HEIGHT);
        assert!(ht_digests.insert(ht.digest_fnv1a()));
        let svg = render_halftone_dot_screen_svg(&cfg);
        assert_svg_envelope(&svg);
        assert!(svg.contains("data-overlay=\"halftone_screen\""));
    }
    assert_eq!(ht_digests.len(), 4);

    let jag_cfg = JaggedMaskConfig::default();
    let jag = render_jagged_panel_mask_rgba8(&jag_cfg);
    assert_eq!(jag.width, DEFAULT_KINETIC_WIDTH);
    assert_eq!(jag.height, DEFAULT_KINETIC_HEIGHT);
    // Center is inside mask; outer corner is transparent.
    assert_eq!(
        jag.get_pixel(DEFAULT_KINETIC_WIDTH / 2, DEFAULT_KINETIC_HEIGHT / 2)[0],
        255
    );
    assert_eq!(jag.get_pixel(0, 0)[3], 0);
    let jag_svg = render_jagged_panel_mask_svg(&jag_cfg);
    assert_svg_envelope(&jag_svg);
    assert!(jag_svg.contains("data-overlay=\"jagged_panel_mask\""));
}

#[test]
fn weather_textures_tile_smoothly_and_have_valid_channel_semantics() {
    let seed = 0x5117_e200;

    // 1. Raindrop / rivulet normal + flow map (256x256).
    let rain = render_rain_rivulet_normal_flow_rgba8(WEATHER_TEXTURE_SIZE, seed);
    let rain2 = render_rain_rivulet_normal_flow_rgba8(WEATHER_TEXTURE_SIZE, seed);
    assert_eq!(rain, rain2);
    assert_eq!(rain.width, WEATHER_TEXTURE_SIZE);
    assert_eq!(rain.height, WEATHER_TEXTURE_SIZE);
    let rain_seam = mean_seam_delta(rain.width, rain.height, &rain.pixels);
    assert!(
        rain_seam < 12.0,
        "rain normal+flow seam delta too high for smooth tiling: {rain_seam:.2}"
    );
    let mut non_neutral_normals = 0usize;
    let mut flowing_pixels = 0usize;
    for px in rain.pixels.as_chunks::<4>().0 {
        let nx = (f32::from(px[0]) / 255.0) * 2.0 - 1.0;
        let ny = (f32::from(px[1]) / 255.0) * 2.0 - 1.0;
        assert!(
            nx * nx + ny * ny <= 1.03,
            "tangent normal XY exceeded unit circle: nx={nx}, ny={ny}"
        );
        if px[0].abs_diff(128) > 8 || px[1].abs_diff(128) > 8 {
            non_neutral_normals += 1;
        }
        if px[2] > 60 {
            flowing_pixels += 1;
        }
    }
    assert!(
        non_neutral_normals > 500,
        "expected active raindrop/rivulet normals"
    );
    assert!(
        flowing_pixels > 500,
        "expected active downward flow channel"
    );

    // 2. Wet cobblestone puddle height / roughness mask (256x256).
    let cobble = render_wet_cobblestone_puddle_rgba8(WEATHER_TEXTURE_SIZE, seed);
    let cobble2 = render_wet_cobblestone_puddle_rgba8(WEATHER_TEXTURE_SIZE, seed);
    assert_eq!(cobble, cobble2);
    assert_eq!(cobble.width, WEATHER_TEXTURE_SIZE);
    assert_eq!(cobble.height, WEATHER_TEXTURE_SIZE);
    let cobble_seam = mean_seam_delta(cobble.width, cobble.height, &cobble.pixels);
    let mut interior_total = 0u64;
    let mut interior_samples = 0u64;
    for y in 0..cobble.height {
        let a = ((y * cobble.width + cobble.width / 2) * 4) as usize;
        let b = ((y * cobble.width + cobble.width / 2 + 1) * 4) as usize;
        for c in 0..4 {
            interior_total += u64::from(cobble.pixels[a + c].abs_diff(cobble.pixels[b + c]));
            interior_samples += 1;
        }
    }
    let cobble_interior = interior_total as f32 / interior_samples.max(1) as f32;
    assert!(
        cobble_seam <= cobble_interior * 1.5 + 2.0,
        "cobblestone seam delta ({cobble_seam:.2}) exceeded interior gradient ({cobble_interior:.2})"
    );
    let mut puddle_rough_sum = 0u64;
    let mut puddle_count = 0u64;
    let mut dry_rough_sum = 0u64;
    let mut dry_count = 0u64;
    for px in cobble.pixels.as_chunks::<4>().0 {
        if px[2] > 200 {
            puddle_rough_sum += u64::from(px[1]);
            puddle_count += 1;
        } else if px[2] < 30 {
            dry_rough_sum += u64::from(px[1]);
            dry_count += 1;
        }
    }
    assert!(puddle_count > 100, "expected standing puddle regions");
    assert!(dry_count > 100, "expected exposed cobble crown regions");
    let mean_puddle_rough = puddle_rough_sum as f32 / puddle_count as f32;
    let mean_dry_rough = dry_rough_sum as f32 / dry_count as f32;
    assert!(
        mean_puddle_rough < mean_dry_rough * 0.4,
        "puddles ({mean_puddle_rough:.1}) must be much smoother than damp stone ({mean_dry_rough:.1})"
    );

    // 3. Branching lightning sprite sheet (256x256, 2x2 grid).
    let sheet = render_lightning_sprite_sheet_rgba8(WEATHER_TEXTURE_SIZE, seed);
    let sheet2 = render_lightning_sprite_sheet_rgba8(WEATHER_TEXTURE_SIZE, seed);
    assert_eq!(sheet, sheet2);
    assert_eq!(sheet.width, WEATHER_TEXTURE_SIZE);
    assert_eq!(sheet.height, WEATHER_TEXTURE_SIZE);
    let cell_w = WEATHER_TEXTURE_SIZE / LIGHTNING_SHEET_COLS;
    let cell_h = WEATHER_TEXTURE_SIZE / LIGHTNING_SHEET_ROWS;
    let mut quad_digests = HashSet::new();
    for row in 0..LIGHTNING_SHEET_ROWS {
        for col in 0..LIGHTNING_SHEET_COLS {
            let mut active = 0usize;
            let mut qbytes = Vec::new();
            for y in (row * cell_h)..((row + 1) * cell_h) {
                for x in (col * cell_w)..((col + 1) * cell_w) {
                    let px = sheet.get_pixel(x, y);
                    qbytes.extend_from_slice(&px);
                    if px[3] > 180 {
                        active += 1;
                    }
                }
            }
            assert!(
                active > 60,
                "lightning quadrant ({col},{row}) lacked bright bolt core pixels ({active})"
            );
            assert!(quad_digests.insert(ef_procedural_card_art::fnv1a_64(&qbytes)));
        }
    }
    assert_eq!(quad_digests.len(), 4);
}

#[test]
fn register_generated_pack_in_manifest_passes_commercial_gate() {
    let pack = generate_procedural_asset_pack(0x00ab_cdef_1357_2468);
    // 5*3 frames/foils + 6*2 mana + 8*2 keywords + 3*2 kinetic + 3 weather = 52 assets.
    assert_eq!(pack.assets.len(), 52);
    assert!(pack.total_bytes > 500_000);

    for asset in &pack.assets {
        assert_eq!(
            asset.provenance,
            ProceduralAssetProvenance::ProceduralSynthesis
        );
        assert!(
            asset
                .prompt_ref_id
                .starts_with(PROCEDURAL_SYNTHESIS_PROVENANCE_PREFIX)
        );
        assert_eq!(asset.sha256_hex.len(), 64);
        assert!(asset.slot_id.is_ascii());
    }

    let mut manifest = LfsManifestV1::default();
    let count = register_generated_pack_in_manifest(&mut manifest, &pack)
        .expect("register procedural pack");
    assert_eq!(count, pack.assets.len());
    assert_eq!(manifest.entries.len(), pack.assets.len());

    // Re-registration must be idempotent.
    let count_again = register_generated_pack_in_manifest(&mut manifest, &pack)
        .expect("re-register procedural pack");
    assert_eq!(count_again, pack.assets.len());
    assert_eq!(manifest.entries.len(), pack.assets.len());

    // Every entry must be CleanRoomOriginal and pass integrity validation.
    for entry in &manifest.entries {
        assert_eq!(entry.license_tier, LicenseTier::CleanRoomOriginal);
    }
    let validation = manifest.validate();
    assert!(
        validation.valid,
        "manifest validation failed: {:?}",
        validation.issues
    );

    let report = evaluate_distribution_gate(&manifest, DistributionProfile::Commercial);
    assert!(
        report.allowed,
        "Commercial distribution gate blocked procedural pack: {:?}",
        report.blockers
    );
    assert_eq!(report.blocker_count, 0);
    assert_eq!(report.clean_room_count, pack.assets.len());

    // Verify all expected slot kinds are represented.
    let stats = manifest.stats();
    assert!(stats.by_kind.contains_key(&AssetSlotKind::CardArt2d));
    assert!(
        stats
            .by_kind
            .contains_key(&AssetSlotKind::GemIntaglioRelief)
    );
    assert!(stats.by_kind.contains_key(&AssetSlotKind::KineticUiPlate));
    assert!(stats.by_kind.contains_key(&AssetSlotKind::WeatherTexture));
}
