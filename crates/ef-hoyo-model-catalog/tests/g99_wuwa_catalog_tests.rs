use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ef_hoyo_model_catalog::{
    BENCHMARK_SEMANTIC_TAGS, CatalogIndexOptions, ClassifiedBone, ClassifiedMaterial,
    ClassifiedRigidBody, CrossGameBenchmarkReport, DEFAULT_MIRROR_ROOT, FranchiseMirrorStatus,
    GameId, GarterStrapAttachment, JiggleBoneGroup, JiggleSide, RigPhysicsExtraction,
    RigidBodyMode, SemanticTag, SkindentationZone, SpringChain, benchmark_mirror,
    benchmark_mirror_with_limit, index_mirror, normalize_viewer_slug, parse_catalog_json,
    semantic_tag_key,
};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef_g99_wuwa_{label}_{pid}_{nanos}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn synthetic_extraction(tags: &[SemanticTag]) -> RigPhysicsExtraction {
    let has_garter = tags.contains(&SemanticTag::GarterStrap);
    let has_jiggle = tags.contains(&SemanticTag::SoftTissueJiggle);
    let has_skindentation = tags.contains(&SemanticTag::SkindentationZone);
    let has_abyssal = tags.contains(&SemanticTag::AbyssalVoid);
    let materials: Vec<ClassifiedMaterial> = tags
        .iter()
        .enumerate()
        .map(|(i, &tag)| ClassifiedMaterial {
            index: i,
            name: format!("mat_{i}"),
            name_en: format!("Material {i}"),
            tags: vec![tag],
        })
        .collect();
    let bones: Vec<ClassifiedBone> = tags
        .iter()
        .enumerate()
        .map(|(i, &tag)| ClassifiedBone {
            index: i,
            name: format!("bone_{i}"),
            name_en: format!("Bone {i}"),
            tags: vec![tag],
        })
        .collect();
    let rigid_bodies: Vec<ClassifiedRigidBody> = tags
        .iter()
        .enumerate()
        .map(|(i, &tag)| ClassifiedRigidBody {
            index: i,
            name: format!("rb_{i}"),
            name_en: format!("RigidBody {i}"),
            bone_index: Some(i),
            mode: RigidBodyMode::Dynamic,
            tags: vec![tag],
        })
        .collect();
    let spring_chains = if !rigid_bodies.is_empty() {
        vec![SpringChain {
            id: 0,
            dominant_tag: tags[0],
            rigid_body_indices: vec![0],
            joint_indices: vec![],
            anchor_bone_index: Some(0),
        }]
    } else {
        vec![]
    };
    let garter_straps = if has_garter {
        vec![GarterStrapAttachment {
            name: "garter_l".to_owned(),
            bone_index: Some(0),
            parent_bone_index: None,
            rigid_body_indices: vec![0],
            material_indices: vec![0],
            anchor_position: Some([0.1, 0.5, 0.0]),
        }]
    } else {
        vec![]
    };
    let jiggle_groups = if has_jiggle {
        vec![JiggleBoneGroup {
            name: "soft_l".to_owned(),
            side: JiggleSide::Left,
            bone_indices: vec![0],
            rigid_body_indices: vec![0],
        }]
    } else {
        vec![]
    };
    let skindentation_zones = if has_skindentation {
        vec![SkindentationZone {
            name: "thigh_band_l".to_owned(),
            side: JiggleSide::Left,
            bone_indices: vec![0],
            material_indices: vec![0],
            rigid_body_indices: vec![0],
            center_hint: Some([0.1, 0.45, 0.0]),
        }]
    } else {
        vec![]
    };
    let abyssal_void_materials = if has_abyssal { vec![0] } else { vec![] };

    RigPhysicsExtraction {
        materials,
        bones,
        rigid_bodies,
        spring_chains,
        collider_proxies: vec![],
        garter_straps,
        jiggle_groups,
        skindentation_zones,
        abyssal_void_materials,
        face_stencil_materials: vec![],
        eye_highlight_materials: vec![],
    }
}

