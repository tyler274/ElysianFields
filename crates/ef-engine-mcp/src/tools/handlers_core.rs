use super::*;

pub(super) fn validate_safe_path(raw: &str, param_name: &str) -> Result<PathBuf, EngineMcpError> {
    if raw
        .chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
    {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter '{param_name}' must not contain control or invisible/bidi characters"
        )));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter '{param_name}' must be non-empty"
        )));
    }
    if ef_core::spoiler_norm::has_forbidden_percent_encoding(trimmed) {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter '{param_name}' must not contain forbidden percent-encoded sequences"
        )));
    }
    let path = Path::new(trimmed);
    for component in path.components() {
        if matches!(component, Component::ParentDir) {
            return Err(EngineMcpError::InvalidParams(format!(
                "parameter '{param_name}' must not contain '..' path traversal: '{trimmed}'"
            )));
        }
    }
    Ok(path.to_path_buf())
}

pub(super) fn validate_safe_out_dir(raw: &str) -> Result<PathBuf, EngineMcpError> {
    validate_safe_path(raw, "out_dir")
}

pub(super) fn draft_report_to_json(report: &DraftPodReport) -> Value {
    let all_decks_legal = report.seats.iter().all(|s| s.is_legal_commander_deck);
    let seat_summaries: Vec<Value> = report
        .seats
        .iter()
        .map(|s| {
            json!({
                "seat_index": s.seat_index,
                "commander_id": s.commander_id.as_str(),
                "commander_name": s.commander_name,
                "commander_color_identity": s.commander_color_identity.to_string(),
                "drafted_pool_size": s.drafted_pool_size,
                "on_color_drafted_count": s.on_color_drafted_count,
                "off_color_drafted_count": s.off_color_drafted_count,
                "basic_filler_count": s.basic_filler_count,
                "deck_total_size": s.deck_total_size,
                "is_legal_commander_deck": s.is_legal_commander_deck,
            })
        })
        .collect();

    json!({
        "seed": report.seed,
        "draft_hash": report.draft_hash,
        "draft_hash_hex": format!("{:016x}", report.draft_hash),
        "total_pool_size": report.total_pool_size,
        "drafted_count": report.total_drafted_cards,
        "leftover_count": report.leftover_card_ids.len(),
        "all_decks_legal": all_decks_legal,
        "seat_summaries": seat_summaries,
    })
}

pub(super) fn count_by_rarity(cards: &[HsrCardSpec]) -> (usize, usize, usize, usize) {
    let mut commons = 0usize;
    let mut uncommons = 0usize;
    let mut rares = 0usize;
    let mut mythics = 0usize;
    for card in cards {
        match card.rarity {
            CardRarity::Common => commons += 1,
            CardRarity::Uncommon => uncommons += 1,
            CardRarity::Rare => rares += 1,
            CardRarity::Mythic => mythics += 1,
        }
    }
    (commons, uncommons, rares, mythics)
}

pub(super) fn summarize_planar_records(
    set_key: &str,
    set_code: &str,
    records: &[PenaconyCardRecord],
) -> Value {
    let specs: Vec<HsrCardSpec> = records.iter().map(|r| r.spec.clone()).collect();
    let (commons, uncommons, rares, mythics) = count_by_rarity(&specs);
    let total_faces: usize = records.iter().map(PenaconyCardRecord::face_count).sum();
    let designated_commanders = records
        .iter()
        .filter(|r| r.assets.is_designated_commander)
        .count();
    let hosiery_tagged_count = records
        .iter()
        .filter(|r| r.assets.hosiery_preset_key.is_some())
        .count();
    let boss_saga_cards = records
        .iter()
        .filter(|r| r.spec.boss_saga.is_some())
        .count();
    let sample_commanders: Vec<Value> = records
        .iter()
        .filter(|r| r.assets.is_designated_commander || r.spec.can_be_commander)
        .take(10)
        .map(|r| {
            json!({
                "id": r.spec.id.as_str(),
                "collector_number": r.assets.collector_number,
                "name": r.spec.name,
                "back_face_name": r.assets.back_face_name,
                "color_identity": r.spec.color_identity.to_string(),
                "is_designated_commander": r.assets.is_designated_commander,
                "summon_3d_archetype": r.assets.summon_3d_archetype,
                "hosiery_preset_key": r.assets.hosiery_preset_key,
            })
        })
        .collect();

    json!({
        "set": set_key,
        "set_code": set_code,
        "unique_cards": records.len(),
        "total_faces": total_faces,
        "commons": commons,
        "uncommons": uncommons,
        "rares": rares,
        "mythics": mythics,
        "designated_commanders": designated_commanders,
        "double_faced_cards": total_faces.saturating_sub(records.len()),
        "boss_saga_cards": boss_saga_cards,
        "hosiery_tagged_count": hosiery_tagged_count,
        "sample_commanders": sample_commanders,
        "draft_sim": Value::Null,
    })
}

pub(super) fn handle_inspect_hsr_set(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let set_raw = opt_str(map, "set")?.unwrap_or("penacony");
    let set_norm = set_raw.trim().to_ascii_lowercase();
    let draft_sim = opt_bool(map, "draft_sim", false)?;
    let seed = opt_u64(map, "seed", DEFAULT_CORPUS_SEED)?;

    match set_norm.as_str() {
        "penacony" => {
            let stats = penacony_set_stats();
            let records = penacony_full_set();
            let hosiery_tagged_count = records
                .iter()
                .filter(|r| r.assets.hosiery_preset_key.is_some())
                .count();
            let sample_commanders: Vec<Value> = records
                .iter()
                .filter(|r| r.assets.is_designated_commander)
                .map(|r| {
                    json!({
                        "id": r.spec.id.as_str(),
                        "collector_number": r.assets.collector_number,
                        "name": r.spec.name,
                        "back_face_name": r.assets.back_face_name,
                        "color_identity": r.spec.color_identity.to_string(),
                        "summon_3d_archetype": r.assets.summon_3d_archetype,
                        "hosiery_preset_key": r.assets.hosiery_preset_key,
                    })
                })
                .collect();
            let draft_payload = if draft_sim {
                Some(draft_report_to_json(&simulate_penacony_draft(seed)?))
            } else {
                None
            };

            Ok(json!({
                "set": "penacony",
                "unique_cards": stats.total_cards,
                "total_faces": stats.total_faces,
                "commons": stats.common.total(),
                "uncommons": stats.uncommon.total(),
                "rares": stats.rare.total(),
                "mythics": stats.mythic.total(),
                "designated_commanders": stats.designated_commanders,
                "double_faced_cards": stats.double_faced_cards,
                "hosiery_tagged_count": hosiery_tagged_count,
                "sample_commanders": sample_commanders,
                "rarity_breakdown": {
                    "common": stats.common,
                    "uncommon": stats.uncommon,
                    "rare": stats.rare,
                    "mythic": stats.mythic,
                },
                "draft_sim": draft_payload,
            }))
        }
        "penacony-set2" => {
            if draft_sim {
                return Err(EngineMcpError::InvalidParams(
                    "draft_sim is only supported for set 'penacony' or 'all', got 'penacony-set2'"
                        .to_owned(),
                ));
            }
            let records = penacony_set2();
            debug_assert_eq!(records.len(), PENACONY_SET2_SIZE);
            Ok(summarize_planar_records("penacony-set2", "PE2", &records))
        }
        "xianzhou" => {
            if draft_sim {
                return Err(EngineMcpError::InvalidParams(
                    "draft_sim is only supported for set 'penacony' or 'all', got 'xianzhou'"
                        .to_owned(),
                ));
            }
            let records = xianzhou_luofu_set();
            debug_assert_eq!(records.len(), XIANZHOU_LUOFU_SET_SIZE);
            Ok(summarize_planar_records("xianzhou", "XLU", &records))
        }
        "amphoreus" => {
            if draft_sim {
                return Err(EngineMcpError::InvalidParams(
                    "draft_sim is only supported for set 'penacony' or 'all', got 'amphoreus'"
                        .to_owned(),
                ));
            }
            let records = amphoreus_set();
            debug_assert_eq!(records.len(), AMPHOREUS_SET_SIZE);
            Ok(summarize_planar_records("amphoreus", "AMP", &records))
        }
        "hss" | "jarilo-vi" => {
            if draft_sim {
                return Err(EngineMcpError::InvalidParams(format!(
                    "draft_sim is only supported for set 'penacony' or 'all', got '{set_norm}'"
                )));
            }
            let cards = if set_norm == "hss" {
                hss_set()
            } else {
                jarilo_set()
            };
            let (commons, uncommons, rares, mythics) = count_by_rarity(&cards);
            let inputs: Vec<CardAssetInput> = cards
                .iter()
                .enumerate()
                .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
                .collect();
            let hosiery_tagged_count = inputs
                .iter()
                .filter(|inp| inp.hosiery_preset_key.is_some())
                .count();
            let sample_commanders: Vec<Value> = cards
                .iter()
                .filter(|c| c.can_be_commander)
                .take(5)
                .map(|c| {
                    json!({
                        "id": c.id.as_str(),
                        "name": c.name,
                        "color_identity": c.color_identity.to_string(),
                        "set": c.set.as_code(),
                    })
                })
                .collect();

            Ok(json!({
                "set": set_norm,
                "unique_cards": cards.len(),
                "total_faces": cards.len(),
                "commons": commons,
                "uncommons": uncommons,
                "rares": rares,
                "mythics": mythics,
                "designated_commanders": 0,
                "double_faced_cards": 0,
                "hosiery_tagged_count": hosiery_tagged_count,
                "sample_commanders": sample_commanders,
                "draft_sim": Value::Null,
            }))
        }
        "all" => {
            let records = all_hsr_card_records();
            debug_assert_eq!(records.len(), ALL_HSR_RECORDS_SIZE);
            let exp_stats = planar_expansion_stats();
            let core_cards = full_catalog();
            let (core_commons, core_uncommons, core_rares, core_mythics) =
                count_by_rarity(&core_cards);
            let specs: Vec<HsrCardSpec> = records.iter().map(|r| r.spec.clone()).collect();
            let (commons, uncommons, rares, mythics) = count_by_rarity(&specs);
            let hosiery_tagged_count = records
                .iter()
                .filter(|r| r.assets.hosiery_preset_key.is_some())
                .count();
            let designated_commanders = records
                .iter()
                .filter(|r| r.assets.is_designated_commander)
                .count();
            let sample_commanders: Vec<Value> = records
                .iter()
                .filter(|r| r.assets.is_designated_commander)
                .map(|r| {
                    json!({
                        "id": r.spec.id.as_str(),
                        "collector_number": r.assets.collector_number,
                        "name": r.spec.name,
                        "back_face_name": r.assets.back_face_name,
                        "color_identity": r.spec.color_identity.to_string(),
                        "summon_3d_archetype": r.assets.summon_3d_archetype,
                        "hosiery_preset_key": r.assets.hosiery_preset_key,
                    })
                })
                .collect();
            let draft_payload = if draft_sim {
                Some(draft_report_to_json(&simulate_penacony_draft(seed)?))
            } else {
                None
            };

            Ok(json!({
                "set": "all",
                "unique_cards": exp_stats.total_cards,
                "full_descriptor_cards": exp_stats.total_cards,
                "total_faces": exp_stats.total_faces,
                "expansion_cards": exp_stats.expansion_cards,
                "commons": commons,
                "uncommons": uncommons,
                "rares": rares,
                "mythics": mythics,
                "designated_commanders": designated_commanders,
                "double_faced_cards": exp_stats.total_faces.saturating_sub(exp_stats.total_cards),
                "boss_saga_cards": exp_stats.boss_saga_cards,
                "hosiery_tagged_count": hosiery_tagged_count,
                "core_catalog_cards": core_cards.len(),
                "core_catalog": {
                    "unique_cards": core_cards.len(),
                    "commons": core_commons,
                    "uncommons": core_uncommons,
                    "rares": core_rares,
                    "mythics": core_mythics,
                },
                "planar_expansion": exp_stats,
                "sample_commanders": sample_commanders,
                "draft_sim": draft_payload,
            }))
        }
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid set '{other}' (expected 'penacony', 'penacony-set2', 'xianzhou', 'amphoreus', 'hss', 'jarilo-vi', or 'all')"
        ))),
    }
}

