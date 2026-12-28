//! Pure-Rust streaming MTGJSON v5 `AtomicCards.json` loader and card normalizer.
//!
//! Reads arbitrarily large `AtomicCards.json` streams entry-by-entry without
//! buffering the entire JSON DOM in memory. File-system loading is gated behind
//! `#[cfg(not(target_arch = "wasm32"))]` so browser/Wasm targets stay clean.

use std::io::{self, BufRead, BufReader, Read};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use ef_mtg_importer::{RawImportCard, RawImportFace};
use ef_mtg_oracle::{AtomicCardEntry, CardLayout};
use serde::{Deserialize, Serialize};

use crate::CatalogScaleError;

/// Single canonical card streamed from an MTGJSON v5 `AtomicCards.json` `"data"` map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtomicStreamCard {
    /// Canonical map key (card name, including `" // "` for multi-face cards).
    pub name: String,
    /// Ordered face entries belonging to this card.
    pub faces: Vec<AtomicCardEntry>,
}

/// Summary counters returned after streaming an `AtomicCards.json` document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamStats {
    /// Total canonical card entries yielded.
    pub cards_read: usize,
    /// Total individual face objects parsed across all yielded cards.
    pub faces_read: usize,
    /// Approximate bytes consumed from the underlying reader.
    pub bytes_read: u64,
    /// Whether an optional `"meta"` header object was encountered.
    pub saw_meta: bool,
}

/// Streams a single MTGJSON v5 `AtomicCards.json` file from disk without loading
/// the full file into memory.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_atomic_cards_file<P, F>(path: P, on_card: F) -> Result<StreamStats, CatalogScaleError>
where
    P: AsRef<Path>,
    F: FnMut(AtomicStreamCard) -> Result<(), CatalogScaleError>,
{
    let file = std::fs::File::open(path.as_ref()).map_err(|source| CatalogScaleError::Io {
        path: path.as_ref().display().to_string(),
        source,
    })?;
    parse_atomic_cards_reader(file, on_card)
}

/// Streams an `AtomicCards.json` file if it exists on disk, returning `Ok(None)`
/// when the optional external file is absent so offline CI remains self-contained.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_atomic_cards_file_if_present<P, F>(
    path: P,
    on_card: F,
) -> Result<Option<StreamStats>, CatalogScaleError>
where
    P: AsRef<Path>,
    F: FnMut(AtomicStreamCard) -> Result<(), CatalogScaleError>,
{
    if !path.as_ref().exists() {
        return Ok(None);
    }
    load_atomic_cards_file(path, on_card).map(Some)
}

/// Streams an MTGJSON v5 `AtomicCards.json` payload from an in-memory byte slice.
pub fn parse_atomic_cards_slice<F>(
    bytes: &[u8],
    on_card: F,
) -> Result<StreamStats, CatalogScaleError>
where
    F: FnMut(AtomicStreamCard) -> Result<(), CatalogScaleError>,
{
    parse_atomic_cards_reader(io::Cursor::new(bytes), on_card)
}

