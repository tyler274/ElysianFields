//! Parser and query index for the official Magic: The Gathering Comprehensive Rules text file.

use std::collections::BTreeMap;
use std::str::FromStr;

use crate::error::CrError;
use crate::types::{ExtendedRule, KeywordIndex, RuleEntry, RuleNumber, RuleSection};

const EFFECTIVE_DATE_PREFIX: &str = "These rules are effective as of ";
const EXAMPLE_PREFIX: &str = "Example:";

/// Parsed representation and query index of the Magic: The Gathering Comprehensive Rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComprehensiveRules {
    /// Document effective date (for example, `"November 6, 2026"`).
    pub effective_date: String,
    /// Top-level sections mapped to their titles.
    pub sections: BTreeMap<RuleSection, String>,
    /// All standard rules indexed by typed `RuleNumber`.
    pub rules: BTreeMap<RuleNumber, RuleEntry>,
    /// Rules with multi-letter subrule suffixes (for example, `704.5aa`), indexed by code string.
    pub extended_rules: BTreeMap<String, ExtendedRule>,
    /// Glossary terms mapped to their full definitions.
    pub glossary: BTreeMap<String, String>,
}

enum ParsePhase {
    Header,
    Contents,
    Rules,
    Glossary,
    Done,
}

enum ActiveRuleKey {
    Standard(RuleNumber),
    Extended(String),
}

enum ParsedRuleLine<'a> {
    Standard {
        number: RuleNumber,
        text: &'a str,
    },
    Extended {
        code: String,
        parent: RuleNumber,
        suffix: String,
        text: &'a str,
    },
}

struct GlossaryBuffer {
    term: Option<String>,
    lines: Vec<String>,
}

impl GlossaryBuffer {
    fn new() -> Self {
        Self {
            term: None,
            lines: Vec::new(),
        }
    }

    fn push_line(&mut self, line: &str) {
        if self.term.is_none() {
            self.term = Some(line.to_owned());
        } else {
            self.lines.push(line.to_owned());
        }
    }

    fn flush_into(&mut self, glossary: &mut BTreeMap<String, String>) {
        if let Some(term) = self.term.take() {
            let definition = self.lines.join("\n");
            let _ = glossary.insert(term, definition);
            self.lines.clear();
        }
    }
}

impl ComprehensiveRules {
    /// Parse a Comprehensive Rules document from raw UTF-8 text.
    ///
    /// Handles a leading UTF-8 BOM (`\u{feff}`) and both LF and CRLF line endings.
    pub fn parse(raw: &str) -> Result<Self, CrError> {
        let content = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        if content.trim().is_empty() {
            return Err(CrError::EmptyInput);
        }

        let mut effective_date: Option<String> = None;
        let mut sections = BTreeMap::new();
        let mut rules: BTreeMap<RuleNumber, RuleEntry> = BTreeMap::new();
        let mut extended_rules: BTreeMap<String, ExtendedRule> = BTreeMap::new();
        let mut glossary = BTreeMap::new();

        let mut phase = ParsePhase::Header;
        let mut active_rule: Option<ActiveRuleKey> = None;
        let mut glossary_buf = GlossaryBuffer::new();

        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed = raw_line.trim();

            if effective_date.is_none()
                && let Some(date) = extract_effective_date(trimmed)
            {
                effective_date = Some(date.to_owned());
            }

            match phase {
                ParsePhase::Header => {
                    if trimmed == "Contents" {
                        phase = ParsePhase::Contents;
                    } else if let Some((section_num, title)) = parse_section_heading(trimmed) {
                        let section = RuleSection::from_section_number(section_num).ok_or(
                            CrError::InvalidSectionNumber {
                                section: section_num,
                                line: line_no,
                            },
                        )?;
                        phase = ParsePhase::Rules;
                        let _ = sections.insert(section, title.to_owned());
                    } else if let Some(parsed) = parse_rule_line(trimmed)? {
                        phase = ParsePhase::Rules;
                        active_rule = Some(insert_rule(
                            parsed,
                            line_no,
                            &mut rules,
                            &mut extended_rules,
                        )?);
                    }
                }
                ParsePhase::Contents => {
                    if trimmed == "Credits" {
                        phase = ParsePhase::Rules;
                    }
                }
                ParsePhase::Rules => {
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed == "Glossary" {
                        active_rule = None;
                        phase = ParsePhase::Glossary;
                        continue;
                    }
                    if let Some((section_num, title)) = parse_section_heading(trimmed) {
                        let section = RuleSection::from_section_number(section_num).ok_or(
                            CrError::InvalidSectionNumber {
                                section: section_num,
                                line: line_no,
                            },
                        )?;
                        active_rule = None;
                        let _ = sections.insert(section, title.to_owned());
                        continue;
                    }
                    if let Some(parsed) = parse_rule_line(trimmed)? {
                        active_rule = Some(insert_rule(
                            parsed,
                            line_no,
                            &mut rules,
                            &mut extended_rules,
                        )?);
                        continue;
                    }
                    if let Some(example_body) = trimmed.strip_prefix(EXAMPLE_PREFIX) {
                        if let Some(key) = active_rule.as_ref() {
                            push_example(key, example_body.trim(), &mut rules, &mut extended_rules);
                        }
                        continue;
                    }
                    if let Some(key) = active_rule.as_ref() {
                        append_continuation(key, trimmed, &mut rules, &mut extended_rules);
                    }
                }
                ParsePhase::Glossary => {
                    if trimmed == "Credits" {
                        glossary_buf.flush_into(&mut glossary);
                        phase = ParsePhase::Done;
                        continue;
                    }
                    if trimmed.is_empty() {
                        glossary_buf.flush_into(&mut glossary);
                    } else {
                        glossary_buf.push_line(trimmed);
                    }
                }
                ParsePhase::Done => break,
            }
        }

