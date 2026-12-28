//! Compact deterministic `EFDECK1:<base32>-<crc32hex>` deck share code codec.
//!
//! Wire format inside the unpadded uppercase RFC 4648 base32 payload:
//! - `version`: `u8` (`1`)
//! - `format`: `u8` (`DeckFormat::tag`)
//! - `declared_bracket`: `u8` (`0` = none, `1..=5` = Bracket 1..5)
//! - `commander_color_identity`: `u8` (6-bit `W/U/B/R/G/C` mask)
//! - `name_len`: varint (`0..=128`) + UTF-8 deck name bytes
//! - `entry_count`: varint (`0..=512`)
//! - Repeated canonicalized entries sorted by `(section, normalized_name, name)`:
//!   - `section`: `u8` (`DeckSection::tag`)
//!   - `quantity`: varint (`1..=250`)
//!   - `mana_value`: varint (`0..=255`)
//!   - `flags`: `u8` (`CARD_FLAG_*`)
//!   - `pip_mask`: `u8` (6-bit mask of non-zero `W/U/B/R/G/C` pips)
//!   - For each set bit in `pip_mask` (`W, U, B, R, G, C`): `pip_count` varint (`u32`)
//!   - `card_name_len`: varint (`1..=128`) + UTF-8 card name bytes
//!
//! The trailing `-<crc32hex>` is 8 uppercase hexadecimal digits of the IEEE 802.3
//! CRC-32 computed over the exact ASCII bytes of `"EFDECK1:<base32>"`.

use std::collections::BTreeMap;

use crate::base32;
use crate::crc32::crc32_ieee;
use crate::error::ShareDiffError;
use crate::types::{
    CARD_FLAGS_VALID_MASK, COLOR_IDENTITY_B, COLOR_IDENTITY_C, COLOR_IDENTITY_G, COLOR_IDENTITY_R,
    COLOR_IDENTITY_U, COLOR_IDENTITY_VALID_MASK, COLOR_IDENTITY_W, ColorPips, DeckCard, DeckFormat,
    DeckSection, DeckSnapshot, collapse_whitespace, normalize_card_name,
};

/// Required versioned prefix for share codes emitted by this crate.
pub const SHARE_CODE_PREFIX: &str = "EFDECK1:";
/// Current binary wire format version.
pub const SHARE_CODE_VERSION: u8 = 1;
/// Maximum allowed raw binary payload size in bytes.
pub const MAX_PAYLOAD_BYTES: usize = 8 * 1024;
/// Maximum allowed share code string length in bytes.
pub const MAX_SHARE_CODE_LEN: usize = 16 * 1024;
/// Maximum allowed number of canonical deck entries.
pub const MAX_ENTRIES: usize = 512;
/// Maximum allowed deck name length in UTF-8 bytes.
pub const MAX_DECK_NAME_BYTES: usize = 128;
/// Maximum allowed card name length in UTF-8 bytes.
pub const MAX_CARD_NAME_BYTES: usize = 128;
/// Maximum allowed quantity per canonical `(section, card)` entry.
pub const MAX_CARD_QUANTITY: u16 = 250;

