//! OmniVoice / Qwen non-verbal performance tags and deterministic pronunciation lexicon.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Non-verbal performance tag supported by OmniVoice and Qwen TTS bridges.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NonVerbalTag {
    /// Audible exhale or sigh.
    Sigh,
    /// Brief laugh.
    Laugh,
    /// Whispered delivery.
    Whisper,
    /// Sharp intake of breath.
    Gasp,
    /// Dry chuckle or wry "heh".
    Heh,
    /// Explicit silence beat in milliseconds.
    PauseMs(u32),
    /// Directed vocal tone shift label (e.g. `"deadpan"`, `"measured"`).
    ToneShift(String),
}

impl NonVerbalTag {
    /// Renders this tag as an OmniVoice/Qwen inline control marker.
    pub fn to_omnivoice_marker(&self) -> String {
        match self {
            Self::Sigh => "[sigh]".to_owned(),
            Self::Laugh => "[laugh]".to_owned(),
            Self::Whisper => "[whisper]".to_owned(),
            Self::Gasp => "[gasp]".to_owned(),
            Self::Heh => "[heh]".to_owned(),
            Self::PauseMs(ms) => format!("[pause:{ms}ms]"),
            Self::ToneShift(tone) => format!("[tone:{}]", tone.trim()),
        }
    }

    /// Returns an accessibility caption fragment for spoken non-verbal cues.
    pub fn to_caption(&self) -> Option<String> {
        match self {
            Self::Sigh => Some("sighs".to_owned()),
            Self::Laugh => Some("laughs".to_owned()),
            Self::Whisper => Some("whispering".to_owned()),
            Self::Gasp => Some("gasps".to_owned()),
            Self::Heh => Some("chuckles wryly".to_owned()),
            Self::PauseMs(_) => None,
            Self::ToneShift(tone) => {
                let trimmed = tone.trim();
                (!trimmed.is_empty()).then(|| format!("tone: {trimmed}"))
            }
        }
    }

    /// Additional timeline duration contributed by this performance tag in milliseconds.
    pub fn extra_duration_ms(&self) -> u64 {
        match self {
            Self::Sigh => 450,
            Self::Laugh => 550,
            Self::Whisper => 0,
            Self::Gasp => 300,
            Self::Heh => 280,
            Self::PauseMs(ms) => u64::from(*ms),
            Self::ToneShift(_) => 0,
        }
    }

    /// Parses a recognized bracketed marker (with or without surrounding `[` `]`).
    pub fn parse_marker(raw: &str) -> Option<Self> {
        let inner = raw
            .trim()
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(raw.trim())
            .trim();
        let lower = inner.to_ascii_lowercase();

        match lower.as_str() {
            "sigh" => Some(Self::Sigh),
            "laugh" => Some(Self::Laugh),
            "whisper" => Some(Self::Whisper),
            "gasp" => Some(Self::Gasp),
            "heh" => Some(Self::Heh),
            _ => {
                if let Some(rest) = lower.strip_prefix("pause:") {
                    let digits = rest.trim().strip_suffix("ms").unwrap_or(rest.trim()).trim();
                    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    let ms = digits.parse::<u32>().ok()?;
                    return Some(Self::PauseMs(ms));
                }
                if let Some(prefix_len) = inner.find(':') {
                    let (key, val) = inner.split_at(prefix_len);
                    if key.trim().eq_ignore_ascii_case("tone") {
                        let tone = val[1..].trim();
                        if !tone.is_empty() {
                            return Some(Self::ToneShift(tone.to_owned()));
                        }
                    }
                }
                None
            }
        }
    }
}

/// Converts raw `ef-stage3d-core` beat `nv_tags` strings into typed [`NonVerbalTag`] values.
pub fn parse_nv_tags(raw_tags: &[String]) -> Vec<NonVerbalTag> {
    raw_tags
        .iter()
        .filter_map(|tag| NonVerbalTag::parse_marker(tag))
        .collect()
}

/// Formats a combined accessibility caption for a slice of [`NonVerbalTag`]s.
pub fn format_non_verbal_caption(tags: &[NonVerbalTag]) -> Option<String> {
    let parts: Vec<String> = tags.iter().filter_map(NonVerbalTag::to_caption).collect();
    if parts.is_empty() {
        None
    } else {
        Some(format!("({})", parts.join(", ")))
    }
}

