//! Parsers and serializers for GemCAD `.asc`, bounded binary `.gem`, and
//! Gem Cut Studio `.gcs` XML files.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Magic header bytes for the clean-room binary `.gem` format.
pub const GEM_BINARY_MAGIC: [u8; 4] = *b"GEM1";
/// Supported binary `.gem` container format version.
pub const GEM_BINARY_VERSION: u16 = 1;
/// Hard upper bound on facet tiers accepted from untrusted binary payloads.
pub const MAX_BINARY_TIERS: u32 = 512;
/// Hard upper bound on indices per tier accepted from untrusted binary payloads.
pub const MAX_BINARY_INDICES: u32 = 512;
/// Hard upper bound on string count accepted from untrusted binary payloads.
pub const MAX_BINARY_STRINGS: u32 = 256;
/// Hard upper bound on UTF-8 byte length for any binary string field.
pub const MAX_BINARY_TEXT_BYTES: u32 = 16_384;
/// Hard upper bound on `.gcs` XML element nesting depth to prevent stack overflow.
pub const MAX_XML_DEPTH: usize = 64;
/// Hard upper bound on GemCAD `.asc` text input length (2 MiB).
pub const MAX_ASC_INPUT_BYTES: usize = 2 * 1024 * 1024;
/// Hard upper bound on Gem Cut Studio `.gcs` XML input length (2 MiB).
pub const MAX_GCS_INPUT_BYTES: usize = 2 * 1024 * 1024;

fn is_invisible_or_bidi_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn contains_forbidden_text_char(s: &str) -> bool {
    s.chars()
        .any(|ch| (ch.is_control() && ch != '\t') || is_invisible_or_bidi_char(ch))
}

/// Structured errors returned by `.asc`, `.gem`, and `.gcs` parsers.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GemFormatError {
    #[error("input is empty")]
    EmptyInput,
    #[error("invalid header: {0}")]
    InvalidHeader(String),
    #[error("invalid directive on line {line}: {message}")]
    InvalidDirective { line: usize, message: String },
    #[error("invalid number on line {line}: {token}")]
    InvalidNumber { line: usize, token: String },
    #[error("invalid gear setting {0}; must be in 1..=1024")]
    InvalidGear(u32),
    #[error("invalid symmetry fold {0}; must be in 1..=128")]
    InvalidSymmetryFold(u32),
    #[error("invalid facet index {index} on line {line} for gear {gear}")]
    InvalidIndex {
        line: usize,
        index: String,
        gear: u32,
    },
    #[error("invalid refractive index on line {line}: {value}")]
    InvalidRefractiveIndex { line: usize, value: String },
    #[error("binary payload too short: expected at least {expected} bytes, got {actual}")]
    BinaryTooShort { expected: usize, actual: usize },
    #[error("binary invalid magic bytes: {found:?}")]
    BinaryInvalidMagic { found: [u8; 4] },
    #[error("binary unsupported version: {0}")]
    BinaryUnsupportedVersion(u16),
    #[error("binary invalid count for {field}: {count} exceeds max {max}")]
    BinaryInvalidCount {
        field: &'static str,
        count: u32,
        max: u32,
    },
    #[error("binary truncated reading {field} at offset {offset}: need {needed}, have {available}")]
    BinaryTruncated {
        field: &'static str,
        offset: usize,
        needed: usize,
        available: usize,
    },
    #[error("binary non-finite float in {field} at offset {offset}")]
    BinaryNonFinite { field: &'static str, offset: usize },
    #[error("binary invalid boolean byte {value} in {field}")]
    BinaryInvalidBool { field: &'static str, value: u8 },
    #[error("binary invalid UTF-8 string in {field}")]
    BinaryInvalidUtf8 { field: &'static str },
    #[error("malformed XML: {0}")]
    XmlMalformed(String),
    #[error("unexpected end of XML document")]
    XmlUnexpectedEof,
    #[error("missing required XML field: {0}")]
    XmlMissingField(&'static str),
}

/// Rotational and mirror symmetry configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymmetrySpec {
    /// Number of rotational symmetry sectors around the vertical axis.
    pub fold: u32,
    /// When true, mirror each index across the `0..gear` axis inside each sector.
    pub mirror: bool,
}

impl Default for SymmetrySpec {
    fn default() -> Self {
        Self {
            fold: 1,
            mirror: false,
        }
    }
}

/// A single cutting tier consisting of one angle, one center distance, and base indices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FacetTier {
    /// Elevation angle in degrees (`0.0` table, positive crown, `90.0` girdle, negative pavilion).
    pub angle_deg: f64,
    /// Signed center-to-plane distance along the outward normal.
    pub distance: f64,
    /// Base index gear positions prior to symmetry expansion.
    pub indices: Vec<f64>,
    /// Optional tier label (from `n` directive in `.asc`).
    pub name: Option<String>,
}

/// Complete portable representation of a faceted gemstone design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GemDesign {
    /// Format version string (e.g. `"5.1"`).
    pub format_version: String,
    /// Optional display title.
    pub title: Option<String>,
    /// Index gear tooth count (commonly 64, 80, 96, or 120).
    pub gear: u32,
    /// Fractional index gear offset applied to every index.
    pub offset: f64,
    /// Symmetry fold and mirror settings.
    pub symmetry: SymmetrySpec,
    /// Design reference refractive index.
    pub refractive_index: f64,
    /// Header metadata lines (`H` directives).
    pub headers: Vec<String>,
    /// Footer metadata lines (`F` directives).
    pub footers: Vec<String>,
    /// Cutting notes (`G` directives).
    pub notes: Vec<String>,
    /// Ordered list of cutting tiers (`a` directives).
    pub tiers: Vec<FacetTier>,
}

