#![forbid(unsafe_code)]
//! Clean-room offline-first local card-art cache CLI (`ef_art_cache`).
//!
//! Subcommands:
//! - `status`: inspect cache manifest, counts by `ArtOrigin`, bytes, and missing/corrupt files.
//! - `plan`: build a deterministic offline missing-art import/fetch plan with `>= 100 ms` pacing.
//! - `import-dir <dir>`: offline import of user-supplied images with SHA-256 & safety checks.
//! - `fetch`: fail-closed offline-by-default; refuses network activity without `--confirm-network`
//!   and allowlists `https://api.scryfall.com/cards/` and `https://cards.scryfall.io/` only.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use ef_card_art_audio_pipeline::{
    ArtHydrationSource, ArtOrigin, CardArtCacheEntry, CardArtCacheKey, CardArtDatabaseCache,
    CardArtResolution, MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS, normalize_card_name, sha256_hex,
};
use serde::{Deserialize, Serialize};

const DEFAULT_CACHE_DIR: &str = "card_art_cache";
const DEFAULT_MANIFEST_NAME: &str = "card_art_cache.json";
const DEFAULT_URL_TEMPLATE: &str = "https://api.scryfall.com/cards/{set_code}/{collector_number}?format=image&version={resolution}";
const ALLOWED_FETCH_PREFIXES: [&str; 2] = [
    "https://api.scryfall.com/cards/",
    "https://cards.scryfall.io/",
];
const USER_AGENT_HEADER: &str = "ElysianFields-CardArtCache/0.1";
const ALLOWED_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

fn is_allowlisted_fetch_url(url: &str) -> bool {
    ALLOWED_FETCH_PREFIXES
        .iter()
        .any(|prefix| url.starts_with(prefix))
}

#[derive(Debug, Clone, Deserialize)]
struct CardSpecInput {
    card_name: String,
    #[serde(default = "default_set_code")]
    set_code: String,
    #[serde(default = "default_collector_number")]
    collector_number: String,
    #[serde(default)]
    face_idx: u8,
    #[serde(default)]
    resolution: Option<CardArtResolution>,
    #[serde(default)]
    source_url: Option<String>,
}

fn default_set_code() -> String {
    "local".to_owned()
}

fn default_collector_number() -> String {
    "001".to_owned()
}

#[derive(Debug, Clone, Serialize)]
struct StatusReport {
    manifest_path: String,
    manifest_exists: bool,
    total_entries: usize,
    by_origin: BTreeMap<String, usize>,
    total_bytes: u64,
    missing_on_disk: usize,
    corrupt_entries: usize,
    missing_keys: Vec<String>,
    corrupt_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ImportReport {
    source_dir: String,
    cache_dir: String,
    manifest_path: String,
    origin: String,
    resolution: String,
    imported_count: usize,
    total_bytes: u64,
    imported_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct PlanCliOutput {
    missing_count: usize,
    estimated_bytes: u64,
    rate_limit_ms: u64,
    estimated_min_duration_ms: u64,
    zero_runtime_http: bool,
    items: Vec<PlanCliItem>,
}

#[derive(Debug, Clone, Serialize)]
struct PlanCliItem {
    storage_key: String,
    source_locator: String,
    target_relative_path: String,
    estimated_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
struct FetchReport {
    fetched_count: usize,
    skipped_verified: usize,
    total_bytes: u64,
    rate_limit_ms: u64,
    manifest_path: String,
    fetched_keys: Vec<String>,
}

fn print_usage() {
    println!(
        "ef_art_cache - offline-first clean-room local card-art cache CLI\n\
         \n\
         USAGE:\n\
           ef_art_cache status [--cache-dir <DIR>] [--manifest <PATH>] [--json]\n\
           ef_art_cache plan --cards <PATH> [--cache-dir <DIR>] [--manifest <PATH>]\n\
                             [--resolution <small|normal|large|art_crop>]\n\
                             [--url-template <URL>] [--rate-limit-ms <MS>] [--json]\n\
           ef_art_cache import-dir <DIR> [--cache-dir <DIR>] [--manifest <PATH>]\n\
                                   [--origin <reference_downloaded|hsr_ai_generated|custom_player_pack|procedural_fallback>]\n\
                                   [--resolution <small|normal|large|art_crop>] [--json]\n\
           ef_art_cache fetch --cards <PATH> [--cache-dir <DIR>] [--manifest <PATH>]\n\
                              [--resolution <small|normal|large|art_crop>]\n\
                              [--url-template <URL>] [--rate-limit-ms <MS>]\n\
                              [--confirm-network] [--json]\n"
    );
}

fn parse_resolution(raw: &str) -> Result<CardArtResolution, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "small" => Ok(CardArtResolution::Small),
        "normal" => Ok(CardArtResolution::Normal),
        "large" => Ok(CardArtResolution::Large),
        "art_crop" => Ok(CardArtResolution::ArtCrop),
        other => Err(format!(
            "invalid resolution '{other}' (expected small|normal|large|art_crop)"
        )),
    }
}

fn parse_origin(raw: &str) -> Result<ArtOrigin, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "reference_downloaded" => Ok(ArtOrigin::ReferenceDownloaded),
        "hsr_ai_generated" => Ok(ArtOrigin::HsrAiGenerated),
        "custom_player_pack" => Ok(ArtOrigin::CustomPlayerPack),
        "procedural_fallback" => Ok(ArtOrigin::ProceduralFallback),
        other => Err(format!(
            "invalid origin '{other}' (expected reference_downloaded|hsr_ai_generated|custom_player_pack|procedural_fallback)"
        )),
    }
}