#[test]
fn wuwa_catalog_json_and_skins_indexing_and_slug_normalization() {
    let wuwa_json = r#"[
        {
            "id": 1104,
            "name": "Jinhsi",
            "weaponType": "Broadblade",
            "element": "Spectro",
            "gender": "Female",
            "rarity": 5,
            "region": "Huanglong",
            "directory": "ww/chars/Jinhsi",
            "image": "WW/Jinhsi.png",
            "pmx": "Jinhsi.pmx"
        },
        {
            "id": 1205,
            "name": "Camellya (Bloom)",
            "weapon": "Sword",
            "attribute": "Havoc",
            "gender": "Female",
            "rarity": 5,
            "region": "Black Shores",
            "directory": "chars/Camellya",
            "image": "WW/Camellya.png",
            "pmx": "Camellya.pmx",
            "exception": true
        },
        {
            "id": 1406,
            "name": "Rover%20(Spectro)",
            "weaponType": "Sword",
            "element": "Spectro",
            "gender": "Female",
            "rarity": 5,
            "directory": "ww/chars/Rover",
            "image": "WW/Rover.png",
            "pmx": "Rover.pmx"
        }
    ]"#;
    let skins_json = r#"[
        {
            "id": 110401,
            "name": "Jinhsi (Peach Blossom)",
            "weaponType": "Broadblade",
            "element": "Spectro",
            "gender": "Female",
            "rarity": 5,
            "region": "Huanglong",
            "directory": "ww/chars/JinhsiSkin",
            "image": "WW/JinhsiSkin.png",
            "pmx": "JinhsiSkin.pmx"
        }
    ]"#;

    let parsed = parse_catalog_json(GameId::WutheringWaves, wuwa_json, false)
        .expect("parse synthetic wuwa.json");
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[1].weapon_type, "Sword");
    assert_eq!(parsed[1].element, "Havoc");
    assert!(parsed[1].exception);

    let parsed_skins = parse_catalog_json(GameId::WutheringWaves, skins_json, true)
        .expect("parse synthetic wuwa skins.json");
    assert_eq!(parsed_skins.len(), 1);

    let tmp = TempDirGuard::new("fixture");
    let ww_dir = tmp.path().join("ww");
    fs::create_dir_all(ww_dir.join("chars/Jinhsi")).expect("create Jinhsi dir");
    fs::create_dir_all(ww_dir.join("chars/Camellya")).expect("create Camellya dir");
    fs::create_dir_all(ww_dir.join("chars/JinhsiSkin")).expect("create JinhsiSkin dir");
    fs::create_dir_all(tmp.path().join("model-viewer/docs/res/assets/WW"))
        .expect("create portrait dir");

    fs::write(ww_dir.join("wuwa.json"), wuwa_json).expect("write wuwa.json");
    fs::write(ww_dir.join("skins.json"), skins_json).expect("write skins.json");
    fs::write(ww_dir.join("chars/Jinhsi/Jinhsi.pmx"), b"PMX fake").expect("write jinhsi pmx");
    fs::write(ww_dir.join("chars/Camellya/Camellya.pmx"), b"PMX fake").expect("write camellya pmx");
    fs::write(ww_dir.join("chars/JinhsiSkin/JinhsiSkin.pmx"), b"PMX skin").expect("write skin pmx");
    fs::write(
        tmp.path()
            .join("model-viewer/docs/res/assets/WW/Jinhsi.png"),
        b"PNG",
    )
    .expect("write portrait");

    let index = index_mirror(
        tmp.path(),
        CatalogIndexOptions {
            compute_hashes: true,
            include_skins: true,
        },
    )
    .expect("index synthetic wuwa mirror");

    assert_eq!(index.summary.by_game.get("wuwa"), Some(&4));
    assert_eq!(index.summary.skin_entries, 1);
    assert_eq!(index.summary.present_pmx_count, 3);
    assert_eq!(index.summary.present_portrait_count, 1);
    assert!(
        !index.missing_catalogs.iter().any(|m| m == "ww/wuwa.json"),
        "ww/wuwa.json should be present"
    );
    for expected_missing in [
        "hsr/hsr.json",
        "gi/genshin.json",
        "zzz/zzz.json",
        "hna/hna.json",
    ] {
        assert!(
            index.missing_catalogs.iter().any(|m| m == expected_missing),
            "expected missing catalog {expected_missing}"
        );
    }

    assert_eq!(normalize_viewer_slug("Rover%20(Spectro)"), "roverspectro");
    assert_eq!(
        normalize_viewer_slug("Jinhsi (Peach Blossom)"),
        "jinhsipeachblossom"
    );

    let jinhsi = index.find_by_slug("jinhsi").expect("jinhsi entry");
    assert_eq!(jinhsi.game, GameId::WutheringWaves);
    assert_eq!(jinhsi.game.display_name(), "Wuthering Waves");
    assert!(jinhsi.pmx.exists);
    assert!(jinhsi.pmx.sha256.is_some());
    assert!(jinhsi.portrait.exists);

    let camellya = index
        .find_by_slug("camellyabloom")
        .expect("camellya fallback directory resolution");
    assert!(camellya.pmx.exists);
    assert_eq!(camellya.element, "Havoc");

    let skin = index
        .find_by_slug("jinhsipeachblossom")
        .expect("jinhsi skin entry");
    assert!(skin.is_skin);
    assert!(skin.pmx.exists);

    let bench = benchmark_mirror(
        tmp.path(),
        CatalogIndexOptions {
            compute_hashes: false,
            include_skins: true,
        },
    )
    .expect("benchmark synthetic wuwa mirror");
    assert_eq!(
        bench
            .franchise(GameId::WutheringWaves)
            .expect("wuwa")
            .status,
        FranchiseMirrorStatus::Present
    );
    assert_eq!(
        bench
            .franchise(GameId::WutheringWaves)
            .expect("wuwa")
            .failed_pmx_count,
        3
    );
    assert_eq!(
        bench.franchise(GameId::Hsr).expect("hsr").status,
        FranchiseMirrorStatus::MissingMirror
    );
    assert_eq!(bench.totals.present_franchises, 1);
    assert_eq!(bench.totals.missing_franchises, 4);
}