/// Record of a deterministic pronunciation lexicon substitution applied to a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexiconSubstitution {
    /// Original term matched in the input text.
    pub term: String,
    /// Phonetic or IPA replacement emitted into the synthesis prompt.
    pub phonetic: String,
    /// Number of times this term was substituted.
    pub occurrences: usize,
}

/// Deterministic word-to-phonetic/IPA override map.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PronunciationLexicon {
    /// Lowercase normalized lookup key mapped to phonetic/IPA override string.
    pub entries: BTreeMap<String, String>,
}

impl PronunciationLexicon {
    /// Creates an empty pronunciation lexicon.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates the canonical pronunciation lexicon for key planar lore terms.
    pub fn canonical() -> Self {
        let mut lexicon = Self::new();
        lexicon.insert("Xianzhou", "shyen-joh");
        lexicon.insert("Jarilo", "yah-ree-loh");
        lexicon.insert("Penacony", "pen-uh-koh-nee");
        lexicon.insert("Amphoreus", "am-for-ee-us");
        lexicon.insert("Aeon", "ee-on");
        lexicon.insert("Stellaron", "stel-uh-ron");
        lexicon.insert("Qlipoth", "klee-poth");
        lexicon
    }

    /// Inserts or replaces a term override, normalizing the lookup key to ASCII lowercase.
    pub fn insert(&mut self, term: impl Into<String>, phonetic: impl Into<String>) {
        let key = term.into().trim().to_ascii_lowercase();
        if !key.is_empty() {
            self.entries.insert(key, phonetic.into());
        }
    }

    /// Looks up the phonetic override for `term` case-insensitively.
    pub fn lookup(&self, term: &str) -> Option<&str> {
        let key = term.trim().to_ascii_lowercase();
        self.entries.get(&key).map(String::as_str)
    }

    /// Number of entries in the lexicon.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` if no entries are registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Applies whole-word case-insensitive substitutions in a single deterministic pass.
    pub fn apply(&self, text: &str) -> (String, Vec<LexiconSubstitution>) {
        if self.entries.is_empty() || text.is_empty() {
            return (text.to_owned(), Vec::new());
        }

        let mut output = String::with_capacity(text.len());
        let mut counts: BTreeMap<String, (String, String, usize)> = BTreeMap::new();
        let bytes = text.as_bytes();
        let mut cursor = 0;

        while cursor < text.len() {
            let ch = text[cursor..].chars().next().unwrap_or('\0');
            if is_word_byte(ch) {
                let start = cursor;
                while cursor < bytes.len() {
                    let next_ch = text[cursor..].chars().next().unwrap_or('\0');
                    if is_word_byte(next_ch) {
                        cursor += next_ch.len_utf8();
                    } else {
                        break;
                    }
                }
                let word = &text[start..cursor];
                let key = word.to_ascii_lowercase();
                if let Some(phonetic) = self.entries.get(&key) {
                    output.push_str(phonetic);
                    counts
                        .entry(key)
                        .and_modify(|(_, _, n)| *n = n.saturating_add(1))
                        .or_insert_with(|| (word.to_owned(), phonetic.clone(), 1));
                } else {
                    output.push_str(word);
                }
            } else {
                output.push(ch);
                cursor += ch.len_utf8();
            }
        }

        let substitutions = counts
            .into_values()
            .map(|(term, phonetic, occurrences)| LexiconSubstitution {
                term,
                phonetic,
                occurrences,
            })
            .collect();

        (output, substitutions)
    }
}

/// Formatted performance line combining prompt text, clean plain text, tags, and substitutions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaggedPerformanceLine {
    /// Original raw input string.
    pub raw_text: String,
    /// Clean plain text with recognized inline tag markers removed.
    pub plain_text: String,
    /// Prompt text emitted for OmniVoice/Qwen synthesis with markers and lexicon overrides.
    pub rendered_prompt: String,
    /// Ordered list of explicit and inline extracted non-verbal performance tags.
    pub tags: Vec<NonVerbalTag>,
    /// Deterministic pronunciation overrides applied to spoken text.
    pub lexicon_substitutions: Vec<LexiconSubstitution>,
    /// Optional accessibility caption derived from non-verbal tags.
    pub accessibility_caption: Option<String>,
}