pub(super) fn handle_generate_card_assets(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let set_norm = opt_str(map, "set")?
        .unwrap_or("penacony")
        .trim()
        .to_ascii_lowercase();
    let out_dir_raw = opt_str(map, "out_dir")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'out_dir'".to_owned())
    })?;
    let out_dir = validate_safe_out_dir(out_dir_raw)?;
    let scope = opt_str(map, "scope")?
        .unwrap_or("mythics")
        .trim()
        .to_ascii_lowercase();
    let profile_raw = opt_str(map, "profile")?.unwrap_or("non-commercial");
    let profile = parse_distribution_profile(profile_raw)?;

    let (set_code, inputs): (&str, Vec<CardAssetInput>) = match (set_norm.as_str(), scope.as_str())
    {
        ("penacony", "mythics") => ("pen", penacony_mythic_asset_inputs()),
        ("penacony", "full") => ("pen", penacony_asset_inputs()),
        ("hss", "mythics") => (
            "hss",
            hss_set()
                .iter()
                .enumerate()
                .filter(|(_, s)| s.rarity == CardRarity::Mythic)
                .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
                .collect(),
        ),
        ("hss", "full") => (
            "hss",
            hss_set()
                .iter()
                .enumerate()
                .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
                .collect(),
        ),
        ("jarilo-vi", "mythics") => (
            "jrl",
            jarilo_set()
                .iter()
                .enumerate()
                .filter(|(_, s)| s.rarity == CardRarity::Mythic)
                .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
                .collect(),
        ),
        ("jarilo-vi", "full") => (
            "jrl",
            jarilo_set()
                .iter()
                .enumerate()
                .map(|(i, s)| CardAssetInput::from_hsr_spec(s, i))
                .collect(),
        ),
        (set_other, scope_other) => {
            if !matches!(set_other, "penacony" | "hss" | "jarilo-vi") {
                return Err(EngineMcpError::InvalidParams(format!(
                    "invalid set '{set_other}' (expected 'penacony', 'hss', or 'jarilo-vi')"
                )));
            }
            return Err(EngineMcpError::InvalidParams(format!(
                "invalid scope '{scope_other}' (expected 'mythics' or 'full')"
            )));
        }
    };

    let config = CardAssetBuildConfig {
        distribution_profile: profile,
        ..CardAssetBuildConfig::default()
    };
    let start = Instant::now();
    let report = generate_card_assets_for_inputs(set_code, &inputs, &out_dir, &config)?;
    let elapsed_ms_val = elapsed_ms(start);
    let total_bytes = report.total_svg_bytes
        + report.total_png_bytes
        + report.total_glb_bytes
        + report.total_wav_bytes
        + report.total_sidecar_bytes;
    let passed = report.mesh_validation_passed
        && report.material_validation_passed
        && report.audio_validation_passed;

    Ok(json!({
        "passed": passed,
        "set": set_norm,
        "set_code": report.set_code,
        "scope": scope,
        "profile": match profile {
            DistributionProfile::Commercial => "commercial",
            DistributionProfile::NonCommercial => "non-commercial",
        },
        "out_dir": out_dir.display().to_string(),
        "manifest_path": out_dir.join("set_asset_manifest.json").display().to_string(),
        "total_cards": report.total_cards,
        "total_svg_bytes": report.total_svg_bytes,
        "total_png_bytes": report.total_png_bytes,
        "total_glb_bytes": report.total_glb_bytes,
        "total_wav_bytes": report.total_wav_bytes,
        "total_sidecar_bytes": report.total_sidecar_bytes,
        "total_bytes": total_bytes,
        "atlas_width": report.atlas_width,
        "atlas_height": report.atlas_height,
        "atlas_utilization": report.atlas_utilization,
        "mesh_validation_passed": report.mesh_validation_passed,
        "material_validation_passed": report.material_validation_passed,
        "audio_validation_passed": report.audio_validation_passed,
        "craft_plan_count": report.craft_plan_count,
        "bundle_hash": report.bundle_hash,
        "bundle_hash_hex": format!("{:016x}", report.bundle_hash),
        "elapsed_ms": elapsed_ms_val,
    }))
}

pub(super) fn parse_import_format(raw: &str) -> Result<Option<ImportFormat>, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => Ok(None),
        "mtgjson-set" | "mtgjson_set" | "mtg_json_set" => Ok(Some(ImportFormat::MtgJsonSet)),
        "mtgjson-atomic" | "mtgjson_atomic" | "mtg_json_atomic" => {
            Ok(Some(ImportFormat::MtgJsonAtomic))
        }
        "scryfall" | "scryfall-list" | "scryfall_list" => Ok(Some(ImportFormat::ScryfallList)),
        "hsr-custom" | "custom-hsr" | "custom_hsr_set" => Ok(Some(ImportFormat::CustomHsrSet)),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid format '{other}' (expected 'auto', 'mtgjson-set', 'mtgjson-atomic', 'scryfall', or 'hsr-custom')"
        ))),
    }
}

pub(super) fn read_gitattributes_policy(
    explicit_path: Option<&str>,
) -> Result<(String, String), EngineMcpError> {
    if let Some(raw) = explicit_path {
        let path = validate_safe_path(raw, "gitattributes_path")?;
        let text = fs::read_to_string(&path)?;
        return Ok((path.display().to_string(), text));
    }
    if let Some(default_path) = resolve_default_gitattributes_path() {
        let text = fs::read_to_string(&default_path)?;
        return Ok((default_path.display().to_string(), text));
    }
    Ok((
        "canonical_default".to_owned(),
        canonical_gitattributes().to_owned(),
    ))
}

pub(super) fn load_and_synthesize_import(
    map: &serde_json::Map<String, Value>,
) -> Result<ef_mtg_importer::SetImportReport, EngineMcpError> {
    let input_path_opt = opt_str(map, "input_path")?;
    let inline_json_opt = opt_str(map, "json")?;

    let raw_json = match (input_path_opt, inline_json_opt) {
        (Some(_), Some(_)) => {
            return Err(EngineMcpError::InvalidParams(
                "provide either 'input_path' or 'json', not both".to_owned(),
            ));
        }
        (Some(raw_path), None) => {
            let safe_path = validate_safe_path(raw_path, "input_path")?;
            fs::read_to_string(&safe_path)?
        }
        (None, Some(raw)) => raw.to_owned(),
        (None, None) => {
            return Err(EngineMcpError::InvalidParams(
                "missing required parameter: provide 'input_path' or 'json'".to_owned(),
            ));
        }
    };

    let format_raw = opt_str(map, "format")?.unwrap_or("auto");
    let format_override = parse_import_format(format_raw)?;
    let normalized = match format_override {
        Some(fmt) => parse_set_import(fmt, &raw_json)?,
        None => parse_auto_detect(&raw_json)?,
    };

    let cr_text = match opt_str(map, "cr_rules_path")? {
        Some(raw_cr) => {
            let safe_cr = validate_safe_path(raw_cr, "cr_rules_path")?;
            Some(fs::read_to_string(&safe_cr)?)
        }
        None => {
            let default_cr = resolve_default_cr_path();
            default_cr
                .is_file()
                .then(|| fs::read_to_string(&default_cr).ok())
                .flatten()
        }
    };

    Ok(synthesize_set_rules(&normalized, cr_text.as_deref()))
}

pub(super) fn ensure_parent_dir(path: &Path) -> Result<(), EngineMcpError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub(super) fn handle_import_mtg_set(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = load_and_synthesize_import(map)?;
    let lane_count_raw = opt_u64(map, "lane_count", DEFAULT_SWARM_LANE_COUNT as u64)?;
    if lane_count_raw == 0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'lane_count' must be >= 1".to_owned(),
        ));
    }
    let lane_count = usize::try_from(lane_count_raw)
        .unwrap_or(DEFAULT_SWARM_LANE_COUNT)
        .min(64);

    let mut worklist_hash: Option<u64> = None;
    let mut worklist_hash_hex: Option<String> = None;
    let mut written_worklist: Option<String> = None;
    if let Some(raw_out) = opt_str(map, "out_worklist")? {
        let out_path = validate_safe_path(raw_out, "out_worklist")?;
        let worklist = build_swarm_worklist(&report, lane_count);
        ensure_parent_dir(&out_path)?;
        let serialized = serde_json::to_string_pretty(&worklist)?;
        fs::write(&out_path, serialized)?;
        worklist_hash = Some(worklist.worklist_hash);
        worklist_hash_hex = Some(format!("{:016x}", worklist.worklist_hash));
        written_worklist = Some(out_path.display().to_string());
    }

    let mut code_hash: Option<u64> = None;
    let mut code_hash_hex: Option<String> = None;
    let mut written_rust: Option<String> = None;
    if let Some(raw_rust) = opt_str(map, "out_rust")? {
        let out_path = validate_safe_path(raw_rust, "out_rust")?;
        let bundle = generate_rust_set_module(&report);
        ensure_parent_dir(&out_path)?;
        fs::write(&out_path, &bundle.module_code)?;
        code_hash = Some(bundle.code_hash);
        code_hash_hex = Some(format!("{:016x}", bundle.code_hash));
        written_rust = Some(out_path.display().to_string());
    }

    Ok(json!({
        "set_code": report.set_code,
        "set_name": report.set_name,
        "source_format": report.source_format.as_str(),
        "total_cards": report.total_cards,
        "auto_complete_count": report.auto_complete_count,
        "partial_assist_count": report.partial_assist_count,
        "manual_swarm_count": report.manual_swarm_count,
        "auto_synthesis_pct": report.auto_synthesis_pct,
        "import_hash": report.import_hash,
        "import_hash_hex": format!("{:016x}", report.import_hash),
        "cards": report.cards,
        "code_hash": code_hash,
        "code_hash_hex": code_hash_hex,
        "worklist_hash": worklist_hash,
        "worklist_hash_hex": worklist_hash_hex,
        "out_worklist": written_worklist,
        "out_rust": written_rust,
    }))
}

pub(super) fn handle_plan_swarm_rule_worklist(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let lanes_raw = opt_u64(map, "lanes", DEFAULT_SWARM_LANE_COUNT as u64)?;
    if lanes_raw == 0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'lanes' must be >= 1".to_owned(),
        ));
    }
    let lanes = usize::try_from(lanes_raw)
        .unwrap_or(DEFAULT_SWARM_LANE_COUNT)
        .min(64);
    let report = load_and_synthesize_import(map)?;
    let worklist = build_swarm_worklist(&report, lanes);

    Ok(json!({
        "set_code": worklist.set_code,
        "total_tasks": worklist.total_tasks,
        "lane_count": worklist.lane_count,
        "worklist_hash": worklist.worklist_hash,
        "worklist_hash_hex": format!("{:016x}", worklist.worklist_hash),
        "lanes": worklist.lanes,
    }))
}

pub(super) fn handle_audit_lfs_assets(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let dir_raw = opt_str(map, "dir")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'dir'".to_owned())
    })?;
    let dir = validate_safe_path(dir_raw, "dir")?;
    let (gitattributes_source, gitattributes) =
        read_gitattributes_policy(opt_str(map, "gitattributes_path")?)?;
    let max_non_lfs_bytes = opt_u64(map, "max_non_lfs_bytes", DEFAULT_MAX_NON_LFS_BYTES)?;
    let include_entries = opt_bool(map, "include_entries", false)?;

    let virtual_prefix = match opt_str(map, "virtual_prefix")? {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.contains('\0') {
                return Err(EngineMcpError::InvalidParams(
                    "parameter 'virtual_prefix' must not contain null bytes".to_owned(),
                ));
            }
            if Path::new(trimmed)
                .components()
                .any(|c| matches!(c, Component::ParentDir))
            {
                return Err(EngineMcpError::InvalidParams(format!(
                    "parameter 'virtual_prefix' must not contain '..' path traversal: '{trimmed}'"
                )));
            }
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        None => None,
    };

    let report = match virtual_prefix.as_deref() {
        Some(prefix) => {
            audit_lfs_directory_with_prefix(&dir, prefix, &gitattributes, max_non_lfs_bytes)?
        }
        None => audit_lfs_directory(&dir, &gitattributes, max_non_lfs_bytes)?,
    };

    let mut payload = json!({
        "root_dir": report.root_dir,
        "passed": report.passed,
        "total_files": report.total_files,
        "lfs_tracked_files": report.lfs_tracked_files,
        "plain_text_files": report.plain_text_files,
        "untracked_large_binaries": report.untracked_large_binaries,
        "total_lfs_bytes": report.total_lfs_bytes,
        "max_non_lfs_bytes": max_non_lfs_bytes,
        "manifest_hash": report.manifest_hash,
        "manifest_hash_hex": format!("{:016x}", report.manifest_hash),
        "virtual_prefix": virtual_prefix,
        "gitattributes_source": gitattributes_source,
        "entry_count": report.entries.len(),
    });
    if include_entries && let Some(obj) = payload.as_object_mut() {
        let _ = obj.insert("entries".to_owned(), serde_json::to_value(&report.entries)?);
    }
    Ok(payload)
}

