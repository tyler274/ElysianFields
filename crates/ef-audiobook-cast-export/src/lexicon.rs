//! Pronunciation lexicon management and HSR proper-noun gap detection.

use std::collections::{BTreeMap, BTreeSet};

use ef_audio_playback_bridge::{HsrAudioManifestBundle, PronunciationEntry};
use ef_voice_cast_bridge::PronunciationLexicon;
use serde::{Deserialize, Serialize};

/// Canonical HSR proper-noun terms audited for missing IPA/respelling coverage.
pub const DEFAULT_HSR_PROPER_NOUN_WATCHLIST: &[&str] = &[
    "Aeon",
    "Aha",
    "Akivili",
    "Amphoreus",
    "Belobog",
    "Bronya",
    "Cocolia",
    "Firefly",
    "Herta",
    "Himeko",
    "Jarilo",
    "Kafka",
    "Luofu",
    "Nanook",
    "Penacony",
    "Qlipoth",
    "Screwllum",
    "Seele",
    "Stellaron",
    "Sunday",
    "Welt",
    "Xianzhou",
];

/// Classification of a pronunciation lexicon completeness or coverage gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LexiconGapKind {
    /// Registered entry lacks a plain-English phonetic respelling.
    MissingRespelling,
    /// Registered entry lacks a non-empty IPA transcription.
    MissingIpa,
    /// Registered entry lacks an OmniVoice ARPAbet phoneme override.
    MissingOmnivoicePhoneme,
    /// Required or detected HSR proper noun is absent from the lexicon.
    MissingProperNoun,
}

/// Actionable gap record emitted by [`ExportPronunciationLexicon::detect_gaps`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexiconGap {
    /// Canonical term triggering the gap.
    pub term: String,
    /// Kind of missing metadata or coverage.
    pub kind: LexiconGapKind,
    /// Human-readable remediation detail.
    pub detail: String,
}

/// Deterministic summary emitted by pronunciation gap auditing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PronunciationGapReport {
    /// Total registered entries in the lexicon.
    pub entry_count: usize,
    /// Registered entries containing complete respelling, IPA, and OmniVoice phoneme tokens.
    pub complete_entry_count: usize,
    /// Total tokens inspected across supplied narration/dialogue lines.
    pub scanned_token_count: usize,
    /// Number of unique HSR proper nouns detected across supplied lines and required terms.
    pub unique_proper_nouns_seen: usize,
    /// Sorted list of distinct missing proper-noun terms.
    pub missing_terms: Vec<String>,
    /// Detailed gap records (missing fields and missing proper nouns).
    pub gaps: Vec<LexiconGap>,
    /// `true` iff zero gaps were detected.
    pub passed: bool,
}

/// Deterministic pronunciation lexicon storing full `respelling`, `ipa`, and
/// `omnivoice_phoneme` metadata for `calibre-studio` exports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPronunciationLexicon {
    entries: BTreeMap<String, PronunciationEntry>,
}

impl ExportPronunciationLexicon {
    /// Creates an empty pronunciation lexicon.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Constructs a lexicon from an ordered slice of [`PronunciationEntry`] values.
    #[must_use]
    pub fn from_entries(entries: &[PronunciationEntry]) -> Self {
        let mut lexicon = Self::new();
        for entry in entries {
            lexicon.insert(entry.clone());
        }
        lexicon
    }

    /// Builds a lexicon directly from an [`HsrAudioManifestBundle`].
    #[must_use]
    pub fn from_bundle(bundle: &HsrAudioManifestBundle) -> Self {
        let mut lexicon = Self::new();
        for entry in bundle.pronunciations.values() {
            lexicon.insert(entry.clone());
        }
        lexicon
    }