        if matches!(phase, ParsePhase::Glossary) {
            glossary_buf.flush_into(&mut glossary);
        }

        let effective_date = effective_date.ok_or(CrError::MissingEffectiveDate)?;

        Ok(Self {
            effective_date,
            sections,
            rules,
            extended_rules,
            glossary,
        })
    }

    /// Look up a rule by its typed `RuleNumber`.
    #[must_use]
    pub fn get_rule(&self, num: RuleNumber) -> Option<&RuleEntry> {
        self.rules.get(&num)
    }

    /// Look up an extended multi-letter subrule (for example, `"704.5aa"`).
    #[must_use]
    pub fn get_extended_rule(&self, code: &str) -> Option<&ExtendedRule> {
        self.extended_rules.get(code)
    }

    /// Iterate over all standard rules sharing a three-digit `major` number (for example, `903` or `613`).
    pub fn rules_under(&self, major: u16) -> impl Iterator<Item = &RuleEntry> {
        let start = RuleNumber::major(major);
        self.rules
            .range(start..)
            .take_while(move |(num, _)| num.major == major)
            .map(|(_, entry)| entry)
    }

    /// Iterate over all standard rules belonging to the given top-level `RuleSection`.
    pub fn rules_in_section(&self, section: RuleSection) -> impl Iterator<Item = &RuleEntry> {
        let start = RuleNumber::major(section.base_major());
        self.rules
            .range(start..)
            .take_while(move |(num, _)| RuleSection::from_major(num.major) == Some(section))
            .map(|(_, entry)| entry)
    }

    /// Look up a glossary entry by exact term, falling back to a case-insensitive ASCII match.
    #[must_use]
    pub fn glossary_lookup(&self, term: &str) -> Option<&str> {
        let trimmed = term.trim();
        if let Some(exact) = self.glossary.get(trimmed) {
            return Some(exact.as_str());
        }
        self.glossary
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(trimmed))
            .map(|(_, v)| v.as_str())
    }

    /// Build a typed keyword index of CR `701` actions and CR `702` abilities.
    #[must_use]
    pub fn keywords(&self) -> KeywordIndex {
        KeywordIndex::from_rules(&self.rules)
    }

    /// Return all keyword ability names extracted from CR `702`.
    #[must_use]
    pub fn keyword_abilities(&self) -> Vec<String> {
        self.keywords().ability_names()
    }

    /// Return all keyword action names extracted from CR `701`.
    #[must_use]
    pub fn keyword_actions(&self) -> Vec<String> {
        self.keywords().action_names()
    }
}

fn extract_effective_date(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(EFFECTIVE_DATE_PREFIX)?;
    let date = rest.strip_suffix('.').unwrap_or(rest).trim();
    if date.is_empty() { None } else { Some(date) }
}

fn parse_section_heading(line: &str) -> Option<(u16, &str)> {
    let (digits, rest) = line.split_once(". ")?;
    if digits.len() != 1 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num: u16 = digits.parse().ok()?;
    if num == 0 {
        return None;
    }
    Some((num, rest.trim()))
}