pub(super) fn run_importer_and_lfs_ci_check() -> (bool, String) {
    let fixture = r#"[
  {
    "name": "Lightning Bolt",
    "set": "efx",
    "set_name": "Elysian CI Fixture",
    "collector_number": "001",
    "mana_cost": "{R}",
    "type_line": "Instant",
    "oracle_text": "Lightning Bolt deals 3 damage to any target.",
    "color_identity": ["R"]
  },
  {
    "name": "Shahrazad",
    "set": "efx",
    "collector_number": "002",
    "mana_cost": "{W}{W}",
    "type_line": "Sorcery",
    "oracle_text": "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.",
    "color_identity": ["W"]
  },
  {
    "name": "Astral Express Ticket",
    "set": "efx",
    "collector_number": "003",
    "mana_cost": "{2}",
    "type_line": "Artifact",
    "oracle_text": "Draw two cards.",
    "color_identity": []
  }
]"#;

    let parsed = match parse_auto_detect(fixture) {
        Ok(p) => p,
        Err(err) => return (false, format!("fixture parse failed: {err}")),
    };
    let hsr_sample_ok = hss_set()
        .into_iter()
        .take(1)
        .collect::<Vec<_>>()
        .first()
        .is_some_and(|card| {
            serde_json::to_string(&json!({
                "set_code": "HSS",
                "set_name": "Herta Space Station",
                "cards": [card],
            }))
            .ok()
            .and_then(|raw| parse_auto_detect(&raw).ok())
            .is_some_and(|imp| {
                imp.source_format == ImportFormat::CustomHsrSet && imp.cards.len() == 1
            })
        });

    let report = synthesize_set_rules(&parsed, None);
    let tiers_ok = report.total_cards == 3
        && report.auto_complete_count >= 1
        && report.manual_swarm_count >= 1;

    let wl_a = build_swarm_worklist(&report, 2);
    let wl_b = build_swarm_worklist(&report, 2);
    let worklist_ok =
        wl_a.lane_count == 2 && wl_a.total_tasks >= 1 && wl_a.worklist_hash == wl_b.worklist_hash;

    let code_a = generate_rust_set_module(&report);
    let code_b = generate_rust_set_module(&report);
    let codegen_ok = !code_a.module_code.is_empty() && code_a.code_hash == code_b.code_hash;

    let (_, gitattrs) = match read_gitattributes_policy(None) {
        Ok(pair) => pair,
        Err(err) => return (false, format!("gitattributes read failed: {err}")),
    };

    let tmp_root = unique_smoke_temp_dir("importer_lfs_ci");
    let clean_dir = tmp_root.join("clean");
    let bad_dir = tmp_root.join("bad");
    let write_res = (|| -> Result<(), std::io::Error> {
        fs::create_dir_all(&clean_dir)?;
        fs::create_dir_all(&bad_dir)?;
        fs::write(clean_dir.join("card.png"), [0x89, b'P', b'N', b'G', 0, 1])?;
        fs::write(clean_dir.join("slab.glb"), [b'g', b'l', b'T', b'F', 2, 0])?;
        fs::write(clean_dir.join("cue.wav"), [b'R', b'I', b'F', b'F', 0, 0])?;
        fs::write(clean_dir.join("card.svg"), b"<svg></svg>")?;
        fs::write(clean_dir.join("manifest.json"), b"{}")?;
        fs::write(bad_dir.join("untracked_blob.bin"), vec![0u8; 110_000])?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_dir_all(&tmp_root);
        return (false, format!("temp fixture write failed: {err}"));
    }

    let clean_audit = audit_lfs_directory_with_prefix(
        &clean_dir,
        "assets/generated_cards/ci_smoke",
        &gitattrs,
        DEFAULT_MAX_NON_LFS_BYTES,
    );
    let bad_audit = audit_lfs_directory(&bad_dir, &gitattrs, DEFAULT_MAX_NON_LFS_BYTES);
    let _ = fs::remove_dir_all(&tmp_root);

    let (clean_ok, clean_tracked) = match clean_audit {
        Ok(rep) => (
            rep.passed && rep.lfs_tracked_files == 3,
            rep.lfs_tracked_files,
        ),
        Err(err) => return (false, format!("clean LFS audit failed: {err}")),
    };
    let bad_blocked = match bad_audit {
        Ok(rep) => !rep.passed && !rep.untracked_large_binaries.is_empty(),
        Err(err) => return (false, format!("bad LFS audit failed: {err}")),
    };

    let ok = hsr_sample_ok && tiers_ok && worklist_ok && codegen_ok && clean_ok && bad_blocked;
    let detail = format!(
        "auto={}, partial={}, manual={}, hsr_sample={hsr_sample_ok}, worklist_hash={:016x}, code_hash={:016x}, clean_lfs_tracked={clean_tracked}, bad_bin_blocked={bad_blocked}",
        report.auto_complete_count,
        report.partial_assist_count,
        report.manual_swarm_count,
        wl_a.worklist_hash,
        code_a.code_hash,
    );
    (ok, detail)
}

pub(super) fn build_hosiery_sidecar_for_denier(
    denier: f32,
) -> Result<HosierySidecarSpec, EngineMcpError> {
    if !denier.is_finite() || denier <= 0.0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'hosiery_denier' must be finite and strictly positive".to_owned(),
        ));
    }
    let extinction_sigma = (denier / 15.0) * 16.0;
    let rest_thickness = (0.02 + denier * 0.0012).clamp(0.02, 0.14);
    let payload = json!({
        "preset": null,
        "optical_params": {
            "denier": denier,
            "extinction_sigma": extinction_sigma,
            "rest_thickness": rest_thickness,
            "sheen_strength": 0.42,
            "anisotropy": 0.78,
            "pattern": "SolidWeave",
            "lattice_pitch_mm": 0.30,
            "cord_radius_mm": 0.03,
            "knot_bulge_strength": 0.0
        },
        "min_transmittance": 0.0,
        "max_transmittance": 1.0,
        "max_absorption_sigma": 200.0,
        "guide_buffer_checksum": 1,
        "guide_buffer_len": 1
    });
    serde_json::from_value(payload).map_err(|err| {
        EngineMcpError::CheckFailed(format!("failed to construct hosiery optical params: {err}"))
    })
}

pub(super) fn render_profile_fixture(
    profile: &str,
    vram_override: Option<u32>,
) -> Result<
    (
        HardwareCapabilities,
        TargetProfile,
        FrameTimingSample,
        VramArenaUsage,
    ),
    EngineMcpError,
> {
    match profile {
        "desktop-120" => {
            let vram_mb = vram_override.unwrap_or(16_384);
            let caps = HardwareCapabilities {
                api: GraphicsApiKind::VulkanRayQuery,
                vram_mb,
                rt_cores_tier: CapabilityLevel::Full,
                tensor_ml_tier: CapabilityLevel::Full,
                omm_ser_support: CapabilityLevel::Full,
                max_ray_depth: 4,
                supports_frame_gen: ef_render_pathtrace::FrameGenSupport::HardwareAssisted,
                features: RtFeatureFlags::RAY_QUERY
                    .union(RtFeatureFlags::RT_PIPELINE)
                    .union(RtFeatureFlags::OPACITY_MICROMAPS)
                    .union(RtFeatureFlags::SHADER_EXECUTION_REORDERING)
                    .union(RtFeatureFlags::COOPERATIVE_MATRIX)
                    .union(RtFeatureFlags::FRAME_GEN),
            };
            let timing = FrameTimingSample {
                total_ms: 7.2,
                bvh_build_ms: 0.6,
                pathtrace_ms: 4.1,
                upscale_ms: 1.5,
                ui_ms: 0.8,
            };
            let vram = VramArenaUsage {
                geometry_mb: 128,
                radiance_cache_mb: 32,
                upscaler_mb: 96,
                textures_mb: 256,
            };
            Ok((caps, TargetProfile::Desktop120Hz, timing, vram))
        }
        "desktop-60" => {
            let vram_mb = vram_override.unwrap_or(8_192);
            let caps = HardwareCapabilities {
                api: GraphicsApiKind::VulkanRayQuery,
                vram_mb,
                rt_cores_tier: CapabilityLevel::Full,
                tensor_ml_tier: CapabilityLevel::Basic,
                omm_ser_support: CapabilityLevel::Basic,
                max_ray_depth: 3,
                supports_frame_gen: ef_render_pathtrace::FrameGenSupport::OpticalFlow,
                features: RtFeatureFlags::RAY_QUERY.union(RtFeatureFlags::RT_PIPELINE),
            };
            let timing = FrameTimingSample {
                total_ms: 12.8,
                bvh_build_ms: 0.9,
                pathtrace_ms: 7.2,
                upscale_ms: 2.8,
                ui_ms: 1.2,
            };
            let vram = VramArenaUsage {
                geometry_mb: 128,
                radiance_cache_mb: 0,
                upscaler_mb: 96,
                textures_mb: 256,
            };
            Ok((caps, TargetProfile::Desktop60Hz, timing, vram))
        }
        "handheld" => {
            let vram_mb = vram_override.unwrap_or(4_096);
            let caps = HardwareCapabilities {
                api: GraphicsApiKind::VulkanRayQuery,
                vram_mb,
                rt_cores_tier: CapabilityLevel::Basic,
                tensor_ml_tier: CapabilityLevel::None,
                omm_ser_support: CapabilityLevel::None,
                max_ray_depth: 2,
                supports_frame_gen: ef_render_pathtrace::FrameGenSupport::OpticalFlow,
                features: RtFeatureFlags::RAY_QUERY,
            };
            let timing = FrameTimingSample {
                total_ms: 14.2,
                bvh_build_ms: 1.2,
                pathtrace_ms: 6.5,
                upscale_ms: 4.0,
                ui_ms: 1.5,
            };
            let vram = VramArenaUsage {
                geometry_mb: 48,
                radiance_cache_mb: 0,
                upscaler_mb: 36,
                textures_mb: 128,
            };
            Ok((caps, TargetProfile::Handheld60Hz, timing, vram))
        }
        "mobile" => {
            let vram_mb = vram_override.unwrap_or(2_048);
            let caps = HardwareCapabilities {
                api: GraphicsApiKind::WebGpuCompute,
                vram_mb,
                rt_cores_tier: CapabilityLevel::None,
                tensor_ml_tier: CapabilityLevel::None,
                omm_ser_support: CapabilityLevel::None,
                max_ray_depth: 1,
                supports_frame_gen: ef_render_pathtrace::FrameGenSupport::Unavailable,
                features: RtFeatureFlags::NONE,
            };
            let timing = FrameTimingSample {
                total_ms: 24.5,
                bvh_build_ms: 2.1,
                pathtrace_ms: 12.4,
                upscale_ms: 6.0,
                ui_ms: 2.5,
            };
            let vram = VramArenaUsage {
                geometry_mb: 24,
                radiance_cache_mb: 0,
                upscaler_mb: 24,
                textures_mb: 48,
            };
            Ok((caps, TargetProfile::MobileWebGpu30Hz, timing, vram))
        }
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid profile '{other}' (expected 'desktop-120', 'desktop-60', 'handheld', or 'mobile')"
        ))),
    }
}

pub(super) fn build_smoke_bvh() -> BvhTree {
    let tris = vec![
        Triangle::new(
            PtVec3::new(-1.0, -1.0, 2.0),
            PtVec3::new(1.0, -1.0, 2.0),
            PtVec3::new(1.0, 1.0, 2.0),
            7,
        ),
        Triangle::new(
            PtVec3::new(-1.0, -1.0, 2.0),
            PtVec3::new(1.0, 1.0, 2.0),
            PtVec3::new(-1.0, 1.0, 2.0),
            7,
        ),
    ];
    BvhTree::build(tris)
}

pub(super) fn handle_select_render_tier(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let profile_raw = opt_str(map, "profile")?
        .unwrap_or("desktop-120")
        .trim()
        .to_ascii_lowercase();
    let vram_override = match map.get("vram_mb") {
        None | Some(Value::Null) => None,
        Some(_) => {
            let val = opt_u64(map, "vram_mb", 0)?;
            let parsed = u32::try_from(val).map_err(|_err| {
                EngineMcpError::InvalidParams("parameter 'vram_mb' exceeds u32::MAX".to_owned())
            })?;
            Some(parsed)
        }
    };
    let denier = opt_f64(map, "hosiery_denier", 15.0)? as f32;

    let (caps, target_profile, timing, vram) = render_profile_fixture(&profile_raw, vram_override)?;
    let tier_plan = pathtrace_select_tier(&caps);

    let bvh = build_smoke_bvh();
    let ray = Ray::new(
        PtVec3::new(0.0, 0.0, 0.0),
        PtVec3::new(0.0, 0.0, 1.0),
        0.001,
        100.0,
    );
    let ray_hit = bvh.intersect_ray(&ray);

    let sidecar = build_hosiery_sidecar_for_denier(denier)?;
    let bounce =
        evaluate_hosiery_ray_bounce(&sidecar.optical_params, 1.15, 1.05, 0.85, [0.25, 0.5])?;
    let energy_conserved = bounce.energy_sum.is_finite() && bounce.energy_sum <= 1.0 + 1e-5;

    let frame_budget = audit_frame_budget(target_profile, &timing, &vram);
    let passed = ray_hit.is_some() && energy_conserved && frame_budget.passed;

    Ok(json!({
        "profile": profile_raw,
        "passed": passed,
        "tier_plan": tier_plan,
        "bvh_smoke": {
            "triangle_count": bvh.triangle_count(),
            "node_count": bvh.node_count(),
            "hit": ray_hit.is_some(),
            "hit_t": ray_hit.map(|h| h.t),
            "material_id": ray_hit.map(|h| h.material_id),
        },
        "hosiery_bounce": {
            "denier": denier,
            "transmittance": bounce.transmittance,
            "reflectance": bounce.reflectance,
            "absorbed": bounce.absorbed,
            "fishnet_coverage": bounce.fishnet_coverage,
            "energy_sum": bounce.energy_sum,
            "energy_conserved": energy_conserved,
        },
        "frame_budget": frame_budget,
    }))
}

