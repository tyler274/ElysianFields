//! Parser and transpiler for XMage `CardTestPlayerBase` / `CardTestMultiPlayerBase` Java snippets.

use std::collections::BTreeMap;

use ef_mtg_rules::FormatRules;
use ef_mtg_scenario_dsl::ScenarioBuilder;

use crate::error::XmageOracleError;
use crate::ir::{
    MAX_ORACLE_INPUT_BYTES, MAX_PLACE_CARD_COPIES, OracleTrace, TraceAssertion, TraceEvent,
    TracePhase, TraceSourceKind, TraceZone,
};

const FMT_NAME: &str = "xmage_java";

/// Maximum iterations allowed when unrolling a single bounded `for` loop.
pub const MAX_FOR_LOOP_ITERS: usize = 64;

/// Maximum total lines emitted by bounded `for`-loop expansion per snippet.
pub const MAX_FOR_LOOP_TOTAL_EMITTED: usize = 256;

/// Maximum nesting depth allowed when unrolling bounded `for` loops.
const MAX_FOR_LOOP_NESTING: usize = 4;

/// Maximum positive step magnitude accepted by stepped counted `for` loops.
const MAX_FOR_LOOP_STEP: i64 = 16;

/// Maximum recursion depth allowed when inlining same-file private Java helper methods.
pub const MAX_HELPER_INLINE_DEPTH: usize = 3;

/// Maximum body lines permitted for an inlineable private Java helper method.
pub const MAX_HELPER_INLINE_LINES: usize = 64;

/// Maximum total lines emitted by [`inline_private_helpers`].
const MAX_HELPER_INLINE_TOTAL_LINES: usize = 512;

/// Parsed loop specification used internally by [`expand_bounded_for_loops`].
enum ForLoopSpec {
    Counted { var: String, values: Vec<i64> },
    ForEach { var: String, values: Vec<String> },
}

/// Evaluates a simple deterministic integer expression supporting literals,
/// `int_vars` lookup, optional `(int)` / `(long)` casts, unary `-`/`+`,
/// parentheses, and checked `+`, `-`, `*`.
fn eval_simple_int_expr(raw: &str, int_vars: &BTreeMap<String, i64>) -> Option<i64> {
    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
        vars: &'a BTreeMap<String, i64>,
        depth: usize,
    }
    impl<'a> Parser<'a> {
        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
        }
        fn parse_expr(&mut self) -> Option<i64> {
            let mut acc = self.parse_term()?;
            loop {
                self.skip_ws();
                if self.pos >= self.bytes.len() {
                    break;
                }
                match self.bytes[self.pos] {
                    b'+' => {
                        self.pos += 1;
                        acc = acc.checked_add(self.parse_term()?)?;
                    }
                    b'-' => {
                        self.pos += 1;
                        acc = acc.checked_sub(self.parse_term()?)?;
                    }
                    _ => break,
                }
            }
            Some(acc)
        }
        fn parse_term(&mut self) -> Option<i64> {
            let mut acc = self.parse_unary()?;
            loop {
                self.skip_ws();
                if self.pos >= self.bytes.len() {
                    break;
                }
                match self.bytes[self.pos] {
                    b'*' => {
                        self.pos += 1;
                        acc = acc.checked_mul(self.parse_unary()?)?;
                    }
                    b'/' => {
                        self.pos += 1;
                        let rhs = self.parse_unary()?;
                        if rhs == 0 {
                            return None;
                        }
                        acc = acc.checked_div(rhs)?;
                    }
                    b'%' => {
                        self.pos += 1;
                        let rhs = self.parse_unary()?;
                        if rhs == 0 {
                            return None;
                        }
                        acc = acc.checked_rem(rhs)?;
                    }
                    _ => break,
                }
            }
            Some(acc)
        }
        fn parse_unary(&mut self) -> Option<i64> {
            self.skip_ws();
            if self.depth > 16 || self.pos >= self.bytes.len() {
                return None;
            }
            if self.bytes[self.pos] == b'-' {
                self.pos += 1;
                self.depth += 1;
                let inner = self.parse_unary();
                self.depth -= 1;
                return inner?.checked_neg();
            }
            if self.bytes[self.pos] == b'+' {
                self.pos += 1;
                self.depth += 1;
                let inner = self.parse_unary();
                self.depth -= 1;
                return inner;
            }
            // Optional `(int)` / `(long)` cast prefix or `Integer.valueOf(...)` / `Long.valueOf(...)`.
            let rest = std::str::from_utf8(&self.bytes[self.pos..]).ok()?;
            for cast in ["(int)", "(long)"] {
                if rest.starts_with(cast) {
                    self.pos += cast.len();
                    self.depth += 1;
                    let inner = self.parse_unary();
                    self.depth -= 1;
                    return inner;
                }
            }
            for wrapper in ["Integer.valueOf(", "Long.valueOf("] {
                if rest.starts_with(wrapper) {
                    self.pos += wrapper.len();
                    self.depth += 1;
                    let inner = self.parse_expr()?;
                    self.depth -= 1;
                    self.skip_ws();
                    if self.pos >= self.bytes.len() || self.bytes[self.pos] != b')' {
                        return None;
                    }
                    self.pos += 1;
                    return Some(inner);
                }
            }
            if self.bytes[self.pos] == b'(' {
                self.pos += 1;
                self.depth += 1;
                let v = self.parse_expr()?;
                self.depth -= 1;
                self.skip_ws();
                if self.pos >= self.bytes.len() || self.bytes[self.pos] != b')' {
                    return None;
                }
                self.pos += 1;
                return Some(v);
            }
            let start = self.pos;
            if self.bytes[self.pos].is_ascii_digit() {
                while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                    self.pos += 1;
                }
                let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                return s.parse::<i64>().ok();
            }
            if is_ident_byte(self.bytes[self.pos]) {
                while self.pos < self.bytes.len() && is_ident_byte(self.bytes[self.pos]) {
                    self.pos += 1;
                }
                let ident = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                return self.vars.get(ident).copied();
            }
            None
        }
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut p = Parser {
        bytes: trimmed.as_bytes(),
        pos: 0,
        vars: int_vars,
        depth: 0,
    };
    let val = p.parse_expr()?;
    p.skip_ws();
    if p.pos == p.bytes.len() {
        Some(val)
    } else {
        None
    }
}

/// Parses a local `String[]`, `Player[]`, `int[]`, or `List<String>` literal declaration.
fn parse_array_or_list_decl(stmt: &str) -> Option<(String, Vec<String>)> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_mod = body
        .strip_prefix("private ")
        .or_else(|| body.strip_prefix("protected "))
        .or_else(|| body.strip_prefix("public "))
        .unwrap_or(body);
    let no_static = no_mod.strip_prefix("static ").unwrap_or(no_mod);
    let no_final = no_static.strip_prefix("final ").unwrap_or(no_static);
    let rest = no_final
        .strip_prefix("String[] ")
        .or_else(|| no_final.strip_prefix("String [] "))
        .or_else(|| no_final.strip_prefix("Player[] "))
        .or_else(|| no_final.strip_prefix("int[] "))
        .or_else(|| no_final.strip_prefix("List<String> "))?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if !is_ident(ident) {
        return None;
    }
    let vals = parse_iterable_values(rhs.trim(), &BTreeMap::new())?;
    Some((ident.to_owned(), vals))
}

/// Parses inline array/list expressions such as `new String[]{"a", "b"}`,
/// `{"a", "b"}`, `Arrays.asList("a", "b")`, `List.of("a", "b")`,
/// `new Player[]{playerA, playerB}`, or `new int[]{1, 2}`.
fn parse_iterable_values(
    expr: &str,
    array_vars: &BTreeMap<String, Vec<String>>,
) -> Option<Vec<String>> {
    let trimmed = expr.trim();
    if let Some(existing) = array_vars.get(trimmed) {
        return Some(existing.clone());
    }
    let inner = if let Some(s) = trimmed
        .strip_prefix("new String[]")
        .or_else(|| trimmed.strip_prefix("new String []"))
        .or_else(|| trimmed.strip_prefix("new Player[]"))
        .or_else(|| trimmed.strip_prefix("new int[]"))
        .map(str::trim)
        .and_then(|s| s.strip_prefix('{'))
        .and_then(|s| s.strip_suffix('}'))
    {
        s
    } else if let Some(s) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        s
    } else {
        trimmed
            .strip_prefix("Arrays.asList(")
            .or_else(|| trimmed.strip_prefix("List.of("))
            .and_then(|s| s.strip_suffix(')'))?
    };
    let items = split_args(inner, 0).ok()?;
    if items.len() > MAX_FOR_LOOP_ITERS {
        return None;
    }
    // Accept only literals or player tokens to keep unrolling deterministic.
    for item in &items {
        let t = item.trim();
        let is_str = t.len() >= 2 && t.starts_with('"') && t.ends_with('"');
        let is_int = t.parse::<i64>().is_ok();
        let is_player = matches!(t, "playerA" | "playerB" | "playerC" | "playerD");
        if !(is_str || is_int || is_player) {
            return None;
        }
    }
    Some(items)
}

/// Parses an extended bounded `for` loop header: ascending/descending counted
/// loops (unit or bounded step `1..=16`), `arr.length` upper bounds, or
/// enhanced `for (String|Player|int x : iterable)` loops.
fn parse_extended_for_spec(
    stmt: &str,
    int_vars: &BTreeMap<String, i64>,
    array_vars: &BTreeMap<String, Vec<String>>,
) -> Option<ForLoopSpec> {
    let trimmed = stmt.trim();
    let rest = trimmed.strip_prefix("for")?.trim_start();
    let after_open = rest.strip_prefix('(')?;
    let close_idx = find_matching_paren(after_open)?;
    let inner = after_open[..close_idx].trim();

    // Enhanced for-each: `for ([final] Type var : iterable)`
    if !inner.contains(';')
        && let Some((lhs, rhs)) = inner.split_once(':')
    {
        let lhs_clean = lhs.trim().strip_prefix("final ").unwrap_or(lhs.trim());
        let var = lhs_clean
            .strip_prefix("String ")
            .or_else(|| lhs_clean.strip_prefix("Player "))
            .or_else(|| lhs_clean.strip_prefix("int "))?
            .trim();
        if !is_ident(var) {
            return None;
        }
        let values = parse_iterable_values(rhs.trim(), array_vars)?;
        return Some(ForLoopSpec::ForEach {
            var: var.to_owned(),
            values,
        });
    }

    // Counted loop with `<`, `<=`, `>`, `>=` and unit/bounded step.
    let mut parts = inner.split(';');
    let init = parts.next()?.trim();
    let cond = parts.next()?.trim();
    let step = parts.next()?.trim();
    if parts.next().is_some() {
        return None;
    }

    let mut aug_ints = int_vars.clone();
    for (arr_name, vals) in array_vars {
        if let Ok(len_i64) = i64::try_from(vals.len()) {
            aug_ints.insert(format!("{arr_name}.length"), len_i64);
        }
    }
    let resolve_bound = |expr: &str| -> Option<i64> {
        let e = expr.trim();
        if let Some((arr, _)) = e.split_once(".length")
            && is_ident(arr.trim())
            && let Some(vals) = array_vars.get(arr.trim())
        {
            let len_i64 = i64::try_from(vals.len()).ok()?;
            let replaced = e.replace(&format!("{}.length", arr.trim()), &len_i64.to_string());
            return eval_simple_int_expr(&replaced, int_vars);
        }
        eval_simple_int_expr(e, &aug_ints)
    };

    let init_rest = init
        .strip_prefix("final ")
        .unwrap_or(init)
        .strip_prefix("int ")?
        .trim();
    let (lhs, start_raw) = init_rest.split_once('=')?;
    let var = lhs.trim();
    if !is_ident(var) {
        return None;
    }
    let start = resolve_bound(start_raw)?;

    let (cond_var, op, end_raw) = if let Some((l, r)) = cond.split_once("<=") {
        (l.trim(), "<=", r.trim())
    } else if let Some((l, r)) = cond.split_once(">=") {
        (l.trim(), ">=", r.trim())
    } else if let Some((l, r)) = cond.split_once('<') {
        (l.trim(), "<", r.trim())
    } else if let Some((l, r)) = cond.split_once('>') {
        (l.trim(), ">", r.trim())
    } else {
        return None;
    };
    if cond_var != var {
        return None;
    }
    let end = resolve_bound(end_raw)?;

    let sc: String = step.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let delta: i64 = if sc == format!("{var}++") || sc == format!("++{var}") {
        1
    } else if sc == format!("{var}--") || sc == format!("--{var}") {
        -1
    } else if let Some(k) = sc.strip_prefix(&format!("{var}+=")) {
        let v = k.parse::<i64>().ok()?;
        if (1..=MAX_FOR_LOOP_STEP).contains(&v) {
            v
        } else {
            return None;
        }
    } else if let Some(k) = sc.strip_prefix(&format!("{var}-=")) {
        let v = k.parse::<i64>().ok()?;
        if (1..=MAX_FOR_LOOP_STEP).contains(&v) {
            -v
        } else {
            return None;
        }
    } else if let Some(k) = sc.strip_prefix(&format!("{var}={var}+")) {
        let v = k.parse::<i64>().ok()?;
        if (1..=MAX_FOR_LOOP_STEP).contains(&v) {
            v
        } else {
            return None;
        }
    } else {
        let k = sc.strip_prefix(&format!("{var}={var}-"))?;
        let v = k.parse::<i64>().ok()?;
        if (1..=MAX_FOR_LOOP_STEP).contains(&v) {
            -v
        } else {
            return None;
        }
    };

    let mut values = Vec::new();
    let mut cur = start;
    loop {
        let keep = match op {
            "<" => cur < end,
            "<=" => cur <= end,
            ">" => cur > end,
            ">=" => cur >= end,
            _ => false,
        };
        if !keep {
            break;
        }
        if values.len() >= MAX_FOR_LOOP_ITERS {
            return None;
        }
        values.push(cur);
        cur = cur.checked_add(delta)?;
    }

    Some(ForLoopSpec::Counted {
        var: var.to_owned(),
        values,
    })
}

