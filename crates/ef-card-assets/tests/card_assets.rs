use std::fs;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ef_asset_pipeline::{
    DistributionProfile, LodBudget, validate_audio_graph, validate_material_manifest,
    validate_mesh_rig,
};
use ef_card_assets::{
    CardAssetBuildConfig, CardAssetError, CardAssetInput, CardAudioCueKind, GLB_CHUNK_BIN,
    GLB_CHUNK_JSON, GLB_MAGIC, GLB_VERSION, MAX_SAFE_PEAK_LINEAR, adler32, build_audio_graph,
    build_material_manifest, crc32_ieee, encode_rgba_png, generate_card_assets_for_inputs,
    generate_card_sfx_wav, generate_card_slab_glb, generate_summon_rig_glb, measure_wav_peak_dbtp,
    pack_card_atlas, render_card_svg, render_card_thumbnail_png, render_foil_mask_png,
    sanitize_card_id,
};
use ef_hsr_sets::full_catalog;
use serde_json::Value;

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!(
        "ef_card_assets_{label}_{}_{nanos}",
        std::process::id()
    ))
}

fn verify_png(bytes: &[u8], expected_w: u32, expected_h: u32) {
    assert_eq!(
        &bytes[0..8],
        &[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n']
    );
    let mut cursor = 8_usize;
    let mut saw_ihdr = false;
    let mut saw_iend = false;
    let mut idat_payload = Vec::new();

    while cursor < bytes.len() {
        let len =
            u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().expect("chunk len")) as usize;
        let chunk_type = &bytes[cursor + 4..cursor + 8];
        let data_start = cursor + 8;
        let data_end = data_start + len;
        let crc_end = data_end + 4;
        let expected_crc = u32::from_be_bytes(bytes[data_end..crc_end].try_into().expect("crc"));
        let actual_crc = crc32_ieee(&bytes[cursor + 4..data_end]);
        assert_eq!(
            actual_crc, expected_crc,
            "CRC32 mismatch on chunk {chunk_type:?}"
        );

        match chunk_type {
            b"IHDR" => {
                assert_eq!(len, 13);
                let w =
                    u32::from_be_bytes(bytes[data_start..data_start + 4].try_into().expect("w"));
                let h = u32::from_be_bytes(
                    bytes[data_start + 4..data_start + 8].try_into().expect("h"),
                );
                assert_eq!(w, expected_w);
                assert_eq!(h, expected_h);
                assert_eq!(bytes[data_start + 8], 8);
                assert_eq!(bytes[data_start + 9], 6);
                saw_ihdr = true;
            }
            b"IDAT" => idat_payload.extend_from_slice(&bytes[data_start..data_end]),
            b"IEND" => {
                assert_eq!(len, 0);
                saw_iend = true;
            }
            _ => {}
        }
        cursor = crc_end;
    }

    assert!(saw_ihdr);
    assert!(saw_iend);
    assert_eq!(cursor, bytes.len());
    // Verify zlib stored-block framing and Adler-32 checksum.
    assert!(idat_payload.len() >= 6);
    let cmf = idat_payload[0];
    let flg = idat_payload[1];
    assert_eq!((u16::from(cmf) << 8 | u16::from(flg)) % 31, 0);
    let mut zpos = 2_usize;
    let mut inflated = Vec::new();
    loop {
        let header = idat_payload[zpos];
        let bfinal = header & 1;
        let btype = (header >> 1) & 3;
        assert_eq!(btype, 0, "expected stored deflate block");
        let block_len =
            u16::from_le_bytes([idat_payload[zpos + 1], idat_payload[zpos + 2]]) as usize;
        let nlen = u16::from_le_bytes([idat_payload[zpos + 3], idat_payload[zpos + 4]]) as usize;
        assert_eq!(block_len ^ nlen, 0xFFFF);
        zpos += 5;
        inflated.extend_from_slice(&idat_payload[zpos..zpos + block_len]);
        zpos += block_len;
        if bfinal == 1 {
            break;
        }
    }
    let expected_adler =
        u32::from_be_bytes(idat_payload[zpos..zpos + 4].try_into().expect("adler"));
    assert_eq!(adler32(&inflated), expected_adler);
    assert_eq!(zpos + 4, idat_payload.len());
    assert_eq!(inflated.len(), ((expected_w * 4 + 1) * expected_h) as usize);
}