pub(super) fn handle_retarget_humanoid_clip(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let source_scale = opt_f64(map, "source_scale", 1.80)? as f32;
    let target_scale = opt_f64(map, "target_scale", 1.52)? as f32;
    if !source_scale.is_finite() || source_scale <= 0.0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'source_scale' must be finite and strictly positive".to_owned(),
        ));
    }
    if !target_scale.is_finite() || target_scale <= 0.0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'target_scale' must be finite and strictly positive".to_owned(),
        ));
    }
    let gesture = opt_str(map, "gesture")?
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .unwrap_or("speak_calm");

    let source = HumanoidSkeleton::standard_vrm_skeleton(source_scale);
    let target = HumanoidSkeleton::standard_vrm_skeleton(target_scale);
    let clip = build_stage3d_beat_clip(gesture);
    let retargeted = retarget_clip(
        &source,
        &target,
        &clip,
        &RetargetConfig {
            extract_root_motion: true,
            clamp_floor_y: true,
        },
    )?;
    let mid_frame = sample_clip(&retargeted.clip, retargeted.clip.duration_secs * 0.5);
    let world_poses = target.compute_world_poses(&mid_frame.poses)?;
    let capsules = extract_cloth_collider_capsules(&target, &world_poses);
    let bone_count = target.bones.len();
    let capsule_count = capsules.len();
    let passed = bone_count == 19 && capsule_count == 8 && retargeted.max_quat_norm_err < 1e-4;

    Ok(json!({
        "passed": passed,
        "source_scale": source_scale,
        "target_scale": target_scale,
        "gesture": gesture,
        "clip_name": retargeted.clip.name,
        "duration_secs": retargeted.clip.duration_secs,
        "hip_scale_ratio": retargeted.hip_scale_ratio,
        "max_quat_norm_err": retargeted.max_quat_norm_err,
        "bone_count": bone_count,
        "capsule_count": capsule_count,
        "root_motion": retargeted.root_motion,
        "capsules": capsules,
    }))
}

pub(super) fn parse_gizmo_mode(raw: &str) -> Result<GizmoMode, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "translate" => Ok(GizmoMode::Translate),
        "rotate" => Ok(GizmoMode::Rotate),
        "scale" => Ok(GizmoMode::Scale),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid gizmo mode '{other}' (expected 'translate', 'rotate', or 'scale')"
        ))),
    }
}

pub(super) fn parse_gizmo_axis(raw: &str) -> Result<GizmoAxis, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "x" => Ok(GizmoAxis::X),
        "y" => Ok(GizmoAxis::Y),
        "z" => Ok(GizmoAxis::Z),
        "xy" => Ok(GizmoAxis::XY),
        "xz" => Ok(GizmoAxis::XZ),
        "yz" => Ok(GizmoAxis::YZ),
        "uniform" => Ok(GizmoAxis::Uniform),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid gizmo axis '{other}' (expected 'x', 'y', 'z', 'xy', 'xz', 'yz', or 'uniform')"
        ))),
    }
}

pub(super) fn handle_apply_gizmo_edit(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let scene_path_opt = opt_str(map, "scene_path")?;
    let scene_json_opt = opt_str(map, "scene_json")?;
    let raw_scene = match (scene_path_opt, scene_json_opt) {
        (Some(_), Some(_)) => {
            return Err(EngineMcpError::InvalidParams(
                "provide either 'scene_path' or 'scene_json', not both".to_owned(),
            ));
        }
        (Some(raw_path), None) => {
            let safe_path = validate_safe_path(raw_path, "scene_path")?;
            fs::read_to_string(&safe_path)?
        }
        (None, Some(raw)) => raw.to_owned(),
        (None, None) => {
            return Err(EngineMcpError::InvalidParams(
                "missing required parameter: provide 'scene_path' or 'scene_json'".to_owned(),
            ));
        }
    };
    let doc: EfSceneDoc = serde_json::from_str(&raw_scene)
        .map_err(|err| EngineMcpError::InvalidParams(format!("invalid EfSceneDoc JSON: {err}")))?;

    let node_id = opt_str(map, "node_id")?
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            EngineMcpError::InvalidParams("missing non-empty parameter 'node_id'".to_owned())
        })?
        .to_owned();
    let mode_raw = opt_str(map, "mode")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'mode'".to_owned())
    })?;
    let axis_raw = opt_str(map, "axis")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'axis'".to_owned())
    })?;
    let delta_val = map.get("delta").and_then(Value::as_f64).ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required finite number parameter 'delta'".to_owned())
    })?;
    let delta = delta_val as f32;
    if !delta.is_finite() {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'delta' must be finite".to_owned(),
        ));
    }

    let mode = parse_gizmo_mode(mode_raw)?;
    let axis = parse_gizmo_axis(axis_raw)?;
    let snap_step = match map.get("snap_step") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let step = v.as_f64().ok_or_else(|| {
                EngineMcpError::InvalidParams(
                    "parameter 'snap_step' must be a finite number".to_owned(),
                )
            })? as f32;
            if !step.is_finite() || step < 0.0 {
                return Err(EngineMcpError::InvalidParams(
                    "parameter 'snap_step' must be finite and non-negative".to_owned(),
                ));
            }
            Some(step)
        }
    };

    let mut snap = SnapSettings::default();
    if let Some(step) = snap_step {
        snap.mode = SnapMode::Grid;
        match mode {
            GizmoMode::Translate => snap.translate_step = step,
            GizmoMode::Rotate => snap.rotate_step_deg = step,
            GizmoMode::Scale => snap.scale_step = step,
        }
    }

    let input = GizmoDragInput {
        node_id: node_id.clone(),
        mode,
        axis,
        delta,
        snap,
    };
    let gizmo_res = compute_gizmo_edit(&doc, &input)?;
    let mut updated = doc;
    let mut history = SceneHistoryStack::new(DEFAULT_MAX_HISTORY_DEPTH);
    let outcome = apply_edit(&mut updated, &mut history, gizmo_res.command)?;
    let inspector = inspect_scene_hierarchy(&updated, Some(&node_id));

    Ok(json!({
        "node_id": node_id,
        "mode": mode_raw.trim().to_ascii_lowercase(),
        "axis": axis_raw.trim().to_ascii_lowercase(),
        "delta": delta,
        "snap_step": snap_step,
        "digest_before": outcome.digest_before,
        "digest_before_hex": format!("{:016x}", outcome.digest_before),
        "digest_after": outcome.digest_after,
        "digest_after_hex": format!("{:016x}", outcome.digest_after),
        "before_transform": gizmo_res.before,
        "after_transform": gizmo_res.after,
        "inspector": inspector,
        "updated_scene": updated,
    }))
}

pub(super) fn run_pathtrace_and_hosiery_ci_check() -> (bool, String) {
    let (desktop_caps, desktop_profile, desktop_timing, desktop_vram) =
        match render_profile_fixture("desktop-120", None) {
            Ok(data) => data,
            Err(err) => return (false, format!("desktop fixture failed: {err}")),
        };
    let (mobile_caps, _, _, _) = match render_profile_fixture("mobile", None) {
        Ok(data) => data,
        Err(err) => return (false, format!("mobile fixture failed: {err}")),
    };
    let desktop_plan = pathtrace_select_tier(&desktop_caps);
    let mobile_plan = pathtrace_select_tier(&mobile_caps);
    let desktop_ok =
        desktop_plan.tier == RenderTier::Tier3NeuralAssisted && desktop_plan.enable_nrc;
    let mobile_ok = mobile_plan.tier == RenderTier::Tier4MobileWebGpu
        && !mobile_plan.enable_nrc
        && mobile_plan.max_bounces <= 1;

    let bvh = build_smoke_bvh();
    let ray = Ray::new(
        PtVec3::new(0.0, 0.0, 0.0),
        PtVec3::new(0.0, 0.0, 1.0),
        0.001,
        100.0,
    );
    let bvh_hit = bvh.intersect_ray(&ray);
    let bvh_ok = bvh_hit.is_some();

    let sidecar = match build_hosiery_sidecar_for_denier(15.0) {
        Ok(s) => s,
        Err(err) => return (false, format!("hosiery sidecar failed: {err}")),
    };
    let bounce =
        match evaluate_hosiery_ray_bounce(&sidecar.optical_params, 1.15, 1.05, 0.85, [0.25, 0.5]) {
            Ok(b) => b,
            Err(err) => return (false, format!("hosiery ray bounce failed: {err}")),
        };
    let energy_ok = bounce.energy_sum.is_finite() && bounce.energy_sum <= 1.0 + 1e-5;

    let budget = audit_frame_budget(desktop_profile, &desktop_timing, &desktop_vram);
    let budget_ok = budget.passed;

    let ok = desktop_ok && mobile_ok && bvh_ok && energy_ok && budget_ok;
    let detail = format!(
        "desktop_tier={:?}, mobile_tier={:?}, bvh_hit={bvh_ok}, hosiery_energy_sum={:.6}, desktop_120hz_budget={budget_ok}",
        desktop_plan.tier, mobile_plan.tier, bounce.energy_sum,
    );
    (ok, detail)
}

pub(super) fn run_rig_retarget_and_gizmo_ci_check() -> (bool, String) {
    let source = HumanoidSkeleton::standard_vrm_skeleton(1.80);
    let target = HumanoidSkeleton::standard_vrm_skeleton(1.52);
    let clip = build_stage3d_beat_clip("speak_calm");
    let retargeted = match retarget_clip(
        &source,
        &target,
        &clip,
        &RetargetConfig {
            extract_root_motion: true,
            clamp_floor_y: true,
        },
    ) {
        Ok(r) => r,
        Err(err) => return (false, format!("retarget failed: {err}")),
    };
    let mid_frame = sample_clip(&retargeted.clip, retargeted.clip.duration_secs * 0.5);
    let world_poses = match target.compute_world_poses(&mid_frame.poses) {
        Ok(w) => w,
        Err(err) => return (false, format!("FK solve failed: {err}")),
    };
    let capsules = extract_cloth_collider_capsules(&target, &world_poses);
    let rig_ok =
        target.bones.len() == 19 && capsules.len() == 8 && retargeted.max_quat_norm_err < 1e-4;

    let mut scene = sample_valid_scene_doc();
    let digest_before = compute_scene_digest(&scene);
    let mut history = SceneHistoryStack::new(DEFAULT_MAX_HISTORY_DEPTH);
    let drag = GizmoDragInput {
        node_id: "cam_main".to_owned(),
        mode: GizmoMode::Translate,
        axis: GizmoAxis::X,
        delta: 1.13,
        snap: SnapSettings {
            translate_step: 0.25,
            rotate_step_deg: 15.0,
            scale_step: 0.1,
            mode: SnapMode::Grid,
        },
    };
    let gizmo_res = match compute_gizmo_edit(&scene, &drag) {
        Ok(r) => r,
        Err(err) => return (false, format!("gizmo compute failed: {err}")),
    };
    let snapped_ok = (gizmo_res.after.translation[0] - 1.25).abs() < 1e-5;
    let edit_outcome = match apply_edit(&mut scene, &mut history, gizmo_res.command) {
        Ok(o) => o,
        Err(err) => return (false, format!("gizmo apply failed: {err}")),
    };
    let inspector = inspect_scene_hierarchy(&scene, Some("cam_main"));
    let inspector_ok = inspector.validation.valid && inspector.selected.is_some();
    let undo_outcome = match undo(&mut scene, &mut history) {
        Ok(o) => o,
        Err(err) => return (false, format!("gizmo undo failed: {err}")),
    };
    let undo_ok = edit_outcome.digest_after != digest_before
        && undo_outcome.digest_after == digest_before
        && compute_scene_digest(&scene) == digest_before;

    let ok = rig_ok && snapped_ok && inspector_ok && undo_ok;
    let detail = format!(
        "bones={}, capsules={}, max_quat_err={:.2e}, snapped_ok={snapped_ok}, undo_restored={undo_ok}, inspector_valid={inspector_ok}",
        target.bones.len(),
        capsules.len(),
        retargeted.max_quat_norm_err,
    );
    (ok, detail)
}

pub(super) fn parse_diff_scene(raw: &str) -> Result<CanonicalDiffScene, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "card" => Ok(CanonicalDiffScene::CardFoilTabletop),
        "hosiery" => Ok(CanonicalDiffScene::HosierySheerGradient),
        "fishnet" => Ok(CanonicalDiffScene::FishnetMoireStress),
        "boss" => Ok(CanonicalDiffScene::BossSummonVfxBloom),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid scene '{other}' (expected 'card', 'hosiery', 'fishnet', or 'boss')"
        ))),
    }
}

pub(super) fn parse_diff_mode(raw: &str) -> Result<RenderMode, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "tier1" => Ok(RenderMode::Tier1PathTrace),
        "tier3" => Ok(RenderMode::Tier3NeuralAssisted),
        "tier4" => Ok(RenderMode::Tier4MobileWebGpu),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid mode '{other}' (expected 'tier1', 'tier3', or 'tier4')"
        ))),
    }
}

pub(super) fn parse_render_resolution(
    map: &serde_json::Map<String, Value>,
) -> Result<u32, EngineMcpError> {
    let raw = opt_u64(map, "resolution", 32)?;
    let res = u32::try_from(raw).map_err(|_err| {
        EngineMcpError::InvalidParams("parameter 'resolution' exceeds u32::MAX".to_owned())
    })?;
    if res == 0 || res > 1024 {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'resolution' must be within 1..=1024 (got {res})"
        )));
    }
    Ok(res)
}

pub(super) fn handle_run_render_diff_suite(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let resolution = parse_render_resolution(map)?;
    let heatmap_out_dir = match opt_str(map, "heatmap_out_dir")? {
        Some(raw) => Some(validate_safe_path(raw, "heatmap_out_dir")?),
        None => None,
    };
    let cfg = RenderDiffSuiteConfig {
        resolution,
        heatmap_out_dir,
    };
    let report = run_render_diff_suite(&cfg)?;
    Ok(serde_json::to_value(&report)?)
}