/// Produces a validated, deterministically sorted [`DeckSnapshot`] with
/// duplicate `(section, normalized_name)` entries coalesced by summing quantities.
pub fn canonicalize_deck(deck: &DeckSnapshot) -> Result<DeckSnapshot, ShareDiffError> {
    let clean_deck_name = collapse_whitespace(&deck.name);
    if clean_deck_name.len() > MAX_DECK_NAME_BYTES {
        return Err(ShareDiffError::DeckNameTooLong {
            actual: clean_deck_name.len(),
            max: MAX_DECK_NAME_BYTES,
        });
    }

    if let Some(bracket) = deck.declared_bracket
        && !(1..=5).contains(&bracket)
    {
        return Err(ShareDiffError::InvalidBracket { actual: bracket });
    }

    let invalid_ci_bits = deck.commander_color_identity & !COLOR_IDENTITY_VALID_MASK;
    if invalid_ci_bits != 0 {
        return Err(ShareDiffError::InvalidFlagBits {
            field: "commander_color_identity",
            bits: invalid_ci_bits,
        });
    }

    let mut merged: BTreeMap<(DeckSection, String), DeckCard> = BTreeMap::new();
    for card in &deck.cards {
        let display_name = collapse_whitespace(&card.name);
        if display_name.is_empty() || display_name.len() > MAX_CARD_NAME_BYTES {
            return Err(ShareDiffError::InvalidCardNameLength {
                actual: display_name.len(),
                max: MAX_CARD_NAME_BYTES,
            });
        }

        if card.quantity == 0 || card.quantity > MAX_CARD_QUANTITY {
            return Err(ShareDiffError::InvalidQuantity {
                card: display_name,
                actual: u32::from(card.quantity),
                max: MAX_CARD_QUANTITY,
            });
        }

        let invalid_card_bits = card.flags & !CARD_FLAGS_VALID_MASK;
        if invalid_card_bits != 0 {
            return Err(ShareDiffError::InvalidFlagBits {
                field: "card.flags",
                bits: invalid_card_bits,
            });
        }

        let norm = normalize_card_name(&display_name);
        let key = (card.section, norm);
        if let Some(existing) = merged.get_mut(&key) {
            let combined = u32::from(existing.quantity) + u32::from(card.quantity);
            if combined > u32::from(MAX_CARD_QUANTITY) {
                return Err(ShareDiffError::InvalidQuantity {
                    card: existing.name.clone(),
                    actual: combined,
                    max: MAX_CARD_QUANTITY,
                });
            }
            existing.quantity = combined as u16;
            existing.mana_value = existing.mana_value.max(card.mana_value);
            existing.flags |= card.flags;
            existing.pips = ColorPips::new(
                existing.pips.w.max(card.pips.w),
                existing.pips.u.max(card.pips.u),
                existing.pips.b.max(card.pips.b),
                existing.pips.r.max(card.pips.r),
                existing.pips.g.max(card.pips.g),
                existing.pips.c.max(card.pips.c),
            );
        } else {
            if merged.len() >= MAX_ENTRIES {
                return Err(ShareDiffError::TooManyEntries {
                    actual: merged.len().saturating_add(1),
                    max: MAX_ENTRIES,
                });
            }
            merged.insert(
                key,
                DeckCard {
                    section: card.section,
                    name: display_name,
                    quantity: card.quantity,
                    mana_value: card.mana_value,
                    pips: card.pips,
                    flags: card.flags,
                },
            );
        }
    }

    Ok(DeckSnapshot {
        name: clean_deck_name,
        format: deck.format,
        declared_bracket: deck.declared_bracket,
        commander_color_identity: deck.commander_color_identity,
        cards: merged.into_values().collect(),
    })
}

/// Encodes `deck` into a compact, deterministic `EFDECK1:<base32>-<crc32hex>` share code.
pub fn encode_share_code(deck: &DeckSnapshot) -> Result<String, ShareDiffError> {
    let canonical = canonicalize_deck(deck)?;
    let mut payload = Vec::with_capacity(32 + canonical.cards.len().saturating_mul(16));

    payload.push(SHARE_CODE_VERSION);
    payload.push(canonical.format.tag());
    payload.push(canonical.declared_bracket.unwrap_or(0));
    payload.push(canonical.commander_color_identity);

    write_varint(&mut payload, canonical.name.len() as u32);
    payload.extend_from_slice(canonical.name.as_bytes());
    write_varint(&mut payload, canonical.cards.len() as u32);

    for card in &canonical.cards {
        payload.push(card.section.tag());
        write_varint(&mut payload, u32::from(card.quantity));
        write_varint(&mut payload, u32::from(card.mana_value));
        payload.push(card.flags);
        let pip_mask = card.pips.mask();
        payload.push(pip_mask);
        if (pip_mask & COLOR_IDENTITY_W) != 0 {
            write_varint(&mut payload, card.pips.w);
        }
        if (pip_mask & COLOR_IDENTITY_U) != 0 {
            write_varint(&mut payload, card.pips.u);
        }
        if (pip_mask & COLOR_IDENTITY_B) != 0 {
            write_varint(&mut payload, card.pips.b);
        }
        if (pip_mask & COLOR_IDENTITY_R) != 0 {
            write_varint(&mut payload, card.pips.r);
        }
        if (pip_mask & COLOR_IDENTITY_G) != 0 {
            write_varint(&mut payload, card.pips.g);
        }
        if (pip_mask & COLOR_IDENTITY_C) != 0 {
            write_varint(&mut payload, card.pips.c);
        }
        write_varint(&mut payload, card.name.len() as u32);
        payload.extend_from_slice(card.name.as_bytes());

        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err(ShareDiffError::PayloadTooLarge {
                actual: payload.len(),
                max: MAX_PAYLOAD_BYTES,
            });
        }
    }

    let encoded_payload = base32::encode_unpadded(&payload);
    let mut code = String::with_capacity(SHARE_CODE_PREFIX.len() + encoded_payload.len() + 1 + 8);
    code.push_str(SHARE_CODE_PREFIX);
    code.push_str(&encoded_payload);

    let checksum = crc32_ieee(code.as_bytes());
    code.push('-');
    push_hex_u32_upper(&mut code, checksum);

    if code.len() > MAX_SHARE_CODE_LEN {
        return Err(ShareDiffError::ShareCodeTooLarge {
            actual: code.len(),
            max: MAX_SHARE_CODE_LEN,
        });
    }

    Ok(code)
}