fn has_parent_traversal(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::ParentDir))
}

fn resolve_manifest_path(cache_dir: &Path, explicit: Option<&Path>) -> PathBuf {
    explicit
        .map(Path::to_path_buf)
        .unwrap_or_else(|| cache_dir.join(DEFAULT_MANIFEST_NAME))
}

fn load_cache_optional(manifest_path: &Path) -> Result<(CardArtDatabaseCache, bool), String> {
    if !manifest_path.exists() {
        return Ok((CardArtDatabaseCache::new(), false));
    }
    let raw = fs::read_to_string(manifest_path).map_err(|err| {
        format!(
            "failed to read manifest '{}': {err}",
            manifest_path.display()
        )
    })?;
    let cache = CardArtDatabaseCache::from_json_str(&raw)
        .map_err(|err| format!("invalid manifest '{}': {err}", manifest_path.display()))?;
    Ok((cache, true))
}

fn save_cache(cache: &CardArtDatabaseCache, manifest_path: &Path) -> Result<(), String> {
    if let Some(parent) = manifest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create dir '{}': {err}", parent.display()))?;
    }
    let json = cache
        .to_json_pretty()
        .map_err(|err| format!("failed to serialize cache manifest: {err}"))?;
    fs::write(manifest_path, json).map_err(|err| {
        format!(
            "failed to write manifest '{}': {err}",
            manifest_path.display()
        )
    })
}

fn load_card_specs(
    path: &Path,
    default_res: CardArtResolution,
) -> Result<(Vec<CardArtCacheKey>, BTreeMap<String, String>), String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("failed to read cards file '{}': {err}", path.display()))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok((Vec::new(), BTreeMap::new()));
    }
    if trimmed.starts_with('[') {
        let specs: Vec<CardSpecInput> = serde_json::from_str(trimmed)
            .map_err(|err| format!("failed to parse card manifest JSON: {err}"))?;
        let mut keys = Vec::with_capacity(specs.len());
        let mut source_urls = BTreeMap::new();
        for spec in specs {
            if spec.card_name.trim().is_empty() {
                return Err("card_name must not be empty".to_owned());
            }
            let key = CardArtCacheKey::new(
                &spec.card_name,
                &spec.set_code,
                &spec.collector_number,
                spec.face_idx,
                spec.resolution.unwrap_or(default_res),
            );
            if let Some(url) = spec.source_url {
                let url = url.trim().to_owned();
                if !is_allowlisted_fetch_url(&url) {
                    return Err(format!(
                        "source_url '{url}' rejected for '{}': only allowlisted Scryfall HTTPS endpoints are permitted",
                        key.to_storage_key()
                    ));
                }
                let _ = source_urls.insert(key.to_storage_key(), url);
            }
            keys.push(key);
        }
        return Ok((keys, source_urls));
    }

    let mut keys = Vec::new();
    for (idx, line) in trimmed.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let (card_name, set_code, collector) = match parts.as_slice() {
            [name] => (*name, "local", format!("{:03}", idx + 1)),
            [name, set, col] => (*name, *set, (*col).to_owned()),
            _ => {
                return Err(format!(
                    "invalid card list entry at line {}: expected 'name' or 'name|set|collector'",
                    idx + 1
                ));
            }
        };
        keys.push(CardArtCacheKey::new(
            card_name,
            set_code,
            &collector,
            0,
            default_res,
        ));
    }
    Ok((keys, BTreeMap::new()))
}

