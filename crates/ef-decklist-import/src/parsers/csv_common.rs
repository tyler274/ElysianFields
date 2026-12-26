//! RFC 4180-compliant CSV line parser and field escaper (handles quoted commas and `""` escapes).

/// Parses a single logical CSV record line into fields.
#[must_use]
pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' && current.trim().is_empty() {
            current.clear();
            in_quotes = true;
        } else if ch == ',' {
            fields.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    fields.push(current.trim().to_string());
    fields
}

/// Parses a full CSV document into logical rows (handling CRLF/LF and multiline quoted fields).
#[must_use]
pub fn parse_csv_records(input: &str) -> Vec<(usize, Vec<String>)> {
    let mut records = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    let mut line_number = 1usize;
    let mut record_start_line = 1usize;
    let mut field_started = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                if ch == '\n' {
                    line_number += 1;
                }
                field.push(ch);
            }
        } else {
            match ch {
                '"' if !field_started || field.trim().is_empty() => {
                    field.clear();
                    in_quotes = true;
                    field_started = true;
                }
                ',' => {
                    row.push(field.trim().to_string());
                    field.clear();
                    field_started = false;
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(field.trim().to_string());
                    field.clear();
                    field_started = false;
                    if row.iter().any(|c| !c.is_empty()) {
                        records.push((record_start_line, std::mem::take(&mut row)));
                    } else {
                        row.clear();
                    }
                    line_number += 1;
                    record_start_line = line_number;
                }
                '\n' => {
                    row.push(field.trim().to_string());
                    field.clear();
                    field_started = false;
                    if row.iter().any(|c| !c.is_empty()) {
                        records.push((record_start_line, std::mem::take(&mut row)));
                    } else {
                        row.clear();
                    }
                    line_number += 1;
                    record_start_line = line_number;
                }
                _ => {
                    field.push(ch);
                    if !ch.is_whitespace() {
                        field_started = true;
                    }
                }
            }
        }
    }

    if field_started || !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        if row.iter().any(|c| !c.is_empty()) {
            records.push((record_start_line, row));
        }
    }

    records
}

/// Escapes a CSV field according to RFC 4180 (quotes when containing `,`, `"`, `\n`, or `\r`).
#[must_use]
pub fn escape_csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        let escaped = value.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        value.to_string()
    }
}

/// Interprets common CSV foil/finish strings.
#[must_use]
pub fn parse_foil_flags(raw: &str) -> (bool, bool) {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "etched" | "e" | "foil_etched" | "foil-etched" => (false, true),
        "foil" | "f" | "true" | "1" | "yes" | "y" => (true, false),
        _ => (false, false),
    }
}