/// Decodes and strictly validates an `EFDECK1:<base32>-<crc32hex>` share code.
pub fn decode_share_code(input: &str) -> Result<DeckSnapshot, ShareDiffError> {
    let trimmed = input.trim();
    if trimmed.len() > MAX_SHARE_CODE_LEN {
        return Err(ShareDiffError::ShareCodeTooLarge {
            actual: trimmed.len(),
            max: MAX_SHARE_CODE_LEN,
        });
    }

    let body = trimmed
        .strip_prefix(SHARE_CODE_PREFIX)
        .ok_or(ShareDiffError::InvalidPrefix {
            expected: SHARE_CODE_PREFIX,
        })?;

    let (b32_payload, checksum_hex) = body
        .split_once('-')
        .ok_or(ShareDiffError::InvalidChecksumFormat)?;
    if checksum_hex.contains('-') || checksum_hex.len() != 8 {
        return Err(ShareDiffError::InvalidChecksumFormat);
    }

    let provided_crc = parse_hex_u32_upper(checksum_hex)?;
    let prefix_and_payload_len = SHARE_CODE_PREFIX.len() + b32_payload.len();
    let expected_crc = crc32_ieee(&trimmed.as_bytes()[..prefix_and_payload_len]);
    if provided_crc != expected_crc {
        return Err(ShareDiffError::ChecksumMismatch {
            expected: expected_crc,
            actual: provided_crc,
        });
    }

    let payload = base32::decode_unpadded(b32_payload)?;
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(ShareDiffError::PayloadTooLarge {
            actual: payload.len(),
            max: MAX_PAYLOAD_BYTES,
        });
    }

    let mut cursor = ByteCursor::new(&payload);
    let version = cursor.read_u8("version")?;
    if version != SHARE_CODE_VERSION {
        return Err(ShareDiffError::UnsupportedVersion {
            actual: version,
            supported: SHARE_CODE_VERSION,
        });
    }

    let format_tag = cursor.read_u8("format")?;
    let format = DeckFormat::from_tag(format_tag)
        .ok_or(ShareDiffError::InvalidFormatTag { value: format_tag })?;

    let bracket_raw = cursor.read_u8("declared_bracket")?;
    let declared_bracket = match bracket_raw {
        0 => None,
        1..=5 => Some(bracket_raw),
        other => return Err(ShareDiffError::InvalidBracket { actual: other }),
    };

    let commander_color_identity = cursor.read_u8("commander_color_identity")?;
    let invalid_ci_bits = commander_color_identity & !COLOR_IDENTITY_VALID_MASK;
    if invalid_ci_bits != 0 {
        return Err(ShareDiffError::InvalidFlagBits {
            field: "commander_color_identity",
            bits: invalid_ci_bits,
        });
    }

    let name_len = cursor.read_varint("name_len")? as usize;
    if name_len > MAX_DECK_NAME_BYTES {
        return Err(ShareDiffError::DeckNameTooLong {
            actual: name_len,
            max: MAX_DECK_NAME_BYTES,
        });
    }
    let name_bytes = cursor.read_bytes(name_len, "deck_name")?;
    let name = std::str::from_utf8(name_bytes)
        .map_err(|err| ShareDiffError::InvalidUtf8 {
            field: "deck_name",
            valid_up_to: err.valid_up_to(),
        })?
        .to_string();

    let entry_count = cursor.read_varint("entry_count")? as usize;
    if entry_count > MAX_ENTRIES {
        return Err(ShareDiffError::TooManyEntries {
            actual: entry_count,
            max: MAX_ENTRIES,
        });
    }

    let mut cards = Vec::with_capacity(entry_count);
    for _ in 0..entry_count {
        let section_tag = cursor.read_u8("section")?;
        let section = DeckSection::from_tag(section_tag)
            .ok_or(ShareDiffError::InvalidSectionTag { value: section_tag })?;

        let quantity_u32 = cursor.read_varint("quantity")?;
        let mana_value_u32 = cursor.read_varint("mana_value")?;
        if mana_value_u32 > u32::from(u8::MAX) {
            return Err(ShareDiffError::VarintOverflow {
                field: "mana_value",
            });
        }

        let flags = cursor.read_u8("card.flags")?;
        let invalid_card_bits = flags & !CARD_FLAGS_VALID_MASK;
        if invalid_card_bits != 0 {
            return Err(ShareDiffError::InvalidFlagBits {
                field: "card.flags",
                bits: invalid_card_bits,
            });
        }

        let pip_mask = cursor.read_u8("pip_mask")?;
        let invalid_pip_bits = pip_mask & !COLOR_IDENTITY_VALID_MASK;
        if invalid_pip_bits != 0 {
            return Err(ShareDiffError::InvalidFlagBits {
                field: "pip_mask",
                bits: invalid_pip_bits,
            });
        }

        let w = if (pip_mask & COLOR_IDENTITY_W) != 0 {
            cursor.read_varint("pip_w")?
        } else {
            0
        };
        let u = if (pip_mask & COLOR_IDENTITY_U) != 0 {
            cursor.read_varint("pip_u")?
        } else {
            0
        };
        let b = if (pip_mask & COLOR_IDENTITY_B) != 0 {
            cursor.read_varint("pip_b")?
        } else {
            0
        };
        let r = if (pip_mask & COLOR_IDENTITY_R) != 0 {
            cursor.read_varint("pip_r")?
        } else {
            0
        };
        let g = if (pip_mask & COLOR_IDENTITY_G) != 0 {
            cursor.read_varint("pip_g")?
        } else {
            0
        };
        let c = if (pip_mask & COLOR_IDENTITY_C) != 0 {
            cursor.read_varint("pip_c")?
        } else {
            0
        };

        let card_name_len = cursor.read_varint("card_name_len")? as usize;
        if card_name_len == 0 || card_name_len > MAX_CARD_NAME_BYTES {
            return Err(ShareDiffError::InvalidCardNameLength {
                actual: card_name_len,
                max: MAX_CARD_NAME_BYTES,
            });
        }
        let card_name_bytes = cursor.read_bytes(card_name_len, "card_name")?;
        let card_name = std::str::from_utf8(card_name_bytes)
            .map_err(|err| ShareDiffError::InvalidUtf8 {
                field: "card_name",
                valid_up_to: err.valid_up_to(),
            })?
            .to_string();

        if quantity_u32 == 0 || quantity_u32 > u32::from(MAX_CARD_QUANTITY) {
            return Err(ShareDiffError::InvalidQuantity {
                card: card_name,
                actual: quantity_u32,
                max: MAX_CARD_QUANTITY,
            });
        }

        cards.push(DeckCard {
            section,
            name: card_name,
            quantity: quantity_u32 as u16,
            mana_value: mana_value_u32 as u8,
            pips: ColorPips::new(w, u, b, r, g, c),
            flags,
        });
    }

    if cursor.remaining() != 0 {
        return Err(ShareDiffError::TrailingBytes {
            remaining: cursor.remaining(),
        });
    }

    canonicalize_deck(&DeckSnapshot {
        name,
        format,
        declared_bracket,
        commander_color_identity,
        cards,
    })
}