/// Substitutes loop index `var` and tracked `arr[var]` accesses outside strings.
fn subst_loop_body(
    line: &str,
    var: &str,
    replacement: &str,
    array_vars: &BTreeMap<String, Vec<String>>,
    idx_val: Option<i64>,
) -> String {
    let mut cur = line.to_owned();
    if let Some(i_val) = idx_val
        && let Ok(idx_usize) = usize::try_from(i_val)
    {
        for (arr_name, vals) in array_vars {
            if let Some(elem) = vals.get(idx_usize) {
                let needle = format!("{arr_name}[{var}]");
                if cur.contains(&needle) {
                    cur = replace_outside_strings(&cur, &needle, elem);
                }
            }
        }
    }
    subst_ident_outside_strings(&cur, var, replacement)
}

fn replace_outside_strings(line: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || !line.contains(needle) {
        return line.to_owned();
    }
    let bytes = line.as_bytes();
    let nb = needle.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;
    while i < bytes.len() {
        if in_string {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if bytes[i] == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(nb) {
            out.push_str(replacement);
            i += nb.len();
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Parsed header of a bounded ascending integer `for` loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundedForHeader {
    /// Loop index identifier (for example, `"i"`).
    pub var: String,
    /// Inclusive starting value.
    pub start: i64,
    /// Ending bound value.
    pub end: i64,
    /// `true` for `<=`, `false` for `<`.
    pub inclusive: bool,
}

impl BoundedForHeader {
    /// Materializes the sequence of index values when bounded by [`MAX_FOR_LOOP_ITERS`].
    #[must_use]
    pub fn iter_values(&self) -> Option<Vec<i64>> {
        let last = if self.inclusive {
            self.end
        } else {
            self.end.checked_sub(1)?
        };
        if last < self.start {
            return Some(Vec::new());
        }
        let span = i128::from(last) - i128::from(self.start) + 1;
        if span <= 0 || span > MAX_FOR_LOOP_ITERS as i128 {
            return None;
        }
        let count = usize::try_from(span).ok()?;
        let mut out = Vec::with_capacity(count);
        for offset in 0..count {
            let off_i64 = i64::try_from(offset).ok()?;
            out.push(self.start.checked_add(off_i64)?);
        }
        Some(out)
    }
}

/// Parses a bounded ascending integer `for` loop header such as
/// `for (int i = 0; i < 6; i++)`, `<=`, `++i`, `i += 1`, or `i = i + 1`.
#[must_use]
pub fn parse_bounded_for_header(
    stmt: &str,
    int_vars: &BTreeMap<String, i64>,
) -> Option<BoundedForHeader> {
    let trimmed = stmt.trim();
    let rest = trimmed.strip_prefix("for")?.trim_start();
    let after_open = rest.strip_prefix('(')?;
    let close_idx = find_matching_paren(after_open)?;
    let inner = after_open[..close_idx].trim();
    let mut parts = inner.split(';');
    let init = parts.next()?.trim();
    let cond = parts.next()?.trim();
    let step = parts.next()?.trim();
    if parts.next().is_some() {
        return None;
    }

    let init_rest = init
        .strip_prefix("final ")
        .unwrap_or(init)
        .strip_prefix("int ")?
        .trim();
    let (lhs, start_raw) = init_rest.split_once('=')?;
    let var = lhs.trim();
    if !is_ident(var) {
        return None;
    }
    let start = resolve_int_or_var(start_raw.trim(), int_vars)?;

    let (cond_var, inclusive, end_raw) = if let Some((l, r)) = cond.split_once("<=") {
        (l.trim(), true, r.trim())
    } else if let Some((l, r)) = cond.split_once('<') {
        (l.trim(), false, r.trim())
    } else {
        return None;
    };
    if cond_var != var {
        return None;
    }
    let end = resolve_int_or_var(end_raw, int_vars)?;

    let step_compact: String = step.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let valid_step = step_compact == format!("{var}++")
        || step_compact == format!("++{var}")
        || step_compact == format!("{var}+=1")
        || step_compact == format!("{var}={var}+1");
    if !valid_step {
        return None;
    }

    Some(BoundedForHeader {
        var: var.to_owned(),
        start,
        end,
        inclusive,
    })
}

/// Replaces whole-identifier occurrences of `ident` outside double-quoted strings.
#[must_use]
pub fn subst_ident_outside_strings(line: &str, ident: &str, replacement: &str) -> String {
    if ident.is_empty() || !line.contains(ident) {
        return line.to_owned();
    }
    let bytes = line.as_bytes();
    let ident_bytes = ident.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        if in_string {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if bytes[i] == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(ident_bytes) {
            let prev_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
            let after = i + ident_bytes.len();
            let next_ok = after == bytes.len() || !is_ident_byte(bytes[after]);
            if prev_ok && next_ok {
                out.push_str(replacement);
                i = after;
                continue;
            }
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Expands bounded integer and enhanced for-each `for` loops (single-line,
/// multi-line with same-line or next-line `{`, and braceless single-statement
/// forms) into `(line_no, statement)` pairs.
///
/// Unrecognized, unbounded, or oversized loops are preserved verbatim so
/// callers handle or reject them honestly.
#[must_use]
pub fn expand_bounded_for_loops(
    lines: &[(usize, String)],
    int_vars: &BTreeMap<String, i64>,
) -> Vec<(usize, String)> {
    let mut out = Vec::with_capacity(lines.len());
    let mut local_ints = int_vars.clone();
    let mut local_arrays: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let _ = expand_for_loops_inner(
        lines,
        &mut local_ints,
        &mut local_arrays,
        0,
        MAX_FOR_LOOP_TOTAL_EMITTED,
        &mut out,
    );
    out
}

/// Evaluates a pure deterministic boolean expression composed of `true`/`false`,
/// parentheses, `!`, `&&`, `||`, and integer comparisons (`==`, `!=`, `<=`, `>=`,
/// `<`, `>`) over known constants. Returns `None` on any dynamic/runtime expression.
fn eval_const_bool_expr(raw: &str, int_vars: &BTreeMap<String, i64>) -> Option<bool> {
    fn strip_outer_parens(s: &str) -> &str {
        let mut cur = s.trim();
        while cur.starts_with('(')
            && cur.ends_with(')')
            && find_matching_paren(&cur[1..]).is_some_and(|idx| idx + 2 == cur.len())
        {
            cur = cur[1..cur.len() - 1].trim();
        }
        cur
    }

    fn split_top_level<'a>(s: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
        let bytes = s.as_bytes();
        let op_b = op.as_bytes();
        let mut depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        let mut i = 0usize;
        while i + op_b.len() <= bytes.len() {
            let b = bytes[i];
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
                i += 1;
                continue;
            }
            if b == b'"' {
                in_string = true;
            } else if b == b'(' {
                depth += 1;
            } else if b == b')' {
                depth = depth.saturating_sub(1);
            } else if depth == 0 && bytes[i..].starts_with(op_b) {
                return Some((s[..i].trim(), s[i + op_b.len()..].trim()));
            }
            i += 1;
        }
        None
    }

    let expr = strip_outer_parens(raw);
    if expr == "true" {
        return Some(true);
    }
    if expr == "false" {
        return Some(false);
    }
    if let Some((lhs, rhs)) = split_top_level(expr, "||") {
        let l = eval_const_bool_expr(lhs, int_vars)?;
        let r = eval_const_bool_expr(rhs, int_vars)?;
        return Some(l || r);
    }
    if let Some((lhs, rhs)) = split_top_level(expr, "&&") {
        let l = eval_const_bool_expr(lhs, int_vars)?;
        let r = eval_const_bool_expr(rhs, int_vars)?;
        return Some(l && r);
    }
    if let Some(inner) = expr.strip_prefix('!') {
        return Some(!eval_const_bool_expr(inner, int_vars)?);
    }
    for (op, cmp) in [
        ("==", 0u8),
        ("!=", 1),
        ("<=", 2),
        (">=", 3),
        ("<", 4),
        (">", 5),
    ] {
        if let Some((lhs, rhs)) = split_top_level(expr, op) {
            let l = eval_simple_int_expr(lhs, int_vars)?;
            let r = eval_simple_int_expr(rhs, int_vars)?;
            return Some(match cmp {
                0 => l == r,
                1 => l != r,
                2 => l <= r,
                3 => l >= r,
                4 => l < r,
                _ => l > r,
            });
        }
    }
    None
}

/// Parses a `[private|public|protected] [static] [final] (int|long) ident = <int expr>;`
/// declaration using `int_vars` for already-bound constants.
fn parse_int_const_decl_with_vars(
    stmt: &str,
    int_vars: &BTreeMap<String, i64>,
) -> Option<(String, i64)> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let without_vis = body
        .strip_prefix("private ")
        .or_else(|| body.strip_prefix("protected "))
        .or_else(|| body.strip_prefix("public "))
        .unwrap_or(body);
    let without_static = without_vis.strip_prefix("static ").unwrap_or(without_vis);
    let without_final = without_static
        .strip_prefix("final ")
        .unwrap_or(without_static);
    let rest = without_final
        .strip_prefix("int ")
        .or_else(|| without_final.strip_prefix("long "))?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if !is_ident(ident) {
        return None;
    }
    let val = eval_simple_int_expr(rhs.trim(), int_vars)?;
    Some((ident.to_owned(), val))
}

enum ConstIfOutcome {
    NotFolded,
    Folded(usize),
    Overflowed,
}

fn next_non_empty_starts_with_else(lines: &[(usize, String)], start_idx: usize) -> bool {
    for (_, l) in &lines[start_idx..] {
        let t = l.trim();
        if t.is_empty() {
            continue;
        }
        return t == "else" || t.starts_with("else ") || t.starts_with("else{");
    }
    false
}

/// Scans `lines` outside double-quoted strings and collects identifiers mutated
/// via `++`/`--`, compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`), or plain
/// reassignment (`ident = ...`, excluding declarations and equality checks).
fn collect_mutated_idents(lines: &[(usize, String)]) -> std::collections::BTreeSet<String> {
    let mut mutated = std::collections::BTreeSet::new();
    for (_, raw) in lines {
        let mut in_str = false;
        let mut escaped = false;
        let bytes = raw.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if in_str {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_str = false;
                }
                i += 1;
                continue;
            }
            if b == b'"' {
                in_str = true;
                i += 1;
                continue;
            }
            // Prefix `++ident` or `--ident`.
            if i + 2 < bytes.len()
                && ((b == b'+' && bytes[i + 1] == b'+') || (b == b'-' && bytes[i + 1] == b'-'))
            {
                let mut j = i + 2;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && is_ident_byte(bytes[j]) && !bytes[j].is_ascii_digit() {
                    let start = j;
                    while j < bytes.len() && is_ident_byte(bytes[j]) {
                        j += 1;
                    }
                    if let Ok(ident) = std::str::from_utf8(&bytes[start..j]) {
                        mutated.insert(ident.to_owned());
                    }
                    i = j;
                    continue;
                }
            }
            if is_ident_byte(b) && !b.is_ascii_digit() {
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                let ident = match std::str::from_utf8(&bytes[start..i]) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                // Skip whitespace after identifier to inspect mutation operator.
                let mut j = i;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                let rest = &bytes[j..];
                let is_inc_dec = rest.starts_with(b"++") || rest.starts_with(b"--");
                let is_compound = rest.starts_with(b"+=")
                    || rest.starts_with(b"-=")
                    || rest.starts_with(b"*=")
                    || rest.starts_with(b"/=")
                    || rest.starts_with(b"%=");
                let is_plain_assign = rest.starts_with(b"=") && !rest.starts_with(b"==");
                if is_inc_dec || is_compound {
                    mutated.insert(ident.to_owned());
                } else if is_plain_assign {
                    // Distinguish reassignment from declarations like `int x = 0;` or `final int x = 0;`.
                    let mut p = start;
                    while p > 0 && bytes[p - 1].is_ascii_whitespace() {
                        p -= 1;
                    }
                    let prev_end = p;
                    while p > 0 && is_ident_byte(bytes[p - 1]) {
                        p -= 1;
                    }
                    let prev_word = std::str::from_utf8(&bytes[p..prev_end]).unwrap_or("");
                    let is_decl_prefix = matches!(
                        prev_word,
                        "int"
                            | "long"
                            | "short"
                            | "byte"
                            | "boolean"
                            | "float"
                            | "double"
                            | "char"
                            | "var"
                            | "final"
                            | "String"
                            | "Permanent"
                            | "Card"
                            | "Player"
                            | "List"
                            | "Set"
                            | "Map"
                            | "Ability"
                            | "ManaOptions"
                            | "DeckTester"
                    );
                    let prev_char = if prev_end > 0 { bytes[prev_end - 1] } else { 0 };
                    if !is_decl_prefix && prev_char != b'>' && prev_char != b']' {
                        mutated.insert(ident.to_owned());
                    }
                }
                continue;
            }
            i += 1;
        }
    }
    mutated
}

/// Tries to constant-fold an `if (<const_cond>) ...` statement or block.
/// Uses a trial buffer so overflow propagates cleanly without partial writes.
fn try_fold_const_if(
    lines: &[(usize, String)],
    idx: usize,
    int_vars: &mut BTreeMap<String, i64>,
    array_vars: &mut BTreeMap<String, Vec<String>>,
    depth: usize,
    max_total_emitted: usize,
    out: &mut Vec<(usize, String)>,
) -> ConstIfOutcome {
    if depth >= MAX_FOR_LOOP_NESTING {
        return ConstIfOutcome::NotFolded;
    }
    let (line_no, ref raw) = lines[idx];
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix("if").map(str::trim_start) else {
        return ConstIfOutcome::NotFolded;
    };
    let Some(after_open) = rest.strip_prefix('(') else {
        return ConstIfOutcome::NotFolded;
    };
    let Some(close_idx) = find_matching_paren(after_open) else {
        return ConstIfOutcome::NotFolded;
    };
    let cond_str = &after_open[..close_idx];
    let Some(taken) = eval_const_bool_expr(cond_str, int_vars) else {
        return ConstIfOutcome::NotFolded;
    };
    let after_cond = after_open[close_idx + 1..].trim_start();

    let emit_trial = |chosen: &[(usize, String)],
                      int_vars: &mut BTreeMap<String, i64>,
                      array_vars: &mut BTreeMap<String, Vec<String>>,
                      out: &mut Vec<(usize, String)>|
     -> bool {
        let remaining = max_total_emitted.saturating_sub(out.len());
        let mut trial = Vec::new();
        let mut trial_ints = int_vars.clone();
        let mut trial_arrays = array_vars.clone();
        if expand_for_loops_inner(
            chosen,
            &mut trial_ints,
            &mut trial_arrays,
            depth + 1,
            remaining,
            &mut trial,
        ) || trial.len() > remaining
        {
            return false;
        }
        out.extend(trial);
        *int_vars = trial_ints;
        *array_vars = trial_arrays;
        true
    };

    // Form 1: single-line `if (cond) { ... } [else { ... }]`
    if let Some(body_after_open) = after_cond.strip_prefix('{') {
        if let Some(close_rel) = find_matching_brace(body_after_open) {
            let then_str = &body_after_open[..close_rel];
            let trailing = body_after_open[close_rel + 1..].trim();
            let (else_str, valid_tail) = if trailing.is_empty() {
                if next_non_empty_starts_with_else(lines, idx + 1) {
                    (None, false)
                } else {
                    (None, true)
                }
            } else if let Some(after_else) = trailing.strip_prefix("else").map(str::trim_start) {
                if let Some(eb) = after_else.strip_prefix('{')
                    && let Some(ec) = find_matching_brace(eb)
                    && eb[ec + 1..].trim().is_empty()
                {
                    (Some(&eb[..ec]), true)
                } else {
                    (None, false)
                }
            } else {
                (None, false)
            };
            if valid_tail {
                let chosen = if taken { Some(then_str) } else { else_str };
                if let Some(s) = chosen {
                    let stmts: Vec<(usize, String)> = split_statements_outside_delims(s)
                        .into_iter()
                        .map(|st| (line_no, st))
                        .collect();
                    if !emit_trial(&stmts, int_vars, array_vars, out) {
                        return ConstIfOutcome::Overflowed;
                    }
                }
                return ConstIfOutcome::Folded(idx + 1);
            }
            return ConstIfOutcome::NotFolded;
        }
        // Form 2: multi-line `if (cond) {\n ... \n} [else {\n ... \n}]`
        if body_after_open.trim().is_empty()
            && let Some(then_end) = find_closing_brace_line(lines, idx + 1)
        {
            let then_lines = &lines[idx + 1..then_end];
            let end_line = lines[then_end].1.trim();
            if end_line == "}" {
                if next_non_empty_starts_with_else(lines, then_end + 1) {
                    return ConstIfOutcome::NotFolded;
                }
                if taken && !emit_trial(then_lines, int_vars, array_vars, out) {
                    return ConstIfOutcome::Overflowed;
                }
                return ConstIfOutcome::Folded(then_end + 1);
            }
            if end_line == "} else {"
                && let Some(else_end) = find_closing_brace_line(lines, then_end + 1)
                && lines[else_end].1.trim() == "}"
            {
                let chosen = if taken {
                    then_lines
                } else {
                    &lines[then_end + 1..else_end]
                };
                if !emit_trial(chosen, int_vars, array_vars, out) {
                    return ConstIfOutcome::Overflowed;
                }
                return ConstIfOutcome::Folded(else_end + 1);
            }
        }
        return ConstIfOutcome::NotFolded;
    }

    // Form 3: braceless single-statement `if (cond) stmt;`
    if after_cond.ends_with(';') && !after_cond.contains('{') && !after_cond.starts_with("else") {
        if next_non_empty_starts_with_else(lines, idx + 1) {
            return ConstIfOutcome::NotFolded;
        }
        if taken {
            if out.len().saturating_add(1) > max_total_emitted {
                return ConstIfOutcome::Overflowed;
            }
            out.push((line_no, after_cond.to_owned()));
        }
        return ConstIfOutcome::Folded(idx + 1);
    }
    ConstIfOutcome::NotFolded
}

/// Returns `true` if expanding this block would exceed `max_total_emitted`.
fn expand_for_loops_inner(
    lines: &[(usize, String)],
    int_vars: &mut BTreeMap<String, i64>,
    array_vars: &mut BTreeMap<String, Vec<String>>,
    depth: usize,
    max_total_emitted: usize,
    out: &mut Vec<(usize, String)>,
) -> bool {
    let mutated_idents = collect_mutated_idents(lines);
    for m in &mutated_idents {
        let _ = int_vars.remove(m);
    }

    let mut idx = 0;
    while idx < lines.len() {
        let (line_no, ref raw) = lines[idx];
        let trimmed = raw.trim();
        if let Some((name, val)) = parse_int_const_decl_with_vars(trimmed, int_vars) {
            if mutated_idents.contains(&name) {
                let _ = int_vars.remove(&name);
            } else {
                int_vars.insert(name, val);
            }
            out.push((line_no, raw.clone()));
            idx += 1;
            continue;
        }
        if let Some((arr_name, vals)) = parse_array_or_list_decl(trimmed) {
            array_vars.insert(arr_name, vals);
            out.push((line_no, raw.clone()));
            idx += 1;
            continue;
        }
        if trimmed.starts_with("if") {
            match try_fold_const_if(
                lines,
                idx,
                int_vars,
                array_vars,
                depth,
                max_total_emitted,
                out,
            ) {
                ConstIfOutcome::Folded(next_idx) => {
                    idx = next_idx;
                    continue;
                }
                ConstIfOutcome::Overflowed => {
                    if depth > 0 {
                        return true;
                    }
                    // Top-level cap hit: preserve line verbatim and stop folding it.
                }
                ConstIfOutcome::NotFolded => {}
            }
        }
        if depth < MAX_FOR_LOOP_NESTING
            && trimmed.starts_with("for")
            && let Some(spec) = parse_extended_for_spec(trimmed, int_vars, array_vars)
            && let Some(after_header) = skip_for_header(trimmed)
        {
            let (var_name, replacements): (String, Vec<(String, Option<i64>)>) = match spec {
                ForLoopSpec::Counted { var, values } => (
                    var,
                    values
                        .into_iter()
                        .map(|v| (v.to_string(), Some(v)))
                        .collect(),
                ),
                ForLoopSpec::ForEach { var, values } => {
                    (var, values.into_iter().map(|v| (v, None)).collect())
                }
            };
            let after_header = after_header.trim_start();
            if let Some(body_after_open) = after_header.strip_prefix('{') {
                // Single-line `for (...) { stmt1; stmt2; }`
                if let Some(close_rel) = find_matching_brace(body_after_open) {
                    let body_str = &body_after_open[..close_rel];
                    let trailing = body_after_open[close_rel + 1..].trim();
                    if trailing.is_empty() {
                        let stmts = split_statements_outside_delims(body_str);
                        let est = replacements.len().saturating_mul(stmts.len());
                        if out.len().saturating_add(est) <= max_total_emitted {
                            for (val_str, idx_opt) in &replacements {
                                for s in &stmts {
                                    out.push((
                                        line_no,
                                        subst_loop_body(
                                            s, &var_name, val_str, array_vars, *idx_opt,
                                        ),
                                    ));
                                }
                            }
                            idx += 1;
                            continue;
                        }
                        if depth > 0 {
                            return true;
                        }
                    }
                } else if let Some(end_idx) = find_closing_brace_line(lines, idx + 1) {
                    let mut body_lines: Vec<(usize, String)> = Vec::new();
                    if !body_after_open.trim().is_empty() {
                        body_lines.push((line_no, body_after_open.trim().to_owned()));
                    }
                    body_lines.extend(lines[idx + 1..end_idx].iter().cloned());
                    let est = replacements.len().saturating_mul(body_lines.len());
                    if out.len().saturating_add(est) <= max_total_emitted {
                        let mut trial = Vec::with_capacity(est);
                        let mut overflowed = false;
                        let remaining = max_total_emitted.saturating_sub(out.len());
                        for (val_str, idx_opt) in &replacements {
                            let substituted: Vec<(usize, String)> = body_lines
                                .iter()
                                .map(|(ln, l)| {
                                    (
                                        *ln,
                                        subst_loop_body(
                                            l, &var_name, val_str, array_vars, *idx_opt,
                                        ),
                                    )
                                })
                                .collect();
                            let mut inner_ints = int_vars.clone();
                            if let Some(v) = idx_opt {
                                inner_ints.insert(var_name.clone(), *v);
                            }
                            let mut inner_arrays = array_vars.clone();
                            if expand_for_loops_inner(
                                &substituted,
                                &mut inner_ints,
                                &mut inner_arrays,
                                depth + 1,
                                remaining,
                                &mut trial,
                            ) || trial.len() > remaining
                            {
                                overflowed = true;
                                break;
                            }
                        }
                        if !overflowed {
                            out.extend(trial);
                            idx = end_idx + 1;
                            continue;
                        }
                    }
                    if depth > 0 {
                        return true;
                    }
                    // Top-level cap hit: preserve the entire loop block verbatim.
                    out.extend(lines[idx..=end_idx].iter().cloned());
                    idx = end_idx + 1;
                    continue;
                }
            } else if after_header.is_empty()
                && idx + 1 < lines.len()
                && lines[idx + 1].1.trim() == "{"
                && let Some(end_idx) = find_closing_brace_line(lines, idx + 2)
            {
                // Multi-line `for (...)\n{\n ... \n}`
                let body_lines = &lines[idx + 2..end_idx];
                let est = replacements.len().saturating_mul(body_lines.len());
                if out.len().saturating_add(est) <= max_total_emitted {
                    let mut trial = Vec::with_capacity(est);
                    let mut overflowed = false;
                    let remaining = max_total_emitted.saturating_sub(out.len());
                    for (val_str, idx_opt) in &replacements {
                        let substituted: Vec<(usize, String)> = body_lines
                            .iter()
                            .map(|(ln, l)| {
                                (
                                    *ln,
                                    subst_loop_body(l, &var_name, val_str, array_vars, *idx_opt),
                                )
                            })
                            .collect();
                        let mut inner_ints = int_vars.clone();
                        if let Some(v) = idx_opt {
                            inner_ints.insert(var_name.clone(), *v);
                        }
                        let mut inner_arrays = array_vars.clone();
                        if expand_for_loops_inner(
                            &substituted,
                            &mut inner_ints,
                            &mut inner_arrays,
                            depth + 1,
                            remaining,
                            &mut trial,
                        ) || trial.len() > remaining
                        {
                            overflowed = true;
                            break;
                        }
                    }
                    if !overflowed {
                        out.extend(trial);
                        idx = end_idx + 1;
                        continue;
                    }
                }
                if depth > 0 {
                    return true;
                }
                out.extend(lines[idx..=end_idx].iter().cloned());
                idx = end_idx + 1;
                continue;
            } else if after_header.ends_with(';') && !after_header.contains('{') {
                // Braceless single-statement `for (...) stmt;`
                let est = replacements.len();
                if out.len().saturating_add(est) <= max_total_emitted {
                    for (val_str, idx_opt) in &replacements {
                        out.push((
                            line_no,
                            subst_loop_body(after_header, &var_name, val_str, array_vars, *idx_opt),
                        ));
                    }
                    idx += 1;
                    continue;
                }
                if depth > 0 {
                    return true;
                }
            }
        }
        out.push((line_no, raw.clone()));
        idx += 1;
    }
    false
}

/// Parses a `[private|public|protected] [static] [final] (int|long) ident = <int expr>;` declaration.
#[must_use]
pub fn parse_int_const_decl(stmt: &str) -> Option<(String, i64)> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let without_vis = body
        .strip_prefix("private ")
        .or_else(|| body.strip_prefix("protected "))
        .or_else(|| body.strip_prefix("public "))
        .unwrap_or(body);
    let without_static = without_vis.strip_prefix("static ").unwrap_or(without_vis);
    let without_final = without_static
        .strip_prefix("final ")
        .unwrap_or(without_static);
    let rest = without_final
        .strip_prefix("int ")
        .or_else(|| without_final.strip_prefix("long "))?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if !is_ident(ident) {
        return None;
    }
    let val = eval_simple_int_expr(rhs.trim(), &BTreeMap::new())?;
    Some((ident.to_owned(), val))
}

/// Parses a `[final] Permanent ident = getPermanent("Card"[, playerX[.getId()][, assertExist]]);` declaration.
#[must_use]
pub fn parse_permanent_lookup_decl(
    stmt: &str,
    string_vars: &BTreeMap<String, String>,
) -> Option<(String, String, Option<String>)> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let rest = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("Permanent ")?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if !is_ident(ident) {
        return None;
    }
    let args_raw = rhs
        .trim()
        .strip_prefix("getPermanent(")
        .and_then(|s| s.strip_suffix(')'))?;
    let args = split_args(args_raw, 0).ok()?;
    let (name_arg, player) = match args.as_slice() {
        [n] => (n.as_str(), None),
        [n, p] => {
            let clean_p = p.trim().strip_suffix(".getId()").unwrap_or(p.trim());
            if !matches!(clean_p, "playerA" | "playerB" | "playerC" | "playerD") {
                return None;
            }
            (n.as_str(), Some(clean_p.to_owned()))
        }
        [n, p, flag] => {
            let flag_t = flag.trim();
            if flag_t != "true" && flag_t != "false" {
                return None;
            }
            let clean_p = p.trim().strip_suffix(".getId()").unwrap_or(p.trim());
            if !matches!(clean_p, "playerA" | "playerB" | "playerC" | "playerD") {
                return None;
            }
            (n.as_str(), Some(clean_p.to_owned()))
        }
        _ => return None,
    };
    let n = name_arg.trim();
    let card_name = if let Ok(lit) = unquote(n, 0, "getPermanent") {
        lit
    } else {
        string_vars.get(n)?.clone()
    };
    Some((ident.to_owned(), card_name, player))
}

fn compact_outside_strings(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_string = false;
    let mut escaped = false;
    for ch in raw.chars() {
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
        } else if !ch.is_ascii_whitespace() {
            out.push(ch);
        }
    }
    out
}

