//! Multi-wiki voice-over source descriptors, English voice filename filters,
//! deterministic MediaWiki URL builders, and fail-closed polite harvest guards.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{VoiceCatalogError, to_ascii_display};

/// Minimum polite delay enforced between consecutive MediaWiki/Fandom requests.
pub const MIN_POLITE_DELAY_MS: u64 = 400;

/// Default maximum number of voice clips planned per character.
pub const DEFAULT_MAX_PER_CHAR: usize = 64;

/// Hard upper bound for `max_per_char` to prevent runaway harvest plans.
pub const MAX_PER_CHAR_LIMIT: usize = 500;

/// Default User-Agent string emitted on polite harvest plans.
pub const DEFAULT_USER_AGENT: &str = "ef-wiki-voice-catalog/0.1 (offline-first; polite-rate-limit)";

/// Supported game wiki franchises for character voice-line cataloguing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WikiFranchise {
    /// Honkai: Star Rail (Fandom MediaWiki).
    HonkaiStarRail,
    /// Genshin Impact (Fandom MediaWiki).
    GenshinImpact,
    /// Zenless Zone Zero (Fandom MediaWiki).
    ZenlessZoneZero,
    /// Wuthering Waves (Fandom MediaWiki).
    WutheringWaves,
}

impl WikiFranchise {
    /// Deterministic ordered list of all supported franchises.
    pub const ALL: [Self; 4] = [
        Self::HonkaiStarRail,
        Self::GenshinImpact,
        Self::ZenlessZoneZero,
        Self::WutheringWaves,
    ];

    /// Short CLI/URL slug for the franchise.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::HonkaiStarRail => "hsr",
            Self::GenshinImpact => "gi",
            Self::ZenlessZoneZero => "zzz",
            Self::WutheringWaves => "wuwa",
        }
    }

    /// Human-readable pure-ASCII franchise name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::HonkaiStarRail => "Honkai: Star Rail",
            Self::GenshinImpact => "Genshin Impact",
            Self::ZenlessZoneZero => "Zenless Zone Zero",
            Self::WutheringWaves => "Wuthering Waves",
        }
    }

    /// Parses a short franchise slug (`hsr`, `gi`, `zzz`, `wuwa`).
    #[must_use]
    pub fn parse_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hsr" | "honkai-star-rail" | "honkai_star_rail" => Some(Self::HonkaiStarRail),
            "gi" | "genshin" | "genshin-impact" | "genshin_impact" => Some(Self::GenshinImpact),
            "zzz" | "zenless" | "zenless-zone-zero" | "zenless_zone_zero" => {
                Some(Self::ZenlessZoneZero)
            }
            "wuwa" | "wuthering-waves" | "wuthering_waves" => Some(Self::WutheringWaves),
            _ => None,
        }
    }
}

impl fmt::Display for WikiFranchise {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

/// Static descriptor for a MediaWiki/Fandom character voice-over endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiSourceDescriptor {
    /// Franchise identifier.
    pub franchise: WikiFranchise,
    /// Pure-ASCII display name.
    pub display_name: String,
    /// Canonical MediaWiki host.
    pub host: String,
    /// MediaWiki `api.php` endpoint URL.
    pub api_endpoint: String,
    /// Base wiki page URL prefix.
    pub wiki_page_base: String,
    /// Character voice-over page title templates containing `{character}`.
    pub voice_over_title_templates: Vec<String>,
    /// Case-insensitive prefixes identifying English voice-over files.
    pub english_audio_prefixes: Vec<String>,
    /// Case-insensitive tokens identifying explicit English markers.
    pub english_audio_markers: Vec<String>,
    /// Case-insensitive tokens excluding non-English voice files.
    pub excluded_non_en_tokens: Vec<String>,
    /// Case-insensitive tokens excluding SFX, music, and ambience assets.
    pub excluded_sfx_music_tokens: Vec<String>,
    /// Allowed audio file extensions (lowercase, without leading dot).
    pub allowed_extensions: Vec<String>,
    /// Attribution and licensing reminder for cloned reference audio.
    pub license_note: String,
}