impl Default for GemDesign {
    fn default() -> Self {
        Self {
            format_version: "5.1".to_string(),
            title: None,
            gear: 96,
            offset: 0.0,
            symmetry: SymmetrySpec::default(),
            refractive_index: 1.54,
            headers: Vec::new(),
            footers: Vec::new(),
            notes: Vec::new(),
            tiers: Vec::new(),
        }
    }
}

fn parse_f64_token(line: usize, token: &str) -> Result<f64, GemFormatError> {
    let val = token
        .parse::<f64>()
        .map_err(|_parse_err| GemFormatError::InvalidNumber {
            line,
            token: token.to_string(),
        })?;
    if !val.is_finite() {
        return Err(GemFormatError::InvalidNumber {
            line,
            token: token.to_string(),
        });
    }
    Ok(val)
}

fn parse_u32_token(line: usize, token: &str) -> Result<u32, GemFormatError> {
    token
        .parse::<u32>()
        .map_err(|_parse_err| GemFormatError::InvalidNumber {
            line,
            token: token.to_string(),
        })
}

fn validate_gear(gear: u32) -> Result<u32, GemFormatError> {
    if gear == 0 || gear > 1024 {
        return Err(GemFormatError::InvalidGear(gear));
    }
    Ok(gear)
}

fn validate_fold(fold: u32) -> Result<u32, GemFormatError> {
    if fold == 0 || fold > 128 {
        return Err(GemFormatError::InvalidSymmetryFold(fold));
    }
    Ok(fold)
}