/// Streams an MTGJSON v5 `AtomicCards.json` payload from any [`Read`] source,
/// invoking `on_card` once per canonical entry inside `"data"`.
pub fn parse_atomic_cards_reader<R, F>(
    reader: R,
    mut on_card: F,
) -> Result<StreamStats, CatalogScaleError>
where
    R: Read,
    F: FnMut(AtomicStreamCard) -> Result<(), CatalogScaleError>,
{
    let mut scanner = JsonStreamScanner::new(reader);
    scanner.skip_bom()?;
    scanner.expect_byte(b'{')?;

    let mut saw_meta = false;
    let mut saw_data = false;
    let mut cards_read = 0usize;
    let mut faces_read = 0usize;

    loop {
        scanner.skip_ws()?;
        match scanner.peek_byte()? {
            Some(b'}') => {
                let _ = scanner.next_byte()?;
                break;
            }
            Some(b'"') => {
                let key = scanner.read_json_string()?;
                scanner.expect_byte(b':')?;
                if key == "data" {
                    if saw_data {
                        return Err(CatalogScaleError::InvalidStream {
                            reason: "duplicate top-level \"data\" field".to_owned(),
                        });
                    }
                    saw_data = true;
                    scanner.expect_byte(b'{')?;
                    loop {
                        scanner.skip_ws()?;
                        match scanner.peek_byte()? {
                            Some(b'}') => {
                                let _ = scanner.next_byte()?;
                                break;
                            }
                            Some(b'"') => {
                                let raw_name = scanner.read_json_string()?;
                                let trimmed_name = raw_name.trim().to_owned();
                                if trimmed_name.is_empty() {
                                    return Err(CatalogScaleError::InvalidStream {
                                        reason: "empty canonical card name in \"data\"".to_owned(),
                                    });
                                }
                                scanner.expect_byte(b':')?;
                                let value_buf = scanner.read_json_array_raw()?;
                                let faces: Vec<AtomicCardEntry> = serde_json::from_slice(
                                    &value_buf,
                                )
                                .map_err(|err| CatalogScaleError::InvalidStream {
                                    reason: format!(
                                        "invalid face array for card `{trimmed_name}`: {err}"
                                    ),
                                })?;
                                if faces.is_empty() {
                                    return Err(CatalogScaleError::InvalidStream {
                                        reason: format!(
                                            "card `{trimmed_name}` has an empty face array"
                                        ),
                                    });
                                }
                                cards_read = cards_read.saturating_add(1);
                                faces_read = faces_read.saturating_add(faces.len());
                                on_card(AtomicStreamCard {
                                    name: trimmed_name,
                                    faces,
                                })?;
                                scanner.skip_ws()?;
                                match scanner.peek_byte()? {
                                    Some(b',') => {
                                        let _ = scanner.next_byte()?;
                                        scanner.skip_ws()?;
                                        if scanner.peek_byte()? == Some(b'}') {
                                            return Err(CatalogScaleError::InvalidStream {
                                                reason: "trailing comma in \"data\" object"
                                                    .to_owned(),
                                            });
                                        }
                                    }
                                    Some(b'}') => {}
                                    other => {
                                        return Err(CatalogScaleError::InvalidStream {
                                            reason: format!(
                                                "expected ',' or '}}' after card entry, got {}",
                                                describe_byte(other)
                                            ),
                                        });
                                    }
                                }
                            }
                            other => {
                                return Err(CatalogScaleError::InvalidStream {
                                    reason: format!(
                                        "expected card name string or '}}' in \"data\", got {}",
                                        describe_byte(other)
                                    ),
                                });
                            }
                        }
                    }
                } else {
                    if key == "meta" {
                        saw_meta = true;
                    }
                    scanner.skip_json_value()?;
                }

                scanner.skip_ws()?;
                match scanner.peek_byte()? {
                    Some(b',') => {
                        let _ = scanner.next_byte()?;
                        scanner.skip_ws()?;
                        if scanner.peek_byte()? == Some(b'}') {
                            return Err(CatalogScaleError::InvalidStream {
                                reason: "trailing comma in top-level object".to_owned(),
                            });
                        }
                    }
                    Some(b'}') => {}
                    other => {
                        return Err(CatalogScaleError::InvalidStream {
                            reason: format!(
                                "expected ',' or '}}' in top-level object, got {}",
                                describe_byte(other)
                            ),
                        });
                    }
                }
            }
            other => {
                return Err(CatalogScaleError::InvalidStream {
                    reason: format!(
                        "expected top-level field name or '}}', got {}",
                        describe_byte(other)
                    ),
                });
            }
        }
    }

    scanner.skip_ws()?;
    if let Some(extra) = scanner.peek_byte()? {
        return Err(CatalogScaleError::InvalidStream {
            reason: format!("unexpected trailing byte 0x{extra:02x} after AtomicCards root object"),
        });
    }

    if !saw_data {
        return Err(CatalogScaleError::InvalidStream {
            reason: "missing top-level \"data\" object in AtomicCards payload".to_owned(),
        });
    }

    Ok(StreamStats {
        cards_read,
        faces_read,
        bytes_read: scanner.bytes_read,
        saw_meta,
    })
}

