//! Lightweight, panic-free XML helpers for MTGO `.dek` and Cockatrice `.cod` files.

/// A parsed XML opening or self-closing tag with its decoded attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlStartTag {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub self_closing: bool,
    pub body_start: usize,
    pub tag_end: usize,
}

impl XmlStartTag {
    /// Looks up an attribute by case-insensitive ASCII name.
    #[must_use]
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

/// Escapes special XML characters for attribute values and element text.
#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Unescapes standard XML entities and numeric character references (`&#...;`, `&#x...;`).
#[must_use]
pub fn unescape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx + 1..];
        if let Some(semi_idx) = after_amp.find(';') {
            let entity = &after_amp[..semi_idx];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after_amp[semi_idx + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}

/// Strips XML comments (`<!-- ... -->`) and processing instructions (`<? ... ?>`).
#[must_use]
pub fn strip_xml_comments_and_pi(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut idx = 0;
    let bytes = xml.as_bytes();
    while idx < bytes.len() {
        if xml[idx..].starts_with("<!--") {
            if let Some(end) = xml[idx + 4..].find("-->") {
                idx += 4 + end + 3;
                continue;
            }
            break;
        }
        if xml[idx..].starts_with("<?") {
            if let Some(end) = xml[idx + 2..].find("?>") {
                idx += 2 + end + 2;
                continue;
            }
            break;
        }
        let Some(ch) = xml[idx..].chars().next() else {
            break;
        };
        out.push(ch);
        idx += ch.len_utf8();
    }
    out
}

/// Replaces XML comments (`<!-- ... -->`) and processing instructions (`<? ... ?>`)
/// with ASCII spaces while preserving newlines so byte offsets map to exact 1-based lines.
#[must_use]
pub fn blank_xml_comments_and_pi(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut idx = 0;
    let bytes = xml.as_bytes();
    while idx < bytes.len() {
        if xml[idx..].starts_with("<!--") {
            let end = xml[idx + 4..]
                .find("-->")
                .map_or(bytes.len(), |rel| idx + 4 + rel + 3);
            for ch in xml[idx..end].chars() {
                if ch == '\n' {
                    out.push('\n');
                } else {
                    for _ in 0..ch.len_utf8() {
                        out.push(' ');
                    }
                }
            }
            idx = end;
            continue;
        }
        if xml[idx..].starts_with("<?") {
            let end = xml[idx + 2..]
                .find("?>")
                .map_or(bytes.len(), |rel| idx + 2 + rel + 2);
            for ch in xml[idx..end].chars() {
                if ch == '\n' {
                    out.push('\n');
                } else {
                    for _ in 0..ch.len_utf8() {
                        out.push(' ');
                    }
                }
            }
            idx = end;
            continue;
        }
        let Some(ch) = xml[idx..].chars().next() else {
            break;
        };
        out.push(ch);
        idx += ch.len_utf8();
    }
    out
}

/// Computes the 1-based line number for a UTF-8 byte offset within `src`.
#[must_use]
pub fn line_number_at_offset(src: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(src.len());
    let safe_end = if src.is_char_boundary(clamped) {
        clamped
    } else {
        (0..=clamped)
            .rev()
            .find(|&i| src.is_char_boundary(i))
            .unwrap_or(0)
    };
    src[..safe_end].bytes().filter(|&b| b == b'\n').count() + 1
}

/// Parses all start/self-closing tags matching `target_name` (case-insensitive) in `xml`.
#[must_use]
pub fn find_start_tags(xml: &str, target_name: &str) -> Vec<XmlStartTag> {
    find_start_tags_with_offsets(xml, target_name)
        .into_iter()
        .map(|(_, tag)| tag)
        .collect()
}

/// Parses all start/self-closing tags matching `target_name` together with their start byte offsets.
#[must_use]
pub fn find_start_tags_with_offsets(xml: &str, target_name: &str) -> Vec<(usize, XmlStartTag)> {
    let mut tags = Vec::new();
    let mut cursor = 0;
    while let Some(rel_lt) = xml[cursor..].find('<') {
        let lt = cursor + rel_lt;
        let after_lt = &xml[lt + 1..];
        if after_lt.starts_with('/') || after_lt.starts_with('!') || after_lt.starts_with('?') {
            cursor = lt + 1;
            continue;
        }
        let Some(gt_rel) = find_tag_close(after_lt) else {
            break;
        };
        let inside = after_lt[..gt_rel].trim();
        let (content, self_closing) = if let Some(stripped) = inside.strip_suffix('/') {
            (stripped.trim(), true)
        } else {
            (inside, false)
        };
        let name_end = content
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(content.len());
        let name = &content[..name_end];
        let tag_end = lt + 1 + gt_rel + 1;
        if name.eq_ignore_ascii_case(target_name) {
            let attr_part = content[name_end..].trim();
            let attributes = parse_attributes(attr_part);
            tags.push((
                lt,
                XmlStartTag {
                    name: name.to_string(),
                    attributes,
                    self_closing,
                    body_start: tag_end,
                    tag_end,
                },
            ));
        }
        cursor = tag_end;
    }
    tags
}

/// Extracts inner text between `<tag ...>` and `</tag>` for the first matching tag.
#[must_use]
pub fn extract_element_text(xml: &str, tag_name: &str) -> Option<String> {
    let start = find_start_tags(xml, tag_name).into_iter().next()?;
    if start.self_closing {
        return Some(String::new());
    }
    let close_needle = format!("</{tag_name}>");
    let lower_rest = xml[start.body_start..].to_ascii_lowercase();
    let lower_close = close_needle.to_ascii_lowercase();
    let end_rel = lower_rest.find(&lower_close)?;
    let inner = &xml[start.body_start..start.body_start + end_rel];
    Some(unescape_xml(inner.trim()))
}

/// Extracts `(start_tag, inner_xml)` pairs for top-level matching elements in a single O(L) pass.
///
/// Tracks nesting depth for same-name elements so nested overlapping tags (for example a
/// `<zone>` nested inside another `<zone>`) are skipped instead of duplicated across matches.
#[must_use]
pub fn find_elements(xml: &str, tag_name: &str) -> Vec<(XmlStartTag, String)> {
    let mut result = Vec::new();
    let mut cursor = 0;
    let mut depth: usize = 0;
    let mut active_open: Option<XmlStartTag> = None;

    while let Some(rel_lt) = xml[cursor..].find('<') {
        let lt = cursor + rel_lt;
        let after_lt = &xml[lt + 1..];
        if after_lt.starts_with('!') || after_lt.starts_with('?') {
            cursor = lt + 1;
            continue;
        }
        if let Some(after_slash) = after_lt.strip_prefix('/') {
            let Some(gt_rel) = find_tag_close(after_slash) else {
                break;
            };
            let close_raw = after_slash[..gt_rel].trim();
            let close_end = close_raw
                .find(|c: char| c.is_whitespace() || c == '/')
                .unwrap_or(close_raw.len());
            let close_name = &close_raw[..close_end];
            let tag_end = lt + 2 + gt_rel + 1;
            if depth > 0 && close_name.eq_ignore_ascii_case(tag_name) {
                depth -= 1;
                if depth == 0
                    && let Some(start) = active_open.take()
                {
                    let inner = xml[start.body_start..lt].to_string();
                    result.push((start, inner));
                }
            }
            cursor = tag_end;
            continue;
        }

        let Some(gt_rel) = find_tag_close(after_lt) else {
            break;
        };
        let inside = after_lt[..gt_rel].trim();
        let (content, self_closing) = if let Some(stripped) = inside.strip_suffix('/') {
            (stripped.trim(), true)
        } else {
            (inside, false)
        };
        let name_end = content
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(content.len());
        let name = &content[..name_end];
        let tag_end = lt + 1 + gt_rel + 1;

        if name.eq_ignore_ascii_case(tag_name) {
            if self_closing {
                if depth == 0 {
                    let attr_part = content[name_end..].trim();
                    let attributes = parse_attributes(attr_part);
                    result.push((
                        XmlStartTag {
                            name: name.to_string(),
                            attributes,
                            self_closing: true,
                            body_start: tag_end,
                            tag_end,
                        },
                        String::new(),
                    ));
                }
            } else if depth == 0 {
                let attr_part = content[name_end..].trim();
                let attributes = parse_attributes(attr_part);
                active_open = Some(XmlStartTag {
                    name: name.to_string(),
                    attributes,
                    self_closing: false,
                    body_start: tag_end,
                    tag_end,
                });
                depth = 1;
            } else {
                depth += 1;
            }
        }
        cursor = tag_end;
    }

    result
}

/// Finds the index of the closing `>` outside single- or double-quoted attributes.
fn find_tag_close(s: &str) -> Option<usize> {
    let mut in_quote: Option<char> = None;
    for (idx, ch) in s.char_indices() {
        match in_quote {
            Some(q) if ch == q => in_quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => in_quote = Some(ch),
            None if ch == '>' => return Some(idx),
            None => {}
        }
    }
    None
}

/// Parses XML attributes `key="value"` or `key='value'`.
fn parse_attributes(input: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut chars = input.char_indices().peekable();

    while let Some(&(idx, ch)) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        let key_start = idx;
        while let Some(&(_, c)) = chars.peek() {
            if c == '=' || c.is_whitespace() {
                break;
            }
            chars.next();
        }
        let key_end = chars.peek().map_or(input.len(), |&(i, _)| i);
        let key = input[key_start..key_end].trim();
        if key.is_empty() {
            chars.next();
            continue;
        }

        while let Some(&(_, c)) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
            } else {
                break;
            }
        }
        if chars.peek().map(|&(_, c)| c) != Some('=') {
            continue;
        }
        chars.next(); // consume '='
        while let Some(&(_, c)) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
            } else {
                break;
            }
        }

        let Some(&(_, quote)) = chars.peek() else {
            break;
        };
        if quote == '"' || quote == '\'' {
            chars.next();
            let val_start = chars.peek().map_or(input.len(), |&(i, _)| i);
            while let Some(&(_, c)) = chars.peek() {
                if c == quote {
                    break;
                }
                chars.next();
            }
            let val_end = chars.peek().map_or(input.len(), |&(i, _)| i);
            if chars.peek().is_some() {
                chars.next(); // consume closing quote
            }
            let val = unescape_xml(&input[val_start..val_end]);
            attrs.push((key.to_string(), val));
        } else {
            let val_start = chars.peek().map_or(input.len(), |&(i, _)| i);
            while let Some(&(_, c)) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                chars.next();
            }
            let val_end = chars.peek().map_or(input.len(), |&(i, _)| i);
            attrs.push((key.to_string(), unescape_xml(&input[val_start..val_end])));
        }
    }

    attrs
}