/// Parses a GemCAD `.asc` text diagram into a [`GemDesign`].
pub fn parse_asc(input: &str) -> Result<GemDesign, GemFormatError> {
    if input.len() > MAX_ASC_INPUT_BYTES {
        return Err(GemFormatError::InvalidHeader(format!(
            "input length {} exceeds maximum {MAX_ASC_INPUT_BYTES} bytes",
            input.len()
        )));
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(GemFormatError::EmptyInput);
    }

    let mut design = GemDesign::default();
    let mut saw_header = false;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if contains_forbidden_text_char(line) {
            return Err(GemFormatError::InvalidDirective {
                line: line_no,
                message: "line contains forbidden control or invisible character".to_string(),
            });
        }

        if !saw_header {
            let mut parts = line.split_whitespace();
            let head = parts.next().unwrap_or("");
            if !head.eq_ignore_ascii_case("GemCad") {
                return Err(GemFormatError::InvalidHeader(format!(
                    "expected 'GemCad <version>' on line {line_no}, got '{head}'"
                )));
            }
            let ver = parts.next().ok_or_else(|| {
                GemFormatError::InvalidHeader(format!("missing version on line {line_no}"))
            })?;
            design.format_version = ver.to_string();
            saw_header = true;
            continue;
        }

        let (tag, rest) = split_directive(line);
        match tag {
            "g" => {
                let tokens: Vec<&str> = rest.split_whitespace().collect();
                if tokens.is_empty() {
                    return Err(GemFormatError::InvalidDirective {
                        line: line_no,
                        message: "g directive requires gear count".to_string(),
                    });
                }
                design.gear = validate_gear(parse_u32_token(line_no, tokens[0])?)?;
                design.offset = if tokens.len() >= 2 {
                    parse_f64_token(line_no, tokens[1])?
                } else {
                    0.0
                };
            }
            "y" => {
                let tokens: Vec<&str> = rest.split_whitespace().collect();
                if tokens.is_empty() {
                    return Err(GemFormatError::InvalidDirective {
                        line: line_no,
                        message: "y directive requires fold count".to_string(),
                    });
                }
                let fold = validate_fold(parse_u32_token(line_no, tokens[0])?)?;
                let mirror = if tokens.len() >= 2 {
                    match tokens[1] {
                        "y" | "Y" | "1" | "true" => true,
                        "n" | "N" | "0" | "false" => false,
                        other => {
                            return Err(GemFormatError::InvalidDirective {
                                line: line_no,
                                message: format!("invalid mirror flag '{other}'"),
                            });
                        }
                    }
                } else {
                    false
                };
                design.symmetry = SymmetrySpec { fold, mirror };
            }
            "I" => {
                let token = rest.split_whitespace().next().ok_or_else(|| {
                    GemFormatError::InvalidDirective {
                        line: line_no,
                        message: "I directive requires refractive index".to_string(),
                    }
                })?;
                let ri = parse_f64_token(line_no, token)?;
                if ri < 1.0 || ri > 5.0 {
                    return Err(GemFormatError::InvalidRefractiveIndex {
                        line: line_no,
                        value: token.to_string(),
                    });
                }
                design.refractive_index = ri;
            }
            "H" => {
                let text = rest.to_string();
                if design.title.is_none() && !text.is_empty() {
                    design.title = Some(text.clone());
                }
                design.headers.push(text);
            }
            "F" => {
                design.footers.push(rest.to_string());
            }
            "G" => {
                design.notes.push(rest.to_string());
            }
            "n" => {
                let Some(last_tier) = design.tiers.last_mut() else {
                    return Err(GemFormatError::InvalidDirective {
                        line: line_no,
                        message: "n directive must follow an a tier directive".to_string(),
                    });
                };
                last_tier.name = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_string())
                };
            }
            "a" => {
                if design.tiers.len() >= MAX_BINARY_TIERS as usize {
                    return Err(GemFormatError::InvalidDirective {
                        line: line_no,
                        message: format!("tier count exceeds maximum {MAX_BINARY_TIERS}"),
                    });
                }
                let tokens: Vec<&str> = rest.split_whitespace().collect();
                if tokens.len() < 3 {
                    return Err(GemFormatError::InvalidDirective {
                        line: line_no,
                        message: "a directive requires angle, distance, and at least one index"
                            .to_string(),
                    });
                }
                let index_count = tokens.len() - 2;
                if index_count > MAX_BINARY_INDICES as usize {
                    return Err(GemFormatError::InvalidDirective {
                        line: line_no,
                        message: format!(
                            "tier index count {index_count} exceeds maximum {MAX_BINARY_INDICES}"
                        ),
                    });
                }
                let angle_deg = parse_f64_token(line_no, tokens[0])?;
                if !(-90.0..=90.0).contains(&angle_deg) {
                    return Err(GemFormatError::InvalidDirective {
                        line: line_no,
                        message: format!("angle {angle_deg} outside [-90, 90]"),
                    });
                }
                let distance = parse_f64_token(line_no, tokens[1])?;
                let mut indices = Vec::with_capacity(index_count);
                for tok in &tokens[2..] {
                    let index_val = parse_f64_token(line_no, tok)?;
                    if index_val < -(f64::from(design.gear))
                        || index_val > f64::from(design.gear) * 2.0
                    {
                        return Err(GemFormatError::InvalidIndex {
                            line: line_no,
                            index: (*tok).to_string(),
                            gear: design.gear,
                        });
                    }
                    indices.push(index_val);
                }
                design.tiers.push(FacetTier {
                    angle_deg,
                    distance,
                    indices,
                    name: None,
                });
            }
            other => {
                return Err(GemFormatError::InvalidDirective {
                    line: line_no,
                    message: format!("unknown directive '{other}'"),
                });
            }
        }
    }

    if !saw_header {
        return Err(GemFormatError::EmptyInput);
    }

    Ok(design)
}

fn split_directive(line: &str) -> (&str, &str) {
    match line.find(char::is_whitespace) {
        Some(pos) => (&line[..pos], line[pos..].trim_start()),
        None => (line, ""),
    }
}