fn strip_balanced_outer_parens(raw: &str) -> &str {
    let mut cur = raw.trim();
    while cur.starts_with('(')
        && cur.ends_with(')')
        && find_matching_paren(&cur[1..]).is_some_and(|idx| idx + 2 == cur.len())
    {
        cur = cur[1..cur.len() - 1].trim();
    }
    cur
}

fn find_outside_strings_and_parens(haystack: &str, needle: &str) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let nb = needle.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0usize;
    while i + nb.len() <= bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
        } else if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && bytes[i..].starts_with(nb) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn is_junit_message_arg(msg: &str) -> bool {
    let t = msg.trim();
    t.starts_with('"') || t.contains('"')
}

/// Lowers safe, unambiguous JUnit `Assert.assertEquals([msg,] expected, actual)`
/// idioms into existing [`TraceAssertion`] variants.
///
/// Returns `None` when the expression is ambiguous or needs an IR variant that
/// does not exist (honest skip, zero guessing).
#[must_use]
pub fn lower_assert_equals_expr(
    args: &[String],
    players: &[String],
    perm_vars: &BTreeMap<String, (String, Option<String>)>,
    int_vars: &BTreeMap<String, i64>,
) -> Option<TraceAssertion> {
    let (expected_raw, actual_raw) = match args.len() {
        2 => (args[0].trim(), args[1].trim()),
        3 => {
            // Optional JUnit message must contain a string literal so numeric 3-arg calls fail closed.
            if !is_junit_message_arg(&args[0]) {
                return None;
            }
            (args[1].trim(), args[2].trim())
        }
        _ => return None,
    };
    let expected_i64 = eval_simple_int_expr(expected_raw, int_vars)?;
    let actual_compact = compact_outside_strings(strip_balanced_outer_parens(actual_raw));

    lower_int_getter_assertion(&actual_compact, expected_i64, players, perm_vars)
}