/// Formats `raw_text` with explicit `tags` and `lexicon` overrides for OmniVoice/Qwen synthesis.
///
/// Inline recognized `[...]` markers inside `raw_text` are extracted into `tags`, stripped
/// from `plain_text`, and preserved inside `rendered_prompt` without passing through lexicon
/// substitution.
pub fn format_tagged_line(
    raw_text: &str,
    tags: &[NonVerbalTag],
    lexicon: &PronunciationLexicon,
) -> TaggedPerformanceLine {
    let mut extracted_tags: Vec<NonVerbalTag> = tags.to_vec();
    let mut plain_parts = Vec::new();
    let mut prompt_segments: Vec<String> =
        tags.iter().map(NonVerbalTag::to_omnivoice_marker).collect();
    let mut merged_counts: BTreeMap<String, LexiconSubstitution> = BTreeMap::new();

    for segment in split_inline_markers(raw_text) {
        match segment {
            InlineSegment::Tag(tag) => {
                prompt_segments.push(tag.to_omnivoice_marker());
                extracted_tags.push(tag);
            }
            InlineSegment::Text(text) => {
                if !text.is_empty() {
                    plain_parts.push(text);
                    let (substituted, subs) = lexicon.apply(text);
                    let trimmed = substituted.trim();
                    if !trimmed.is_empty() {
                        prompt_segments.push(trimmed.to_owned());
                    }
                    for sub in subs {
                        let key = sub.term.to_ascii_lowercase();
                        merged_counts
                            .entry(key)
                            .and_modify(|existing| {
                                existing.occurrences =
                                    existing.occurrences.saturating_add(sub.occurrences);
                            })
                            .or_insert(sub);
                    }
                }
            }
        }
    }

    let plain_text = normalize_whitespace(&plain_parts.join(" "));
    let rendered_prompt = normalize_whitespace(&prompt_segments.join(" "));
    let accessibility_caption = format_non_verbal_caption(&extracted_tags);
    let lexicon_substitutions = merged_counts.into_values().collect();

    TaggedPerformanceLine {
        raw_text: raw_text.to_owned(),
        plain_text,
        rendered_prompt,
        tags: extracted_tags,
        lexicon_substitutions,
        accessibility_caption,
    }
}

/// Strips recognized inline non-verbal `[...]` markers and collapses redundant whitespace.
pub fn strip_performance_tags(text: &str) -> String {
    let mut parts = Vec::new();
    for segment in split_inline_markers(text) {
        if let InlineSegment::Text(chunk) = segment {
            let trimmed = chunk.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }
    }
    normalize_whitespace(&parts.join(" "))
}

/// Extracts recognized inline [`NonVerbalTag`] markers from `text` in order.
pub fn extract_inline_tags(text: &str) -> Vec<NonVerbalTag> {
    split_inline_markers(text)
        .into_iter()
        .filter_map(|segment| match segment {
            InlineSegment::Tag(tag) => Some(tag),
            InlineSegment::Text(_) => None,
        })
        .collect()
}

enum InlineSegment<'a> {
    Text(&'a str),
    Tag(NonVerbalTag),
}

fn split_inline_markers(input: &str) -> Vec<InlineSegment<'_>> {
    let mut segments = Vec::new();
    let mut cursor = 0;
    let mut text_start = 0;

    while let Some(open_rel) = input[cursor..].find('[') {
        let open_idx = cursor + open_rel;
        let Some(close_rel) = input[open_idx + 1..].find(']') else {
            break;
        };
        let close_idx = open_idx + 1 + close_rel;
        let candidate = &input[open_idx..=close_idx];

        if let Some(tag) = NonVerbalTag::parse_marker(candidate) {
            if open_idx > text_start {
                segments.push(InlineSegment::Text(&input[text_start..open_idx]));
            }
            segments.push(InlineSegment::Tag(tag));
            cursor = close_idx + 1;
            text_start = cursor;
        } else {
            cursor = open_idx + 1;
        }
    }

    if text_start < input.len() {
        segments.push(InlineSegment::Text(&input[text_start..]));
    }
    segments
}

fn normalize_whitespace(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    for word in input.split_whitespace() {
        if !result.is_empty() {
            // Avoid inserting a space right before sentence punctuation left after tag removal.
            if matches!(word, "," | "." | "!" | "?" | ";" | ":") {
                result.push_str(word);
                continue;
            }
            result.push(' ');
        }
        result.push_str(word);
    }
    result
}

fn is_word_byte(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}