pub(super) fn handle_run_gameplay_diff_suite(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let seed_count_raw = opt_u64(map, "seed_count", 10)?;
    let seed_count = u32::try_from(seed_count_raw).map_err(|_err| {
        EngineMcpError::InvalidParams("parameter 'seed_count' exceeds u32::MAX".to_owned())
    })?;
    if seed_count == 0 || seed_count > 1000 {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'seed_count' must be within 1..=1000 (got {seed_count})"
        )));
    }
    let steps_raw = opt_u64(map, "steps_per_seed", 15)?;
    let steps_per_seed = u32::try_from(steps_raw).map_err(|_err| {
        EngineMcpError::InvalidParams("parameter 'steps_per_seed' exceeds u32::MAX".to_owned())
    })?;
    if steps_per_seed == 0 || steps_per_seed > 500 {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'steps_per_seed' must be within 1..=500 (got {steps_per_seed})"
        )));
    }
    let base_seed = opt_u64(map, "base_seed", DEFAULT_GAMEPLAY_DIFF_BASE_SEED)?;
    let cfg = DiffFuzzConfig {
        seed_count,
        steps_per_seed,
        base_seed,
    };
    let report = run_gameplay_diff_suite(&cfg);
    Ok(serde_json::to_value(&report)?)
}

pub(super) fn handle_run_gui_diff_suite(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = run_gui_diff_suite()?;
    Ok(serde_json::to_value(&report)?)
}

pub(super) fn handle_compare_render_frames(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let scene_raw = opt_str(map, "scene")?.unwrap_or("hosiery");
    let mode_raw = opt_str(map, "mode")?.unwrap_or("tier3");
    let scene = parse_diff_scene(scene_raw)?;
    let mode = parse_diff_mode(mode_raw)?;
    let resolution = parse_render_resolution(map)?;
    let perturbation = opt_f64(map, "perturbation", 0.0)? as f32;
    if !perturbation.is_finite() || perturbation < 0.0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'perturbation' must be finite and non-negative".to_owned(),
        ));
    }

    let (ref_srgb, _ref_hdr) =
        render_canonical_scene(scene, RenderMode::SupersampledReference, resolution, 0.0)?;
    let (cand_srgb, cand_hdr) = render_canonical_scene(scene, mode, resolution, perturbation)?;
    let threshold = match scene {
        CanonicalDiffScene::HosierySheerGradient | CanonicalDiffScene::FishnetMoireStress => {
            RenderDiffThreshold::hosiery_moire_guard()
        }
        CanonicalDiffScene::CardFoilTabletop | CanonicalDiffScene::BossSummonVfxBloom => {
            RenderDiffThreshold::strict_cross_tier()
        }
    };
    let name = format!("{}__{}", scene.display_name(), mode.label());
    let report = compare_frames(&name, &ref_srgb, &cand_srgb, Some(&cand_hdr), &threshold)?;
    Ok(serde_json::to_value(&report)?)
}

pub(super) fn run_render_diff_ci_check() -> (bool, String) {
    let cfg = RenderDiffSuiteConfig {
        resolution: 32,
        heatmap_out_dir: None,
    };
    match run_render_diff_suite(&cfg) {
        Ok(report) => {
            let nan_inf_total: usize = report
                .scene_reports
                .iter()
                .map(|r| r.metrics.nan_or_inf_count)
                .sum();
            let ok = report.passed && nan_inf_total == 0;
            let detail = format!(
                "resolution={}, comparisons={}, nan_or_inf={nan_inf_total}, suite_hash={:016x}",
                report.resolution,
                report.scene_reports.len(),
                report.suite_hash,
            );
            (ok, detail)
        }
        Err(err) => (false, format!("render diff suite error: {err}")),
    }
}

pub(super) fn run_gameplay_diff_ci_check() -> (bool, String) {
    let cfg = DiffFuzzConfig {
        seed_count: 6,
        steps_per_seed: 12,
        base_seed: DEFAULT_GAMEPLAY_DIFF_BASE_SEED,
    };
    let report = run_gameplay_diff_suite(&cfg);
    let oracles_passed = report.oracles.iter().filter(|o| o.passed).count();
    let oracles_total = report.oracles.len();
    let ok = report.passed
        && oracles_total == EXPECTED_GAMEPLAY_ORACLE_COUNT
        && oracles_passed == EXPECTED_GAMEPLAY_ORACLE_COUNT
        && report.total_divergences == 0;
    let detail = format!(
        "oracles={oracles_passed}/{oracles_total}, fuzz_seeds={}, fuzz_steps={}, divergences={}, suite_hash={:016x}",
        report.fuzz.seeds_run, report.fuzz.total_steps, report.total_divergences, report.suite_hash,
    );
    (ok, detail)
}

pub(super) fn run_gui_diff_ci_check() -> (bool, String) {
    match run_gui_diff_suite() {
        Ok(report) => {
            let passed_scenarios = report.scenarios.iter().filter(|s| s.passed).count();
            let total_scenarios = report.scenarios.len();
            let ok = report.passed
                && report.guidance_matrix_distinct
                && report.total_a11y_violations == 0;
            let detail = format!(
                "scenarios={passed_scenarios}/{total_scenarios}, guidance_matrix_distinct={}, a11y_violations={}, suite_hash={:016x}",
                report.guidance_matrix_distinct, report.total_a11y_violations, report.suite_hash,
            );
            (ok, detail)
        }
        Err(err) => (false, format!("gui diff suite error: {err}")),
    }
}

pub(super) fn parse_world_filter(raw: &str) -> Result<Option<WorldArc>, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "all" => Ok(None),
        "herta-space-station" | "herta_space_station" | "hss" => {
            Ok(Some(WorldArc::HertaSpaceStation))
        }
        "jarilo-vi" | "jarilo_vi" | "jrl" => Ok(Some(WorldArc::JariloVI)),
        "xianzhou-luofu" | "xianzhou_luofu" | "xianzhou" | "xlu" => {
            Ok(Some(WorldArc::XianzhouLuofu))
        }
        "penacony" | "pen" | "pnc" => Ok(Some(WorldArc::Penacony)),
        "amphoreus" | "amp" => Ok(Some(WorldArc::Amphoreus)),
        "planarcadia" | "pln" => Ok(Some(WorldArc::Planarcadia)),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid world '{other}' (expected 'herta-space-station', 'jarilo-vi', 'xianzhou-luofu', 'penacony', 'amphoreus', 'planarcadia', or 'all')"
        ))),
    }
}

pub(super) fn parse_planar_set(raw: &str) -> Result<PlanarSetId, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "penacony" | "pen" => Ok(PlanarSetId::PenaconySet1),
        "penacony-set2" | "penacony_set2" | "pe2" => Ok(PlanarSetId::PenaconySet2),
        "xianzhou" | "xianzhou-luofu" | "xianzhou_luofu" | "xlu" => Ok(PlanarSetId::XianzhouLuofu),
        "amphoreus" | "amp" => Ok(PlanarSetId::Amphoreus),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid set '{other}' (expected 'penacony', 'penacony-set2', 'xianzhou', or 'amphoreus')"
        ))),
    }
}

pub(super) fn parse_bake_scope(raw: &str) -> Result<BakeScope, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "sample" => Ok(BakeScope::Sample),
        "mythics" => Ok(BakeScope::Mythics),
        "full" => Ok(BakeScope::Full),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid scope '{other}' (expected 'sample', 'mythics', or 'full')"
        ))),
    }
}

pub(super) fn parse_gpu_backend_target(raw: &str) -> Result<GpuBackendTarget, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vulkan_ray_query" | "vulkan-ray-query" | "vulkan" => Ok(GpuBackendTarget::VulkanRayQuery),
        "dx12_dxr12" | "dx12-dxr12" | "dx12" => Ok(GpuBackendTarget::Dx12Dxr12),
        "metal34_rt" | "metal34-rt" | "metal" => Ok(GpuBackendTarget::Metal34Rt),
        "webgpu_compute" | "web_gpu_compute" | "webgpu-compute" | "webgpu" => {
            Ok(GpuBackendTarget::WebGpuCompute)
        }
        "software_reference" | "software-reference" | "software" => {
            Ok(GpuBackendTarget::SoftwareReference)
        }
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid backend '{other}' (expected 'vulkan_ray_query', 'dx12_dxr12', 'metal34_rt', 'webgpu_compute', or 'software_reference')"
        ))),
    }
}

pub(super) fn parse_gpu_backends_arg(
    map: &serde_json::Map<String, Value>,
) -> Result<Vec<GpuBackendTarget>, EngineMcpError> {
    match map.get("backends") {
        None | Some(Value::Null) => Ok(GpuBackendTarget::ALL.to_vec()),
        Some(Value::Array(items)) => {
            if items.is_empty() {
                return Err(EngineMcpError::InvalidParams(
                    "parameter 'backends' must not be empty".to_owned(),
                ));
            }
            let mut parsed = Vec::with_capacity(items.len());
            for item in items {
                let raw = item.as_str().ok_or_else(|| {
                    EngineMcpError::InvalidParams(
                        "every entry in 'backends' must be a string".to_owned(),
                    )
                })?;
                parsed.push(parse_gpu_backend_target(raw)?);
            }
            Ok(parsed)
        }
        Some(_) => Err(EngineMcpError::InvalidParams(
            "parameter 'backends' must be an array of strings".to_owned(),
        )),
    }
}

pub(super) fn handle_inspect_campaign_state(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let world_raw = opt_str(map, "world")?.unwrap_or("all");
    let world_filter = parse_world_filter(world_raw)?;

    let chapters = canonical_campaign_chapters();
    let world_count = WorldArc::ALL.len();
    let volume_count = chapters.len();
    let stage3d_act_slot_count: usize = chapters
        .iter()
        .map(|chapter| chapter.stage3d_act_slot_ids.len())
        .sum();
    let firewall_res = verify_campaign_spoiler_firewall(&chapters);
    let spoiler_firewall_passed = firewall_res.is_ok();
    let spoiler_firewall_error = firewall_res.err().map(|err| err.to_string());

    let state = CampaignState::default();
    let hub = build_parlor_car_hub(&state);
    let clinic_is_dormant_decoupled =
        find_station(&hub, ParlorCarStation::DormantClinicCartridgeSlot)
            .is_some_and(|station| station.access == StationAccess::DormantDecoupled);

    let saved_json = save_campaign_json(&state)?;
    let reloaded = load_and_verify_campaign_json(&saved_json)?;
    let save_checksum_fnv1a = fnv1a_state_checksum(&reloaded);
    let save_roundtrip_ok = reloaded == state;

    let filtered_chapters: Vec<Value> = chapters
        .iter()
        .filter(|chapter| world_filter.is_none_or(|w| chapter.world == w))
        .map(|chapter| {
            json!({
                "chapter_id": chapter.chapter_id,
                "world": chapter.world,
                "volume_number": chapter.volume_number,
                "book_number": chapter.book_number,
                "title": chapter.title,
                "genre_beat": chapter.genre_beat,
                "stage3d_act_count": chapter.stage3d_act_slot_ids.len(),
                "unlocks_aspect": chapter.unlocks_aspect,
            })
        })
        .collect();

    let passed = world_count == 6
        && volume_count == CANONICAL_VOLUME_COUNT
        && stage3d_act_slot_count == CANONICAL_ACT_SLOT_COUNT
        && spoiler_firewall_passed
        && clinic_is_dormant_decoupled
        && save_roundtrip_ok;

    Ok(json!({
        "passed": passed,
        "world_filter": world_raw.trim().to_ascii_lowercase(),
        "world_count": world_count,
        "volume_count": volume_count,
        "stage3d_act_slot_count": stage3d_act_slot_count,
        "unlocked_aspects": state.unlocked_aspects,
        "completed_worlds": state.completed_worlds,
        "clinic_station_access": if clinic_is_dormant_decoupled { "dormant_decoupled" } else { "unexpected" },
        "clinic_is_dormant_decoupled": clinic_is_dormant_decoupled,
        "spoiler_firewall_passed": spoiler_firewall_passed,
        "spoiler_firewall_error": spoiler_firewall_error,
        "save_roundtrip_ok": save_roundtrip_ok,
        "save_checksum_fnv1a": save_checksum_fnv1a,
        "save_checksum_hex": format!("{save_checksum_fnv1a:016x}"),
        "hub_stations": hub.stations,
        "chapters_count": filtered_chapters.len(),
        "chapters": filtered_chapters,
    }))
}

pub(super) fn handle_bake_production_assets(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let set_raw = opt_str(map, "set")?.unwrap_or("penacony-set2");
    let set_id = parse_planar_set(set_raw)?;
    let out_dir_raw = opt_str(map, "out_dir")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'out_dir'".to_owned())
    })?;
    let out_dir = validate_safe_out_dir(out_dir_raw)?;
    let scope_raw = opt_str(map, "scope")?.unwrap_or("sample");
    let scope = parse_bake_scope(scope_raw)?;
    let profile_raw = opt_str(map, "profile")?.unwrap_or("non-commercial");
    let profile = parse_distribution_profile(profile_raw)?;

    let cfg = AssetBakeConfig {
        scope,
        profile,
        ..AssetBakeConfig::default()
    };
    let report = bake_set_production_assets(set_id, &out_dir, &cfg)?;
    let mut payload = serde_json::to_value(&report)?;
    if let Some(obj) = payload.as_object_mut() {
        let _ = obj.insert(
            "bake_hash_hex".to_owned(),
            json!(format!("{:016x}", report.bake_hash)),
        );
        let _ = obj.insert("out_dir".to_owned(), json!(out_dir.display().to_string()));
        let _ = obj.insert("scope".to_owned(), json!(scope));
        let _ = obj.insert("profile".to_owned(), json!(profile));
    }
    Ok(payload)
}