#[test]
fn cross_game_benchmark_aggregation_all_five_franchises() {
    let mut report = CrossGameBenchmarkReport::new("synthetic://all-five");
    assert_eq!(GameId::ALL.len(), 5);
    assert_eq!(report.franchises.len(), 5);
    assert_eq!(report.totals.missing_franchises, 5);
    assert_eq!(BENCHMARK_SEMANTIC_TAGS.len(), 8);

    let hsr = synthetic_extraction(&[
        SemanticTag::HosieryStockings,
        SemanticTag::GarterStrap,
        SemanticTag::LaceTrim,
        SemanticTag::SkindentationZone,
    ]);
    let gi = synthetic_extraction(&[SemanticTag::AbyssalVoid, SemanticTag::SkirtCloth]);
    let zzz = synthetic_extraction(&[SemanticTag::SoftTissueJiggle, SemanticTag::HosieryStockings]);
    let hna = synthetic_extraction(&[SemanticTag::HairChain]);
    let wuwa = synthetic_extraction(&[
        SemanticTag::HairChain,
        SemanticTag::SkirtCloth,
        SemanticTag::SoftTissueJiggle,
        SemanticTag::HosieryStockings,
    ]);

    report.record_model_extraction(GameId::Hsr, 12000, &hsr);
    report.record_model_extraction(GameId::Genshin, 10000, &gi);
    report.record_model_extraction(GameId::Zzz, 15000, &zzz);
    report.record_model_extraction(GameId::Hna, 9000, &hna);
    report.record_model_extraction(GameId::WutheringWaves, 18000, &wuwa);
    report.finalize_totals();

    assert_eq!(report.totals.present_franchises, 5);
    assert_eq!(report.totals.missing_franchises, 0);
    assert_eq!(report.totals.parsed_pmx_count, 5);
    assert_eq!(report.totals.total_vertices, 64000);
    assert_eq!(report.totals.total_garter_straps, 1);
    assert_eq!(report.totals.total_jiggle_groups, 2);
    assert_eq!(report.totals.total_skindentation_zones, 1);
    assert_eq!(report.totals.total_abyssal_void_materials, 1);
    assert_eq!(report.totals.total_spring_chains, 5);

    for tag in BENCHMARK_SEMANTIC_TAGS {
        let key = semantic_tag_key(tag);
        let stats = report
            .totals
            .semantic_tags
            .get(key)
            .expect("semantic tag key must exist");
        assert!(
            stats.models_with_tag >= 1,
            "expected at least one model with {key}"
        );
    }

    let hosiery = report
        .totals
        .semantic_tags
        .get("hosiery_stockings")
        .expect("hosiery key");
    assert_eq!(hosiery.models_with_tag, 3);
    assert_eq!(hosiery.material_hits, 3);
    assert_eq!(hosiery.bone_hits, 3);
    assert_eq!(hosiery.rigid_body_hits, 3);

    let json = serde_json::to_string(&report).expect("serialize benchmark report");
    let decoded: CrossGameBenchmarkReport =
        serde_json::from_str(&json).expect("deserialize benchmark report");
    assert_eq!(decoded, report);
}