/// Lowers safe, unambiguous JUnit `Assert.assertTrue([msg,] cond)` expressions
/// into existing [`TraceAssertion`] variants when an exact equality holds.
#[must_use]
pub fn lower_assert_true_expr(
    args: &[String],
    players: &[String],
    perm_vars: &BTreeMap<String, (String, Option<String>)>,
    int_vars: &BTreeMap<String, i64>,
) -> Option<TraceAssertion> {
    let cond_raw = match args.len() {
        1 => args[0].trim(),
        2 => {
            if !is_junit_message_arg(&args[0]) {
                return None;
            }
            args[1].trim()
        }
        _ => return None,
    };
    let cond_clean = strip_balanced_outer_parens(cond_raw);
    // Exact zero-count emptiness checks (`<zone>.isEmpty()` == 0).
    if let Some(target_raw) = cond_clean.strip_suffix(".isEmpty()") {
        let target_compact = compact_outside_strings(strip_balanced_outer_parens(target_raw));
        if let Some(assertion) = lower_empty_zone_assertion(&target_compact, players) {
            return Some(assertion);
        }
    }
    let eq_idx = find_outside_strings_and_parens(cond_clean, "==")?;
    let lhs_t = cond_clean[..eq_idx].trim();
    let rhs_t = cond_clean[eq_idx + 2..].trim();
    let (expr_raw, expected_i64) = if let Some(v) = eval_simple_int_expr(rhs_t, int_vars) {
        (lhs_t, v)
    } else {
        let v = eval_simple_int_expr(lhs_t, int_vars)?;
        (rhs_t, v)
    };
    let compact = compact_outside_strings(strip_balanced_outer_parens(expr_raw));
    lower_int_getter_assertion(&compact, expected_i64, players, perm_vars)
}

fn lower_empty_zone_assertion(target_compact: &str, players: &[String]) -> Option<TraceAssertion> {
    if matches!(
        target_compact,
        "currentGame.getExile()" | "currentGame.getExile().getAllCards(currentGame)"
    ) {
        let player = players.first()?.clone();
        return Some(TraceAssertion::ZoneCardCount {
            player,
            zone: TraceZone::Exile,
            card_name: None,
            expected: 0,
        });
    }
    let (player, method) = split_player_getter(target_compact, players)?;
    match method {
        "getHand()" | "getHand().getCards(currentGame)" => Some(TraceAssertion::HandCount {
            player,
            expected: 0,
        }),
        "getGraveyard()" | "getGraveyard().getCards(currentGame)" => {
            Some(TraceAssertion::GraveyardCount {
                player,
                expected: 0,
            })
        }
        "getLibrary()" | "getLibrary().getCards(currentGame)" | "getLibrary().getCardList()" => {
            Some(TraceAssertion::ZoneCardCount {
                player,
                zone: TraceZone::Library,
                card_name: None,
                expected: 0,
            })
        }
        _ => None,
    }
}

/// Lowers a safe, assertion-only `runCode("...", turn, phase, player, (info, p, g) -> { ... })`
/// lambda (braced or braceless single-statement) into [`TraceAssertion`] items.
/// Returns `None` if the lambda body contains any non-assertion or mutating statement.
#[must_use]
pub fn lower_safe_run_code_lambda(
    stmt: &str,
    players: &[String],
    perm_vars: &BTreeMap<String, (String, Option<String>)>,
    int_vars: &BTreeMap<String, i64>,
) -> Option<Vec<TraceAssertion>> {
    let trimmed = stmt.trim().strip_suffix(';').unwrap_or(stmt.trim()).trim();
    let no_this = trimmed.strip_prefix("this.").unwrap_or(trimmed).trim();
    let run_args_str = no_this
        .strip_prefix("runCode(")
        .and_then(|s| s.strip_suffix(')'))?;
    let arrow_idx = find_outside_strings_and_parens(no_this, "->").or_else(|| {
        // When `->` sits inside `runCode(...)` parens, search inside `run_args_str`.
        find_outside_strings_and_parens(run_args_str, "->").map(|rel| "runCode(".len() + rel)
    })?;

    // Extract optional target player seat from the 4th argument of `runCode(...)`,
    // and lambda parameter names `(info, player_param, game_param)`.
    let before_arrow = &no_this["runCode(".len()..arrow_idx];
    let outer_args = split_args(before_arrow, 0).ok();
    let run_code_player: Option<String> = outer_args
        .as_ref()
        .and_then(|a| a.get(3))
        .map(|s| s.trim().to_owned())
        .filter(|s| players.iter().any(|p| p == s));
    let mut param_map: BTreeMap<String, String> = BTreeMap::new();
    if let Some(lp_open) = before_arrow.rfind('(')
        && let Some(lp_close) = before_arrow[lp_open + 1..].find(')')
    {
        let params_raw = &before_arrow[lp_open + 1..lp_open + 1 + lp_close];
        let p_list: Vec<&str> = params_raw.split(',').map(str::trim).collect();
        if p_list.len() == 3 {
            if is_ident(p_list[1])
                && let Some(ref seat) = run_code_player
                && p_list[1] != seat
            {
                param_map.insert(p_list[1].to_owned(), seat.clone());
            }
            if is_ident(p_list[2]) && p_list[2] != "currentGame" {
                param_map.insert(p_list[2].to_owned(), "currentGame".to_owned());
            }
        }
    }

    let after_arrow = no_this[arrow_idx + 2..].trim_start();
    let body_owned: String;
    let body = if let Some(body_after_open) = after_arrow.strip_prefix('{') {
        let close_brace = find_matching_brace(body_after_open)?;
        if body_after_open[close_brace + 1..].trim() != ")" {
            return None;
        }
        body_after_open[..close_brace].trim()
    } else {
        let single = after_arrow.strip_suffix(')')?;
        body_owned = single.trim().to_owned();
        body_owned.as_str()
    };
    if body.is_empty() {
        return None;
    }

    let stmts = split_statements_outside_delims(body);
    let mut local_ints = int_vars.clone();
    let mut local_perms = perm_vars.clone();
    let string_vars: BTreeMap<String, String> = BTreeMap::new();
    let mut assertions = Vec::with_capacity(stmts.len());
    for raw_s in stmts {
        let s_raw = raw_s
            .trim()
            .strip_suffix(';')
            .unwrap_or(raw_s.trim())
            .trim();
        if s_raw.is_empty() {
            continue;
        }
        let s_norm = subst_idents_simultaneous_outside_strings(s_raw, &param_map);
        let s = s_norm.trim();
        if let Some((name, val)) = parse_int_const_decl_with_vars(s, &local_ints) {
            local_ints.insert(name, val);
            continue;
        }
        if let Some((var_name, card_name, player_opt)) =
            parse_permanent_lookup_decl(s, &string_vars)
        {
            local_perms.insert(var_name, (card_name, player_opt));
            continue;
        }
        let open = s.find('(')?;
        let close = s.rfind(')')?;
        if close <= open || close + 1 != s.len() {
            return None;
        }
        let call = s[..open].trim();
        let args = split_args(&s[open + 1..close], 0).ok()?;
        let parsed = match call {
            "Assert.assertEquals" | "assertEquals" => {
                lower_assert_equals_expr(&args, players, &local_perms, &local_ints)?
            }
            "Assert.assertTrue" | "assertTrue" => {
                lower_assert_true_expr(&args, players, &local_perms, &local_ints)?
            }
            "assertLife" if args.len() == 2 => {
                let player = args[0].trim();
                if !players.iter().any(|p| p == player) {
                    return None;
                }
                let expected = i32::try_from(eval_simple_int_expr(&args[1], &local_ints)?).ok()?;
                TraceAssertion::Life {
                    player: player.to_owned(),
                    expected,
                }
            }
            "assertHandCount" if args.len() == 2 => {
                let player = args[0].trim();
                if !players.iter().any(|p| p == player) {
                    return None;
                }
                let expected = u32::try_from(eval_simple_int_expr(&args[1], &local_ints)?).ok()?;
                TraceAssertion::HandCount {
                    player: player.to_owned(),
                    expected,
                }
            }
            "assertGraveyardCount" if args.len() == 2 => {
                let player = args[0].trim();
                if !players.iter().any(|p| p == player) {
                    return None;
                }
                let expected = u32::try_from(eval_simple_int_expr(&args[1], &local_ints)?).ok()?;
                TraceAssertion::GraveyardCount {
                    player: player.to_owned(),
                    expected,
                }
            }
            "assertLibraryCount" if args.len() == 2 => {
                let player = args[0].trim();
                if !players.iter().any(|p| p == player) {
                    return None;
                }
                let expected = u32::try_from(eval_simple_int_expr(&args[1], &local_ints)?).ok()?;
                TraceAssertion::ZoneCardCount {
                    player: player.to_owned(),
                    zone: TraceZone::Library,
                    card_name: None,
                    expected,
                }
            }
            "assertExileCount" if args.len() == 1 => {
                let player = players.first()?.clone();
                let expected = u32::try_from(eval_simple_int_expr(&args[0], &local_ints)?).ok()?;
                TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Exile,
                    card_name: None,
                    expected,
                }
            }
            "assertCounterCount" if args.len() == 4 => {
                let player = args[0].trim();
                if !players.iter().any(|p| p == player) {
                    return None;
                }
                let card_name = unquote(&args[1], 0, "assertCounterCount").ok()?;
                let counter_kind = args[2].trim().trim_start_matches("CounterType.").to_owned();
                if counter_kind.is_empty() || counter_kind.contains('(') {
                    return None;
                }
                let expected = u32::try_from(eval_simple_int_expr(&args[3], &local_ints)?).ok()?;
                TraceAssertion::CounterCount {
                    player: player.to_owned(),
                    card_name,
                    counter_kind,
                    expected,
                }
            }
            _ => return None,
        };
        assertions.push(parsed);
    }
    if assertions.is_empty() {
        None
    } else {
        Some(assertions)
    }
}