/// Converts a streamed [`AtomicStreamCard`] into an [`ef_mtg_importer::RawImportCard`],
/// validating its layout against the 23 official [`CardLayout`] variants.
pub fn atomic_card_to_raw_import(
    card: &AtomicStreamCard,
    set_code: &str,
    collector_number: &str,
) -> Result<RawImportCard, CatalogScaleError> {
    if card.faces.is_empty() {
        return Err(CatalogScaleError::InvalidStream {
            reason: format!("card `{}` has zero faces", card.name),
        });
    }

    let raw_layout = card
        .faces
        .iter()
        .find_map(|face| face.layout.as_deref())
        .unwrap_or("normal");
    let layout = CardLayout::from_mtgjson_layout(raw_layout).ok_or_else(|| {
        CatalogScaleError::UnsupportedLayout {
            card_name: card.name.clone(),
            layout: raw_layout.to_owned(),
        }
    })?;

    let mut color_identity = Vec::new();
    let mut keywords = Vec::new();
    let mut faces = Vec::with_capacity(card.faces.len());

    for entry in &card.faces {
        for color in &entry.color_identity {
            if !color_identity.iter().any(|existing| existing == color) {
                color_identity.push(color.clone());
            }
        }
        for kw in &entry.keywords {
            if !keywords.iter().any(|existing| existing == kw) {
                keywords.push(kw.clone());
            }
        }
        let face_name = entry
            .face_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| entry.name.trim())
            .to_owned();
        faces.push(RawImportFace {
            name: face_name,
            mana_cost: entry.mana_cost.clone(),
            type_line: entry.type_line.clone(),
            oracle_text: entry.text.clone().unwrap_or_default(),
            power: entry.power.clone(),
            toughness: entry.toughness.clone(),
            loyalty: entry.loyalty.clone(),
            defense: entry.defense.clone(),
            keywords: entry.keywords.clone(),
            color_identity: entry.color_identity.clone(),
        });
    }

    Ok(RawImportCard {
        name: card.name.clone(),
        set_code: set_code.to_owned(),
        collector_number: collector_number.to_owned(),
        layout,
        color_identity,
        keywords,
        faces,
    })
}

const MAX_STREAM_NESTING_DEPTH: usize = 64;
const MAX_STREAM_STRING_BYTES: usize = 1024 * 1024;
const MAX_STREAM_ENTRY_BYTES: usize = 4 * 1024 * 1024;

fn push_bounded_byte(
    out: &mut Vec<u8>,
    byte: u8,
    max_bytes: usize,
    kind: &str,
) -> Result<(), CatalogScaleError> {
    if out.len() >= max_bytes {
        return Err(CatalogScaleError::InvalidStream {
            reason: format!("{kind} exceeded maximum size of {max_bytes} bytes"),
        });
    }
    out.push(byte);
    Ok(())
}

fn push_expected_closer(stack: &mut Vec<u8>, opener: u8) -> Result<(), CatalogScaleError> {
    if stack.len() >= MAX_STREAM_NESTING_DEPTH {
        return Err(CatalogScaleError::InvalidStream {
            reason: format!("JSON nesting depth exceeded maximum of {MAX_STREAM_NESTING_DEPTH}"),
        });
    }
    let closer = if opener == b'[' { b']' } else { b'}' };
    stack.push(closer);
    Ok(())
}

fn pop_matching_closer(stack: &mut Vec<u8>, byte: u8) -> Result<(), CatalogScaleError> {
    match stack.pop() {
        Some(expected) if expected == byte => Ok(()),
        Some(expected) => Err(CatalogScaleError::InvalidStream {
            reason: format!(
                "mismatched JSON closing delimiter: expected '{}', got '{}'",
                expected as char, byte as char
            ),
        }),
        None => Err(CatalogScaleError::InvalidStream {
            reason: format!("unexpected JSON closing delimiter '{}'", byte as char),
        }),
    }
}