fn common_non_en_tokens() -> Vec<String> {
    [
        "vo_ja_", "vo_jp_", "vo_zh_", "vo_cn_", "vo_ko_", "vo_kr_", "_ja_", "_jp_", "_zh_", "_cn_",
        "_ko_", "_kr_", "_ja.", "_jp.", "_zh.", "_cn.", "_ko.", "_kr.", "ja_", "zh_", "ko_",
        "japanese", "chinese", "korean",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn common_sfx_music_tokens() -> Vec<String> {
    [
        "sfx",
        "bgm",
        "ost",
        "music",
        "ambience",
        "ambient",
        "soundtrack",
        "foley",
        "ui_",
        "_ui",
        "footstep",
        "whoosh",
        "chime",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn common_allowed_extensions() -> Vec<String> {
    ["ogg", "oga", "wav", "flac"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// Returns the canonical descriptor for a single wiki franchise.
#[must_use]
pub fn source_descriptor(franchise: WikiFranchise) -> WikiSourceDescriptor {
    match franchise {
        WikiFranchise::HonkaiStarRail => WikiSourceDescriptor {
            franchise,
            display_name: franchise.display_name().to_owned(),
            host: "honkai-star-rail.fandom.com".to_owned(),
            api_endpoint: "https://honkai-star-rail.fandom.com/api.php".to_owned(),
            wiki_page_base: "https://honkai-star-rail.fandom.com/wiki/".to_owned(),
            voice_over_title_templates: vec![
                "{character}/Voice-Overs".to_owned(),
                "{character}/Dialogue".to_owned(),
            ],
            english_audio_prefixes: vec!["vo_".to_owned(), "en_".to_owned(), "vo_en_".to_owned()],
            english_audio_markers: vec!["_en_".to_owned(), "_en.".to_owned(), "english".to_owned()],
            excluded_non_en_tokens: common_non_en_tokens(),
            excluded_sfx_music_tokens: common_sfx_music_tokens(),
            allowed_extensions: common_allowed_extensions(),
            license_note:
                "Fan wiki EN voice clips are strictly non_commercial_only reference audio; \
                           commercial builds must fail closed to the locked narrator fallback."
                    .to_owned(),
        },
        WikiFranchise::GenshinImpact => WikiSourceDescriptor {
            franchise,
            display_name: franchise.display_name().to_owned(),
            host: "genshin-impact.fandom.com".to_owned(),
            api_endpoint: "https://genshin-impact.fandom.com/api.php".to_owned(),
            wiki_page_base: "https://genshin-impact.fandom.com/wiki/".to_owned(),
            voice_over_title_templates: vec![
                "{character}/Voice-Overs".to_owned(),
                "{character}/Dialogue".to_owned(),
            ],
            english_audio_prefixes: vec!["vo_".to_owned(), "en_".to_owned()],
            english_audio_markers: vec!["_en_".to_owned(), "_en.".to_owned(), "english".to_owned()],
            excluded_non_en_tokens: common_non_en_tokens(),
            excluded_sfx_music_tokens: common_sfx_music_tokens(),
            allowed_extensions: common_allowed_extensions(),
            license_note:
                "Fan wiki EN voice clips are strictly non_commercial_only reference audio; \
                           commercial builds must fail closed to the locked narrator fallback."
                    .to_owned(),
        },
        WikiFranchise::ZenlessZoneZero => WikiSourceDescriptor {
            franchise,
            display_name: franchise.display_name().to_owned(),
            host: "zenless-zone-zero.fandom.com".to_owned(),
            api_endpoint: "https://zenless-zone-zero.fandom.com/api.php".to_owned(),
            wiki_page_base: "https://zenless-zone-zero.fandom.com/wiki/".to_owned(),
            voice_over_title_templates: vec![
                "{character}/Voice-Overs".to_owned(),
                "{character}/Combat/Voice-Overs".to_owned(),
            ],
            english_audio_prefixes: vec!["vo_".to_owned(), "en_".to_owned(), "zzz_en_".to_owned()],
            english_audio_markers: vec!["_en_".to_owned(), "_en.".to_owned(), "english".to_owned()],
            excluded_non_en_tokens: common_non_en_tokens(),
            excluded_sfx_music_tokens: common_sfx_music_tokens(),
            allowed_extensions: common_allowed_extensions(),
            license_note:
                "Fan wiki EN voice clips are strictly non_commercial_only reference audio; \
                           commercial builds must fail closed to the locked narrator fallback."
                    .to_owned(),
        },
        WikiFranchise::WutheringWaves => WikiSourceDescriptor {
            franchise,
            display_name: franchise.display_name().to_owned(),
            host: "wutheringwaves.fandom.com".to_owned(),
            api_endpoint: "https://wutheringwaves.fandom.com/api.php".to_owned(),
            wiki_page_base: "https://wutheringwaves.fandom.com/wiki/".to_owned(),
            voice_over_title_templates: vec![
                "{character}/Voicelines".to_owned(),
                "{character}/Voice-Overs".to_owned(),
            ],
            english_audio_prefixes: vec!["vo_".to_owned(), "en_".to_owned(), "wuwa_en_".to_owned()],
            english_audio_markers: vec![
                "_en_".to_owned(),
                "_en.".to_owned(),
                "voiceline".to_owned(),
                "english".to_owned(),
            ],
            excluded_non_en_tokens: common_non_en_tokens(),
            excluded_sfx_music_tokens: common_sfx_music_tokens(),
            allowed_extensions: common_allowed_extensions(),
            license_note:
                "Fan wiki EN voice clips are strictly non_commercial_only reference audio; \
                           commercial builds must fail closed to the locked narrator fallback."
                    .to_owned(),
        },
    }
}

/// Returns descriptors for all four supported wiki franchises in canonical order.
#[must_use]
pub fn all_source_descriptors() -> Vec<WikiSourceDescriptor> {
    WikiFranchise::ALL
        .into_iter()
        .map(source_descriptor)
        .collect()
}

/// Returns `true` when `filename` represents an English voice-over audio file
/// matching the descriptor's allow/exclude filter rules.
#[must_use]
pub fn is_english_voice_filename(descriptor: &WikiSourceDescriptor, filename: &str) -> bool {
    let trimmed = filename.trim();
    if trimmed.is_empty() {
        return false;
    }

    // Strip any MediaWiki File: prefix or path directory.
    let base = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .strip_prefix("File:")
        .or_else(|| {
            trimmed
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(trimmed)
                .strip_prefix("file:")
        })
        .unwrap_or_else(|| trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed));

    let lower = base.to_ascii_lowercase();
    let Some((stem, ext)) = lower.rsplit_once('.') else {
        return false;
    };
    if stem.is_empty()
        || !descriptor
            .allowed_extensions
            .iter()
            .any(|allowed| allowed == ext)
    {
        return false;
    }

    if descriptor
        .excluded_sfx_music_tokens
        .iter()
        .any(|token| lower.contains(token))
    {
        return false;
    }

    if descriptor
        .excluded_non_en_tokens
        .iter()
        .any(|token| lower.contains(token))
    {
        return false;
    }

    let normalized = lower.replace([' ', '-'], "_");
    descriptor
        .english_audio_prefixes
        .iter()
        .any(|prefix| normalized.starts_with(prefix))
        || descriptor
            .english_audio_markers
            .iter()
            .any(|marker| normalized.contains(marker))
}

/// Fail-closed polite harvesting policy.
///
/// Defaults to `online: false` so accidental network requests are impossible
/// unless explicitly opted into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestPolicy {
    /// Explicit online opt-in flag (defaults to `false`).
    pub online: bool,
    /// Minimum milliseconds between requests (must be `>= MIN_POLITE_DELAY_MS`).
    pub rate_limit_ms: u64,
    /// Bounded cap on voice clips planned per character (`1..=MAX_PER_CHAR_LIMIT`).
    pub max_per_char: usize,
    /// Non-empty User-Agent identifier sent by downstream harvesters.
    pub user_agent: String,
}

impl Default for HarvestPolicy {
    fn default() -> Self {
        Self {
            online: false,
            rate_limit_ms: MIN_POLITE_DELAY_MS,
            max_per_char: DEFAULT_MAX_PER_CHAR,
            user_agent: DEFAULT_USER_AGENT.to_owned(),
        }
    }
}

impl HarvestPolicy {
    /// Constructs an online-enabled policy while preserving the polite floor.
    #[must_use]
    pub fn online_with_delay(rate_limit_ms: u64, max_per_char: usize) -> Self {
        Self {
            online: true,
            rate_limit_ms,
            max_per_char,
            user_agent: DEFAULT_USER_AGENT.to_owned(),
        }
    }

    /// Validates all fail-closed guardrails on this policy.
    pub fn validate(&self) -> Result<(), VoiceCatalogError> {
        if !self.online {
            return Err(VoiceCatalogError::OfflinePolicyRejected);
        }
        if self.rate_limit_ms < MIN_POLITE_DELAY_MS {
            return Err(VoiceCatalogError::RateLimitTooLow {
                requested_ms: self.rate_limit_ms,
                floor_ms: MIN_POLITE_DELAY_MS,
            });
        }
        if self.max_per_char == 0 || self.max_per_char > MAX_PER_CHAR_LIMIT {
            return Err(VoiceCatalogError::InvalidMaxPerChar {
                requested: self.max_per_char,
                max: MAX_PER_CHAR_LIMIT,
            });
        }
        if self.user_agent.trim().is_empty() {
            return Err(VoiceCatalogError::EmptyUserAgent);
        }
        Ok(())
    }
}

/// Deterministic planned MediaWiki API request (never executed by this crate).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestRequest {
    /// Target wiki franchise.
    pub franchise: WikiFranchise,
    /// Normalized character display name.
    pub character: String,
    /// MediaWiki page title derived from template.
    pub page_title: String,
    /// Deterministic MediaWiki API URL.
    pub url: String,
    /// Minimum delay enforced before the next request.
    pub min_delay_ms: u64,
    /// Bounded clip cap for this character.
    pub max_clips: usize,
}

/// Validated offline harvest plan containing deterministic request descriptors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestPlan {
    /// Policy validated before emitting requests.
    pub policy: HarvestPolicy,
    /// Ordered planned MediaWiki API requests.
    pub requests: Vec<HarvestRequest>,
    /// Total request count.
    pub total_requests: usize,
    /// Minimum total elapsed wall time if executed politely.
    pub estimated_min_duration_ms: u64,
}

fn validate_character_name(character: &str) -> Result<String, VoiceCatalogError> {
    if character
        .chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
    {
        return Err(VoiceCatalogError::InvalidCharacterName(
            "character name must not contain control or invisible/bidi characters".to_owned(),
        ));
    }
    let trimmed = character.trim();
    if trimmed.is_empty() {
        return Err(VoiceCatalogError::InvalidCharacterName(
            "character name must not be empty".to_owned(),
        ));
    }
    if trimmed.contains("..")
        || trimmed.contains('\\')
        || ef_core::spoiler_norm::has_forbidden_percent_encoding(trimmed)
    {
        return Err(VoiceCatalogError::InvalidCharacterName(
            "character name must not contain path traversal or encoded separators".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn percent_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/');
        if is_unreserved {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Formats a MediaWiki page title from a descriptor template and character name.
pub fn format_page_title(character: &str, template: &str) -> Result<String, VoiceCatalogError> {
    let clean_char = validate_character_name(character)?;
    if !template.contains("{character}") {
        return Err(VoiceCatalogError::InvalidCharacterName(
            "template missing '{character}' placeholder".to_owned(),
        ));
    }
    let title = template
        .replace("{character}", &clean_char)
        .replace(' ', "_");
    Ok(title)
}

/// Builds a deterministic MediaWiki `api.php` parse URL without touching the network.
pub fn build_harvest_url(
    descriptor: &WikiSourceDescriptor,
    character: &str,
    template: &str,
) -> Result<String, VoiceCatalogError> {
    let page_title = format_page_title(character, template)?;
    let encoded_page = percent_encode_component(&page_title);
    Ok(format!(
        "{}?action=parse&format=json&prop=text%7Cimages&page={encoded_page}",
        descriptor.api_endpoint
    ))
}

/// Plans deterministic polite MediaWiki requests after enforcing `policy`.
///
/// Fails closed when `policy.online == false` or `policy.rate_limit_ms < 400`.
pub fn plan_harvest(
    policy: &HarvestPolicy,
    franchises: &[WikiFranchise],
    character: &str,
) -> Result<HarvestPlan, VoiceCatalogError> {
    policy.validate()?;
    if franchises.is_empty() {
        return Err(VoiceCatalogError::EmptyFranchiseList);
    }
    let clean_char = validate_character_name(character)?;

    let mut sorted_franchises = franchises.to_vec();
    sorted_franchises.sort();
    sorted_franchises.dedup();

    let mut requests = Vec::new();
    for franchise in sorted_franchises {
        let descriptor = source_descriptor(franchise);
        for template in &descriptor.voice_over_title_templates {
            let page_title = format_page_title(&clean_char, template)?;
            let url = build_harvest_url(&descriptor, &clean_char, template)?;
            requests.push(HarvestRequest {
                franchise,
                character: clean_char.clone(),
                page_title,
                url,
                min_delay_ms: policy.rate_limit_ms,
                max_clips: policy.max_per_char,
            });
        }
    }

    let total_requests = requests.len();
    let intervals = total_requests.saturating_sub(1) as u64;
    let estimated_min_duration_ms = intervals.saturating_mul(policy.rate_limit_ms);

    Ok(HarvestPlan {
        policy: policy.clone(),
        requests,
        total_requests,
        estimated_min_duration_ms,
    })
}

/// Formats source descriptors as deterministic pure-ASCII text.
#[must_use]
pub fn format_sources_text(descriptors: &[WikiSourceDescriptor]) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Multi-wiki voice sources ({})\n",
        descriptors.len()
    ));
    for desc in descriptors {
        out.push_str(&format!(
            "- [{}] {} ({})\n",
            desc.franchise.slug(),
            to_ascii_display(&desc.display_name),
            to_ascii_display(&desc.host)
        ));
        out.push_str(&format!(
            "  api: {}\n",
            to_ascii_display(&desc.api_endpoint)
        ));
        out.push_str(&format!(
            "  templates: {}\n",
            desc.voice_over_title_templates
                .iter()
                .map(|t| to_ascii_display(t))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        out.push_str(&format!(
            "  extensions: {}\n",
            desc.allowed_extensions.join(", ")
        ));
    }
    out
}

/// Formats a harvest plan as deterministic pure-ASCII text.
#[must_use]
pub fn format_harvest_plan_text(plan: &HarvestPlan) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Harvest plan (online={}, rate_limit_ms={}, max_per_char={}, requests={}, min_duration_ms={})\n",
        plan.policy.online,
        plan.policy.rate_limit_ms,
        plan.policy.max_per_char,
        plan.total_requests,
        plan.estimated_min_duration_ms
    ));
    for req in &plan.requests {
        out.push_str(&format!(
            "- [{}] {} -> {}\n",
            req.franchise.slug(),
            to_ascii_display(&req.page_title),
            to_ascii_display(&req.url)
        ));
    }
    out
}