fn sniff_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n']) {
        Some(("png", "image/png"))
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

fn rewrite_relative_extension(rel_path: &str, new_ext: &str) -> String {
    match rel_path.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => format!("{stem}.{new_ext}"),
        _ => format!("{rel_path}.{new_ext}"),
    }
}

fn validate_mime_and_ext(path: &Path) -> Result<(&'static str, &'static str), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .ok_or_else(|| format!("missing image file extension on '{}'", path.display()))?;
    if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(format!(
            "unsupported image extension '.{ext}' on '{}' (allowed: png, jpg, jpeg, webp)",
            path.display()
        ));
    }
    match ext.as_str() {
        "png" => Ok(("png", "image/png")),
        "webp" => Ok(("webp", "image/webp")),
        _ => Ok(("jpg", "image/jpeg")),
    }
}

fn derive_key_from_stem(
    stem: &str,
    index: usize,
    resolution: CardArtResolution,
) -> CardArtCacheKey {
    let parts: Vec<&str> = stem.split("__").collect();
    if parts.len() == 4
        && let Ok(face_idx) = parts[2].trim_start_matches('f').parse::<u8>()
    {
        return CardArtCacheKey::new(parts[3], parts[0], parts[1], face_idx, resolution);
    }
    let clean = normalize_card_name(stem);
    let name = if clean.is_empty() {
        format!("card {}", index + 1)
    } else {
        clean
    };
    CardArtCacheKey::new(&name, "local", &format!("{:03}", index + 1), 0, resolution)
}