fn verify_glb(bytes: &[u8]) -> Value {
    assert!(bytes.len() >= 28);
    assert_eq!(
        u32::from_le_bytes(bytes[0..4].try_into().expect("magic")),
        GLB_MAGIC
    );
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().expect("version")),
        GLB_VERSION
    );
    let total_len = u32::from_le_bytes(bytes[8..12].try_into().expect("total")) as usize;
    assert_eq!(total_len, bytes.len());

    let json_len = u32::from_le_bytes(bytes[12..16].try_into().expect("json len")) as usize;
    assert_eq!(json_len % 4, 0);
    assert_eq!(
        u32::from_le_bytes(bytes[16..20].try_into().expect("json type")),
        GLB_CHUNK_JSON
    );
    let json_slice = &bytes[20..20 + json_len];
    let doc: Value = serde_json::from_slice(json_slice).expect("valid glTF JSON");

    let bin_hdr = 20 + json_len;
    let bin_len =
        u32::from_le_bytes(bytes[bin_hdr..bin_hdr + 4].try_into().expect("bin len")) as usize;
    assert_eq!(bin_len % 4, 0);
    assert_eq!(
        u32::from_le_bytes(
            bytes[bin_hdr + 4..bin_hdr + 8]
                .try_into()
                .expect("bin type")
        ),
        GLB_CHUNK_BIN
    );
    assert_eq!(bin_hdr + 8 + bin_len, bytes.len());
    assert_eq!(doc["asset"]["version"], "2.0");
    doc
}

#[test]
fn svg_is_valid_xml_and_escapes_special_chars() {
    let mut input = CardAssetInput::from_hsr_spec(&full_catalog()[0], 0);
    input.spec.name = "A & B <\"Test\"> 'Prime'".to_owned();
    input.spec.rules_summary = "Deal 2 <damage> & draw \"1\" card.".to_owned();
    input.back_face_name = Some("Back <Face> & Echo".to_owned());

    let svg = render_card_svg(&input);
    assert!(svg.starts_with("<svg "));
    assert!(svg.trim_end().ends_with("</svg>"));
    assert!(svg.contains("width=\"300\" height=\"420\""));
    assert!(svg.contains("A &amp; B &lt;&quot;Test&quot;&gt; &apos;Prime&apos;"));
    assert!(svg.contains("Deal 2 &lt;damage&gt; &amp; draw &quot;1&quot; card."));
    assert!(svg.contains("DFC: Back &lt;Face&gt; &amp; Echo"));
    assert!(svg.contains("<polygon points="));
    assert!(svg.contains("id=\"foil-sheen\""));
    assert!(!svg.contains("<damage>"));
}

#[test]
fn png_has_valid_signature_crc32_ihdr_and_iend() {
    let input = CardAssetInput::from_hsr_spec(&full_catalog()[0], 0);
    let thumb = render_card_thumbnail_png(&input, 64, 90).expect("thumbnail png");
    verify_png(&thumb, 64, 90);

    let foil = render_foil_mask_png(&input, 64, 90).expect("foil png");
    verify_png(&foil, 64, 90);

    let err = encode_rgba_png(4, 4, &[0; 10]);
    assert!(matches!(
        err,
        Err(CardAssetError::InvalidImageBuffer { .. })
    ));
}