fn write_varint(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7F) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

struct ByteCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ByteCursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    const fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self, field: &'static str) -> Result<u8, ShareDiffError> {
        let byte = *self
            .bytes
            .get(self.pos)
            .ok_or(ShareDiffError::TruncatedPayload { field })?;
        self.pos += 1;
        Ok(byte)
    }

    fn read_bytes(&mut self, len: usize, field: &'static str) -> Result<&'a [u8], ShareDiffError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(ShareDiffError::TruncatedPayload { field })?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(ShareDiffError::TruncatedPayload { field })?;
        self.pos = end;
        Ok(slice)
    }

    fn read_varint(&mut self, field: &'static str) -> Result<u32, ShareDiffError> {
        let mut result: u32 = 0;
        let mut shift: u32 = 0;
        loop {
            let byte = self.read_u8(field)?;
            let low = u32::from(byte & 0x7F);
            if shift >= 28 && low > 0x0F {
                return Err(ShareDiffError::VarintOverflow { field });
            }
            result |= low << shift;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift >= 35 {
                return Err(ShareDiffError::VarintOverflow { field });
            }
        }
    }
}

fn push_hex_u32_upper(out: &mut String, value: u32) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for shift in (0..8).rev() {
        let nibble = ((value >> (shift * 4)) & 0x0F) as usize;
        out.push(char::from(HEX[nibble]));
    }
}

fn parse_hex_u32_upper(hex: &str) -> Result<u32, ShareDiffError> {
    let mut value: u32 = 0;
    for byte in hex.bytes() {
        let digit = match byte {
            b'0'..=b'9' => u32::from(byte - b'0'),
            b'A'..=b'F' => u32::from(byte - b'A') + 10,
            _ => return Err(ShareDiffError::InvalidChecksumFormat),
        };
        value = (value << 4) | digit;
    }
    Ok(value)
}