fn lower_int_getter_assertion(
    actual_compact: &str,
    expected_i64: i64,
    players: &[String],
    perm_vars: &BTreeMap<String, (String, Option<String>)>,
) -> Option<TraceAssertion> {
    // Direct player getters (including `currentGame.getState().getPlayer(...)`).
    if let Some((player, method)) = split_player_getter(actual_compact, players) {
        return match method {
            "getLife()" => {
                let expected = i32::try_from(expected_i64).ok()?;
                Some(TraceAssertion::Life { player, expected })
            }
            "getHand().size()"
            | "getHandCount()"
            | "getHand().count(currentGame)"
            | "getHand().count(null,currentGame)"
            | "getHand().getCards(currentGame).size()" => {
                let expected = u32::try_from(expected_i64).ok()?;
                Some(TraceAssertion::HandCount { player, expected })
            }
            "getGraveyard().size()"
            | "getGraveyardCount()"
            | "getGraveyard().count(currentGame)"
            | "getGraveyard().count(null,currentGame)"
            | "getGraveyard().getCards(currentGame).size()" => {
                let expected = u32::try_from(expected_i64).ok()?;
                Some(TraceAssertion::GraveyardCount { player, expected })
            }
            "getLibrary().size()"
            | "getLibraryCount()"
            | "getLibrary().count(currentGame)"
            | "getLibrary().count(null,currentGame)"
            | "getLibrary().getCards(currentGame).size()"
            | "getLibrary().getCardList().size()" => {
                let expected = u32::try_from(expected_i64).ok()?;
                Some(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Library,
                    card_name: None,
                    expected,
                })
            }
            _ => None,
        };
    }

    // Exile zone total counts.
    if actual_compact == "currentGame.getExile().getAllCards(currentGame).size()" {
        let player = players.first()?.clone();
        let expected = u32::try_from(expected_i64).ok()?;
        return Some(TraceAssertion::ZoneCardCount {
            player,
            zone: TraceZone::Exile,
            card_name: None,
            expected,
        });
    }
    if let Some(rest) = actual_compact
        .strip_prefix("currentGame.getExile().getCardsInRange(currentGame,")
        .or_else(|| {
            actual_compact.strip_prefix("currentGame.getExile().getCardsOwned(currentGame,")
        })
        && let Some(arg) = rest.strip_suffix(").size()")
    {
        let clean = arg.strip_suffix(".getId()").unwrap_or(arg);
        if players.iter().any(|p| p == clean) {
            let expected = u32::try_from(expected_i64).ok()?;
            return Some(TraceAssertion::ZoneCardCount {
                player: clean.to_owned(),
                zone: TraceZone::Exile,
                card_name: None,
                expected,
            });
        }
    }

    // Bound `Permanent` variable or inline `getPermanent(...)` counter getter.
    if let Some((target_raw, rest)) =
        actual_compact.split_once(".getCounters(currentGame).getCount(")
        && let Some(counter_raw) = rest.strip_suffix(')')
    {
        let counter_kind = if let Some(inner) = counter_raw
            .strip_prefix("CounterType.getByName(\"")
            .and_then(|s| s.strip_suffix("\")"))
        {
            inner
        } else {
            counter_raw.trim_start_matches("CounterType.")
        };
        if counter_kind.is_empty() || counter_kind.contains('(') {
            return None;
        }
        let expected = u32::try_from(expected_i64).ok()?;
        if let Some((card_name, Some(player))) = perm_vars.get(target_raw) {
            return Some(TraceAssertion::CounterCount {
                player: player.clone(),
                card_name: card_name.clone(),
                counter_kind: counter_kind.to_owned(),
                expected,
            });
        }
        if let Some(inner) = target_raw
            .strip_prefix("getPermanent(")
            .and_then(|s| s.strip_suffix(')'))
        {
            let parts = split_args(inner, 0).ok()?;
            let valid_arity = parts.len() == 2
                || (parts.len() == 3 && matches!(parts[2].trim(), "true" | "false"));
            if valid_arity && let Ok(card_name) = unquote(&parts[0], 0, "getPermanent") {
                let clean_p = parts[1]
                    .trim()
                    .strip_suffix(".getId()")
                    .unwrap_or(parts[1].trim());
                if players.iter().any(|p| p == clean_p) {
                    return Some(TraceAssertion::CounterCount {
                        player: clean_p.to_owned(),
                        card_name,
                        counter_kind: counter_kind.to_owned(),
                        expected,
                    });
                }
            }
        }
    }

    None
}

/// Parsed same-file private/package-private Java helper method definition.
struct PrivateHelperDef {
    params: Vec<(String, String)>,
    body_lines: Vec<String>,
    def_range: (usize, usize),
}

fn is_atomic_int_arg(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return false;
    }
    if t.parse::<i64>().is_ok() || is_ident(t) {
        return true;
    }
    t.starts_with('(') && find_matching_paren(&t[1..]).is_some_and(|close| close + 2 == t.len())
}

fn format_param_arg(param_ty: &str, raw_arg: &str) -> String {
    let trimmed = raw_arg.trim();
    if matches!(param_ty, "int" | "long") && !is_atomic_int_arg(trimmed) {
        format!("({trimmed})")
    } else {
        trimmed.to_owned()
    }
}

/// Replaces all identifiers present in `subst_map` outside double-quoted strings
/// in a single left-to-right pass (no sequential re-substitution).
fn subst_idents_simultaneous_outside_strings(
    line: &str,
    subst_map: &BTreeMap<String, String>,
) -> String {
    if subst_map.is_empty() {
        return line.to_owned();
    }
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        if in_string {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if bytes[i] == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }
        if is_ident_byte(bytes[i]) && !bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && is_ident_byte(bytes[i]) {
                i += 1;
            }
            let ident = &line[start..i];
            if let Some(repl) = subst_map.get(ident) {
                out.push_str(repl);
            } else {
                out.push_str(ident);
            }
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Inlines same-file private/package-private `void` helper method calls up to
/// [`MAX_HELPER_INLINE_DEPTH`] levels deep with cycle protection and original
/// source line-number preservation (expanded lines inherit their call-site line).
fn inline_private_helpers_with_lines(source: &str) -> Vec<(usize, String)> {
    use std::collections::BTreeSet;

    let lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let indexed_lines: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .map(|(idx, l)| (idx + 1, l.clone()))
        .collect();
    let mut helpers: BTreeMap<(String, usize), PrivateHelperDef> = BTreeMap::new();
    let mut ambiguous_keys: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        let prev_is_test = i > 0
            && (lines[i - 1].trim().starts_with("@Test")
                || lines[i - 1].trim().starts_with("@Before")
                || lines[i - 1].trim().starts_with("@After")
                || lines[i - 1].trim().starts_with("@Override"));
        let sig_rest = if !prev_is_test {
            trimmed
                .strip_prefix("private void ")
                .or_else(|| trimmed.strip_prefix("void "))
        } else {
            None
        };
        if let Some(rest) = sig_rest
            && let Some(open) = rest.find('(')
            && let Some(close) = find_matching_paren(&rest[open + 1..]).map(|c| open + 1 + c)
        {
            let name = rest[..open].trim();
            let after_paren = rest[close + 1..].trim();
            if is_ident(name)
                && !name.starts_with("test")
                && after_paren == "{"
                && let Some(end_idx) = find_closing_brace_line(&indexed_lines, i + 1)
            {
                let body_slice = &lines[i + 1..end_idx];
                if body_slice.len() <= MAX_HELPER_INLINE_LINES {
                    let params_raw = &rest[open + 1..close];
                    let mut params = Vec::new();
                    let mut valid = true;
                    if !params_raw.trim().is_empty() {
                        for p in params_raw.split(',') {
                            let pt = p.trim().strip_prefix("final ").unwrap_or(p.trim());
                            let mut toks = pt.split_whitespace();
                            let Some(ty) = toks.next() else {
                                valid = false;
                                break;
                            };
                            let Some(pname) = toks.next() else {
                                valid = false;
                                break;
                            };
                            if toks.next().is_some()
                                || ty.contains("...")
                                || !is_ident(pname)
                                || !matches!(
                                    ty,
                                    "String"
                                        | "int"
                                        | "long"
                                        | "boolean"
                                        | "Zone"
                                        | "Player"
                                        | "PhaseStep"
                                        | "CardType"
                                        | "SubType"
                                        | "SuperType"
                                        | "CounterType"
                                )
                            {
                                valid = false;
                                break;
                            }
                            params.push((ty.to_owned(), pname.to_owned()));
                        }
                    }
                    if valid {
                        let key = (name.to_owned(), params.len());
                        if !ambiguous_keys.contains(&key) {
                            match helpers.entry(key) {
                                std::collections::btree_map::Entry::Occupied(entry) => {
                                    // Same-arity overload detected: mark ineligible instead of overwriting.
                                    let (dup_key, _) = entry.remove_entry();
                                    let _ = ambiguous_keys.insert(dup_key);
                                }
                                std::collections::btree_map::Entry::Vacant(entry) => {
                                    let _ = entry.insert(PrivateHelperDef {
                                        params,
                                        body_lines: body_slice.to_vec(),
                                        def_range: (i, end_idx),
                                    });
                                }
                            }
                        }
                    }
                }
                i = end_idx + 1;
                continue;
            }
        }
        i += 1;
    }

    if helpers.is_empty() {
        return indexed_lines;
    }

    // Drop only surviving unambiguous private helper definitions while keeping
    // original 1-based line numbers intact on every remaining line.
    let mut helper_ranges: Vec<(usize, usize)> =
        helpers.values().map(|def| def.def_range).collect();
    helper_ranges.sort_unstable();
    let mut active_lines: Vec<(usize, String)> = Vec::with_capacity(lines.len());
    let mut r_idx = 0usize;
    let mut line_idx = 0usize;
    while line_idx < lines.len() {
        if r_idx < helper_ranges.len() && line_idx == helper_ranges[r_idx].0 {
            line_idx = helper_ranges[r_idx].1 + 1;
            r_idx += 1;
            continue;
        }
        active_lines.push((line_idx + 1, lines[line_idx].clone()));
        line_idx += 1;
    }

    fn expand_lines(
        lines: &[(usize, String)],
        helpers: &BTreeMap<(String, usize), PrivateHelperDef>,
        active: &mut BTreeSet<(String, usize)>,
        depth: usize,
        out: &mut Vec<(usize, String)>,
    ) {
        for (line_no, raw) in lines {
            if out.len() >= MAX_HELPER_INLINE_TOTAL_LINES {
                out.push((*line_no, raw.clone()));
                continue;
            }
            let t = raw.trim();
            let no_semi = t.strip_suffix(';').unwrap_or(t).trim();
            let no_this = no_semi.strip_prefix("this.").unwrap_or(no_semi).trim();
            if depth < MAX_HELPER_INLINE_DEPTH
                && !no_this.starts_with("private ")
                && !no_this.starts_with("public ")
                && !no_this.starts_with("protected ")
                && !no_this.starts_with("void ")
                && !no_this.contains('{')
                && let Some(open) = no_this.find('(')
                && let Some(close) = no_this.rfind(')')
                && close > open
                && close + 1 == no_this.len()
            {
                let call = no_this[..open].trim();
                if is_ident(call)
                    && let Ok(args) = split_args(&no_this[open + 1..close], 0)
                {
                    let key = (call.to_owned(), args.len());
                    if let Some(def) = helpers.get(&key)
                        && !active.contains(&key)
                    {
                        let mut subst_map: BTreeMap<String, String> = BTreeMap::new();
                        for ((pty, pname), arg_val) in def.params.iter().zip(args.iter()) {
                            subst_map.insert(pname.clone(), format_param_arg(pty, arg_val));
                        }
                        let subst_body: Vec<(usize, String)> = def
                            .body_lines
                            .iter()
                            .map(|bl| {
                                (
                                    *line_no,
                                    subst_idents_simultaneous_outside_strings(bl, &subst_map),
                                )
                            })
                            .collect();
                        active.insert(key.clone());
                        expand_lines(&subst_body, helpers, active, depth + 1, out);
                        active.remove(&key);
                        continue;
                    }
                }
            }
            out.push((*line_no, raw.clone()));
        }
    }

    let mut active = BTreeSet::new();
    let mut out = Vec::with_capacity(active_lines.len());
    expand_lines(&active_lines, &helpers, &mut active, 0, &mut out);
    out
}

/// Inlines same-file private/package-private `void` helper method calls up to
/// [`MAX_HELPER_INLINE_DEPTH`] levels deep with cycle protection.
///
/// Only methods with plain scalar/enum/player parameters and bodies of at most
/// [`MAX_HELPER_INLINE_LINES`] lines are eligible. Test methods (`@Test`,
/// `public void`), varargs, same-arity overloads, and recursive cycles are
/// left untouched honestly.
#[must_use]
pub fn inline_private_helpers(source: &str) -> String {
    inline_private_helpers_with_lines(source)
        .into_iter()
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && !s.as_bytes()[0].is_ascii_digit() && s.bytes().all(is_ident_byte)
}

const fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn resolve_int_or_var(raw: &str, int_vars: &BTreeMap<String, i64>) -> Option<i64> {
    raw.parse::<i64>()
        .ok()
        .or_else(|| int_vars.get(raw).copied())
}

fn find_matching_paren(after_open: &str) -> Option<usize> {
    find_matching_delim(after_open, b'(', b')')
}

fn find_matching_brace(after_open: &str) -> Option<usize> {
    find_matching_delim(after_open, b'{', b'}')
}

fn find_matching_delim(after_open: &str, open: u8, close: u8) -> Option<usize> {
    let bytes = after_open.as_bytes();
    let mut depth = 1usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn skip_for_header(trimmed: &str) -> Option<&str> {
    let rest = trimmed.strip_prefix("for")?.trim_start();
    let after_open = rest.strip_prefix('(')?;
    let close_idx = find_matching_paren(after_open)?;
    Some(&after_open[close_idx + 1..])
}

fn find_closing_brace_line(lines: &[(usize, String)], start_idx: usize) -> Option<usize> {
    let mut depth = 1usize;
    for (offset, (_, line)) in lines[start_idx..].iter().enumerate() {
        let mut in_string = false;
        let mut escaped = false;
        for b in line.bytes() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
                continue;
            }
            if b == b'"' {
                in_string = true;
            } else if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
                if depth == 0 {
                    return Some(start_idx + offset);
                }
            }
        }
    }
    None
}