fn describe_byte(byte: Option<u8>) -> String {
    match byte {
        Some(b) if b.is_ascii_graphic() => format!("'{}'", b as char),
        Some(b) => format!("0x{b:02x}"),
        None => "EOF".to_owned(),
    }
}

struct JsonStreamScanner<R: Read> {
    reader: BufReader<R>,
    peeked: Option<u8>,
    bytes_read: u64,
    scratch: Vec<u8>,
}

impl<R: Read> JsonStreamScanner<R> {
    fn new(reader: R) -> Self {
        Self {
            reader: BufReader::with_capacity(64 * 1024, reader),
            peeked: None,
            bytes_read: 0,
            scratch: Vec::with_capacity(2048),
        }
    }

    fn peek_byte(&mut self) -> Result<Option<u8>, CatalogScaleError> {
        if let Some(b) = self.peeked {
            return Ok(Some(b));
        }
        let buf = self
            .reader
            .fill_buf()
            .map_err(|source| CatalogScaleError::Io {
                path: "<stream>".to_owned(),
                source,
            })?;
        if let Some(&b) = buf.first() {
            self.reader.consume(1);
            self.bytes_read = self.bytes_read.saturating_add(1);
            self.peeked = Some(b);
            Ok(Some(b))
        } else {
            Ok(None)
        }
    }

    fn next_byte(&mut self) -> Result<Option<u8>, CatalogScaleError> {
        if let Some(b) = self.peeked.take() {
            return Ok(Some(b));
        }
        let buf = self
            .reader
            .fill_buf()
            .map_err(|source| CatalogScaleError::Io {
                path: "<stream>".to_owned(),
                source,
            })?;
        if let Some(&b) = buf.first() {
            self.reader.consume(1);
            self.bytes_read = self.bytes_read.saturating_add(1);
            Ok(Some(b))
        } else {
            Ok(None)
        }
    }

    fn skip_bom(&mut self) -> Result<(), CatalogScaleError> {
        if self.peek_byte()? == Some(0xEF) {
            let _ = self.next_byte()?;
            let b2 = self.next_byte()?;
            let b3 = self.next_byte()?;
            if b2 != Some(0xBB) || b3 != Some(0xBF) {
                return Err(CatalogScaleError::InvalidStream {
                    reason: "invalid UTF-8 BOM prefix".to_owned(),
                });
            }
        }
        Ok(())
    }

    fn skip_ws(&mut self) -> Result<(), CatalogScaleError> {
        while let Some(b) = self.peek_byte()? {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                let _ = self.next_byte()?;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), CatalogScaleError> {
        self.skip_ws()?;
        match self.next_byte()? {
            Some(b) if b == expected => Ok(()),
            other => Err(CatalogScaleError::InvalidStream {
                reason: format!(
                    "expected '{}', got {}",
                    expected as char,
                    describe_byte(other)
                ),
            }),
        }
    }

    fn read_json_string_raw(&mut self, out: &mut Vec<u8>) -> Result<(), CatalogScaleError> {
        self.skip_ws()?;
        let open = self.next_byte()?;
        if open != Some(b'"') {
            return Err(CatalogScaleError::InvalidStream {
                reason: format!("expected '\"', got {}", describe_byte(open)),
            });
        }
        push_bounded_byte(out, b'"', MAX_STREAM_STRING_BYTES, "JSON string")?;
        let mut escaped = false;
        loop {
            let Some(b) = self.next_byte()? else {
                return Err(CatalogScaleError::InvalidStream {
                    reason: "unterminated JSON string".to_owned(),
                });
            };
            push_bounded_byte(out, b, MAX_STREAM_STRING_BYTES, "JSON string")?;
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                return Ok(());
            }
        }
    }