fn parse_rule_line(line: &str) -> Result<Option<ParsedRuleLine<'_>>, CrError> {
    let bytes = line.as_bytes();
    if bytes.len() < 4 || !bytes[..3].iter().all(u8::is_ascii_digit) {
        return Ok(None);
    }

    // Major heading form: `100. General`
    if bytes[3] == b'.' && bytes.get(4) == Some(&b' ') {
        let number = RuleNumber::from_str(&line[..3])?;
        return Ok(Some(ParsedRuleLine::Standard {
            number,
            text: line[5..].trim(),
        }));
    }

    // Subrule form: `601.2. ...`, `903.10a ...`, `119.1d. ...`, or `704.5aa ...`
    if bytes[3] != b'.' {
        return Ok(None);
    }

    let Some(space_idx) = line.find(' ') else {
        return Ok(None);
    };
    let raw_token = &line[..space_idx];
    let token = raw_token.strip_suffix('.').unwrap_or(raw_token);
    let text = line[space_idx + 1..].trim();

    if let Some((major_str, sub_part)) = token.split_once('.') {
        let digit_len = sub_part.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digit_len == 0 || digit_len == sub_part.len().saturating_sub(1) {
            // Standard `DDD.SS` or `DDD.SSa` form.
            let number = RuleNumber::from_str(token)?;
            return Ok(Some(ParsedRuleLine::Standard { number, text }));
        }
        if digit_len == sub_part.len() {
            // Standard `DDD.SS` form without letter suffix.
            let number = RuleNumber::from_str(token)?;
            return Ok(Some(ParsedRuleLine::Standard { number, text }));
        }

        let suffix = &sub_part[digit_len..];
        if suffix.len() >= 2 && suffix.bytes().all(|b| b.is_ascii_lowercase()) {
            let parent_token = format!("{major_str}.{}", &sub_part[..digit_len]);
            let parent = RuleNumber::from_str(&parent_token)?;
            return Ok(Some(ParsedRuleLine::Extended {
                code: token.to_owned(),
                parent,
                suffix: suffix.to_owned(),
                text,
            }));
        }
    }

    Ok(None)
}

fn insert_rule(
    parsed: ParsedRuleLine<'_>,
    line_no: usize,
    rules: &mut BTreeMap<RuleNumber, RuleEntry>,
    extended_rules: &mut BTreeMap<String, ExtendedRule>,
) -> Result<ActiveRuleKey, CrError> {
    match parsed {
        ParsedRuleLine::Standard { number, text } => {
            if rules.contains_key(&number) {
                return Err(CrError::DuplicateRule {
                    rule: number.to_string(),
                    line: line_no,
                });
            }
            let _ = rules.insert(
                number,
                RuleEntry {
                    number,
                    text: text.to_owned(),
                    examples: Vec::new(),
                },
            );
            Ok(ActiveRuleKey::Standard(number))
        }
        ParsedRuleLine::Extended {
            code,
            parent,
            suffix,
            text,
        } => {
            if extended_rules.contains_key(&code) {
                return Err(CrError::DuplicateExtendedRule {
                    code,
                    line: line_no,
                });
            }
            let _ = extended_rules.insert(
                code.clone(),
                ExtendedRule {
                    code: code.clone(),
                    parent,
                    suffix,
                    text: text.to_owned(),
                    examples: Vec::new(),
                },
            );
            Ok(ActiveRuleKey::Extended(code))
        }
    }
}

fn push_example(
    key: &ActiveRuleKey,
    example: &str,
    rules: &mut BTreeMap<RuleNumber, RuleEntry>,
    extended_rules: &mut BTreeMap<String, ExtendedRule>,
) {
    if example.is_empty() {
        return;
    }
    match key {
        ActiveRuleKey::Standard(num) => {
            if let Some(entry) = rules.get_mut(num) {
                entry.examples.push(example.to_owned());
            }
        }
        ActiveRuleKey::Extended(code) => {
            if let Some(entry) = extended_rules.get_mut(code) {
                entry.examples.push(example.to_owned());
            }
        }
    }
}

fn append_continuation(
    key: &ActiveRuleKey,
    line: &str,
    rules: &mut BTreeMap<RuleNumber, RuleEntry>,
    extended_rules: &mut BTreeMap<String, ExtendedRule>,
) {
    match key {
        ActiveRuleKey::Standard(num) => {
            if let Some(entry) = rules.get_mut(num) {
                if !entry.text.is_empty() {
                    entry.text.push('\n');
                }
                entry.text.push_str(line);
            }
        }
        ActiveRuleKey::Extended(code) => {
            if let Some(entry) = extended_rules.get_mut(code) {
                if !entry.text.is_empty() {
                    entry.text.push('\n');
                }
                entry.text.push_str(line);
            }
        }
    }
}