fn split_statements_outside_delims(body: &str) -> Vec<String> {
    let mut stmts = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut depth = 0usize;
    for ch in body.chars() {
        if in_string {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                current.push(ch);
            }
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ';' if depth == 0 => {
                let s = current.trim();
                if !s.is_empty() {
                    stmts.push(format!("{s};"));
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let tail = current.trim();
    if !tail.is_empty() {
        stmts.push(tail.to_owned());
    }
    stmts
}

fn split_player_getter<'a>(compact: &'a str, players: &[String]) -> Option<(String, &'a str)> {
    if let Some(rest) = compact
        .strip_prefix("currentGame.getState().getPlayer(")
        .or_else(|| compact.strip_prefix("currentGame.getPlayer("))
        .or_else(|| compact.strip_prefix("getPlayer("))
        && let Some((arg, method)) = rest.split_once(").")
    {
        let clean = arg.strip_suffix(".getId()").unwrap_or(arg);
        if players.iter().any(|p| p == clean) {
            return Some((clean.to_owned(), method));
        }
    }
    for p in players {
        if let Some(rest) = compact.strip_prefix(p.as_str())
            && let Some(method) = rest.strip_prefix('.')
        {
            return Some((p.clone(), method));
        }
    }
    None
}

/// Parses an XMage `CardTestPlayerBase` or `CardTestMultiPlayerBase` Java snippet into an [`OracleTrace`].
///
/// Supports `addCard`, `castSpell`, `activateAbility`, `setChoice`, `addTarget`, `attack`, `block`,
/// `setStopAt`, `setLife`, `assertLife`, `assertPermanentCount`, `assertGraveyardCount`,
/// `assertHandCount`, `assertPowerToughness`, `assertCounterCount`, and `assertWon`.
///
/// # Errors
/// Returns a typed [`XmageOracleError`] on empty input, syntax errors, unknown players/zones/phases,
/// invalid integer literals, or wrong call arity.
pub fn parse_xmage_java_test(source: &str) -> Result<OracleTrace, XmageOracleError> {
    if source.trim().is_empty() {
        return Err(XmageOracleError::EmptyInput {
            source_kind: FMT_NAME,
        });
    }
    if source.len() > MAX_ORACLE_INPUT_BYTES {
        return Err(XmageOracleError::SyntaxError {
            format: FMT_NAME,
            line: 1,
            message: format!(
                "input length {} exceeds {MAX_ORACLE_INPUT_BYTES}-byte limit",
                source.len()
            ),
        });
    }

    let is_multiplayer =
        source.contains("CardTestMultiPlayerBase") || source.contains("CardTestCommander4Players");
    let source_kind = if is_multiplayer {
        TraceSourceKind::XmageMultiPlayer
    } else {
        TraceSourceKind::XmageSinglePlayer
    };
    let format = if is_multiplayer {
        FormatRules::Commander
    } else {
        FormatRules::Standard
    };
    let players = if is_multiplayer {
        vec![
            "playerA".to_owned(),
            "playerB".to_owned(),
            "playerC".to_owned(),
            "playerD".to_owned(),
        ]
    } else {
        vec!["playerA".to_owned(), "playerB".to_owned()]
    };

    let (id, name) = extract_test_identity(source, is_multiplayer);
    let mut trace = OracleTrace::new(id, name, source_kind, format, players);
    let mut in_block_comment = false;
    let mut string_vars: BTreeMap<String, String> = BTreeMap::new();
    let mut int_vars: BTreeMap<String, i64> = BTreeMap::new();
    let mut perm_vars: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();

    let inlined_lines = inline_private_helpers_with_lines(source);
    let cleaned_lines: Vec<(usize, String)> = inlined_lines
        .into_iter()
        .map(|(line_no, raw_line)| (line_no, strip_comments(&raw_line, &mut in_block_comment)))
        .collect();
    if in_block_comment {
        return Err(XmageOracleError::SyntaxError {
            format: FMT_NAME,
            line: source.lines().count(),
            message: "unterminated block comment `/*`".to_owned(),
        });
    }
    let expanded_lines = expand_bounded_for_loops(&cleaned_lines, &int_vars);

    for (line_no, cleaned) in expanded_lines {
        let stmt = cleaned.trim();
        if stmt.is_empty()
            || stmt.starts_with("package ")
            || stmt.starts_with("import ")
            || stmt.starts_with('@')
            || stmt.starts_with("public class ")
            || stmt.starts_with("public void ")
            || stmt.starts_with("execute(")
            || stmt == "{"
            || stmt == "}"
            || stmt == "};"
        {
            continue;
        }

        // Support pure declarative `[final] String ident = "literal";` aliases.
        if let Some((var_name, literal)) = parse_string_const_decl(stmt) {
            string_vars.insert(var_name, literal);
            continue;
        }
        if let Some((var_name, val)) = parse_int_const_decl(stmt) {
            int_vars.insert(var_name, val);
            trace
                .notes
                .push(format!("line {line_no}: primitive const decl `{stmt}`"));
            continue;
        }
        if is_primitive_const_decl(stmt) {
            trace
                .notes
                .push(format!("line {line_no}: primitive const decl `{stmt}`"));
            continue;
        }
        if is_mana_options_query_decl(stmt) {
            trace
                .notes
                .push(format!("line {line_no}: mana options query `{stmt}`"));
            continue;
        }
        if let Some((var_name, card_name, player)) = parse_permanent_lookup_decl(stmt, &string_vars)
        {
            perm_vars.insert(var_name, (card_name, player));
            trace
                .notes
                .push(format!("line {line_no}: permanent lookup `{stmt}`"));
            continue;
        }
        if is_permanent_lookup_decl(stmt) {
            trace
                .notes
                .push(format!("line {line_no}: permanent lookup `{stmt}`"));
            continue;
        }
        if is_deck_tester_decl(stmt) {
            trace
                .notes
                .push(format!("line {line_no}: deck tester decl `{stmt}`"));
            continue;
        }

        // Remove trailing statement semicolon and optional leading `this.`.
        let stmt = stmt.strip_suffix(';').unwrap_or(stmt).trim();
        let stmt = stmt.strip_prefix("this.").unwrap_or(stmt).trim();
        let Some(open_paren) = stmt.find('(') else {
            continue;
        };
        let call_name = stmt[..open_paren].trim();
        // Skip structural Java headers like `class Foo extends ... {`
        if call_name.contains(' ') {
            continue;
        }
        let Some(close_paren) = stmt.rfind(')') else {
            return Err(XmageOracleError::SyntaxError {
                format: FMT_NAME,
                line: line_no,
                message: format!("unterminated call `{call_name}`"),
            });
        };
        if close_paren <= open_paren {
            return Err(XmageOracleError::SyntaxError {
                format: FMT_NAME,
                line: line_no,
                message: format!("malformed call delimiters in `{stmt}`"),
            });
        }
        if let Some(safe_assertions) =
            lower_safe_run_code_lambda(stmt, &trace.players, &perm_vars, &int_vars)
        {
            trace.assertions.extend(safe_assertions);
            continue;
        }
        let args_str = &stmt[open_paren + 1..close_paren];
        let mut args = split_args(args_str, line_no)?;
        let is_assert_eq = matches!(call_name, "Assert.assertEquals" | "assertEquals");
        let is_assert_true = matches!(call_name, "Assert.assertTrue" | "assertTrue");
        if !is_assert_eq && !is_assert_true {
            for arg in &mut args {
                let key = arg.trim();
                if let Some(val) = string_vars.get(key) {
                    *arg = format!("\"{}\"", val.replace('\\', "\\\\").replace('"', "\\\""));
                } else if let Some(val) = int_vars
                    .get(key)
                    .copied()
                    .or_else(|| eval_simple_int_expr(key, &int_vars))
                {
                    *arg = val.to_string();
                }
            }
        } else if is_assert_eq {
            if let Some(assertion) =
                lower_assert_equals_expr(&args, &trace.players, &perm_vars, &int_vars)
            {
                trace.assertions.push(assertion);
            } else {
                trace.notes.push(format!(
                    "line {line_no}: unlowered `{call_name}` ({} arg(s))",
                    args.len()
                ));
            }
            continue;
        } else {
            if let Some(assertion) =
                lower_assert_true_expr(&args, &trace.players, &perm_vars, &int_vars)
            {
                trace.assertions.push(assertion);
            } else {
                trace.notes.push(format!(
                    "line {line_no}: unlowered `{call_name}` ({} arg(s))",
                    args.len()
                ));
            }
            continue;
        }

        parse_call(call_name, &args, line_no, &mut trace)?;
    }

    if trace.events.is_empty() && trace.assertions.is_empty() {
        return Err(XmageOracleError::NoEventsParsed { format: FMT_NAME });
    }

    Ok(trace)
}

/// Parses an XMage Java test snippet and directly transpiles it into an `ef-mtg-scenario-dsl` [`ScenarioBuilder`].
///
/// # Errors
/// Returns [`XmageOracleError`] if parsing or scenario conversion fails.
pub fn transpile_xmage_to_scenario(source: &str) -> Result<ScenarioBuilder, XmageOracleError> {
    let trace = parse_xmage_java_test(source)?;
    trace.to_scenario_builder()
}

fn extract_test_identity(source: &str, is_multiplayer: bool) -> (String, String) {
    let mut class_name = if is_multiplayer {
        "XmageMultiPlayerTest".to_owned()
    } else {
        "XmageSinglePlayerTest".to_owned()
    };
    let mut method_name = "testScenario".to_owned();

    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("public class ")
            && let Some(ident) = rest.split_whitespace().next()
        {
            class_name = ident.to_owned();
        } else if let Some(rest) = trimmed.strip_prefix("public void ")
            && let Some(ident) = rest.split('(').next()
        {
            method_name = ident.trim().to_owned();
        }
    }

    (
        format!("{class_name}::{method_name}"),
        format!("{class_name} - {method_name}"),
    )
}

fn strip_comments(line: &str, in_block_comment: &mut bool) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        if *in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_string {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            break;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            *in_block_comment = true;
            i += 2;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        if ch == '"' {
            in_string = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn parse_string_const_decl(stmt: &str) -> Option<(String, String)> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let rest = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("String ")?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let val = unquote(rhs.trim(), 0, "String").ok()?;
    Some((ident.to_owned(), val))
}

fn is_primitive_const_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let without_final = body.strip_prefix("final ").unwrap_or(body);
    let rest = without_final
        .strip_prefix("int ")
        .or_else(|| without_final.strip_prefix("long "))
        .or_else(|| without_final.strip_prefix("boolean "));
    let Some(rest) = rest else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let val = rhs.trim();
    val == "true" || val == "false" || val.parse::<i64>().is_ok()
}

fn is_mana_options_query_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let Some(rest) = body.strip_prefix("ManaOptions ") else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let rhs = rhs.trim();
    matches!(
        rhs,
        "playerA.getAvailableManaTest(currentGame)"
            | "playerB.getAvailableManaTest(currentGame)"
            | "playerC.getAvailableManaTest(currentGame)"
            | "playerD.getAvailableManaTest(currentGame)"
            | "playerA.getManaAvailable(currentGame)"
            | "playerB.getManaAvailable(currentGame)"
            | "playerC.getManaAvailable(currentGame)"
            | "playerD.getManaAvailable(currentGame)"
    )
}

fn is_permanent_lookup_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let Some(rest) = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("Permanent ")
    else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let Some(args) = rhs
        .trim()
        .strip_prefix("getPermanent(")
        .and_then(|s| s.strip_suffix(')'))
    else {
        return false;
    };
    let (name_arg, player_ok) = match args.rsplit_once(',') {
        Some((n, p)) => (
            n,
            matches!(
                p.trim(),
                "playerA"
                    | "playerB"
                    | "playerC"
                    | "playerD"
                    | "playerA.getId()"
                    | "playerB.getId()"
                    | "playerC.getId()"
                    | "playerD.getId()"
            ),
        ),
        None => (args, true),
    };
    let name_ok = {
        let n = name_arg.trim();
        (n.len() >= 2 && n.starts_with('"') && n.ends_with('"'))
            || (!n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    };
    name_ok && player_ok
}

fn is_deck_tester_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let Some(rest) = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("DeckTester ")
    else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    rhs.trim().starts_with("new DeckTester(") && rhs.trim().ends_with(')')
}

fn split_args(args_str: &str, line: usize) -> Result<Vec<String>, XmageOracleError> {
    if args_str.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut depth = 0usize;

    for ch in args_str.chars() {
        if in_string {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                current.push(ch);
            }
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                args.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    if in_string {
        return Err(XmageOracleError::SyntaxError {
            format: FMT_NAME,
            line,
            message: "unterminated string literal".to_owned(),
        });
    }
    let last = current.trim();
    if !last.is_empty() {
        args.push(last.to_owned());
    }
    Ok(args)
}

fn unquote(raw: &str, line: usize, call: &str) -> Result<String, XmageOracleError> {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut escaped = false;
        for ch in inner.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else {
                out.push(ch);
            }
        }
        Ok(out)
    } else {
        Err(XmageOracleError::InvalidArgument {
            format: FMT_NAME,
            line,
            call: call.to_owned(),
            detail: format!("expected quoted string, got `{trimmed}`"),
        })
    }
}

fn parse_i32(raw: &str, line: usize) -> Result<i32, XmageOracleError> {
    raw.trim()
        .parse::<i32>()
        .map_err(|source| XmageOracleError::InvalidInteger {
            format: FMT_NAME,
            line,
            value: raw.trim().to_owned(),
            source,
        })
}

fn parse_u32(raw: &str, line: usize) -> Result<u32, XmageOracleError> {
    raw.trim()
        .parse::<u32>()
        .map_err(|source| XmageOracleError::InvalidInteger {
            format: FMT_NAME,
            line,
            value: raw.trim().to_owned(),
            source,
        })
}