    /// Returns a curated lexicon covering the embedded HSR core lore terms with
    /// complete respelling, IPA, and OmniVoice ARPAbet tokens.
    #[must_use]
    pub fn canonical() -> Self {
        let entries = [
            entry(
                "Aeon",
                "Ee-on",
                "/\u{02c8}i\u{02d0}.\u{0252}n/",
                "[IY1 AA0 N]",
            ),
            entry(
                "Aha",
                "Ah-hah",
                "/\u{0251}\u{02d0}\u{02c8}h\u{0251}\u{02d0}/",
                "[AA0 HH AA1]",
            ),
            entry(
                "Akivili",
                "Ah-kee-vee-lee",
                "/\u{02cc}\u{0251}\u{02d0}.ki\u{02c8}vi\u{02d0}.li/",
                "[AA0 K IY0 V IY1 L IY0]",
            ),
            entry(
                "Amphoreus",
                "Am-for-ee-us",
                "/\u{00e6}m\u{02c8}f\u{0254}\u{02d0}r.i.\u{0259}s/",
                "[AE0 M F AO1 R IY0 AH0 S]",
            ),
            entry(
                "Belobog",
                "Bel-oh-bog",
                "/\u{02c8}b\u{025b}l.\u{0259}.b\u{0252}\u{0261}/",
                "[B EH1 L AH0 B AA0 G]",
            ),
            entry(
                "Jarilo",
                "Jah-ree-loh",
                "/d\u{0292}\u{0259}\u{02c8}ri\u{02d0}.lo\u{028a}/",
                "[JH AH0 R IY1 L OW0]",
            ),
            entry(
                "Penacony",
                "Pen-uh-koh-nee",
                "/p\u{025b}n.\u{0259}\u{02c8}ko\u{028a}.ni/",
                "[P EH0 N AH0 K OW1 N IY0]",
            ),
            entry(
                "Qlipoth",
                "Klee-poth",
                "/\u{02c8}kli\u{02d0}.p\u{0252}\u{03b8}/",
                "[K L IY1 P AA0 TH]",
            ),
            entry(
                "Stellaron",
                "Stel-uh-ron",
                "/\u{02c8}st\u{025b}l.\u{0259}.r\u{0252}n/",
                "[S T EH1 L AH0 R AA0 N]",
            ),
            entry(
                "Xianzhou",
                "Shyen-joh",
                "/\u{0283}j\u{025b}n\u{02c8}d\u{0292}o\u{028a}/",
                "[SH Y EH0 N JH OW1]",
            ),
        ];
        Self::from_entries(&entries)
    }

    /// Inserts or replaces an entry normalized by ASCII lowercase term.
    pub fn insert(&mut self, entry: PronunciationEntry) {
        let key = normalize_term_key(&entry.term);
        if !key.is_empty() {
            self.entries.insert(key, entry);
        }
    }

    /// Removes a term case-insensitively.
    pub fn remove(&mut self, term: &str) -> Option<PronunciationEntry> {
        let key = normalize_term_key(term);
        self.entries.remove(&key)
    }

    /// Looks up a pronunciation entry case-insensitively.
    #[must_use]
    pub fn get(&self, term: &str) -> Option<&PronunciationEntry> {
        let key = normalize_term_key(term);
        self.entries.get(&key)
    }

    /// Number of entries in the lexicon.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` if the lexicon contains no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns entries sorted deterministically by normalized lowercase key.
    #[must_use]
    pub fn sorted_entries(&self) -> Vec<PronunciationEntry> {
        self.entries.values().cloned().collect()
    }

    /// Converts this export lexicon into an `ef-voice-cast-bridge` substitution lexicon.
    #[must_use]
    pub fn to_voice_bridge_lexicon(&self) -> PronunciationLexicon {
        let mut out = PronunciationLexicon::new();
        for entry in self.entries.values() {
            let override_text = if !entry.respelling.trim().is_empty() {
                entry.respelling.trim()
            } else {
                entry.term.trim()
            };
            out.insert(entry.term.clone(), override_text.to_owned());
        }
        out
    }