fn take_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn cmd_status(args: &mut impl Iterator<Item = String>) -> Result<ExitCode, String> {
    let mut cache_dir = PathBuf::from(DEFAULT_CACHE_DIR);
    let mut manifest_opt: Option<PathBuf> = None;
    let mut json_out = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cache-dir" => cache_dir = PathBuf::from(take_value(args, "--cache-dir")?),
            "--manifest" => manifest_opt = Some(PathBuf::from(take_value(args, "--manifest")?)),
            "--json" => json_out = true,
            other => return Err(format!("unknown status flag: {other}")),
        }
    }

    if has_parent_traversal(&cache_dir) {
        return Err("cache-dir must not contain '..' traversal segments".to_owned());
    }
    let manifest_path = resolve_manifest_path(&cache_dir, manifest_opt.as_deref());
    let (cache, exists) = load_cache_optional(&manifest_path)?;

    let mut by_origin: BTreeMap<String, usize> = BTreeMap::new();
    for origin in [
        ArtOrigin::HsrAiGenerated,
        ArtOrigin::ReferenceDownloaded,
        ArtOrigin::CustomPlayerPack,
        ArtOrigin::ProceduralFallback,
    ] {
        let _ = by_origin.insert(origin.as_str().to_owned(), 0);
    }

    let mut total_bytes: u64 = 0;
    let mut missing_keys = Vec::new();
    let mut corrupt_keys = Vec::new();

    for (key, entry) in &cache.entries {
        *by_origin
            .entry(entry.origin.as_str().to_owned())
            .or_insert(0) += 1;
        total_bytes = total_bytes.saturating_add(entry.byte_len);

        if exists {
            let disk_path = cache_dir.join(&entry.relative_path);
            match fs::read(&disk_path) {
                Ok(bytes) => {
                    if sha256_hex(&bytes) != entry.sha256 {
                        corrupt_keys.push(key.clone());
                    }
                }
                Err(_) => missing_keys.push(key.clone()),
            }
        }
    }

    let report = StatusReport {
        manifest_path: manifest_path.display().to_string(),
        manifest_exists: exists,
        total_entries: cache.entries.len(),
        by_origin,
        total_bytes,
        missing_on_disk: missing_keys.len(),
        corrupt_entries: corrupt_keys.len(),
        missing_keys,
        corrupt_keys,
    };

    if json_out {
        let rendered = serde_json::to_string_pretty(&report)
            .map_err(|err| format!("JSON encode failed: {err}"))?;
        println!("{rendered}");
    } else {
        println!(
            "manifest={} exists={} total_entries={} total_bytes={} missing={} corrupt={}",
            report.manifest_path,
            report.manifest_exists,
            report.total_entries,
            report.total_bytes,
            report.missing_on_disk,
            report.corrupt_entries
        );
        for (origin, count) in &report.by_origin {
            println!("  {origin}={count}");
        }
    }

    if report.corrupt_entries > 0 {
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn cmd_plan(args: &mut impl Iterator<Item = String>) -> Result<ExitCode, String> {
    let mut cards_path: Option<PathBuf> = None;
    let mut cache_dir = PathBuf::from(DEFAULT_CACHE_DIR);
    let mut manifest_opt: Option<PathBuf> = None;
    let mut resolution = CardArtResolution::Normal;
    let mut url_template = DEFAULT_URL_TEMPLATE.to_owned();
    let mut rate_limit_ms = MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS;
    let mut json_out = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cards" => cards_path = Some(PathBuf::from(take_value(args, "--cards")?)),
            "--cache-dir" => cache_dir = PathBuf::from(take_value(args, "--cache-dir")?),
            "--manifest" => manifest_opt = Some(PathBuf::from(take_value(args, "--manifest")?)),
            "--resolution" => resolution = parse_resolution(&take_value(args, "--resolution")?)?,
            "--url-template" => url_template = take_value(args, "--url-template")?,
            "--rate-limit-ms" => {
                let raw = take_value(args, "--rate-limit-ms")?;
                rate_limit_ms = raw
                    .parse::<u64>()
                    .map_err(|err| format!("invalid --rate-limit-ms '{raw}': {err}"))?;
            }
            "--json" => json_out = true,
            other => return Err(format!("unknown plan flag: {other}")),
        }
    }

    let cards = cards_path.ok_or_else(|| "plan requires --cards <PATH>".to_owned())?;
    if has_parent_traversal(&cache_dir) {
        return Err("cache-dir must not contain '..' traversal segments".to_owned());
    }
    let manifest_path = resolve_manifest_path(&cache_dir, manifest_opt.as_deref());
    let (cache, _) = load_cache_optional(&manifest_path)?;
    let (required_keys, source_urls) = load_card_specs(&cards, resolution)?;
    let missing = cache.missing_art_queue(&required_keys);
    let plan = cache.build_resumable_download_plan(
        &missing,
        ArtHydrationSource::RemoteBulkTemplate { url_template },
        rate_limit_ms,
    );

    let mut estimated_bytes: u64 = 0;
    let mut items = Vec::with_capacity(plan.items.len());
    for item in plan.items {
        let source_locator = source_urls
            .get(&item.storage_key)
            .cloned()
            .unwrap_or(item.source_locator);
        let est = item.key.resolution.estimated_atlas_bytes_per_card();
        estimated_bytes = estimated_bytes.saturating_add(est);
        items.push(PlanCliItem {
            storage_key: item.storage_key,
            source_locator,
            target_relative_path: item.target_relative_path,
            estimated_bytes: est,
        });
    }

    let output = PlanCliOutput {
        missing_count: items.len(),
        estimated_bytes,
        rate_limit_ms: plan.rate_limit_ms,
        estimated_min_duration_ms: plan.estimated_min_duration_ms,
        zero_runtime_http: plan.zero_runtime_http,
        items,
    };

    if json_out {
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|err| format!("JSON encode failed: {err}"))?;
        println!("{rendered}");
    } else {
        println!(
            "missing={} estimated_bytes={} rate_limit_ms={} min_duration_ms={} zero_runtime_http={}",
            output.missing_count,
            output.estimated_bytes,
            output.rate_limit_ms,
            output.estimated_min_duration_ms,
            output.zero_runtime_http
        );
        for item in &output.items {
            println!("  {} -> {}", item.storage_key, item.target_relative_path);
        }
    }

    Ok(ExitCode::SUCCESS)
}