fn check_player(raw: &str, line: usize, trace: &OracleTrace) -> Result<String, XmageOracleError> {
    let token = raw.trim();
    if trace.players.iter().any(|p| p == token) {
        Ok(token.to_owned())
    } else {
        Err(XmageOracleError::UnknownPlayer {
            format: FMT_NAME,
            line,
            player: token.to_owned(),
        })
    }
}

fn parse_zone(raw: &str, line: usize) -> Result<TraceZone, XmageOracleError> {
    TraceZone::parse(raw).ok_or_else(|| XmageOracleError::UnknownZone {
        format: FMT_NAME,
        line,
        zone: raw.trim().to_owned(),
    })
}

fn parse_phase(raw: &str, line: usize) -> Result<TracePhase, XmageOracleError> {
    TracePhase::parse(raw).ok_or_else(|| XmageOracleError::UnknownPhase {
        format: FMT_NAME,
        line,
        phase: raw.trim().to_owned(),
    })
}

fn require_arity(
    call: &str,
    args: &[String],
    min: usize,
    max: usize,
    line: usize,
) -> Result<(), XmageOracleError> {
    if args.len() < min || args.len() > max {
        return Err(XmageOracleError::InvalidArgument {
            format: FMT_NAME,
            line,
            call: call.to_owned(),
            detail: format!("expected {min}..={max} arguments, got {}", args.len()),
        });
    }
    Ok(())
}