fn fmt_num(val: f64) -> String {
    if val == 0.0 && val.is_sign_negative() {
        return "-0.0000".to_string();
    }
    format!("{val:.6}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// Serializes a [`GemDesign`] into canonical GemCAD `.asc` text format.
#[must_use]
pub fn serialize_asc(design: &GemDesign) -> String {
    let mut out = String::new();
    out.push_str(&format!("GemCad {}\n", design.format_version));
    out.push_str(&format!("g {} {}\n", design.gear, fmt_num(design.offset)));
    let mirror_char = if design.symmetry.mirror { 'y' } else { 'n' };
    out.push_str(&format!("y {} {}\n", design.symmetry.fold, mirror_char));
    out.push_str(&format!("I {}\n", fmt_num(design.refractive_index)));
    for header in &design.headers {
        out.push_str("H ");
        out.push_str(header);
        out.push('\n');
    }
    for tier in &design.tiers {
        out.push_str(&format!(
            "a {} {}",
            fmt_num(tier.angle_deg),
            fmt_num(tier.distance)
        ));
        for index in &tier.indices {
            out.push(' ');
            out.push_str(&fmt_num(*index));
        }
        out.push('\n');
        if let Some(name) = &tier.name {
            out.push_str("n ");
            out.push_str(name);
            out.push('\n');
        }
    }
    for note in &design.notes {
        out.push_str("G ");
        out.push_str(note);
        out.push('\n');
    }
    for footer in &design.footers {
        out.push_str("F ");
        out.push_str(footer);
        out.push('\n');
    }
    out
}

struct BinaryCursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> BinaryCursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, field: &'static str, len: usize) -> Result<&'a [u8], GemFormatError> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or(GemFormatError::BinaryTruncated {
                field,
                offset: self.offset,
                needed: len,
                available: self.bytes.len().saturating_sub(self.offset),
            })?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(GemFormatError::BinaryTruncated {
                field,
                offset: self.offset,
                needed: len,
                available: self.bytes.len().saturating_sub(self.offset),
            })?;
        self.offset = end;
        Ok(slice)
    }

    fn read_u8(&mut self, field: &'static str) -> Result<u8, GemFormatError> {
        Ok(self.take(field, 1)?[0])
    }

    fn read_u16(&mut self, field: &'static str) -> Result<u16, GemFormatError> {
        let s = self.take(field, 2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    fn read_u32(&mut self, field: &'static str) -> Result<u32, GemFormatError> {
        let s = self.take(field, 4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_f64(&mut self, field: &'static str) -> Result<f64, GemFormatError> {
        let start = self.offset;
        let s = self.take(field, 8)?;
        let val = f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
        if !val.is_finite() {
            return Err(GemFormatError::BinaryNonFinite {
                field,
                offset: start,
            });
        }
        Ok(val)
    }

    fn read_string(&mut self, field: &'static str) -> Result<String, GemFormatError> {
        let len = self.read_u32(field)?;
        if len > MAX_BINARY_TEXT_BYTES {
            return Err(GemFormatError::BinaryInvalidCount {
                field,
                count: len,
                max: MAX_BINARY_TEXT_BYTES,
            });
        }
        let s = self.take(field, len as usize)?;
        let text = std::str::from_utf8(s)
            .map(ToString::to_string)
            .map_err(|_utf8_err| GemFormatError::BinaryInvalidUtf8 { field })?;
        if contains_forbidden_text_char(&text) {
            return Err(GemFormatError::BinaryInvalidUtf8 { field });
        }
        Ok(text)
    }

    fn read_string_vec(&mut self, field: &'static str) -> Result<Vec<String>, GemFormatError> {
        let count = self.read_u32(field)?;
        if count > MAX_BINARY_STRINGS {
            return Err(GemFormatError::BinaryInvalidCount {
                field,
                count,
                max: MAX_BINARY_STRINGS,
            });
        }
        let mut items = Vec::with_capacity(count as usize);
        for _ in 0..count {
            items.push(self.read_string(field)?);
        }
        Ok(items)
    }
}

/// Bounds-checked clean-room binary `.gem` decoder.
///
/// Strictly avoids panicking on malformed, truncated, or adversarial byte slices.
pub fn parse_gem_binary(bytes: &[u8]) -> Result<GemDesign, GemFormatError> {
    const MIN_HEADER_BYTES: usize = 4 + 2 + 4 + 8 + 4 + 1 + 8 + 4;
    if bytes.len() < MIN_HEADER_BYTES {
        return Err(GemFormatError::BinaryTooShort {
            expected: MIN_HEADER_BYTES,
            actual: bytes.len(),
        });
    }

    let mut cur = BinaryCursor::new(bytes);
    let magic_slice = cur.take("magic", 4)?;
    let magic = [
        magic_slice[0],
        magic_slice[1],
        magic_slice[2],
        magic_slice[3],
    ];
    if magic != GEM_BINARY_MAGIC {
        return Err(GemFormatError::BinaryInvalidMagic { found: magic });
    }

    let version = cur.read_u16("version")?;
    if version != GEM_BINARY_VERSION {
        return Err(GemFormatError::BinaryUnsupportedVersion(version));
    }

    let gear = validate_gear(cur.read_u32("gear")?)?;
    let offset = cur.read_f64("offset")?;
    let fold = validate_fold(cur.read_u32("symmetry_fold")?)?;
    let mirror = match cur.read_u8("symmetry_mirror")? {
        0 => false,
        1 => true,
        value => {
            return Err(GemFormatError::BinaryInvalidBool {
                field: "symmetry_mirror",
                value,
            });
        }
    };
    let refractive_index = cur.read_f64("refractive_index")?;
    if !(1.0..=5.0).contains(&refractive_index) {
        return Err(GemFormatError::InvalidRefractiveIndex {
            line: 0,
            value: refractive_index.to_string(),
        });
    }

    let tier_count = cur.read_u32("tier_count")?;
    if tier_count > MAX_BINARY_TIERS {
        return Err(GemFormatError::BinaryInvalidCount {
            field: "tier_count",
            count: tier_count,
            max: MAX_BINARY_TIERS,
        });
    }

    let mut tiers = Vec::with_capacity(tier_count as usize);
    for _ in 0..tier_count {
        let angle_deg = cur.read_f64("tier_angle")?;
        if !(-90.0..=90.0).contains(&angle_deg) {
            return Err(GemFormatError::InvalidDirective {
                line: 0,
                message: format!("binary tier angle {angle_deg} outside [-90, 90]"),
            });
        }
        let distance = cur.read_f64("tier_distance")?;
        let index_count = cur.read_u32("tier_index_count")?;
        if index_count > MAX_BINARY_INDICES {
            return Err(GemFormatError::BinaryInvalidCount {
                field: "tier_index_count",
                count: index_count,
                max: MAX_BINARY_INDICES,
            });
        }
        let mut indices = Vec::with_capacity(index_count as usize);
        for _ in 0..index_count {
            indices.push(cur.read_f64("tier_index")?);
        }
        let has_name = match cur.read_u8("tier_has_name")? {
            0 => false,
            1 => true,
            value => {
                return Err(GemFormatError::BinaryInvalidBool {
                    field: "tier_has_name",
                    value,
                });
            }
        };
        let name = if has_name {
            Some(cur.read_string("tier_name")?)
        } else {
            None
        };
        tiers.push(FacetTier {
            angle_deg,
            distance,
            indices,
            name,
        });
    }

    let format_version = cur.read_string("format_version")?;
    let has_title = match cur.read_u8("has_title")? {
        0 => false,
        1 => true,
        value => {
            return Err(GemFormatError::BinaryInvalidBool {
                field: "has_title",
                value,
            });
        }
    };
    let title = if has_title {
        Some(cur.read_string("title")?)
    } else {
        None
    };
    let headers = cur.read_string_vec("headers")?;
    let notes = cur.read_string_vec("notes")?;
    let footers = cur.read_string_vec("footers")?;

    Ok(GemDesign {
        format_version,
        title,
        gear,
        offset,
        symmetry: SymmetrySpec { fold, mirror },
        refractive_index,
        headers,
        footers,
        notes,
        tiers,
    })
}

fn write_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(MAX_BINARY_TEXT_BYTES as usize);
    out.extend_from_slice(&(len as u32).to_le_bytes());
    out.extend_from_slice(&bytes[..len]);
}

fn write_string_vec(out: &mut Vec<u8>, items: &[String]) {
    let count = items.len().min(MAX_BINARY_STRINGS as usize);
    out.extend_from_slice(&(count as u32).to_le_bytes());
    for item in &items[..count] {
        write_string(out, item);
    }
}

/// Encodes a [`GemDesign`] into the clean-room binary `.gem` format.
#[must_use]
pub fn serialize_gem_binary(design: &GemDesign) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    out.extend_from_slice(&GEM_BINARY_MAGIC);
    out.extend_from_slice(&GEM_BINARY_VERSION.to_le_bytes());
    out.extend_from_slice(&design.gear.to_le_bytes());
    out.extend_from_slice(&design.offset.to_le_bytes());
    out.extend_from_slice(&design.symmetry.fold.to_le_bytes());
    out.push(u8::from(design.symmetry.mirror));
    out.extend_from_slice(&design.refractive_index.to_le_bytes());

    let tier_count = design.tiers.len().min(MAX_BINARY_TIERS as usize);
    out.extend_from_slice(&(tier_count as u32).to_le_bytes());
    for tier in &design.tiers[..tier_count] {
        out.extend_from_slice(&tier.angle_deg.to_le_bytes());
        out.extend_from_slice(&tier.distance.to_le_bytes());
        let idx_count = tier.indices.len().min(MAX_BINARY_INDICES as usize);
        out.extend_from_slice(&(idx_count as u32).to_le_bytes());
        for idx in &tier.indices[..idx_count] {
            out.extend_from_slice(&idx.to_le_bytes());
        }
        if let Some(name) = &tier.name {
            out.push(1);
            write_string(&mut out, name);
        } else {
            out.push(0);
        }
    }

    write_string(&mut out, &design.format_version);
    if let Some(title) = &design.title {
        out.push(1);
        write_string(&mut out, title);
    } else {
        out.push(0);
    }
    write_string_vec(&mut out, &design.headers);
    write_string_vec(&mut out, &design.notes);
    write_string_vec(&mut out, &design.footers);
    out
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn xml_unescape(input: &str) -> Result<String, GemFormatError> {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            let mut entity = String::new();
            let mut closed = false;
            for ec in chars.by_ref() {
                if ec == ';' {
                    closed = true;
                    break;
                }
                entity.push(ec);
                if entity.len() > 16 {
                    return Err(GemFormatError::XmlMalformed(format!(
                        "unterminated XML entity '&{entity}'"
                    )));
                }
            }
            if !closed {
                return Err(GemFormatError::XmlMalformed(format!(
                    "unterminated XML entity '&{entity}'"
                )));
            }
            match entity.as_str() {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                other => {
                    return Err(GemFormatError::XmlMalformed(format!(
                        "unsupported XML entity '&{other};'"
                    )));
                }
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

/// Serializes a [`GemDesign`] into the clean-room Gem Cut Studio `.gcs` XML subset.
#[must_use]
pub fn serialize_gcs(design: &GemDesign) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<GemDesign version=\"{}\" format=\"gcs\">\n",
        xml_escape(&design.format_version)
    ));
    let title_attr = design
        .title
        .as_deref()
        .map(|t| format!(" title=\"{}\"", xml_escape(t)))
        .unwrap_or_default();
    out.push_str(&format!(
        "  <Meta{} ri=\"{}\" gear=\"{}\" offset=\"{}\" fold=\"{}\" mirror=\"{}\"/>\n",
        title_attr,
        fmt_num(design.refractive_index),
        design.gear,
        fmt_num(design.offset),
        design.symmetry.fold,
        design.symmetry.mirror
    ));
    out.push_str("  <Headers>\n");
    for header in &design.headers {
        out.push_str(&format!("    <Header>{}</Header>\n", xml_escape(header)));
    }
    out.push_str("  </Headers>\n");
    out.push_str("  <Tiers>\n");
    for tier in &design.tiers {
        let name_attr = tier
            .name
            .as_deref()
            .map(|n| format!(" name=\"{}\"", xml_escape(n)))
            .unwrap_or_default();
        out.push_str(&format!(
            "    <Tier angle=\"{}\" distance=\"{}\"{}>\n",
            fmt_num(tier.angle_deg),
            fmt_num(tier.distance),
            name_attr
        ));
        for index in &tier.indices {
            out.push_str(&format!("      <Index>{}</Index>\n", fmt_num(*index)));
        }
        out.push_str("    </Tier>\n");
    }
    out.push_str("  </Tiers>\n");
    out.push_str("  <Notes>\n");
    for note in &design.notes {
        out.push_str(&format!("    <Note>{}</Note>\n", xml_escape(note)));
    }
    out.push_str("  </Notes>\n");
    out.push_str("  <Footers>\n");
    for footer in &design.footers {
        out.push_str(&format!("    <Footer>{}</Footer>\n", xml_escape(footer)));
    }
    out.push_str("  </Footers>\n");
    out.push_str("</GemDesign>\n");
    out
}

#[derive(Debug, Clone)]
struct XmlElement {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<XmlElement>,
}

impl XmlElement {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn child(&self, name: &str) -> Option<&XmlElement> {
        self.children.iter().find(|c| c.name == name)
    }
}

struct XmlParser<'a> {
    input: &'a str,
    pos: usize,
    depth: usize,
}

impl<'a> XmlParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            pos: 0,
            depth: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn skip_ws(&mut self) {
        let bytes = self.rest().as_bytes();
        let mut i = 0;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        self.pos += i;
    }

    fn skip_prolog(&mut self) -> Result<(), GemFormatError> {
        loop {
            self.skip_ws();
            if self.rest().starts_with("<?") {
                let Some(end) = self.rest().find("?>") else {
                    return Err(GemFormatError::XmlMalformed(
                        "unclosed processing instruction".to_string(),
                    ));
                };
                self.pos += end + 2;
            } else if self.rest().starts_with("<!--") {
                let Some(end) = self.rest().find("-->") else {
                    return Err(GemFormatError::XmlMalformed("unclosed comment".to_string()));
                };
                self.pos += end + 3;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn parse_name(&mut self) -> Result<String, GemFormatError> {
        let rest = self.rest();
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '/' || c == '>')
            .unwrap_or(rest.len());
        if end == 0 {
            return Err(GemFormatError::XmlMalformed(
                "expected identifier".to_string(),
            ));
        }
        let name = rest[..end].to_string();
        self.pos += end;
        Ok(name)
    }

    fn parse_attr_value(&mut self) -> Result<String, GemFormatError> {
        self.skip_ws();
        let Some(quote) = self.rest().chars().next() else {
            return Err(GemFormatError::XmlUnexpectedEof);
        };
        if quote != '"' && quote != '\'' {
            return Err(GemFormatError::XmlMalformed(
                "expected quoted attribute value".to_string(),
            ));
        }
        self.pos += 1;
        let rest = self.rest();
        let Some(end) = rest.find(quote) else {
            return Err(GemFormatError::XmlMalformed(
                "unterminated attribute value".to_string(),
            ));
        };
        let raw = &rest[..end];
        self.pos += end + 1;
        xml_unescape(raw)
    }

    fn parse_element(&mut self) -> Result<XmlElement, GemFormatError> {
        if self.depth >= MAX_XML_DEPTH {
            return Err(GemFormatError::XmlMalformed(format!(
                "XML nesting exceeds maximum depth {MAX_XML_DEPTH}"
            )));
        }
        self.depth += 1;
        let res = self.parse_element_inner();
        self.depth -= 1;
        res
    }

    fn parse_element_inner(&mut self) -> Result<XmlElement, GemFormatError> {
        self.skip_ws();
        if !self.rest().starts_with('<') {
            return Err(GemFormatError::XmlMalformed("expected '<'".to_string()));
        }
        self.pos += 1;
        if self.rest().starts_with('/') {
            return Err(GemFormatError::XmlMalformed(
                "unexpected closing tag".to_string(),
            ));
        }
        let name = self.parse_name()?;
        let mut attrs = Vec::new();
        let self_closing = loop {
            self.skip_ws();
            if self.rest().starts_with("/>") {
                self.pos += 2;
                break true;
            }
            if self.rest().starts_with('>') {
                self.pos += 1;
                break false;
            }
            if self.rest().is_empty() {
                return Err(GemFormatError::XmlUnexpectedEof);
            }
            let attr_name = self.parse_name()?;
            self.skip_ws();
            if !self.rest().starts_with('=') {
                return Err(GemFormatError::XmlMalformed(format!(
                    "expected '=' after attribute '{attr_name}'"
                )));
            }
            self.pos += 1;
            let attr_val = self.parse_attr_value()?;
            attrs.push((attr_name, attr_val));
        };

        if self_closing {
            return Ok(XmlElement {
                name,
                attrs,
                text: String::new(),
                children: Vec::new(),
            });
        }

        let mut text = String::new();
        let mut children = Vec::new();
        loop {
            if self.rest().is_empty() {
                return Err(GemFormatError::XmlUnexpectedEof);
            }
            if self.rest().starts_with("<!--") {
                let Some(end) = self.rest().find("-->") else {
                    return Err(GemFormatError::XmlMalformed("unclosed comment".to_string()));
                };
                self.pos += end + 3;
                continue;
            }
            if self.rest().starts_with("</") {
                self.pos += 2;
                let close_name = self.parse_name()?;
                self.skip_ws();
                if !self.rest().starts_with('>') {
                    return Err(GemFormatError::XmlMalformed(
                        "expected '>' in closing tag".to_string(),
                    ));
                }
                self.pos += 1;
                if close_name != name {
                    return Err(GemFormatError::XmlMalformed(format!(
                        "mismatched closing tag '</{close_name}>' for '<{name}>'"
                    )));
                }
                break;
            }
            if self.rest().starts_with('<') {
                children.push(self.parse_element()?);
            } else {
                let rest = self.rest();
                let next_lt = rest.find('<').unwrap_or(rest.len());
                text.push_str(&xml_unescape(&rest[..next_lt])?);
                self.pos += next_lt;
            }
        }

        Ok(XmlElement {
            name,
            attrs,
            text: text.trim().to_string(),
            children,
        })
    }
}

/// Parses a clean-room Gem Cut Studio `.gcs` XML document into a [`GemDesign`].
pub fn parse_gcs(xml: &str) -> Result<GemDesign, GemFormatError> {
    if xml.len() > MAX_GCS_INPUT_BYTES {
        return Err(GemFormatError::XmlMalformed(format!(
            "XML input length {} exceeds maximum {MAX_GCS_INPUT_BYTES} bytes",
            xml.len()
        )));
    }
    if xml.trim().is_empty() {
        return Err(GemFormatError::EmptyInput);
    }

    let mut parser = XmlParser::new(xml);
    parser.skip_prolog()?;
    let root = parser.parse_element()?;
    if root.name != "GemDesign" {
        return Err(GemFormatError::XmlMalformed(format!(
            "expected root element <GemDesign>, got <{}>",
            root.name
        )));
    }

    let format_version = root.attr("version").unwrap_or("1.0").to_string();
    if contains_forbidden_text_char(&format_version) {
        return Err(GemFormatError::XmlMalformed(
            "version attribute contains forbidden control or invisible character".to_string(),
        ));
    }
    let meta = root
        .child("Meta")
        .ok_or(GemFormatError::XmlMissingField("Meta"))?;

    let gear = validate_gear(
        meta.attr("gear")
            .ok_or(GemFormatError::XmlMissingField("Meta@gear"))?
            .parse::<u32>()
            .map_err(|_parse_err| {
                GemFormatError::XmlMalformed("invalid gear integer".to_string())
            })?,
    )?;
    let offset = parse_f64_token(1, meta.attr("offset").unwrap_or("0"))?;
    let fold = validate_fold(
        meta.attr("fold")
            .unwrap_or("1")
            .parse::<u32>()
            .map_err(|_parse_err| {
                GemFormatError::XmlMalformed("invalid fold integer".to_string())
            })?,
    )?;
    let mirror = match meta.attr("mirror").unwrap_or("false") {
        "true" | "1" | "y" | "Y" => true,
        "false" | "0" | "n" | "N" => false,
        other => {
            return Err(GemFormatError::XmlMalformed(format!(
                "invalid mirror boolean '{other}'"
            )));
        }
    };
    let refractive_index = parse_f64_token(
        1,
        meta.attr("ri")
            .ok_or(GemFormatError::XmlMissingField("Meta@ri"))?,
    )?;
    if !(1.0..=5.0).contains(&refractive_index) {
        return Err(GemFormatError::InvalidRefractiveIndex {
            line: 1,
            value: refractive_index.to_string(),
        });
    }
    let title = meta.attr("title").map(ToString::to_string);
    if title.as_deref().is_some_and(contains_forbidden_text_char) {
        return Err(GemFormatError::XmlMalformed(
            "title attribute contains forbidden control or invisible character".to_string(),
        ));
    }

    let mut headers = Vec::new();
    if let Some(el) = root.child("Headers") {
        for child in &el.children {
            if child.name == "Header" {
                if contains_forbidden_text_char(&child.text) {
                    return Err(GemFormatError::XmlMalformed(
                        "Header contains forbidden control or invisible character".to_string(),
                    ));
                }
                headers.push(child.text.clone());
            }
        }
    }

    let mut tiers = Vec::new();
    if let Some(el) = root.child("Tiers") {
        for child in &el.children {
            if child.name != "Tier" {
                continue;
            }
            if tiers.len() >= MAX_BINARY_TIERS as usize {
                return Err(GemFormatError::XmlMalformed(format!(
                    "tier count exceeds maximum {MAX_BINARY_TIERS}"
                )));
            }
            let angle_deg = parse_f64_token(
                1,
                child
                    .attr("angle")
                    .ok_or(GemFormatError::XmlMissingField("Tier@angle"))?,
            )?;
            let distance = parse_f64_token(
                1,
                child
                    .attr("distance")
                    .ok_or(GemFormatError::XmlMissingField("Tier@distance"))?,
            )?;
            if !(-90.0..=90.0).contains(&angle_deg) {
                return Err(GemFormatError::XmlMalformed(format!(
                    "tier angle {angle_deg} outside [-90, 90]"
                )));
            }
            let mut indices = Vec::new();
            for idx_el in &child.children {
                if idx_el.name == "Index" {
                    if indices.len() >= MAX_BINARY_INDICES as usize {
                        return Err(GemFormatError::XmlMalformed(format!(
                            "tier index count exceeds maximum {MAX_BINARY_INDICES}"
                        )));
                    }
                    indices.push(parse_f64_token(1, &idx_el.text)?);
                }
            }
            if indices.is_empty() {
                return Err(GemFormatError::XmlMalformed(
                    "Tier must contain at least one <Index>".to_string(),
                ));
            }
            let tier_name = child.attr("name").map(ToString::to_string);
            if tier_name
                .as_deref()
                .is_some_and(contains_forbidden_text_char)
            {
                return Err(GemFormatError::XmlMalformed(
                    "Tier name contains forbidden control or invisible character".to_string(),
                ));
            }
            tiers.push(FacetTier {
                angle_deg,
                distance,
                indices,
                name: tier_name,
            });
        }
    }

    let mut notes = Vec::new();
    if let Some(el) = root.child("Notes") {
        for child in &el.children {
            if child.name == "Note" {
                if contains_forbidden_text_char(&child.text) {
                    return Err(GemFormatError::XmlMalformed(
                        "Note contains forbidden control or invisible character".to_string(),
                    ));
                }
                notes.push(child.text.clone());
            }
        }
    }

    let mut footers = Vec::new();
    if let Some(el) = root.child("Footers") {
        for child in &el.children {
            if child.name == "Footer" {
                if contains_forbidden_text_char(&child.text) {
                    return Err(GemFormatError::XmlMalformed(
                        "Footer contains forbidden control or invisible character".to_string(),
                    ));
                }
                footers.push(child.text.clone());
            }
        }
    }

    Ok(GemDesign {
        format_version,
        title,
        gear,
        offset,
        symmetry: SymmetrySpec { fold, mirror },
        refractive_index,
        headers,
        footers,
        notes,
        tiers,
    })
}