pub(super) fn handle_run_bulk_mtg_campaign(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let lanes_raw = opt_u64(map, "lanes", DEFAULT_SWARM_LANE_COUNT as u64)?;
    if lanes_raw == 0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'lanes' must be >= 1".to_owned(),
        ));
    }
    let lane_count = usize::try_from(lanes_raw)
        .unwrap_or(DEFAULT_SWARM_LANE_COUNT)
        .min(64);

    let batch_size_raw = opt_u64(map, "batch_size", DEFAULT_BULK_BATCH_SIZE as u64)?;
    if batch_size_raw == 0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'batch_size' must be >= 1".to_owned(),
        ));
    }
    let batch_size = usize::try_from(batch_size_raw)
        .unwrap_or(DEFAULT_BULK_BATCH_SIZE)
        .min(10_000);

    let scale_opt = match map.get("scale") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let n = v.as_u64().ok_or_else(|| {
                EngineMcpError::InvalidParams(
                    "parameter 'scale' must be a non-negative integer".to_owned(),
                )
            })?;
            if n > 50_000 {
                return Err(EngineMcpError::InvalidParams(format!(
                    "parameter 'scale' exceeds maximum 50000 (got {n})"
                )));
            }
            Some(usize::try_from(n).unwrap_or(0))
        }
    };

    let (corpus_mode, import, baseline) = match scale_opt {
        Some(n) => {
            let baseline = if n >= 10 {
                SYNTHETIC_SCALE_BASELINE
            } else {
                CoverageRatchetBaseline::default()
            };
            (
                "synthetic_scale",
                generate_synthetic_scale_corpus(n),
                baseline,
            )
        }
        None => {
            let raw = archetype_100_atomic_json();
            let parsed = parse_set_import(ImportFormat::MtgJsonAtomic, &raw)?;
            ("archetype_100", parsed, ARCHETYPE_100_BASELINE)
        }
    };

    let cfg = BulkImportConfig {
        batch_size,
        lane_count,
        cr_rules_enabled: false,
    };
    let report = run_bulk_atomic_campaign(&import, &cfg, &baseline, None);

    Ok(json!({
        "passed": report.ratchet_passed,
        "corpus_mode": corpus_mode,
        "set_code": report.set_code,
        "total_cards": report.total_cards,
        "batches_processed": report.batches_processed,
        "batch_size": batch_size,
        "lane_count": report.worklist.lane_count,
        "auto_complete_count": report.auto_complete_count,
        "partial_assist_count": report.partial_assist_count,
        "manual_swarm_count": report.manual_swarm_count,
        "avg_ir_coverage_pct": report.avg_ir_coverage_pct,
        "auto_synthesis_pct": report.auto_synthesis_pct,
        "manual_swarm_pct": manual_swarm_pct(&report),
        "ratchet_passed": report.ratchet_passed,
        "ratchet_violations": report.ratchet_violations,
        "total_tasks": report.worklist.total_tasks,
        "worklist_hash": report.worklist.worklist_hash,
        "worklist_hash_hex": format!("{:016x}", report.worklist.worklist_hash),
        "campaign_hash": report.campaign_hash,
        "campaign_hash_hex": format!("{:016x}", report.campaign_hash),
        "elapsed_ms": report.elapsed_ms,
        "batches": report.batches,
    }))
}

pub(super) fn handle_plan_lfs_publish(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let source_raw = opt_str(map, "source_dir")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'source_dir'".to_owned())
    })?;
    let source_dir = validate_safe_path(source_raw, "source_dir")?;

    let set_slug = opt_str(map, "set_slug")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'set_slug'".to_owned())
    })?;
    validate_set_slug(set_slug)?;

    let stage_dir_opt = match opt_str(map, "stage_dir")? {
        Some(raw) => Some(validate_safe_out_dir(raw)?),
        None => None,
    };

    let (gitattributes_source, gitattributes) = read_gitattributes_policy(None)?;
    let virtual_prefix = format!("assets/generated_cards/{set_slug}");

    let (mode, staged_dir, files_copied, audit_report) = match stage_dir_opt {
        Some(stage_root) => {
            let cfg = PromoteConfig {
                source_dir: source_dir.clone(),
                stage_root,
                set_slug: set_slug.to_owned(),
                virtual_prefix,
                max_non_lfs_bytes: DEFAULT_MAX_NON_LFS_BYTES,
            };
            let promotion = promote_dist_to_lfs_stage(&cfg, &gitattributes)?;
            (
                "promote",
                Some(promotion.staged_dir.display().to_string()),
                promotion.files_copied,
                promotion.audit_report,
            )
        }
        None => {
            let report = audit_lfs_directory_with_prefix(
                &source_dir,
                &virtual_prefix,
                &gitattributes,
                DEFAULT_MAX_NON_LFS_BYTES,
            )?;
            ("audit_in_place", None, 0usize, report)
        }
    };

    let pack_index = build_cdn_pack_index(&audit_report, set_slug);
    let empty_prev = CdnPackIndex {
        schema_version: CDN_PACK_SCHEMA_VERSION,
        set_slug: set_slug.to_owned(),
        entries: Vec::new(),
        total_bytes: 0,
        total_lfs_bytes: 0,
        index_hash: 0,
    };
    let delta = diff_pack_indices(&empty_prev, &pack_index);
    let upload_plan = build_lfs_upload_plan(&delta, set_slug, "origin", "main")?;

    Ok(json!({
        "passed": audit_report.passed,
        "mode": mode,
        "set_slug": set_slug,
        "source_dir": source_dir.display().to_string(),
        "staged_dir": staged_dir,
        "files_copied": files_copied,
        "gitattributes_source": gitattributes_source,
        "total_files": audit_report.total_files,
        "lfs_tracked_files": audit_report.lfs_tracked_files,
        "plain_text_files": audit_report.plain_text_files,
        "untracked_large_binaries": audit_report.untracked_large_binaries,
        "total_lfs_bytes": audit_report.total_lfs_bytes,
        "pack_index": {
            "schema_version": pack_index.schema_version,
            "set_slug": pack_index.set_slug,
            "entry_count": pack_index.entries.len(),
            "total_bytes": pack_index.total_bytes,
            "total_lfs_bytes": pack_index.total_lfs_bytes,
            "index_hash": pack_index.index_hash,
            "index_hash_hex": format!("{:016x}", pack_index.index_hash),
        },
        "delta": {
            "added_oid_count": delta.added_oids.len(),
            "changed_oid_count": delta.changed_oids.len(),
            "unchanged_oid_count": delta.unchanged_oids.len(),
            "removed_path_count": delta.removed_paths.len(),
            "bytes_to_upload": delta.bytes_to_upload,
        },
        "upload_plan": {
            "set_slug": upload_plan.set_slug,
            "remote_name": upload_plan.remote_name,
            "branch_name": upload_plan.branch_name,
            "dry_run_only": upload_plan.dry_run_only,
            "auto_push": false,
            "step_count": upload_plan.steps.len(),
            "bytes_to_upload": upload_plan.bytes_to_upload,
            "steps": upload_plan.steps,
        },
    }))
}

pub(super) fn handle_ratchet_gpu_goldens(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let out_dir_raw = opt_str(map, "out_dir")?.ok_or_else(|| {
        EngineMcpError::InvalidParams("missing required parameter 'out_dir'".to_owned())
    })?;
    let out_dir = validate_safe_out_dir(out_dir_raw)?;
    let resolution_raw = opt_u64(map, "resolution", u64::from(DEFAULT_GPU_GOLDEN_RESOLUTION))?;
    let resolution = u32::try_from(resolution_raw).map_err(|_err| {
        EngineMcpError::InvalidParams("parameter 'resolution' exceeds u32::MAX".to_owned())
    })?;
    if resolution == 0 || resolution > 1024 {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'resolution' must be within 1..=1024 (got {resolution})"
        )));
    }
    let perturbation = opt_f64(map, "perturbation", 0.0)? as f32;
    if !perturbation.is_finite() || perturbation < 0.0 {
        return Err(EngineMcpError::InvalidParams(
            "parameter 'perturbation' must be finite and non-negative".to_owned(),
        ));
    }
    let backends = parse_gpu_backends_arg(map)?;

    let (_gitattrs_source, gitattributes) = read_gitattributes_policy(None)?;
    let manifest_path = out_dir.join(GOLDEN_MANIFEST_FILENAME);
    let captured_fresh = !manifest_path.is_file();
    if captured_fresh {
        let _ = capture_golden_baseline(&out_dir, resolution, &backends)?;
    }
    let report = verify_against_goldens(&out_dir, resolution, perturbation, &gitattributes)?;
    let nan_or_inf_total: usize = report.outcomes.iter().map(|o| o.nan_or_inf_count).sum();
    let heatmap_paths: Vec<String> = report
        .outcomes
        .iter()
        .filter_map(|o| o.heatmap_path.clone())
        .collect();

    let mut payload = serde_json::to_value(&report)?;
    if let Some(obj) = payload.as_object_mut() {
        let _ = obj.insert("out_dir".to_owned(), json!(out_dir.display().to_string()));
        let _ = obj.insert("captured_fresh".to_owned(), json!(captured_fresh));
        let _ = obj.insert("nan_or_inf_total".to_owned(), json!(nan_or_inf_total));
        let _ = obj.insert("heatmap_paths".to_owned(), json!(heatmap_paths));
        let _ = obj.insert(
            "manifest_hash_hex".to_owned(),
            json!(format!("{:016x}", report.manifest.manifest_hash)),
        );
        let _ = obj.insert(
            "report_hash_hex".to_owned(),
            json!(format!("{:016x}", report.report_hash)),
        );
    }
    Ok(payload)
}

pub(super) fn run_campaign_meta_ci_check() -> (bool, String) {
    let chapters = canonical_campaign_chapters();
    let worlds = WorldArc::ALL.len();
    let volumes = chapters.len();
    let acts: usize = chapters.iter().map(|c| c.stage3d_act_slot_ids.len()).sum();
    let firewall_ok = verify_campaign_spoiler_firewall(&chapters).is_ok();

    let state = CampaignState::default();
    let hub = build_parlor_car_hub(&state);
    let clinic_dormant = find_station(&hub, ParlorCarStation::DormantClinicCartridgeSlot)
        .is_some_and(|s| s.access == StationAccess::DormantDecoupled);

    let (save_ok, tamper_rejected, checksum_hex) = match save_campaign_json(&state) {
        Ok(saved) => {
            let roundtrip = load_and_verify_campaign_json(&saved);
            let rt_ok = roundtrip.as_ref().is_ok_and(|loaded| loaded == &state);
            let csum = roundtrip.as_ref().map_or(0u64, fnv1a_state_checksum);
            let mut tampered = saved;
            if let Some(pos) = tampered.find("\"total_stage3d_acts_unlocked\": 0") {
                tampered.replace_range(
                    pos..pos + "\"total_stage3d_acts_unlocked\": 0".len(),
                    "\"total_stage3d_acts_unlocked\": 1",
                );
            }
            let rej = load_and_verify_campaign_json(&tampered).is_err();
            (rt_ok, rej, format!("{csum:016x}"))
        }
        Err(_) => (false, false, String::new()),
    };

    let ok = worlds == 6
        && volumes == CANONICAL_VOLUME_COUNT
        && acts == CANONICAL_ACT_SLOT_COUNT
        && firewall_ok
        && clinic_dormant
        && save_ok
        && tamper_rejected;
    let detail = format!(
        "worlds={worlds}/6, volumes={volumes}/{CANONICAL_VOLUME_COUNT}, acts={acts}/{CANONICAL_ACT_SLOT_COUNT}, firewall={firewall_ok}, clinic_dormant={clinic_dormant}, save_roundtrip={save_ok}, tamper_rejected={tamper_rejected}, checksum={checksum_hex}"
    );
    (ok, detail)
}

pub(super) fn run_production_baker_ci_check() -> (bool, String) {
    let tmp_dir = unique_smoke_temp_dir("baker_pe2_ci");
    let cfg = AssetBakeConfig {
        scope: BakeScope::Sample,
        profile: DistributionProfile::NonCommercial,
        ..AssetBakeConfig::default()
    };
    let result = bake_set_production_assets(PlanarSetId::PenaconySet2, &tmp_dir, &cfg);
    let _ = fs::remove_dir_all(&tmp_dir);
    match result {
        Ok(report) => {
            let ok = report.passed
                && report.set_code == "PE2"
                && report.cards_baked > 0
                && report.vrm_glbs_validated > 0
                && report.key_art_pngs == report.cards_baked * 3
                && report.voicebox_cues > 0;
            let detail = format!(
                "set={}, cards={}, key_art_pngs={}, vrm_19bone_validated={}, voicebox_cues={}, hosiery_sidecars={}, bake_hash={:016x}",
                report.set_code,
                report.cards_baked,
                report.key_art_pngs,
                report.vrm_glbs_validated,
                report.voicebox_cues,
                report.hosiery_sidecars,
                report.bake_hash,
            );
            (ok, detail)
        }
        Err(err) => (false, format!("production baker error: {err}")),
    }
}