#[test]
fn glb_slab_and_summon_rig_pass_header_alignment_and_mesh_rig_validation() {
    let input = CardAssetInput::from_hsr_spec(&full_catalog()[0], 0);

    let slab = generate_card_slab_glb(&input);
    let slab_doc = verify_glb(&slab);
    assert_eq!(
        slab_doc["meshes"][0]["primitives"][0]["attributes"]["POSITION"],
        0
    );
    assert_eq!(
        slab_doc["meshes"][0]["primitives"][0]["attributes"]["NORMAL"],
        1
    );
    assert_eq!(
        slab_doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"],
        2
    );

    let (rig_glb, rig_spec) = generate_summon_rig_glb(&input);
    let rig_doc = verify_glb(&rig_glb);
    assert_eq!(
        rig_doc["skins"][0]["joints"]
            .as_array()
            .expect("joints")
            .len(),
        5
    );
    assert!(rig_doc["meshes"][0]["primitives"][0]["attributes"]["JOINTS_0"].is_u64());
    assert!(rig_doc["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"].is_u64());

    let mesh_report = validate_mesh_rig(&rig_spec, &LodBudget::default());
    assert!(
        mesh_report.passed,
        "mesh rig issues: {:?}",
        mesh_report.issues
    );

    let mat = build_material_manifest(&input, "hss-001");
    assert!(mat.hosiery.is_some());
    let mat_report = validate_material_manifest(&mat);
    assert!(
        mat_report.passed,
        "material issues: {:?}",
        mat_report.issues
    );
}

#[test]
fn wav_header_and_peak_limiter_respect_headroom_and_audio_graph_validation() {
    let catalog = full_catalog();
    let inputs: Vec<CardAssetInput> = catalog
        .iter()
        .enumerate()
        .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
        .collect();

    for cue in CardAudioCueKind::ALL {
        let wav = generate_card_sfx_wav(&inputs[0], cue, 24_000, 250);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1); // PCM
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1); // mono
        assert_eq!(
            u32::from_le_bytes(wav[24..28].try_into().expect("sr")),
            24_000
        );
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes(wav[40..44].try_into().expect("data len")) as usize;
        assert_eq!(data_len, 24_000 / 4 * 2);
        assert_eq!(wav.len(), 44 + data_len);

        let peak_dbtp = measure_wav_peak_dbtp(&wav).expect("peak measurement");
        assert!(
            peak_dbtp <= -1.0 + 0.01,
            "cue {cue:?} exceeded -1.0 dBTP: {peak_dbtp}"
        );
        const { assert!(MAX_SAFE_PEAK_LINEAR <= 0.892) };
    }

    let (stems, edges) = build_audio_graph("full", &inputs, 24_000, 250);
    let report = validate_audio_graph(&stems, &edges, DistributionProfile::NonCommercial);
    assert!(report.passed, "audio issues: {:?}", report.issues);
}