fn cmd_import_dir(args: &mut impl Iterator<Item = String>) -> Result<ExitCode, String> {
    let mut source_dir: Option<PathBuf> = None;
    let mut cache_dir = PathBuf::from(DEFAULT_CACHE_DIR);
    let mut manifest_opt: Option<PathBuf> = None;
    let mut origin = ArtOrigin::CustomPlayerPack;
    let mut resolution = CardArtResolution::Normal;
    let mut json_out = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cache-dir" => cache_dir = PathBuf::from(take_value(args, "--cache-dir")?),
            "--manifest" => manifest_opt = Some(PathBuf::from(take_value(args, "--manifest")?)),
            "--origin" => origin = parse_origin(&take_value(args, "--origin")?)?,
            "--resolution" => resolution = parse_resolution(&take_value(args, "--resolution")?)?,
            "--json" => json_out = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown import-dir flag: {flag}"));
            }
            positional => {
                if source_dir.is_some() {
                    return Err(format!(
                        "unexpected extra positional argument: {positional}"
                    ));
                }
                source_dir = Some(PathBuf::from(positional));
            }
        }
    }

    let src_dir = source_dir.ok_or_else(|| "import-dir requires <DIR>".to_owned())?;
    if has_parent_traversal(&src_dir) {
        return Err(format!(
            "rejected source directory '{}' containing parent traversal '..'",
            src_dir.display()
        ));
    }
    if has_parent_traversal(&cache_dir) {
        return Err("cache-dir must not contain '..' traversal segments".to_owned());
    }

    let dir_meta = fs::symlink_metadata(&src_dir)
        .map_err(|err| format!("failed to stat '{}': {err}", src_dir.display()))?;
    if dir_meta.file_type().is_symlink() {
        return Err(format!(
            "rejected symlink source directory '{}'",
            src_dir.display()
        ));
    }
    if !dir_meta.is_dir() {
        return Err(format!(
            "source path '{}' is not a directory",
            src_dir.display()
        ));
    }

    let manifest_path = resolve_manifest_path(&cache_dir, manifest_opt.as_deref());
    let (mut cache, _) = load_cache_optional(&manifest_path)?;

    let mut entries: Vec<PathBuf> = Vec::new();
    for entry_res in fs::read_dir(&src_dir)
        .map_err(|err| format!("failed to read '{}': {err}", src_dir.display()))?
    {
        let entry = entry_res.map_err(|err| format!("directory entry error: {err}"))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|err| format!("failed to stat '{}': {err}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("rejected symlink file '{}'", path.display()));
        }
        if meta.is_file() {
            entries.push(path);
        }
    }
    entries.sort();

    let mut imported_keys = Vec::new();
    let mut total_bytes: u64 = 0;

    for (idx, path) in entries.into_iter().enumerate() {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("non-UTF8 filename rejected: '{}'", path.display()))?;
        if !file_name.is_ascii()
            || file_name.contains(['/', '\\', '\0'])
            || file_name.contains("..")
        {
            return Err(format!("unsafe filename rejected: '{file_name}'"));
        }

        let (ext, mime_type) = validate_mime_and_ext(&path)?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("invalid file stem on '{file_name}'"))?;
        let key = derive_key_from_stem(stem, idx, resolution);

        let bytes =
            fs::read(&path).map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
        let digest = sha256_hex(&bytes);
        let rel_path = format!(
            "images/{}/{}/{}_f{}.{}",
            key.resolution.as_str(),
            key.set_code,
            key.collector_number,
            key.face_idx,
            ext
        );
        let dest = cache_dir.join(&rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
        }
        fs::write(&dest, &bytes)
            .map_err(|err| format!("failed to write '{}': {err}", dest.display()))?;

        let cache_entry = CardArtCacheEntry {
            key: key.clone(),
            origin,
            sha256: digest,
            byte_len: bytes.len() as u64,
            relative_path: rel_path,
            mime_type: mime_type.to_owned(),
            verified: false,
            composition_notes: None,
        };
        let storage_key = cache
            .insert(cache_entry)
            .map_err(|err| format!("cache insert failed for '{file_name}': {err}"))?;
        let _ = cache
            .verify_entry_bytes(&key, &bytes)
            .map_err(|err| format!("SHA-256 verification failed for '{file_name}': {err}"))?;

        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        imported_keys.push(storage_key);
    }

    save_cache(&cache, &manifest_path)?;

    let report = ImportReport {
        source_dir: src_dir.display().to_string(),
        cache_dir: cache_dir.display().to_string(),
        manifest_path: manifest_path.display().to_string(),
        origin: origin.as_str().to_owned(),
        resolution: resolution.as_str().to_owned(),
        imported_count: imported_keys.len(),
        total_bytes,
        imported_keys,
    };

    if json_out {
        let rendered = serde_json::to_string_pretty(&report)
            .map_err(|err| format!("JSON encode failed: {err}"))?;
        println!("{rendered}");
    } else {
        println!(
            "imported={} total_bytes={} origin={} manifest={}",
            report.imported_count, report.total_bytes, report.origin, report.manifest_path
        );
    }

    Ok(ExitCode::SUCCESS)
}