fn parse_call(
    call: &str,
    args: &[String],
    line: usize,
    trace: &mut OracleTrace,
) -> Result<(), XmageOracleError> {
    match call {
        "addCard" => {
            require_arity(call, args, 3, 4, line)?;
            let zone = parse_zone(&args[0], line)?;
            let player = check_player(&args[1], line, trace)?;
            let card_name = unquote(&args[2], line, call)?;
            let count = if args.len() == 4 {
                parse_u32(&args[3], line)?
            } else {
                1
            };
            if count > MAX_PLACE_CARD_COPIES {
                return Err(XmageOracleError::InvalidArgument {
                    format: FMT_NAME,
                    line,
                    call: call.to_owned(),
                    detail: format!("card count {count} exceeds max {MAX_PLACE_CARD_COPIES}"),
                });
            }
            trace.events.push(TraceEvent::PlaceCard {
                zone,
                player,
                card_name,
                count,
            });
        }
        "castSpell" => {
            require_arity(call, args, 4, 5, line)?;
            let turn = parse_u32(&args[0], line)?;
            let phase = parse_phase(&args[1], line)?;
            let player = check_player(&args[2], line, trace)?;
            let card_name = unquote(&args[3], line, call)?;
            let targets = if args.len() == 5 {
                let raw_t = args[4].trim();
                if raw_t.starts_with('"') {
                    vec![unquote(raw_t, line, call)?]
                } else {
                    vec![check_player(raw_t, line, trace)?]
                }
            } else {
                Vec::new()
            };
            trace.events.push(TraceEvent::PhaseMarker { turn, phase });
            trace.events.push(TraceEvent::CastSpell {
                player,
                card_name,
                phase: Some(phase),
                targets,
            });
        }
        "activateAbility" => {
            require_arity(call, args, 4, 5, line)?;
            let turn = parse_u32(&args[0], line)?;
            let phase = parse_phase(&args[1], line)?;
            let player = check_player(&args[2], line, trace)?;
            let card_name = unquote(&args[3], line, call)?;
            let description = if args.len() == 5 {
                Some(unquote(&args[4], line, call)?)
            } else {
                None
            };
            trace.events.push(TraceEvent::PhaseMarker { turn, phase });
            trace.events.push(TraceEvent::ActivateAbility {
                player,
                card_name,
                phase: Some(phase),
                description,
            });
        }
        "setChoice" => {
            require_arity(call, args, 1, 2, line)?;
            if args.len() == 1 {
                let choice = unquote(&args[0], line, call)?;
                trace.events.push(TraceEvent::SetChoice {
                    player: None,
                    choice,
                });
            } else {
                let player = check_player(&args[0], line, trace)?;
                let choice = unquote(&args[1], line, call)?;
                trace.events.push(TraceEvent::SetChoice {
                    player: Some(player),
                    choice,
                });
            }
        }
        "addTarget" => {
            require_arity(call, args, 2, 2, line)?;
            let player = check_player(&args[0], line, trace)?;
            let raw_t = args[1].trim();
            let target = if raw_t.starts_with('"') {
                unquote(raw_t, line, call)?
            } else {
                check_player(raw_t, line, trace)?
            };
            trace.events.push(TraceEvent::AddTarget { player, target });
        }
        "attack" => {
            require_arity(call, args, 3, 4, line)?;
            let turn = parse_u32(&args[0], line)?;
            let player = check_player(&args[1], line, trace)?;
            let card_name = unquote(&args[2], line, call)?;
            let defender = if args.len() == 4 {
                Some(check_player(&args[3], line, trace)?)
            } else {
                None
            };
            trace.events.push(TraceEvent::PhaseMarker {
                turn,
                phase: TracePhase::DeclareAttackers,
            });
            trace.events.push(TraceEvent::DeclareAttacker {
                player,
                card_name,
                defender,
            });
        }
        "block" => {
            require_arity(call, args, 4, 4, line)?;
            let turn = parse_u32(&args[0], line)?;
            let player = check_player(&args[1], line, trace)?;
            let card_name = unquote(&args[2], line, call)?;
            let attacker = unquote(&args[3], line, call)?;
            trace.events.push(TraceEvent::PhaseMarker {
                turn,
                phase: TracePhase::DeclareBlockers,
            });
            trace.events.push(TraceEvent::DeclareBlocker {
                player,
                card_name,
                attacker,
            });
        }
        "setStopAt" => {
            require_arity(call, args, 2, 2, line)?;
            let turn = parse_u32(&args[0], line)?;
            let phase = parse_phase(&args[1], line)?;
            let default_player = trace.players.first().cloned().unwrap_or_default();
            trace.events.push(TraceEvent::StopAt {
                turn,
                phase,
                player: default_player,
            });
        }
        "setLife" => {
            require_arity(call, args, 2, 2, line)?;
            let player = check_player(&args[0], line, trace)?;
            let life = parse_i32(&args[1], line)?;
            trace.events.push(TraceEvent::SetLife { player, life });
        }
        "assertLife" => {
            require_arity(call, args, 2, 2, line)?;
            let player = check_player(&args[0], line, trace)?;
            let expected = parse_i32(&args[1], line)?;
            trace
                .assertions
                .push(TraceAssertion::Life { player, expected });
        }
        "assertPermanentCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Battlefield,
                    card_name: None,
                    expected,
                });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::PermanentCount {
                    player,
                    card_name,
                    expected,
                });
            }
        }
        "assertGraveyardCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace
                    .assertions
                    .push(TraceAssertion::GraveyardCount { player, expected });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Graveyard,
                    card_name: Some(card_name),
                    expected,
                });
            }
        }
        "assertHandCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace
                    .assertions
                    .push(TraceAssertion::HandCount { player, expected });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Hand,
                    card_name: Some(card_name),
                    expected,
                });
            }
        }
        "assertPowerToughness" => {
            require_arity(call, args, 4, 4, line)?;
            let player = check_player(&args[0], line, trace)?;
            let card_name = unquote(&args[1], line, call)?;
            let power = parse_i32(&args[2], line)?;
            let toughness = parse_i32(&args[3], line)?;
            trace.assertions.push(TraceAssertion::PowerToughness {
                player,
                card_name,
                power,
                toughness,
            });
        }
        "assertCounterCount" => {
            require_arity(call, args, 4, 4, line)?;
            let player = check_player(&args[0], line, trace)?;
            let card_name = unquote(&args[1], line, call)?;
            let counter_kind = args[2].trim().trim_start_matches("CounterType.").to_owned();
            let expected = parse_u32(&args[3], line)?;
            trace.assertions.push(TraceAssertion::CounterCount {
                player,
                card_name,
                counter_kind,
                expected,
            });
        }
        "assertWon" => {
            require_arity(call, args, 1, 1, line)?;
            let player = check_player(&args[0], line, trace)?;
            trace.assertions.push(TraceAssertion::Winner { player });
        }
        "assertExileCount" => {
            require_arity(call, args, 1, 3, line)?;
            if args.len() == 1 {
                let expected = parse_u32(&args[0], line)?;
                let player = trace.players.first().cloned().unwrap_or_default();
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Exile,
                    card_name: None,
                    expected,
                });
            } else if args.len() == 2 {
                if let Ok(expected) = args[1].trim().parse::<u32>() {
                    if let Ok(player) = check_player(&args[0], line, trace) {
                        trace.assertions.push(TraceAssertion::ZoneCardCount {
                            player,
                            zone: TraceZone::Exile,
                            card_name: None,
                            expected,
                        });
                    } else {
                        let card_name = unquote(&args[0], line, call)?;
                        let player = trace.players.first().cloned().unwrap_or_default();
                        trace.assertions.push(TraceAssertion::ZoneCardCount {
                            player,
                            zone: TraceZone::Exile,
                            card_name: Some(card_name),
                            expected,
                        });
                    }
                } else {
                    trace.notes.push(format!(
                        "line {line}: extended helper `assertExileCount` recorded"
                    ));
                }
            } else {
                let player = check_player(&args[0], line, trace)?;
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Exile,
                    card_name: Some(card_name),
                    expected,
                });
            }
        }
        "assertCommandZoneCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Command,
                    card_name: None,
                    expected,
                });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Command,
                    card_name: Some(card_name),
                    expected,
                });
            }
        }
        "assertLibraryCount" => {
            require_arity(call, args, 2, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            if args.len() == 2 {
                let expected = parse_u32(&args[1], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Library,
                    card_name: None,
                    expected,
                });
            } else {
                let card_name = unquote(&args[1], line, call)?;
                let expected = parse_u32(&args[2], line)?;
                trace.assertions.push(TraceAssertion::ZoneCardCount {
                    player,
                    zone: TraceZone::Library,
                    card_name: Some(card_name),
                    expected,
                });
            }
        }
        "setModeChoice" => {
            require_arity(call, args, 2, 2, line)?;
            let player = check_player(&args[0], line, trace)?;
            let choice = unquote(&args[1], line, call)?;
            trace.events.push(TraceEvent::SetChoice {
                player: Some(player),
                choice,
            });
        }
        "addTargetAmount" => {
            require_arity(call, args, 3, 3, line)?;
            let player = check_player(&args[0], line, trace)?;
            let raw_t = args[1].trim();
            let target = if raw_t.starts_with('"') {
                unquote(raw_t, line, call)?
            } else {
                check_player(raw_t, line, trace)?
            };
            let amount = parse_u32(&args[2], line)?;
            trace.events.push(TraceEvent::AddTarget {
                player,
                target: format!("{target}:{amount}"),
            });
        }
        "addCounters" => {
            require_arity(call, args, 6, 6, line)?;
            let _turn = parse_u32(&args[0], line)?;
            let _phase = TracePhase::parse(&args[1]);
            let player = check_player(&args[2], line, trace)?;
            let card_name = unquote(&args[3], line, call)?;
            let counter_kind = args[4].trim().trim_start_matches("CounterType.").to_owned();
            let delta = parse_i32(&args[5], line)?;
            trace.events.push(TraceEvent::CounterChange {
                player,
                card_name,
                counter_kind,
                delta,
            });
        }
        "checkPermanentCounters" => {
            require_arity(call, args, 7, 7, line)?;
            let _label = unquote(&args[0], line, call)?;
            let _turn = parse_u32(&args[1], line)?;
            let _phase = TracePhase::parse(&args[2]);
            let player = check_player(&args[3], line, trace)?;
            let card_name = unquote(&args[4], line, call)?;
            let counter_kind = args[5].trim().trim_start_matches("CounterType.").to_owned();
            let expected = parse_u32(&args[6], line)?;
            trace.assertions.push(TraceAssertion::CounterCount {
                player,
                card_name,
                counter_kind,
                expected,
            });
        }
        "checkLife" => {
            if !lower_check_life(args, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkHandCount" => {
            if !lower_check_hand_count(args, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkHandCardCount" => {
            if !lower_check_zone_card_count(args, TraceZone::Hand, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkPermanentCount" => {
            if !lower_check_permanent_count(args, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkGraveyardCount" => {
            if !lower_check_zone_card_count(args, TraceZone::Graveyard, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkExileCount" => {
            if !lower_check_zone_card_count(args, TraceZone::Exile, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkLibraryCount" => {
            if !lower_check_zone_card_count(args, TraceZone::Library, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkCommandCardCount" => {
            if !lower_check_zone_card_count(args, TraceZone::Command, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "checkPT" => {
            if !lower_check_pt(args, line, trace) {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "assertWonTheGame" => {
            if args.len() == 1
                && let Ok(player) = check_player(&args[0], line, trace)
            {
                trace.assertions.push(TraceAssertion::Winner { player });
            } else {
                trace.notes.push(format!(
                    "line {line}: extended helper `{call}` ({} arg(s))",
                    args.len()
                ));
            }
        }
        "setStrictChooseMode"
        | "waitStackResolved"
        | "assertAbility"
        | "assertTapped"
        | "assertTappedCount"
        | "assertDamageReceived"
        | "assertEmblemCount"
        | "assertType"
        | "assertSubtype"
        | "assertNotType"
        | "assertNotSubtype"
        | "assertColor"
        | "assertStackCount"
        | "assertStackEmpty"
        | "assertAttachedTo"
        | "assertManaOptions"
        | "assertLost"
        | "checkPlayableAbility"
        | "checkStackSize"
        | "checkAbility"
        | "removeAllCardsFromLibrary"
        | "removeAllCardsFromHand"
        | "addCustomEffect_TargetDestroy"
        | "addCustomCardWithAbility"
        | "checkStackObject"
        | "checkManaPool"
        | "assertFullyIncludes"
        | "checkMayAttackDefender"
        | "aiPlayPriority"
        | "checkPermanentTapped"
        | "addCards"
        | "setChoiceAmount"
        | "concede"
        | "disableManaAutoPayment"
        | "checkAttackers"
        | "assertManaPool"
        | "checkBlockers"
        | "assertTokenCount"
        | "assertFindCard"
        | "printStart"
        | "printEnd"
        | "addPlayerAction"
        | "setupLands"
        | "setupBattlefield"
        | "prepareCardsDeck"
        | "assertDecks"
        | "checkMonarch"
        | "assertRing"
        | "assertLostTheGame"
        | "rollbackTurns"
        | "checkPlayerInGame"
        | "checkAliasZone"
        | "checkSubType"
        | "checkType"
        | "abilitySourceMustBeSame"
        | "assertHasNotWonTheGame"
        | "assertCardsCount"
        | "checkTurnControl"
        | "assertDayNight"
        | "addCustomEffect_TargetDamage"
        | "assertAttacking"
        | "assertDungeonRoom"
        | "makeTester"
        | "makeCreature"
        | "assertSpeed"
        | "testReduce"
        | "testManaToPayVsLand"
        | "assertAliaseSupportInActivateCommand"
        | "choicesRemoveCurrent"
        | "assertAbilityCount"
        | "addPlane"
        | "rollbackAfterActionsStart"
        | "rollbackAfterActionsEnd"
        | "assertDeck"
        | "setDecknamePlayerA"
        | "assertCounterOnExiledCardCount"
        | "assertBlitzed"
        | "assertRuleExist"
        | "addCustomEffect_TargetBlink"
        | "assertAbilities"
        | "assertBasePowerToughness"
        | "initLibrary"
        | "assertLibrary"
        | "loadGameDeck"
        | "assertCounterspellValid"
        | "assertMaxValuesUnconstrained"
        | "assertDefaultValuesUnconstrained"
        | "assertAliasSupportInChoices"
        | "expectedPossibleTest"
        | "checkAutomaton"
        | "run_PlayerChooseTarget_OnActivate"
        | "run_PlayerChoose_OnResolve"
        | "testSingle"
        | "checkDamage"
        | "checkColor"
        | "assertBattle"
        | "assertSuggestedLands"
        | "assertLostLifeHint"
        | "checkCardCounters"
        | "assertResult"
        | "assertParseUnconstrained"
        | "checkState"
        | "show"
        | "addFreezeAbility"
        | "addErrorAbility"
        | "printCards"
        | "runManifestThenBlink"
        | "run_PlayerChoose_OnResolve_AI"
        | "showAvailableAbilities"
        | "targetsRemoveCurrent"
        | "assertActivePlayer"
        | "addEmblem"
        | "prepareStepChecks"
        | "useTester"
        | "testBase"
        | "attackWithAttackers"
        | "setChoices"
        | "setDayNight"
        | "assertGoaded"
        | "assertHasNotLostTheGame"
        | "assertPermanent"
        | "printPermanents"
        | "printAbilities"
        | "printMana"
        | "assertClassLevel"
        | "assertExiledFaceDown"
        | "assertSuspected"
        | "assertTargets"
        | "assertVisibleName"
        | "assertPlayersList"
        | "assertPlayersListFromCollection"
        | "addCustomCardWithSpell"
        | "addCustomEffect_SpellCostModification"
        | "addCustomEffect_TargetTransform"
        | "changeAIControl"
        | "prepare"
        | "finish"
        | "checkTargetDefinitionMarksSupport"
        | "assertHasImpending"
        | "assertNamePredicate"
        | "doTest"
        | "assertRuffianSmasher"
        | "setupTestTripleMutate"
        | "runKrarksOtherThumbTest"
        | "castCasey"
        | "expectedIllegalTest"
        | "setupTestMutateMimicVat"
        | "assertIsFoodArtifactToken"
        | "checkProwlers"
        | "runGoblinTest"
        | "castManticoreAndSacrifice"
        | "executeUntilPostcombatMain"
        | "initToTransform"
        | "runManyTargetOptionsInActivate"
        | "setupTestMutateBasic"
        | "setupTestMutateSymbiote"
        | "setupTestMutateToGraveyard"
        | "setupTestMutateToHand"
        | "setupTestMutateToLibrary"
        | "setupTestMutateToExileAndBack"
        | "setupTestMutateCount"
        | "setupTestMutateClone"
        | "setupTestMutateTokenCopy"
        | "setupTestMutateConditional"
        | "setupTestMutateCopySpell"
        | "setupTestMutatePrototype"
        | "setupTestMutateTransform"
        | "setupTestMutateImprint"
        | "setupTestMutatePhasing"
        | "setupTestMutateSoulbond"
        | "setupTestMutateMonstrous"
        | "setupTestMutateRenown"
        | "setupTestMutateLoseAbilities"
        | "checkSpacecraft"
        | "nagaVitalist_GiftOfParadisesLandCanGiveAnyColorToNaga_Setup"
        | "addCustomEffect_ReturnFromAnyToHand"
        | "makeRainbowLand"
        | "baseWhirlwindTest"
        | "addFourteenCreatureTypes"
        | "finalPaymentTest"
        | "prepareReduceEffect"
        | "run_WithAutoSelection"
        | "setupTestMutateCommanderBasic"
        | "setupTestMutateCommanderKilled"
        | "setupTestMutateCommanderToExileAndBack"
        | "setupTestMutateCommanderLeadershipVacuum"
        | "killPlayerB"
        | "assertDaxosBoost"
        | "prepareAndRunLeaveGameWithLongEffectTest"
        | "addDragonToHand"
        | "addDragonToBattlefield"
        | "addCustomEffect_TargetExile"
        | "castWitnesses"
        | "assertGoadedByPlayer"
        | "addCanceledSource"
        | "castBolgAndSacrifice"
        | "setupSingleMode"
        | "setupMultiMode"
        | "setupChooseTwoMode"
        | "attackSkip"
        | "addCreatureManaOnlyAssistCard"
        | "checkCounteredSpell"
        | "playDaxosAndVampire"
        | "setupLibrariesEtc"
        | "setupTestMutateTriggered"
        | "setupTestReptilianReflection"
        | "setupTestMutateMorph"
        | "setupTestMutateAttachment"
        | "setupTestMutateReturnEnchanted"
        | "setupTestMutateBoostedSource"
        | "setupTestMutateFlicker"
        | "setupTestMutateSlowFlicker"
        | "setupTestMutateLuminousBroodmoth"
        | "setupTestMutateRegenerate"
        | "setupTestMutatePersist"
        | "setupTestMutateUndying"
        | "setupTestMutateDiesReturnToHand"
        | "setupTestMutateDiesReturnToLibrary"
        | "setupTestMutateBrokkosApexOfForever"
        | "setupTestSpellMultipleSameTargetMutateOver"
        | "setupTestMutateFaceDown"
        | "setupTestMutateGodEternal"
        | "setupTestMutateNightmareShepherd"
        | "checkOffspring"
        | "assertSaddled"
        | "prepareAndRunUntilYourTurnLeaveTest"
        | "runFaridehTest"
        | "castCoyoteOn"
        | "checkSupertypes"
        | "setupCreatures"
        | "castPainThenShock"
        | "assertOptions"
        | "setUp"
        | "showStack"
        | "assertOneRandomMode"
        | "setUpEquippedBears"
        | "testThisTownAintBigEnoughBase"
        | "setupTestMutateCommanderDamage"
        | "assert_Inner"
        | "blockSkip"
        | "assertChoicesCount"
        | "assertNotGoaded"
        | "checkIncubate"
        | "assertMultipleInstancesOfAbility"
        | "setupMoltenDisaster"
        | "checkUnderControl"
        | "prepareCustomCardInHand"
        | "prepareCustomPermanent"
        | "initTriplets"
        | "checkPowerToughness"
        | "initGame"
        | "assertExiledCardSubtype"
        | "addCustomEffect_AllDestroy"
        | "assertTopCardRevealed"
        | "addEffectToGame"
        | "checkEmblemCount"
        | "showAvailableMana"
        | "prepareCommandersAndLands"
        | "enableDuelCommanderRule"
        | "assertActionsCount"
        | "assertHandSort"
        | "showAliases"
        | "firstMethod"
        | "setupTest"
        | "performClashing"
        | "prepareClashing"
        | "assertOnlyBearFaceDown"
        | "castIxidron"
        | "assertReachesExile"
        | "assertReachesGraveyard"
        | "prepareGraveyardAndExileWatchers"
        | "ensurePermanentHasBelloEffects"
        | "ensurePermanentDoesNotHaveBelloEffects"
        | "initBelloTest"
        | "brood_of_cockroaches_diesat_precombat_main_phase"
        | "playerA_casts_Brood_of_Cockroaches_at_precombat_main_phase"
        | "makeAttackers"
        | "makeCombatCounter"
        | "activate_MemorialToGlory"
        | "assert_MemorialToGlory"
        | "prepareCards_MemorialToGlory"
        | "assert_TokenOrCardImageNumber"
        | "activate_TheHive"
        | "assert_TheHive"
        | "prepareCards_TheHive"
        | "activate_SacredCat"
        | "assert_SacredCat"
        | "prepareCards_SacredCat"
        | "aiPlayStep"
        | "playLand"
        | "activateManaAbility"
        | "setDieRollResult"
        | "setFlipCoinResult"
        | "skipInitShuffling"
        | "showBattlefield"
        | "showHand"
        | "showGraveyard"
        | "showExile"
        | "showLibrary"
        | "showCommandZone" => {
            trace.notes.push(format!(
                "line {line}: extended helper `{call}` ({} arg(s))",
                args.len()
            ));
        }
        other => {
            trace.notes.push(format!(
                "line {line}: ignored unrecognized helper `{other}`"
            ));
        }
    }
    Ok(())
}

fn lower_check_life(args: &[String], line: usize, trace: &mut OracleTrace) -> bool {
    if args.len() != 5 || parse_u32(&args[1], line).is_err() || parse_phase(&args[2], line).is_err()
    {
        return false;
    }
    let Ok(player) = check_player(&args[3], line, trace) else {
        return false;
    };
    let Ok(expected) = parse_i32(&args[4], line) else {
        return false;
    };
    trace
        .assertions
        .push(TraceAssertion::Life { player, expected });
    true
}

fn lower_check_hand_count(args: &[String], line: usize, trace: &mut OracleTrace) -> bool {
    if args.len() != 5 || parse_u32(&args[1], line).is_err() || parse_phase(&args[2], line).is_err()
    {
        return false;
    }
    let Ok(player) = check_player(&args[3], line, trace) else {
        return false;
    };
    let Ok(expected) = parse_u32(&args[4], line) else {
        return false;
    };
    trace
        .assertions
        .push(TraceAssertion::HandCount { player, expected });
    true
}

fn lower_check_permanent_count(args: &[String], line: usize, trace: &mut OracleTrace) -> bool {
    if args.len() < 6 || parse_u32(&args[1], line).is_err() || parse_phase(&args[2], line).is_err()
    {
        return false;
    }
    let (player_arg, card_arg, count_arg) = match args.len() {
        6 => (&args[3], &args[4], &args[5]),
        7 => (&args[4], &args[5], &args[6]),
        _ => return false,
    };
    let Ok(player) = check_player(player_arg, line, trace) else {
        return false;
    };
    let Ok(card_name) = unquote(card_arg, line, "checkPermanentCount") else {
        return false;
    };
    let Ok(expected) = parse_u32(count_arg, line) else {
        return false;
    };
    trace.assertions.push(TraceAssertion::PermanentCount {
        player,
        card_name,
        expected,
    });
    true
}

fn lower_check_zone_card_count(
    args: &[String],
    zone: TraceZone,
    line: usize,
    trace: &mut OracleTrace,
) -> bool {
    if args.len() < 5 || parse_u32(&args[1], line).is_err() || parse_phase(&args[2], line).is_err()
    {
        return false;
    }
    let Ok(player) = check_player(&args[3], line, trace) else {
        return false;
    };
    match args.len() {
        5 => {
            let Ok(expected) = parse_u32(&args[4], line) else {
                return false;
            };
            trace.assertions.push(TraceAssertion::ZoneCardCount {
                player,
                zone,
                card_name: None,
                expected,
            });
            true
        }
        6 => {
            let Ok(card_name) = unquote(&args[4], line, "checkZoneCount") else {
                return false;
            };
            let Ok(expected) = parse_u32(&args[5], line) else {
                return false;
            };
            trace.assertions.push(TraceAssertion::ZoneCardCount {
                player,
                zone,
                card_name: Some(card_name),
                expected,
            });
            true
        }
        _ => false,
    }
}

fn lower_check_pt(args: &[String], line: usize, trace: &mut OracleTrace) -> bool {
    if args.len() != 7 || parse_u32(&args[1], line).is_err() || parse_phase(&args[2], line).is_err()
    {
        return false;
    }
    let Ok(player) = check_player(&args[3], line, trace) else {
        return false;
    };
    let Ok(card_name) = unquote(&args[4], line, "checkPT") else {
        return false;
    };
    let Ok(power) = parse_i32(&args[5], line) else {
        return false;
    };
    let Ok(toughness) = parse_i32(&args[6], line) else {
        return false;
    };
    trace.assertions.push(TraceAssertion::PowerToughness {
        player,
        card_name,
        power,
        toughness,
    });
    true
}