#[test]
fn commercial_profile_fails_closed_for_cloned_voice_without_fallback() {
    let mut input = CardAssetInput::from_hsr_spec(&full_catalog()[0], 0);
    input.voice_cue_id = Some("voice-cloned-hss-001".to_owned());
    input.cloned_voice = true;
    input.fallback_voice_id = None;

    let out_dir = unique_temp_dir("commercial_gate");
    let config = CardAssetBuildConfig {
        distribution_profile: DistributionProfile::Commercial,
        ..CardAssetBuildConfig::default()
    };

    let res = generate_card_assets_for_inputs("gate", &[input], &out_dir, &config);
    match res {
        Err(CardAssetError::AudioValidation {
            blocked_commercial_stems,
            ..
        }) => {
            assert_eq!(blocked_commercial_stems, vec!["voice-cloned-hss-001"]);
        }
        other => panic!("expected Commercial AudioValidation rejection, got {other:?}"),
    }
    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn pot_atlas_packs_without_overlap_and_sanitizes_traversal_ids() {
    let sanitized = sanitize_card_id("../../Evil Card! #01");
    assert!(!sanitized.contains('/'));
    assert!(!sanitized.contains(".."));
    assert_eq!(sanitized, "evil-card-01");

    let catalog = full_catalog();
    let inputs: Vec<CardAssetInput> = catalog
        .iter()
        .enumerate()
        .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
        .collect();
    let layout = pack_card_atlas(&inputs, 64, 90, 2048).expect("atlas pack");
    assert!(layout.atlas_width.is_power_of_two());
    assert!(layout.atlas_height.is_power_of_two());
    assert_eq!(layout.rects.len(), inputs.len());

    for (i, a) in layout.rects.iter().enumerate() {
        let ax0 = a.x - a.padding;
        let ay0 = a.y - a.padding;
        let ax1 = a.x + a.width + a.padding;
        let ay1 = a.y + a.height + a.padding;
        assert!(ax1 <= layout.atlas_width && ay1 <= layout.atlas_height);
        for b in &layout.rects[i + 1..] {
            let bx0 = b.x - b.padding;
            let by0 = b.y - b.padding;
            let bx1 = b.x + b.width + b.padding;
            let by1 = b.y + b.height + b.padding;
            let overlaps = ax0 < bx1 && ax1 > bx0 && ay0 < by1 && ay1 > by0;
            assert!(!overlaps, "rects {} and {} overlap", a.id, b.id);
        }
    }
}

#[test]
fn full_37_card_batch_is_deterministic_and_writes_expected_tree() {
    let catalog = full_catalog();
    assert_eq!(catalog.len(), 37);
    let inputs: Vec<CardAssetInput> = catalog
        .iter()
        .enumerate()
        .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
        .collect();

    let dir_a = unique_temp_dir("batch_a");
    let dir_b = unique_temp_dir("batch_b");
    let config = CardAssetBuildConfig::default();

    let start = Instant::now();
    let report_a =
        generate_card_assets_for_inputs("ef_all", &inputs, &dir_a, &config).expect("batch run A");
    let elapsed_ms = start.elapsed().as_millis();
    let report_b =
        generate_card_assets_for_inputs("ef_all", &inputs, &dir_b, &config).expect("batch run B");

    assert_eq!(report_a.total_cards, 37);
    assert_eq!(report_a.bundle_hash, report_b.bundle_hash);
    assert!(report_a.mesh_validation_passed);
    assert!(report_a.material_validation_passed);
    assert!(report_a.audio_validation_passed);
    assert_eq!(report_a.craft_plan_count, 4);
    assert!(dir_a.join("set_asset_manifest.json").is_file());

    let manifest_text =
        fs::read_to_string(dir_a.join("set_asset_manifest.json")).expect("manifest");
    let manifest_json: Value = serde_json::from_str(&manifest_text).expect("valid manifest json");
    assert_eq!(manifest_json["total_cards"], 37);

    for card in &report_a.cards {
        assert!(dir_a.join(&card.svg_path).is_file());
        assert!(dir_a.join(&card.png_path).is_file());
        if let Some(foil) = &card.foil_png_path {
            assert!(dir_a.join(foil).is_file());
        }
        assert!(dir_a.join(&card.slab_glb_path).is_file());
        if let Some(rig) = &card.summon_rig_glb_path {
            assert!(dir_a.join(rig).is_file());
        }
        for wav in &card.wav_paths {
            assert!(dir_a.join(wav).is_file());
        }
        assert!(dir_a.join(&card.sidecar_path).is_file());
    }

    eprintln!(
        "37-card batch: svg={}B png={}B glb={}B wav={}B sidecar={}B atlas={}x{} util={:.2} hash={:#018x} elapsed={}ms",
        report_a.total_svg_bytes,
        report_a.total_png_bytes,
        report_a.total_glb_bytes,
        report_a.total_wav_bytes,
        report_a.total_sidecar_bytes,
        report_a.atlas_width,
        report_a.atlas_height,
        report_a.atlas_utilization,
        report_a.bundle_hash,
        elapsed_ms
    );

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}