fn cmd_fetch(args: &mut impl Iterator<Item = String>) -> Result<ExitCode, String> {
    let mut cards_path: Option<PathBuf> = None;
    let mut cache_dir = PathBuf::from(DEFAULT_CACHE_DIR);
    let mut manifest_opt: Option<PathBuf> = None;
    let mut resolution = CardArtResolution::Normal;
    let mut url_template = DEFAULT_URL_TEMPLATE.to_owned();
    let mut rate_limit_ms = MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS;
    let mut confirm_network = false;
    let mut json_out = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cards" => cards_path = Some(PathBuf::from(take_value(args, "--cards")?)),
            "--cache-dir" => cache_dir = PathBuf::from(take_value(args, "--cache-dir")?),
            "--manifest" => manifest_opt = Some(PathBuf::from(take_value(args, "--manifest")?)),
            "--resolution" => resolution = parse_resolution(&take_value(args, "--resolution")?)?,
            "--url-template" => url_template = take_value(args, "--url-template")?,
            "--rate-limit-ms" => {
                let raw = take_value(args, "--rate-limit-ms")?;
                rate_limit_ms = raw
                    .parse::<u64>()
                    .map_err(|err| format!("invalid --rate-limit-ms '{raw}': {err}"))?;
            }
            "--confirm-network" => confirm_network = true,
            "--json" => json_out = true,
            other => return Err(format!("unknown fetch flag: {other}")),
        }
    }

    if !confirm_network {
        eprintln!(
            "error: offline-by-default gate refused network fetch; re-run with --confirm-network to opt in (allowlisted hosts: {}, {}; rate limit >= {MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS} ms)",
            ALLOWED_FETCH_PREFIXES[0], ALLOWED_FETCH_PREFIXES[1]
        );
        return Ok(ExitCode::from(2));
    }

    if !is_allowlisted_fetch_url(&url_template) {
        return Err(format!(
            "url-template '{url_template}' rejected: only allowlisted Scryfall HTTPS prefixes ({}, {}) are permitted",
            ALLOWED_FETCH_PREFIXES[0], ALLOWED_FETCH_PREFIXES[1]
        ));
    }
    if has_parent_traversal(&cache_dir) {
        return Err("cache-dir must not contain '..' traversal segments".to_owned());
    }
    let cards = cards_path.ok_or_else(|| "fetch requires --cards <PATH>".to_owned())?;
    let manifest_path = resolve_manifest_path(&cache_dir, manifest_opt.as_deref());
    let (mut cache, _) = load_cache_optional(&manifest_path)?;
    let (required_keys, source_urls) = load_card_specs(&cards, resolution)?;
    let missing = cache.missing_art_queue(&required_keys);
    let skipped_verified = required_keys.len().saturating_sub(missing.len());

    let plan = cache.build_resumable_download_plan(
        &missing,
        ArtHydrationSource::RemoteBulkTemplate { url_template },
        rate_limit_ms,
    );

    let mut fetched_keys = Vec::new();
    let mut total_bytes: u64 = 0;

    for (idx, item) in plan.items.iter().enumerate() {
        let resolved_url = source_urls
            .get(&item.storage_key)
            .map(String::as_str)
            .unwrap_or(item.source_locator.as_str());
        if !is_allowlisted_fetch_url(resolved_url) {
            return Err(format!(
                "expanded URL '{resolved_url}' rejected: outside allowlist"
            ));
        }
        if idx > 0 {
            thread::sleep(Duration::from_millis(plan.rate_limit_ms));
        }

        let rel_path = item.target_relative_path.clone();
        let dest = cache_dir.join(&rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
        }
        let tmp_dest = cache_dir.join(format!("{rel_path}.part"));

        let status = Command::new("curl")
            .args([
                "-fsSL",
                "--max-time",
                "30",
                "-A",
                USER_AGENT_HEADER,
                "-H",
                "Accept: image/*",
                "--output",
            ])
            .arg(&tmp_dest)
            .arg(resolved_url)
            .status()
            .map_err(|err| format!("failed to invoke curl: {err}"))?;
        if !status.success() {
            let _ = fs::remove_file(&tmp_dest);
            return Err(format!(
                "fetch failed for '{}' (exit status {:?})",
                item.storage_key,
                status.code()
            ));
        }

        let bytes = fs::read(&tmp_dest)
            .map_err(|err| format!("failed to read downloaded '{}': {err}", tmp_dest.display()))?;
        let Some((real_ext, real_mime)) = sniff_image_format(&bytes) else {
            let _ = fs::remove_file(&tmp_dest);
            return Err(format!(
                "fetched payload for '{}' is not a recognized JPEG/PNG/WebP image",
                item.storage_key
            ));
        };
        let rel_path = rewrite_relative_extension(&rel_path, real_ext);
        let dest = cache_dir.join(&rel_path);
        let digest = sha256_hex(&bytes);
        fs::rename(&tmp_dest, &dest)
            .map_err(|err| format!("failed to finalize '{}': {err}", dest.display()))?;

        let entry = CardArtCacheEntry {
            key: item.key.clone(),
            origin: ArtOrigin::ReferenceDownloaded,
            sha256: digest,
            byte_len: bytes.len() as u64,
            relative_path: rel_path,
            mime_type: real_mime.to_owned(),
            verified: false,
            composition_notes: None,
        };
        let storage_key = cache
            .insert(entry)
            .map_err(|err| format!("cache insert failed: {err}"))?;
        let _ = cache
            .verify_entry_bytes(&item.key, &bytes)
            .map_err(|err| format!("SHA-256 verification failed: {err}"))?;

        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        fetched_keys.push(storage_key);
    }

    save_cache(&cache, &manifest_path)?;

    let report = FetchReport {
        fetched_count: fetched_keys.len(),
        skipped_verified,
        total_bytes,
        rate_limit_ms: plan.rate_limit_ms,
        manifest_path: manifest_path.display().to_string(),
        fetched_keys,
    };

    if json_out {
        let rendered = serde_json::to_string_pretty(&report)
            .map_err(|err| format!("JSON encode failed: {err}"))?;
        println!("{rendered}");
    } else {
        println!(
            "fetched={} skipped_verified={} total_bytes={} rate_limit_ms={} manifest={}",
            report.fetched_count,
            report.skipped_verified,
            report.total_bytes,
            report.rate_limit_ms,
            report.manifest_path
        );
    }

    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(subcommand) = args.next() else {
        print_usage();
        return ExitCode::from(2);
    };

    let result = match subcommand.as_str() {
        "status" => cmd_status(&mut args),
        "plan" => cmd_plan(&mut args),
        "import-dir" => cmd_import_dir(&mut args),
        "fetch" => cmd_fetch(&mut args),
        "help" | "--help" | "-h" => {
            print_usage();
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!(
            "unknown subcommand '{other}' (expected status|plan|import-dir|fetch)"
        )),
    };

    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{rewrite_relative_extension, sniff_image_format};

    #[test]
    fn sniff_image_format_detects_jpeg_png_webp_and_rejects_non_images() {
        assert_eq!(
            sniff_image_format(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(("jpg", "image/jpeg"))
        );
        assert_eq!(
            sniff_image_format(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', 0x00]),
            Some(("png", "image/png"))
        );
        assert_eq!(
            sniff_image_format(b"RIFF\x24\x00\x00\x00WEBPVP8 "),
            Some(("webp", "image/webp"))
        );
        assert_eq!(sniff_image_format(b""), None);
        assert_eq!(sniff_image_format(b"<!doctype html><html></html>"), None);
        assert_eq!(sniff_image_format(b"RIFF\x00\x00\x00\x00WAVEfmt "), None);
        assert_eq!(sniff_image_format(&[0xFF, 0xD8]), None);
    }

    #[test]
    fn rewrite_relative_extension_updates_extension_cleanly() {
        assert_eq!(
            rewrite_relative_extension("card_art_cache/art_crop/cmm/943_f0.png", "jpg"),
            "card_art_cache/art_crop/cmm/943_f0.jpg"
        );
        assert_eq!(
            rewrite_relative_extension("card_art_cache/normal/hbl/001_f0", "webp"),
            "card_art_cache/normal/hbl/001_f0.webp"
        );
    }
}