    /// Audits registered entries for missing `respelling`, `ipa`, or `omnivoice_phoneme`,
    /// and scans `texts` plus `required_terms` for uncovered HSR proper nouns.
    #[must_use]
    pub fn detect_gaps(&self, texts: &[&str], required_terms: &[&str]) -> PronunciationGapReport {
        let mut gaps = Vec::new();
        let mut complete_entry_count = 0_usize;

        for entry in self.entries.values() {
            let has_respelling = !entry.respelling.trim().is_empty();
            let has_ipa = !entry.ipa.trim().is_empty();
            let has_phoneme = !entry.omnivoice_phoneme.trim().is_empty();

            if has_respelling && has_ipa && has_phoneme {
                complete_entry_count += 1;
            }
            if !has_respelling {
                gaps.push(LexiconGap {
                    term: entry.term.clone(),
                    kind: LexiconGapKind::MissingRespelling,
                    detail: format!("entry `{}` is missing phonetic respelling", entry.term),
                });
            }
            if !has_ipa {
                gaps.push(LexiconGap {
                    term: entry.term.clone(),
                    kind: LexiconGapKind::MissingIpa,
                    detail: format!("entry `{}` is missing IPA transcription", entry.term),
                });
            }
            if !has_phoneme {
                gaps.push(LexiconGap {
                    term: entry.term.clone(),
                    kind: LexiconGapKind::MissingOmnivoicePhoneme,
                    detail: format!(
                        "entry `{}` is missing OmniVoice ARPAbet phoneme override",
                        entry.term
                    ),
                });
            }
        }

        let watchlist_lower: BTreeMap<String, &'static str> = DEFAULT_HSR_PROPER_NOUN_WATCHLIST
            .iter()
            .map(|term| (normalize_term_key(term), *term))
            .collect();

        let mut proper_nouns_seen: BTreeMap<String, String> = BTreeMap::new();
        for term in required_terms {
            let cleaned = term.trim();
            if !cleaned.is_empty() {
                proper_nouns_seen
                    .entry(normalize_term_key(cleaned))
                    .or_insert_with(|| cleaned.to_owned());
            }
        }

        let mut scanned_token_count = 0_usize;
        for text in texts {
            let stripped = ef_voice_cast_bridge::strip_performance_tags(text);
            let mut at_sentence_start = true;
            for raw_token in stripped.split_whitespace() {
                scanned_token_count += 1;
                let ends_sentence = raw_token.ends_with(['.', '!', '?', ':']);
                let cleaned = clean_token(raw_token);
                if !cleaned.is_empty() {
                    let key = normalize_term_key(cleaned);
                    if let Some(canonical) = watchlist_lower.get(&key) {
                        proper_nouns_seen
                            .entry(key)
                            .or_insert_with(|| (*canonical).to_owned());
                    } else if !at_sentence_start
                        && looks_like_proper_noun(cleaned)
                        && !is_common_capitalized_word(&key)
                    {
                        proper_nouns_seen
                            .entry(key)
                            .or_insert_with(|| cleaned.to_owned());
                    }
                }
                at_sentence_start = ends_sentence;
            }
        }

        let mut missing_set = BTreeSet::new();
        for (key, display_term) in &proper_nouns_seen {
            if !self.entries.contains_key(key) {
                missing_set.insert(display_term.clone());
                gaps.push(LexiconGap {
                    term: display_term.clone(),
                    kind: LexiconGapKind::MissingProperNoun,
                    detail: format!(
                        "proper noun `{display_term}` is absent from pronunciation lexicon"
                    ),
                });
            }
        }

        gaps.sort_by(|a, b| {
            normalize_term_key(&a.term)
                .cmp(&normalize_term_key(&b.term))
                .then_with(|| a.kind.cmp(&b.kind))
        });

        let missing_terms: Vec<String> = missing_set.into_iter().collect();
        let passed = gaps.is_empty();

        PronunciationGapReport {
            entry_count: self.entries.len(),
            complete_entry_count,
            scanned_token_count,
            unique_proper_nouns_seen: proper_nouns_seen.len(),
            missing_terms,
            gaps,
            passed,
        }
    }
}

fn entry(term: &str, respelling: &str, ipa: &str, omnivoice_phoneme: &str) -> PronunciationEntry {
    PronunciationEntry {
        term: term.to_owned(),
        respelling: respelling.to_owned(),
        ipa: ipa.to_owned(),
        omnivoice_phoneme: omnivoice_phoneme.to_owned(),
    }
}

fn normalize_term_key(term: &str) -> String {
    term.trim().to_ascii_lowercase()
}

fn clean_token(raw: &str) -> &str {
    let trimmed =
        raw.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-' && ch != '\'');
    trimmed
        .strip_suffix("'s")
        .or_else(|| trimmed.strip_suffix("\u{2019}s"))
        .unwrap_or(trimmed)
}

fn looks_like_proper_noun(token: &str) -> bool {
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase() && token.len() >= 3 && chars.any(|ch| ch.is_ascii_lowercase())
}

fn is_common_capitalized_word(lower: &str) -> bool {
    matches!(
        lower,
        "the" | "and" | "but" | "for" | "nor" | "yet" | "act" | "part" | "book" | "chapter"
    )
}