    fn read_json_string(&mut self) -> Result<String, CatalogScaleError> {
        self.scratch.clear();
        let mut raw = std::mem::take(&mut self.scratch);
        let res = self.read_json_string_raw(&mut raw);
        let parsed = res.and_then(|()| {
            serde_json::from_slice::<String>(&raw).map_err(|err| CatalogScaleError::InvalidStream {
                reason: format!("invalid JSON string literal: {err}"),
            })
        });
        self.scratch = raw;
        parsed
    }

    fn read_json_array_raw(&mut self) -> Result<Vec<u8>, CatalogScaleError> {
        self.skip_ws()?;
        let open = self.next_byte()?;
        if open != Some(b'[') {
            return Err(CatalogScaleError::InvalidStream {
                reason: format!(
                    "expected '[' for card faces array, got {}",
                    describe_byte(open)
                ),
            });
        }
        let mut out = Vec::with_capacity(512);
        out.push(b'[');
        let mut stack = vec![b']'];
        let mut in_string = false;
        let mut escaped = false;

        while !stack.is_empty() {
            let Some(b) = self.next_byte()? else {
                return Err(CatalogScaleError::InvalidStream {
                    reason: "unterminated JSON array in \"data\"".to_owned(),
                });
            };
            push_bounded_byte(&mut out, b, MAX_STREAM_ENTRY_BYTES, "card face array")?;
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
            } else {
                match b {
                    b'"' => in_string = true,
                    b'[' | b'{' => push_expected_closer(&mut stack, b)?,
                    b']' | b'}' => pop_matching_closer(&mut stack, b)?,
                    _ => {}
                }
            }
        }
        Ok(out)
    }

    fn skip_json_value(&mut self) -> Result<(), CatalogScaleError> {
        self.skip_ws()?;
        match self.peek_byte()? {
            Some(b'"') => {
                self.scratch.clear();
                let mut raw = std::mem::take(&mut self.scratch);
                let res = self.read_json_string_raw(&mut raw);
                self.scratch = raw;
                res
            }
            Some(b'{' | b'[') => {
                let open = self.next_byte()?.unwrap_or(b'{');
                let mut stack = Vec::new();
                push_expected_closer(&mut stack, open)?;
                let mut in_string = false;
                let mut escaped = false;
                while !stack.is_empty() {
                    let Some(b) = self.next_byte()? else {
                        return Err(CatalogScaleError::InvalidStream {
                            reason: "unterminated nested JSON container".to_owned(),
                        });
                    };
                    if in_string {
                        if escaped {
                            escaped = false;
                        } else if b == b'\\' {
                            escaped = true;
                        } else if b == b'"' {
                            in_string = false;
                        }
                    } else {
                        match b {
                            b'"' => in_string = true,
                            b'{' | b'[' => push_expected_closer(&mut stack, b)?,
                            b'}' | b']' => pop_matching_closer(&mut stack, b)?,
                            _ => {}
                        }
                    }
                }
                Ok(())
            }
            Some(b't') => self.expect_literal(b"true"),
            Some(b'f') => self.expect_literal(b"false"),
            Some(b'n') => self.expect_literal(b"null"),
            Some(b'-' | b'0'..=b'9') => {
                let _ = self.next_byte()?;
                while let Some(b) = self.peek_byte()? {
                    if matches!(b, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
                        let _ = self.next_byte()?;
                    } else {
                        break;
                    }
                }
                Ok(())
            }
            other => Err(CatalogScaleError::InvalidStream {
                reason: format!(
                    "unexpected token {} while skipping JSON value",
                    describe_byte(other)
                ),
            }),
        }
    }

    fn expect_literal(&mut self, literal: &[u8]) -> Result<(), CatalogScaleError> {
        for &expected in literal {
            let got = self.next_byte()?;
            if got != Some(expected) {
                return Err(CatalogScaleError::InvalidStream {
                    reason: format!(
                        "invalid JSON literal (expected '{}', got {})",
                        expected as char,
                        describe_byte(got)
                    ),
                });
            }
        }
        Ok(())
    }
}