pub(super) fn run_bulk_mtg_ratchet_ci_check() -> (bool, String) {
    let raw = archetype_100_atomic_json();
    let parsed = match parse_set_import(ImportFormat::MtgJsonAtomic, &raw) {
        Ok(p) => p,
        Err(err) => return (false, format!("archetype_100 parse error: {err}")),
    };
    let cfg = BulkImportConfig {
        batch_size: DEFAULT_BULK_BATCH_SIZE,
        lane_count: DEFAULT_SWARM_LANE_COUNT,
        cr_rules_enabled: false,
    };
    let report = run_bulk_atomic_campaign(&parsed, &cfg, &ARCHETYPE_100_BASELINE, None);
    let ok = report.total_cards == 100
        && report.ratchet_passed
        && report.worklist.lane_count == DEFAULT_SWARM_LANE_COUNT;
    let detail = format!(
        "cards={}, batches={}, auto={}, partial={}, manual={}, avg_ir_pct={:.2}, ratchet_passed={}, campaign_hash={:016x}",
        report.total_cards,
        report.batches_processed,
        report.auto_complete_count,
        report.partial_assist_count,
        report.manual_swarm_count,
        report.avg_ir_coverage_pct,
        report.ratchet_passed,
        report.campaign_hash,
    );
    (ok, detail)
}

pub(super) fn run_lfs_and_gpu_golden_ci_check() -> (bool, String) {
    let (_, gitattrs) = match read_gitattributes_policy(None) {
        Ok(pair) => pair,
        Err(err) => return (false, format!("gitattributes read error: {err}")),
    };
    let tmp_root = unique_smoke_temp_dir("lfs_gpu_golden_ci");
    let lfs_src = tmp_root.join("lfs_src");
    let lfs_stage = tmp_root.join("lfs_stage");
    let golden_dir = tmp_root.join("gpu_goldens");

    let write_res = (|| -> Result<(), std::io::Error> {
        fs::create_dir_all(&lfs_src)?;
        fs::write(lfs_src.join("plate.png"), [0x89, b'P', b'N', b'G', 1, 2])?;
        fs::write(lfs_src.join("meta.json"), b"{}")?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_dir_all(&tmp_root);
        return (false, format!("temp fixture write error: {err}"));
    }

    let outcome = (|| -> Result<(bool, String), EngineMcpError> {
        let promo = promote_dist_to_lfs_stage(
            &PromoteConfig {
                source_dir: lfs_src.clone(),
                stage_root: lfs_stage.clone(),
                set_slug: "ci_smoke".to_owned(),
                virtual_prefix: "assets/generated_cards/ci_smoke".to_owned(),
                max_non_lfs_bytes: DEFAULT_MAX_NON_LFS_BYTES,
            },
            &gitattrs,
        )?;
        let idx = build_cdn_pack_index(&promo.audit_report, "ci_smoke");
        let empty = CdnPackIndex {
            schema_version: CDN_PACK_SCHEMA_VERSION,
            set_slug: "ci_smoke".to_owned(),
            entries: Vec::new(),
            total_bytes: 0,
            total_lfs_bytes: 0,
            index_hash: 0,
        };
        let delta_first = diff_pack_indices(&empty, &idx);
        let delta_repeat = diff_pack_indices(&idx, &idx);
        let plan = build_lfs_upload_plan(&delta_first, "ci_smoke", "origin", "main")?;
        let plan_ok = !plan.steps.is_empty()
            && plan.steps.iter().all(|s| s.program == "git")
            && delta_repeat.bytes_to_upload == 0;

        let _manifest = capture_golden_baseline(
            &golden_dir,
            DEFAULT_GPU_GOLDEN_RESOLUTION,
            &[GpuBackendTarget::SoftwareReference],
        )?;
        let golden =
            verify_against_goldens(&golden_dir, DEFAULT_GPU_GOLDEN_RESOLUTION, 0.0, &gitattrs)?;

        let ok = promo.passed && plan_ok && golden.passed && golden.lfs_audit_passed;
        let detail = format!(
            "lfs_files_copied={}, dedup_repeat_bytes={}, upload_steps={}, golden_count={}, lfs_audit={}, report_hash={:016x}",
            promo.files_copied,
            delta_repeat.bytes_to_upload,
            plan.steps.len(),
            golden.captured_count,
            golden.lfs_audit_passed,
            golden.report_hash,
        );
        Ok((ok, detail))
    })();

    let _ = fs::remove_dir_all(&tmp_root);
    match outcome {
        Ok(pair) => pair,
        Err(err) => (false, format!("lfs/gpu-golden gate error: {err}")),
    }
}

pub(super) fn parse_scenario_category_filter(
    raw: &str,
) -> Result<Option<ScenarioCategory>, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "all" => Ok(None),
        "stack" | "stack_priority" => Ok(Some(ScenarioCategory::StackPriority)),
        "layers" | "layers_and_deps" => Ok(Some(ScenarioCategory::LayersAndDeps)),
        "replacement" | "replacement_chains" => Ok(Some(ScenarioCategory::ReplacementChains)),
        "loops" | "loops_and_draws" => Ok(Some(ScenarioCategory::LoopsAndDraws)),
        "commander" | "commander_rules" => Ok(Some(ScenarioCategory::CommanderRules)),
        "multiplayer" | "multiplayer_elimination" => {
            Ok(Some(ScenarioCategory::MultiplayerElimination))
        }
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid category '{other}' (expected 'all', 'stack', 'layers', 'replacement', 'loops', 'commander', or 'multiplayer')"
        ))),
    }
}

pub(super) fn parse_swiss_format(raw: &str) -> Result<TournamentFormat, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cedh" | "competitive_edh_4p" => Ok(TournamentFormat::CompetitiveEdh4p),
        "commander" | "commander_4p" => Ok(TournamentFormat::Commander4p),
        "duel" | "duel_commander_1v1" => Ok(TournamentFormat::DuelCommander1v1),
        "bo3" | "constructed_bo3" => Ok(TournamentFormat::ConstructedBo3),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid swiss format '{other}' (expected 'cedh', 'commander', 'duel', or 'bo3')"
        ))),
    }
}

pub(super) fn handle_run_tournament_scenarios(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let category_raw = opt_str(map, "category")?.unwrap_or("all");
    let filter = parse_scenario_category_filter(category_raw)?;
    let include_outcomes = opt_bool(map, "include_outcomes", false)?;

    let report = run_all_tournament_scenarios(filter);
    let mut payload = json!({
        "category_filter": category_raw.trim().to_ascii_lowercase(),
        "total": report.total,
        "passed_count": report.passed_count,
        "failed_count": report.failed_count,
        "by_category": report.by_category,
        "passed": report.passed,
        "suite_hash": report.suite_hash,
        "suite_hash_hex": format!("{:016x}", report.suite_hash),
    });

    if let Some(obj) = payload.as_object_mut() {
        if include_outcomes {
            let _ = obj.insert(
                "outcomes".to_owned(),
                serde_json::to_value(&report.outcomes)?,
            );
        } else {
            let summaries: Vec<Value> = report
                .outcomes
                .iter()
                .map(|o| {
                    json!({
                        "id": o.id,
                        "name": o.name,
                        "category": o.category,
                        "passed": o.passed,
                        "assertions_checked": o.assertions_checked,
                        "failure_count": o.failures.len(),
                        "cr_refs": o.cr_refs,
                        "digest_hex": format!("{:016x}", o.digest),
                    })
                })
                .collect();
            let _ = obj.insert("outcome_summaries".to_owned(), Value::Array(summaries));
        }
    }
    Ok(payload)
}

pub(super) fn handle_run_multiplayer_corpus(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let games_raw = opt_u64(
        map,
        "games_per_format",
        CI_TOURNAMENT_GAMES_PER_FORMAT as u64,
    )?;
    let games_per_format = usize::try_from(games_raw)
        .unwrap_or(DEFAULT_TOURNAMENT_GAMES_PER_FORMAT)
        .max(1);
    if games_per_format > 200 {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'games_per_format' must be within 1..=200 (got {games_per_format})"
        )));
    }
    let base_seed = opt_u64(map, "seed", DEFAULT_TOURNAMENT_SEED)?;
    let max_turns_raw = opt_u64(
        map,
        "max_turns_per_game",
        u64::from(DEFAULT_TOURNAMENT_MAX_TURNS),
    )?;
    let max_turns_per_game = u32::try_from(max_turns_raw).map_err(|_err| {
        EngineMcpError::InvalidParams("parameter 'max_turns_per_game' exceeds u32::MAX".to_owned())
    })?;
    if max_turns_per_game == 0 || max_turns_per_game > 200 {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'max_turns_per_game' must be within 1..=200 (got {max_turns_per_game})"
        )));
    }

    let cfg = TournamentCorpusConfig {
        games_per_format,
        base_seed,
        max_turns_per_game,
    };
    let report = run_tournament_corpus(&cfg);
    let mut payload = serde_json::to_value(&report)?;
    if let Some(obj) = payload.as_object_mut() {
        let _ = obj.insert(
            "corpus_hash_hex".to_owned(),
            json!(format!("{:016x}", report.corpus_hash)),
        );
        let _ = obj.insert("base_seed".to_owned(), json!(base_seed));
        let _ = obj.insert("games_per_format".to_owned(), json!(games_per_format));
        let _ = obj.insert("max_turns_per_game".to_owned(), json!(max_turns_per_game));
    }
    Ok(payload)
}

pub(super) fn build_representative_pod(seat_count: usize) -> Vec<SeatBoardSummary> {
    let mut seats = Vec::with_capacity(seat_count);
    // Seat 1: evaluator, goaded by Seat 2 (CR 701.15).
    seats.push(SeatBoardSummary {
        player: PlayerId(1),
        life: 38,
        commander_damage_dealt_max: 6,
        total_power: 8,
        creature_count: 3,
        cards_in_hand: 5,
        open_mana: 3,
        combo_pieces_in_play: 0,
        is_monarch: false,
        has_initiative: false,
        is_goaded_by: Some(PlayerId(2)),
    });
    // Seat 2: Voltron commander threat near lethal 21 commander damage + Monarch + goader.
    if seat_count >= 2 {
        seats.push(SeatBoardSummary {
            player: PlayerId(2),
            life: 36,
            commander_damage_dealt_max: 19,
            total_power: 14,
            creature_count: 3,
            cards_in_hand: 4,
            open_mana: 2,
            combo_pieces_in_play: 0,
            is_monarch: true,
            has_initiative: false,
            is_goaded_by: None,
        });
    }
    // Seat 3: Lethal combo assembly with open interaction mana + Initiative.
    if seat_count >= 3 {
        seats.push(SeatBoardSummary {
            player: PlayerId(3),
            life: 33,
            commander_damage_dealt_max: 4,
            total_power: 2,
            creature_count: 2,
            cards_in_hand: 6,
            open_mana: 4,
            combo_pieces_in_play: 2,
            is_monarch: false,
            has_initiative: true,
            is_goaded_by: None,
        });
    }
    // Seat 4: Midrange value engine.
    if seat_count >= 4 {
        seats.push(SeatBoardSummary {
            player: PlayerId(4),
            life: 40,
            commander_damage_dealt_max: 7,
            total_power: 7,
            creature_count: 3,
            cards_in_hand: 5,
            open_mana: 3,
            combo_pieces_in_play: 1,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        });
    }
    // Seat 5: Board-presence stax threat.
    if seat_count >= 5 {
        seats.push(SeatBoardSummary {
            player: PlayerId(5),
            life: 35,
            commander_damage_dealt_max: 3,
            total_power: 9,
            creature_count: 4,
            cards_in_hand: 3,
            open_mana: 2,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        });
    }
    // Seat 6: Political ramp seat.
    if seat_count >= 6 {
        seats.push(SeatBoardSummary {
            player: PlayerId(6),
            life: 39,
            commander_damage_dealt_max: 0,
            total_power: 5,
            creature_count: 2,
            cards_in_hand: 4,
            open_mana: 5,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        });
    }
    seats
}

pub(super) fn validate_all_archetypes(seed: u64) -> (bool, Vec<Value>) {
    let mut all_valid = true;
    let mut summaries = Vec::with_capacity(EXPECTED_ARCHETYPE_COUNT);
    for (idx, arch) in all_archetypes().into_iter().enumerate() {
        let profile = archetype_profile(arch);
        let seat = PlayerId(u32::try_from(idx).unwrap_or(0).saturating_add(1));
        let bp = build_archetype_deck_blueprint(arch, seat, seed);
        let weights_ok = [
            profile.aggression,
            profile.interaction_hold,
            profile.combo_focus,
            profile.political_bias,
        ]
        .into_iter()
        .all(|w| w.is_finite() && (0.0..=1.0).contains(&w));
        let valid = weights_ok
            && bp.card_names.len() == bp.target_deck_size
            && bp.card_names.first().map(String::as_str) == Some(bp.commander_name.as_str())
            && bp.blueprint_hash != 0;
        if !valid {
            all_valid = false;
        }
        summaries.push(json!({
            "archetype": arch,
            "display_name": profile.display_name,
            "commander_name": bp.commander_name,
            "deck_size": bp.card_names.len(),
            "target_deck_size": bp.target_deck_size,
            "valid": valid,
            "blueprint_hash_hex": format!("{:016x}", bp.blueprint_hash),
        }));
    }
    (
        all_valid && summaries.len() == EXPECTED_ARCHETYPE_COUNT,
        summaries,
    )
}