#[test]
fn opportunistic_live_cross_game_mirror_benchmark() {
    let mirror = Path::new(DEFAULT_MIRROR_ROOT);
    if !mirror.join("hsr/hsr.json").is_file() {
        eprintln!(
            "skipping opportunistic cross-game benchmark: {} not present",
            mirror.display()
        );
        return;
    }

    let report = benchmark_mirror_with_limit(
        mirror,
        CatalogIndexOptions {
            compute_hashes: false,
            include_skins: true,
        },
        Some(5),
    )
    .expect("live cross-game benchmark should succeed without error");

    let wuwa = report
        .franchise(GameId::WutheringWaves)
        .expect("wuwa franchise bucket must exist");
    if !mirror.join("ww/wuwa.json").is_file() {
        assert_eq!(wuwa.status, FranchiseMirrorStatus::MissingMirror);
        assert_eq!(wuwa.status.as_str(), "missing_mirror");
    }

    assert!(report.totals.present_franchises >= 1);
    assert!(report.totals.parsed_pmx_count >= 1);

    println!(
        "cross_game_benchmark: present_franchises={} missing_franchises={} catalog_entries={} present_pmx={} parsed_pmx={} failed_pmx={}",
        report.totals.present_franchises,
        report.totals.missing_franchises,
        report.totals.catalog_entries,
        report.totals.present_pmx_count,
        report.totals.parsed_pmx_count,
        report.totals.failed_pmx_count,
    );
    for (key, f) in &report.franchises {
        println!(
            "  franchise={key} status={} entries={} skins={} present_pmx={} parsed={} failed={} verts={} mats={} bones={} rbs={} chains={} garters={} jiggle={} skindent={} abyssal={}",
            f.status.as_str(),
            f.catalog_entries,
            f.skin_entries,
            f.present_pmx_count,
            f.parsed_pmx_count,
            f.failed_pmx_count,
            f.total_vertices,
            f.total_materials,
            f.total_bones,
            f.total_rigid_bodies,
            f.total_spring_chains,
            f.total_garter_straps,
            f.total_jiggle_groups,
            f.total_skindentation_zones,
            f.total_abyssal_void_materials,
        );
    }
    for tag in BENCHMARK_SEMANTIC_TAGS {
        let key = semantic_tag_key(tag);
        let s = &report.totals.semantic_tags[key];
        println!(
            "  tag={key} models={} mats={} bones={} rbs={}",
            s.models_with_tag, s.material_hits, s.bone_hits, s.rigid_body_hits
        );
    }
}

#[test]
fn wuwa_benchmark_doc_is_pure_ascii_and_spoiler_clean() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let doc_path = manifest_dir.join("../../docs/game/WUWA_AND_CROSS_GAME_PMX_BENCHMARK.md");
    let content = fs::read_to_string(&doc_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", doc_path.display()));
    assert!(!content.is_empty(), "benchmark doc must not be empty");
    assert!(
        content.is_ascii(),
        "{} must contain only pure ASCII bytes",
        doc_path.display()
    );
    let lower = content.to_ascii_lowercase();
    let forbidden = ["nihi", "lux"].concat();
    assert!(
        !lower.contains(&forbidden),
        "strict spoiler firewall violation in {}",
        doc_path.display()
    );
}