pub(super) fn handle_evaluate_table_threats(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let seats_raw = opt_u64(map, "seats", DEFAULT_THREAT_POD_SEATS as u64)?;
    let seats = usize::try_from(seats_raw).unwrap_or(DEFAULT_THREAT_POD_SEATS);
    if !(2..=6).contains(&seats) {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'seats' must be within 2..=6 (got {seats})"
        )));
    }
    let seed = opt_u64(map, "seed", DEFAULT_TOURNAMENT_SEED)?;

    let (all_archetypes_valid, archetype_summaries) = validate_all_archetypes(seed);
    let pod = build_representative_pod(seats);
    let evaluator = PlayerId(1);
    let threat_report =
        evaluate_multiplayer_threats(evaluator, DeckArchetype::CedhMidrangeValue, &pod);

    let goad_decision = choose_multiplayer_action(
        evaluator,
        DeckArchetype::VoltronCommanderDamage,
        &pod,
        LegalActionFlags::ATTACK | LegalActionFlags::PASS_PRIORITY,
        seed,
    );
    let interaction_decision = choose_multiplayer_action(
        evaluator,
        DeckArchetype::CedhMidrangeValue,
        &pod,
        LegalActionFlags::ATTACK
            | LegalActionFlags::HOLD_INTERACTION
            | LegalActionFlags::PASS_PRIORITY,
        seed,
    );

    let goad_respected = if seats >= 3 {
        !threat_report.goad_forced_non_source_targets.is_empty()
            && !threat_report
                .goad_forced_non_source_targets
                .contains(&PlayerId(2))
            && goad_decision.choice == BotActionChoice::AttackTarget
            && goad_decision.target_player != Some(PlayerId(2))
    } else {
        true
    };
    let combo_hold_verified = if seats >= 3 {
        interaction_decision.choice == BotActionChoice::HoldInteraction
            && interaction_decision.target_player == Some(PlayerId(3))
    } else {
        true
    };
    let ranked_sorted = threat_report
        .ranked_targets
        .windows(2)
        .all(|w| w[0].score >= w[1].score);
    let evaluator_excluded = threat_report
        .ranked_targets
        .iter()
        .all(|t| t.target != evaluator);
    let passed = all_archetypes_valid
        && goad_respected
        && combo_hold_verified
        && ranked_sorted
        && evaluator_excluded
        && threat_report.ranked_targets.len() == seats - 1;

    Ok(json!({
        "passed": passed,
        "seats": seats,
        "seed": seed,
        "archetype_count": archetype_summaries.len(),
        "all_archetypes_valid": all_archetypes_valid,
        "archetypes": archetype_summaries,
        "threat_report": threat_report,
        "goad_decision": goad_decision,
        "interaction_decision": interaction_decision,
        "goad_respected": goad_respected,
        "combo_hold_verified": combo_hold_verified,
    }))
}

pub(super) fn handle_run_swiss_tournament(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let players_raw = opt_u64(map, "players", DEFAULT_SWISS_PLAYERS as u64)?;
    let player_count = usize::try_from(players_raw).unwrap_or(DEFAULT_SWISS_PLAYERS);
    let rounds_raw = opt_u64(map, "rounds", DEFAULT_SWISS_ROUNDS as u64)?;
    let rounds = usize::try_from(rounds_raw).unwrap_or(DEFAULT_SWISS_ROUNDS);
    let format_raw = opt_str(map, "format")?.unwrap_or("cedh");
    let format = parse_swiss_format(format_raw)?;
    let seed = opt_u64(map, "seed", DEFAULT_TOURNAMENT_SEED)?;

    let cfg = SwissTournamentConfig {
        player_count,
        rounds,
        format,
        seed,
    };
    let report = run_swiss_tournament(&cfg)?;

    Ok(json!({
        "format": report.format,
        "rounds_completed": report.rounds_completed,
        "total_matches": report.total_matches,
        "standings": report.standings,
        "champion_id": report.champion_id,
        "invariant_violations": report.invariant_violations,
        "passed": report.passed,
        "tournament_hash": report.tournament_hash,
        "tournament_hash_hex": format!("{:016x}", report.tournament_hash),
    }))
}

pub(super) fn run_tournament_scenarios_ci_check() -> (bool, String) {
    let report = run_all_tournament_scenarios(None);
    let ok = report.passed
        && report.total == EXPECTED_TOURNAMENT_SCENARIO_COUNT
        && report.passed_count == EXPECTED_TOURNAMENT_SCENARIO_COUNT
        && report.failed_count == 0
        && report.by_category.len() == ScenarioCategory::ALL.len();
    let detail = format!(
        "passed={}/{}, failed={}, categories={}, suite_hash={:016x}",
        report.passed_count,
        report.total,
        report.failed_count,
        report.by_category.len(),
        report.suite_hash,
    );
    (ok, detail)
}

pub(super) fn run_multiplayer_bot_threat_ci_check() -> (bool, String) {
    let (archetypes_ok, summaries) = validate_all_archetypes(DEFAULT_TOURNAMENT_SEED);
    let mut goad_ok = true;
    let mut combo_hold_ok = true;
    let mut ranking_ok = true;

    for seats in [4usize, 6usize] {
        let pod = build_representative_pod(seats);
        let evaluator = PlayerId(1);
        let report =
            evaluate_multiplayer_threats(evaluator, DeckArchetype::CedhMidrangeValue, &pod);
        let sorted = report
            .ranked_targets
            .windows(2)
            .all(|w| w[0].score >= w[1].score);
        let excluded = report.ranked_targets.iter().all(|t| t.target != evaluator);
        if !sorted || !excluded || report.ranked_targets.len() != seats - 1 {
            ranking_ok = false;
        }

        let goad_decision = choose_multiplayer_action(
            evaluator,
            DeckArchetype::VoltronCommanderDamage,
            &pod,
            LegalActionFlags::ATTACK | LegalActionFlags::PASS_PRIORITY,
            DEFAULT_TOURNAMENT_SEED,
        );
        if report.goad_forced_non_source_targets.is_empty()
            || report.goad_forced_non_source_targets.contains(&PlayerId(2))
            || goad_decision.choice != BotActionChoice::AttackTarget
            || goad_decision.target_player == Some(PlayerId(2))
        {
            goad_ok = false;
        }

        let hold_decision = choose_multiplayer_action(
            evaluator,
            DeckArchetype::CedhMidrangeValue,
            &pod,
            LegalActionFlags::ATTACK
                | LegalActionFlags::HOLD_INTERACTION
                | LegalActionFlags::PASS_PRIORITY,
            DEFAULT_TOURNAMENT_SEED,
        );
        if hold_decision.choice != BotActionChoice::HoldInteraction
            || hold_decision.target_player != Some(PlayerId(3))
        {
            combo_hold_ok = false;
        }
    }

    let ok = archetypes_ok && ranking_ok && goad_ok && combo_hold_ok;
    let detail = format!(
        "archetypes={}/{EXPECTED_ARCHETYPE_COUNT}, archetypes_valid={archetypes_ok}, ranking_4p_6p={ranking_ok}, goad_compliant={goad_ok}, combo_hold={combo_hold_ok}",
        summaries.len(),
    );
    (ok, detail)
}

pub(super) fn run_multi_format_tournament_corpus_ci_check() -> (bool, String) {
    let corpus = run_tournament_corpus(&TournamentCorpusConfig {
        games_per_format: CI_TOURNAMENT_GAMES_PER_FORMAT,
        base_seed: DEFAULT_TOURNAMENT_SEED,
        max_turns_per_game: DEFAULT_TOURNAMENT_MAX_TURNS,
    });
    let expected_games = EXPECTED_TOURNAMENT_FORMAT_COUNT * CI_TOURNAMENT_GAMES_PER_FORMAT;
    let corpus_ok = corpus.passed
        && corpus.formats_tested == EXPECTED_TOURNAMENT_FORMAT_COUNT
        && corpus.total_games == expected_games
        && corpus.total_violations == 0;

    let swiss_res = run_swiss_tournament(&SwissTournamentConfig {
        player_count: DEFAULT_SWISS_PLAYERS,
        rounds: DEFAULT_SWISS_ROUNDS,
        format: TournamentFormat::CompetitiveEdh4p,
        seed: DEFAULT_TOURNAMENT_SEED,
    });
    match swiss_res {
        Ok(swiss) => {
            let swiss_ok = swiss.passed
                && swiss.rounds_completed == DEFAULT_SWISS_ROUNDS
                && swiss.invariant_violations.is_empty()
                && swiss.champion_id.is_some();
            let ok = corpus_ok && swiss_ok;
            let detail = format!(
                "games={}/{expected_games}, formats={}, violations={}, corpus_hash={:016x}, swiss_passed={swiss_ok}, swiss_matches={}, swiss_hash={:016x}",
                corpus.total_games,
                corpus.formats_tested,
                corpus.total_violations,
                corpus.corpus_hash,
                swiss.total_matches,
                swiss.tournament_hash,
            );
            (ok, detail)
        }
        Err(err) => (false, format!("swiss tournament error: {err}")),
    }
}

pub(super) const DEFAULT_DECK_MULLIGAN_SEED: u64 = 1337;
pub(super) const DEFAULT_INTERACTIVE_MATCH_SEED: u64 = 42;
pub(super) const DEFAULT_STRESS_TOKEN_COUNT: usize = 1024;
pub(super) const DEFAULT_STRESS_TRIGGER_COUNT: usize = 40;
pub(super) const EXPECTED_PARITY_AXES_COUNT: usize = 6;

pub(super) const SAMPLE_STANDARD_DECKLIST: &str = "\
# Built-in Standard 60 + 15 sideboard sample
Deck
40 Mountain
20 Plains

Sideboard
15 Plains
";

pub(super) const SAMPLE_COMMANDER_DECKLIST: &str = "\
# Built-in Commander 100 sample
Commander
1 Astral Guide (EF) 1

Deck
99 Plains
";

pub(super) fn parse_deck_format_arg(raw: &str) -> Result<DeckFormat, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "standard" | "standard60" | "standard-60" => Ok(DeckFormat::Standard60),
        "commander" | "commander100" | "commander-100" | "edh" => Ok(DeckFormat::Commander100),
        "limited" | "limited40" | "limited-40" => Ok(DeckFormat::Limited40),
        "bo1" | "bo1-wishboard" | "wishboard" => Ok(DeckFormat::Bo1Wishboard),
        "hsr" | "hsr-story-duel" | "story" => Ok(DeckFormat::HsrStoryDuel),
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid format '{other}' (expected standard, commander, limited, bo1-wishboard, or hsr-story-duel)"
        ))),
    }
}

pub(super) fn parse_clarity_mode_arg(raw: &str) -> Result<TacticalClarityMode, EngineMcpError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cinematic_3d" | "cinematic-3d" | "cinematic" => Ok(TacticalClarityMode::Cinematic3d),
        "combat_focus_3d" | "combat-focus-3d" | "combat" => Ok(TacticalClarityMode::CombatFocus3d),
        "tactical_flat_overlay" | "tactical-flat-overlay" | "tactical" | "flat" => {
            Ok(TacticalClarityMode::TacticalFlatOverlay)
        }
        other => Err(EngineMcpError::InvalidParams(format!(
            "invalid clarity_mode '{other}' (expected cinematic_3d, combat_focus_3d, or tactical_flat_overlay)"
        ))),
    }
}

pub(super) fn build_deckbuilder_sample_catalog() -> CardCatalogSnapshot {
    let mut cards = vec![
        CatalogCardEntry {
            id: CardDefId::new("cmd-guide"),
            name: "Astral Guide".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: ColorIdentity::from_color(Color::White),
            colors: ColorIdentity::from_color(Color::White),
            mana_value: 3,
            color_pips: BTreeMap::from([(Color::White, 1)]),
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature \u{2014} Guide".to_owned(),
            oracle_text: "Guide the table.".to_owned(),
            path_tag: Some("Harmony".to_owned()),
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        },
        CatalogCardEntry {
            id: CardDefId::new("bolt"),
            name: "Lightning Bolt".to_owned(),
            set_code: "STA".to_owned(),
            collector_number: Some("42".to_owned()),
            color_identity: ColorIdentity::from_color(Color::Red),
            colors: ColorIdentity::from_color(Color::Red),
            mana_value: 1,
            color_pips: BTreeMap::from([(Color::Red, 1)]),
            rarity: Rarity::Uncommon,
            type_line: "Instant".to_owned(),
            oracle_text: "Deal 3 damage to any target.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("plains"),
            name: "Plains".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("2".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Plains".to_owned(),
            oracle_text: "Add W.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("mountain"),
            name: "Mountain".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("3".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Mountain".to_owned(),
            oracle_text: "Add R.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("island"),
            name: "Island".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("4".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Island".to_owned(),
            oracle_text: "Add U.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("swamp"),
            name: "Swamp".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("5".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Swamp".to_owned(),
            oracle_text: "Add B.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("forest"),
            name: "Forest".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("6".to_owned()),
            color_identity: ColorIdentity::EMPTY,
            colors: ColorIdentity::EMPTY,
            mana_value: 0,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Common,
            type_line: "Basic Land \u{2014} Forest".to_owned(),
            oracle_text: "Add G.".to_owned(),
            path_tag: None,
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
    ];
    let hsr = CardCatalogSnapshot::from_hsr_catalog();
    cards.extend(hsr.cards().iter().cloned());
    CardCatalogSnapshot::new(cards)
}

pub(super) fn expand_mainboard_names(deck: &DeckList) -> Vec<String> {
    let mut out = Vec::new();
    for entry in &deck.deck {
        for _ in 0..entry.quantity {
            out.push(entry.name.clone());
        }
    }
    out
}
