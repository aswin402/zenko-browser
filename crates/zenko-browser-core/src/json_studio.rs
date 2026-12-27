//! Native Pure-Rust JSON Studio Engine
//! (inspired by JSON Viewer Pro, JSON Hero, and BracketView — zero external regex or JS libs).
//!
//! - Deterministic JSONPath query evaluator (`$`, `.key`, `['key']`, `[idx]`, `[-1]`, `[s:e]`,
//!   `[*]`, `..key` recursive descent, and `[?(@.field ==|!=|>|< val)]` filter predicates).
//! - Smart semantic value inference (ISO-8601 date, URL, image URL, CSS color, UUID, email, JWT).
//! - Array-of-objects table flattener + CSV exporter + SVG visual node-graph layout generator.
//! - One-click deterministic TypeScript Interface, Rust `serde` Struct, and JSON Schema Draft 2020-12 codegen.

use crate::error::{BrowserError, Result};
use crate::web_studio::parse_css_color;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Smart semantic type inferred from a JSON string primitive (JSON Hero-style).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JsonSemanticHint {
    IsoDate,
    ImageUrl,
    Url,
    CssColor { hex: String },
    Uuid,
    Email,
    Jwt { header: String, payload: String },
}

/// Evaluates deterministic byte checks on a JSON string to infer rich semantic previews.
#[must_use]
pub fn infer_json_semantic_hint(raw: &str) -> Option<JsonSemanticHint> {
    let s = raw.trim();
    if s.len() < 4 || s.len() > 4096 {
        return None;
    }
    // JWT (`header.payload.sig` — three base64url segments decoding to JSON objects)
    let mut dot_parts = s.split('.');
    if let (Some(h), Some(p), Some(sig), None) = (
        dot_parts.next(),
        dot_parts.next(),
        dot_parts.next(),
        dot_parts.next(),
    ) && h.len() >= 8
        && p.len() >= 8
        && sig.len() >= 8
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && let (Ok(hb), Ok(pb)) = (
            base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(h),
            base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(p),
        )
        && let (Ok(hs), Ok(ps)) = (String::from_utf8(hb), String::from_utf8(pb))
        && hs.trim_start().starts_with('{')
        && ps.trim_start().starts_with('{')
    {
        return Some(JsonSemanticHint::Jwt {
            header: hs,
            payload: ps,
        });
    }

    // URL / Image URL
    if s.starts_with("https://") || s.starts_with("http://") {
        let lower_path = s
            .split(['?', '#'])
            .next()
            .unwrap_or(s)
            .to_ascii_lowercase();
        let is_img = [".png", ".jpg", ".jpeg", ".webp", ".gif", ".avif", ".svg"]
            .iter()
            .any(|ext| lower_path.ends_with(ext));
        return Some(match is_img {
            true => JsonSemanticHint::ImageUrl,
            false => JsonSemanticHint::Url,
        });
    }

    // CSS Color (`#hex`, `rgb(...)`, `hsl(...)`)
    if (s.starts_with('#') || s.starts_with("rgb(") || s.starts_with("rgba("))
        && let Some(rgb) = parse_css_color(s)
    {
        return Some(JsonSemanticHint::CssColor { hex: rgb.to_hex() });
    }

    // ISO-8601 date (`YYYY-MM-DD` or `YYYY-MM-DDTHH:MM:...`)
    if s.len() >= 10
        && s.as_bytes()[4] == b'-'
        && s.as_bytes()[7] == b'-'
        && s.as_bytes()[0..4].iter().all(u8::is_ascii_digit)
        && s.as_bytes()[5..7].iter().all(u8::is_ascii_digit)
        && s.as_bytes()[8..10].iter().all(u8::is_ascii_digit)
    {
        return Some(JsonSemanticHint::IsoDate);
    }

    // UUID (`8-4-4-4-12` hex)
    if s.len() == 36
        && s.as_bytes()[8] == b'-'
        && s.as_bytes()[13] == b'-'
        && s.as_bytes()[18] == b'-'
        && s.as_bytes()[23] == b'-'
        && s.bytes().enumerate().all(|(i, b)| {
            matches!(i, 8 | 13 | 18 | 23) || b.is_ascii_hexdigit()
        })
    {
        return Some(JsonSemanticHint::Uuid);
    }

    // Email
    if !s.contains(char::is_whitespace)
        && let Some((local, dom)) = s.split_once('@')
        && !local.is_empty()
        && dom.contains('.')
        && !dom.starts_with('.')
        && !dom.ends_with('.')
    {
        return Some(JsonSemanticHint::Email);
    }

    None
}

/// Single JSONPath evaluation match with exact canonical path and value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonPathHit {
    pub path: String,
    pub value: Value,
}

#[derive(Debug, Clone)]
enum JpSeg {
    Key(String),
    Wildcard,
    Index(isize),
    Slice(Option<isize>, Option<isize>),
    RecursiveKey(String),
    Filter { field: String, op: String, rhs: String },
}

fn parse_jsonpath(expr: &str) -> Result<Vec<JpSeg>> {
    let trimmed = expr.trim();
    if trimmed.is_empty() || trimmed == "$" {
        return Ok(Vec::new());
    }
    let bytes = trimmed.as_bytes();
    let mut i = match bytes.first() {
        Some(b'$') => 1,
        _ => 0,
    };
    let mut segs = Vec::new();

    while i < bytes.len() {
        match bytes[i] {
            b'.' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'.' {
                    i += 2;
                    let start = i;
                    while i < bytes.len() && !matches!(bytes[i], b'.' | b'[') {
                        i += 1;
                    }
                    let key = trimmed[start..i].trim();
                    if key.is_empty() {
                        return Err(BrowserError::Tool("expected key after `..`".into()));
                    }
                    segs.push(JpSeg::RecursiveKey(key.to_string()));
                } else {
                    i += 1;
                    if i < bytes.len() && bytes[i] == b'*' {
                        segs.push(JpSeg::Wildcard);
                        i += 1;
                    } else {
                        let start = i;
                        while i < bytes.len() && !matches!(bytes[i], b'.' | b'[') {
                            i += 1;
                        }
                        let key = trimmed[start..i].trim();
                        if !key.is_empty() {
                            segs.push(JpSeg::Key(key.to_string()));
                        }
                    }
                }
            }
            b'[' => {
                i += 1;
                let start = i;
                let mut depth = 1usize;
                let mut in_quote = 0u8;
                while i < bytes.len() && depth > 0 {
                    let b = bytes[i];
                    if in_quote != 0 {
                        if b == in_quote {
                            in_quote = 0;
                        }
                    } else if b == b'\'' || b == b'"' {
                        in_quote = b;
                    } else if b == b'[' {
                        depth += 1;
                    } else if b == b']' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }
                let inner = trimmed[start..i].trim();
                if i < bytes.len() && bytes[i] == b']' {
                    i += 1;
                }
                if inner == "*" {
                    segs.push(JpSeg::Wildcard);
                } else if (inner.starts_with('\'') && inner.ends_with('\''))
                    || (inner.starts_with('"') && inner.ends_with('"'))
                {
                    segs.push(JpSeg::Key(inner[1..inner.len() - 1].to_string()));
                } else if let Some(filt) = inner.strip_prefix("?(").and_then(|s| s.strip_suffix(')'))
                {
                    let (field, op, rhs) = parse_filter_predicate(filt)?;
                    segs.push(JpSeg::Filter { field, op, rhs });
                } else if let Some((a, b)) = inner.split_once(':') {
                    let lo = (!a.trim().is_empty()).then(|| a.trim().parse::<isize>().ok()).flatten();
                    let hi = (!b.trim().is_empty()).then(|| b.trim().parse::<isize>().ok()).flatten();
                    segs.push(JpSeg::Slice(lo, hi));
                } else if let Ok(idx) = inner.parse::<isize>() {
                    segs.push(JpSeg::Index(idx));
                } else {
                    return Err(BrowserError::Tool(format!(
                        "unsupported JSONPath bracket segment `[{inner}]`"
                    )));
                }
            }
            _ => {
                let start = i;
                while i < bytes.len() && !matches!(bytes[i], b'.' | b'[') {
                    i += 1;
                }
                let key = trimmed[start..i].trim();
                if !key.is_empty() {
                    segs.push(JpSeg::Key(key.to_string()));
                }
            }
        }
    }
    Ok(segs)
}

fn parse_filter_predicate(raw: &str) -> Result<(String, String, String)> {
    let s = raw.trim();
    for op in ["==", "!=", ">=", "<=", ">", "<"] {
        if let Some((lhs, rhs)) = s.split_once(op) {
            let field = lhs
                .trim()
                .trim_start_matches('@')
                .trim_start_matches('.')
                .trim()
                .to_string();
            let rhs_clean = rhs
                .trim()
                .trim_matches('\'')
                .trim_matches('"')
                .to_string();
            if !field.is_empty() {
                return Ok((field, op.to_string(), rhs_clean));
            }
        }
    }
    Err(BrowserError::Tool(format!("invalid JSONPath filter `{raw}`")))
}

fn eval_filter_match(item: &Value, field: &str, op: &str, rhs: &str) -> bool {
    let mut cur = item;
    for part in field.split('.') {
        match cur.get(part) {
            Some(v) => cur = v,
            None => return false,
        }
    }
    if let (Some(lhs_n), Ok(rhs_n)) = (cur.as_f64(), rhs.parse::<f64>()) {
        return match op {
            "==" => (lhs_n - rhs_n).abs() <= 1e-9,
            "!=" => (lhs_n - rhs_n).abs() > 1e-9,
            ">" => lhs_n > rhs_n,
            ">=" => lhs_n >= rhs_n,
            "<" => lhs_n < rhs_n,
            "<=" => lhs_n <= rhs_n,
            _ => false,
        };
    }
    let lhs_s = match cur {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => "null".into(),
        _ => return false,
    };
    match op {
        "==" => lhs_s == rhs,
        "!=" => lhs_s != rhs,
        _ => false,
    }
}

fn collect_recursive_key<'a>(
    node: &'a Value,
    path: &str,
    target_key: &str,
    out: &mut Vec<(String, &'a Value)>,
) {
    if out.len() >= 500 {
        return;
    }
    match node {
        Value::Object(map) => {
            for (k, v) in map {
                let child_path = format!("{path}.{k}");
                if k == target_key {
                    out.push((child_path.clone(), v));
                }
                collect_recursive_key(v, &child_path, target_key, out);
            }
        }
        Value::Array(arr) => {
            for (idx, v) in arr.iter().enumerate() {
                let child_path = format!("{path}[{idx}]");
                collect_recursive_key(v, &child_path, target_key, out);
            }
        }
        _ => {}
    }
}

/// Evaluates a JSONPath query against `root` and returns matching `(path, value)` hits (capped at 500).
pub fn query_jsonpath(root: &Value, expr: &str) -> Result<Vec<JsonPathHit>> {
    let segs = parse_jsonpath(expr)?;
    let mut current: Vec<(String, &Value)> = vec![("$".to_string(), root)];

    for seg in &segs {
        let mut next: Vec<(String, &Value)> = Vec::new();
        for (path, val) in current {
            if next.len() >= 500 {
                break;
            }
            match seg {
                JpSeg::Key(k) => {
                    if let Value::Object(map) = val
                        && let Some(child) = map.get(k)
                    {
                        next.push((format!("{path}.{k}"), child));
                    }
                }
                JpSeg::Wildcard => match val {
                    Value::Array(arr) => {
                        for (i, c) in arr.iter().enumerate() {
                            next.push((format!("{path}[{i}]"), c));
                        }
                    }
                    Value::Object(map) => {
                        for (k, c) in map {
                            next.push((format!("{path}.{k}"), c));
                        }
                    }
                    _ => {}
                },
                JpSeg::Index(idx) => {
                    if let Value::Array(arr) = val {
                        let resolved = match *idx < 0 {
                            true => arr.len().checked_sub(idx.unsigned_abs()),
                            false => Some(*idx as usize),
                        };
                        if let Some(i) = resolved
                            && let Some(c) = arr.get(i)
                        {
                            next.push((format!("{path}[{i}]"), c));
                        }
                    }
                }
                JpSeg::Slice(lo, hi) => {
                    if let Value::Array(arr) = val {
                        let len = arr.len() as isize;
                        let s = lo.map(|x| if x < 0 { (len + x).max(0) } else { x.min(len) }).unwrap_or(0) as usize;
                        let e = hi.map(|x| if x < 0 { (len + x).max(0) } else { x.min(len) }).unwrap_or(len) as usize;
                        if s < e {
                            for (i, c) in arr[s..e].iter().enumerate() {
                                next.push((format!("{path}[{}]", s + i), c));
                            }
                        }
                    }
                }
                JpSeg::RecursiveKey(k) => {
                    collect_recursive_key(val, &path, k, &mut next);
                }
                JpSeg::Filter { field, op, rhs } => {
                    if let Value::Array(arr) = val {
                        for (i, item) in arr.iter().enumerate() {
                            if eval_filter_match(item, field, op, rhs) {
                                next.push((format!("{path}[{i}]"), item));
                            }
                        }
                    }
                }
            }
        }
        current = next;
    }

    Ok(current
        .into_iter()
        .take(500)
        .map(|(path, v)| JsonPathHit {
            path,
            value: v.clone(),
        })
        .collect())
}

/// Flattened table view produced from an array of JSON objects (for Table View & CSV export).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonTableView {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[must_use]
pub fn flatten_json_table(root: &Value, max_rows: usize) -> Option<JsonTableView> {
    let arr = match root {
        Value::Array(a) => a,
        Value::Object(map) => map.values().find_map(Value::as_array)?,
        _ => return None,
    };
    let mut cols: BTreeSet<String> = BTreeSet::new();
    for item in arr.iter().take(max_rows) {
        if let Value::Object(map) = item {
            for k in map.keys() {
                cols.insert(k.clone());
            }
        }
    }
    if cols.is_empty() {
        return None;
    }
    let columns: Vec<String> = cols.into_iter().collect();
    let mut rows = Vec::with_capacity(arr.len().min(max_rows));
    for item in arr.iter().take(max_rows) {
        let Some(map) = item.as_object() else {
            continue;
        };
        let row = columns
            .iter()
            .map(|c| match map.get(c) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(s)) => s.clone(),
                Some(Value::Bool(b)) => b.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                Some(other) => serde_json::to_string(other).unwrap_or_default(),
            })
            .collect();
        rows.push(row);
    }
    Some(JsonTableView { columns, rows })
}

#[must_use]
pub fn json_table_to_csv(table: &JsonTableView) -> String {
    let esc = |cell: &str| -> String {
        if cell.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", cell.replace('"', "\"\""))
        } else {
            cell.to_string()
        }
    };
    let mut out = String::new();
    out.push_str(
        &table
            .columns
            .iter()
            .map(|c| esc(c))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in &table.rows {
        out.push_str(&row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    let mut cap = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap {
                out.push(ch.to_ascii_uppercase());
                cap = false;
            } else {
                out.push(ch);
            }
        } else {
            cap = true;
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        format!("Item{out}")
    } else {
        out
    }
}

fn to_snake_case(raw: &str) -> String {
    let mut out = String::new();
    for (i, ch) in raw.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let clean = out.trim_matches('_');
    match clean {
        "" | "type" | "match" | "ref" | "self" | "mod" | "fn" | "struct" | "enum" | "in" => {
            format!("r#{}", if clean.is_empty() { "field" } else { clean })
        }
        other if other.as_bytes()[0].is_ascii_digit() => format!("f_{other}"),
        other => other.to_string(),
    }
}

/// Generates clean TypeScript `interface` definitions deterministically from a JSON payload.
#[must_use]
pub fn generate_typescript_interfaces(root: &Value, root_name: &str) -> String {
    let mut defs: BTreeMap<String, String> = BTreeMap::new();
    fn visit(val: &Value, name: &str, defs: &mut BTreeMap<String, String>) -> String {
        match val {
            Value::Null => "null".into(),
            Value::Bool(_) => "boolean".into(),
            Value::Number(_) => "number".into(),
            Value::String(_) => "string".into(),
            Value::Array(arr) => match arr.first() {
                Some(first) => format!("{}[]", visit(first, &format!("{name}Item"), defs)),
                None => "unknown[]".into(),
            },
            Value::Object(map) => {
                let iface = to_pascal_case(name);
                let mut body = format!("export interface {iface} {{\n");
                for (k, v) in map {
                    let ty = visit(v, k, defs);
                    let key_s = match k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        && !k.is_empty()
                    {
                        true => k.clone(),
                        false => format!("\"{k}\""),
                    };
                    body.push_str(&format!("  {key_s}: {ty};\n"));
                }
                body.push('}');
                defs.insert(iface.clone(), body);
                iface
            }
        }
    }
    let top = visit(root, root_name, &mut defs);
    if defs.is_empty() {
        return format!("export type {} = {top};\n", to_pascal_case(root_name));
    }
    defs.into_values().collect::<Vec<_>>().join("\n\n") + "\n"
}

/// Generates idiomatic Rust `#[derive(Debug, Clone, Serialize, Deserialize)]` structs from JSON.
#[must_use]
pub fn generate_rust_serde_structs(root: &Value, root_name: &str) -> String {
    let mut defs: BTreeMap<String, String> = BTreeMap::new();
    fn visit(val: &Value, name: &str, defs: &mut BTreeMap<String, String>) -> String {
        match val {
            Value::Null => "Option<serde_json::Value>".into(),
            Value::Bool(_) => "bool".into(),
            Value::Number(n) => match n.is_i64() || n.is_u64() {
                true => "i64".into(),
                false => "f64".into(),
            },
            Value::String(_) => "String".into(),
            Value::Array(arr) => match arr.first() {
                Some(first) => format!("Vec<{}>", visit(first, &format!("{name}Item"), defs)),
                None => "Vec<serde_json::Value>".into(),
            },
            Value::Object(map) => {
                let st = to_pascal_case(name);
                let mut body = format!(
                    "#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]\npub struct {st} {{\n"
                );
                for (k, v) in map {
                    let ty = visit(v, k, defs);
                    let field = to_snake_case(k);
                    if field != *k {
                        body.push_str(&format!("    #[serde(rename = \"{k}\")]\n"));
                    }
                    body.push_str(&format!("    pub {field}: {ty},\n"));
                }
                body.push('}');
                defs.insert(st.clone(), body);
                st
            }
        }
    }
    let top = visit(root, root_name, &mut defs);
    if defs.is_empty() {
        return format!("pub type {} = {top};\n", to_pascal_case(root_name));
    }
    defs.into_values().collect::<Vec<_>>().join("\n\n") + "\n"
}

/// Infers a JSON Schema Draft 2020-12 document deterministically from a JSON payload.
#[must_use]
pub fn generate_json_schema(root: &Value) -> Value {
    fn infer(v: &Value) -> Value {
        match v {
            Value::Null => json!({ "type": "null" }),
            Value::Bool(_) => json!({ "type": "boolean" }),
            Value::Number(n) => json!({ "type": if n.is_i64() || n.is_u64() { "integer" } else { "number" } }),
            Value::String(s) => {
                let mut m = Map::new();
                m.insert("type".into(), json!("string"));
                if let Some(hint) = infer_json_semantic_hint(s) {
                    let fmt = match hint {
                        JsonSemanticHint::IsoDate => Some("date-time"),
                        JsonSemanticHint::Url | JsonSemanticHint::ImageUrl => Some("uri"),
                        JsonSemanticHint::Uuid => Some("uuid"),
                        JsonSemanticHint::Email => Some("email"),
                        _ => None,
                    };
                    if let Some(f) = fmt {
                        m.insert("format".into(), json!(f));
                    }
                }
                Value::Object(m)
            }
            Value::Array(arr) => match arr.first() {
                Some(first) => json!({ "type": "array", "items": infer(first) }),
                None => json!({ "type": "array" }),
            },
            Value::Object(map) => {
                let mut props = Map::new();
                let mut req = Vec::new();
                for (k, val) in map {
                    props.insert(k.clone(), infer(val));
                    if !val.is_null() {
                        req.push(json!(k));
                    }
                }
                json!({ "type": "object", "properties": props, "required": req })
            }
        }
    }
    let mut top = infer(root);
    if let Some(obj) = top.as_object_mut() {
        obj.insert(
            "$schema".into(),
            json!("https://json-schema.org/draft/2020-12/schema"),
        );
    }
    top
}

/// Structural diff entry between two JSON documents (`added`, `removed`, `changed`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonDiffEntry {
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
}

/// Computes a bounded deterministic structural diff between two JSON documents.
#[must_use]
pub fn diff_json(left: &Value, right: &Value) -> Vec<JsonDiffEntry> {
    fn walk(path: &str, a: &Value, b: &Value, out: &mut Vec<JsonDiffEntry>) {
        if out.len() >= 250 || a == b {
            return;
        }
        match (a, b) {
            (Value::Object(ma), Value::Object(mb)) => {
                for (k, va) in ma {
                    let p = format!("{path}.{k}");
                    match mb.get(k) {
                        Some(vb) => walk(&p, va, vb, out),
                        None => out.push(JsonDiffEntry {
                            path: p,
                            kind: "removed".into(),
                            before: Some(va.clone()),
                            after: None,
                        }),
                    }
                }
                for (k, vb) in mb {
                    if !ma.contains_key(k) {
                        out.push(JsonDiffEntry {
                            path: format!("{path}.{k}"),
                            kind: "added".into(),
                            before: None,
                            after: Some(vb.clone()),
                        });
                    }
                }
            }
            (Value::Array(aa), Value::Array(ab)) => {
                let n = aa.len().max(ab.len());
                for i in 0..n {
                    let p = format!("{path}[{i}]");
                    match (aa.get(i), ab.get(i)) {
                        (Some(va), Some(vb)) => walk(&p, va, vb, out),
                        (Some(va), None) => out.push(JsonDiffEntry {
                            path: p,
                            kind: "removed".into(),
                            before: Some(va.clone()),
                            after: None,
                        }),
                        (None, Some(vb)) => out.push(JsonDiffEntry {
                            path: p,
                            kind: "added".into(),
                            before: None,
                            after: Some(vb.clone()),
                        }),
                        (None, None) => {}
                    }
                }
            }
            _ => out.push(JsonDiffEntry {
                path: path.to_string(),
                kind: "changed".into(),
                before: Some(a.clone()),
                after: Some(b.clone()),
            }),
        }
    }
    let mut out = Vec::new();
    walk("$", left, right, &mut out);
    out
}

/// Pure-Rust BracketView / JSON Crack visual node-graph SVG generator (60/30/10 theme-aware,
/// zero external JS graph libraries, bounded to 48 nodes for instant rendering).
#[must_use]
pub fn generate_json_graph_svg(
    root: &Value,
    bg: &str,
    surface: &str,
    border: &str,
    text: &str,
    muted: &str,
    accent: &str,
) -> String {
    struct GNode {
        id: usize,
        depth: usize,
        row: usize,
        title: String,
        lines: Vec<String>,
        parent: Option<usize>,
    }
    fn xml_esc(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(ch),
            }
        }
        out
    }
    fn collect(
        val: &Value,
        title: String,
        depth: usize,
        parent: Option<usize>,
        nodes: &mut Vec<GNode>,
        row_cursor: &mut usize,
    ) {
        if nodes.len() >= 42 || depth > 5 {
            return;
        }
        let id = nodes.len();
        let row = *row_cursor;
        *row_cursor += 1;
        let mut lines = Vec::new();
        let mut children: Vec<(String, &Value)> = Vec::new();
        match val {
            Value::Object(map) => {
                // Prioritize nested objects/arrays first so wide REST payloads (e.g. GitHub API)
                // render full multi-level visual trees instead of stopping on flat scalar fields.
                for (k, v) in map {
                    match v {
                        Value::Object(cm) if children.len() < 8 => {
                            lines.push(format!("{k}: {{{}}}", cm.len()));
                            children.push((k.clone(), v));
                        }
                        Value::Array(ca) if children.len() < 8 => {
                            lines.push(format!("{k}: [{}]", ca.len()));
                            children.push((k.clone(), v));
                        }
                        _ => {}
                    }
                }
                for (k, v) in map {
                    if lines.len() >= 10 {
                        break;
                    }
                    if !v.is_object() && !v.is_array() {
                        let s = match v {
                            Value::String(st) => {
                                format!("\"{}\"", st.chars().take(24).collect::<String>())
                            }
                            _ => v.to_string(),
                        };
                        lines.push(format!("{k}: {s}"));
                    }
                }
            }
            Value::Array(arr) => {
                lines.push(format!("Array ({} items)", arr.len()));
                for (i, item) in arr.iter().take(6).enumerate() {
                    if item.is_object() || item.is_array() {
                        children.push((format!("[{i}]"), item));
                    } else {
                        lines.push(format!("[{i}]: {}", item.to_string().chars().take(26).collect::<String>()));
                    }
                }
            }
            other => lines.push(other.to_string().chars().take(30).collect()),
        }
        nodes.push(GNode {
            id,
            depth,
            row,
            title,
            lines,
            parent,
        });
        for (ck, cv) in children {
            collect(cv, ck, depth + 1, Some(id), nodes, row_cursor);
        }
    }

    let mut nodes = Vec::new();
    let mut row_cursor = 0usize;
    collect(root, "$ (root)".into(), 0, None, &mut nodes, &mut row_cursor);

    let col_w = 230usize;
    let node_w = 192usize;
    let mut y_pos = vec![0usize; nodes.len()];
    let mut heights = vec![0usize; nodes.len()];
    let mut cur_y = 18usize;
    for n in &nodes {
        let h = 28 + n.lines.len().min(6) * 14 + 10;
        heights[n.id] = h;
        y_pos[n.id] = cur_y;
        cur_y += h + 14;
    }
    let max_depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
    let svg_w = (max_depth + 1) * col_w + 36;
    let svg_h = cur_y.max(120) + 16;

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{svg_w}\" height=\"{svg_h}\" viewBox=\"0 0 {svg_w} {svg_h}\" style=\"background:{bg};font-family:ui-monospace,monospace\">\n"
    );
    // Edges first
    for n in &nodes {
        if let Some(pid) = n.parent {
            let x1 = 18 + nodes[pid].depth * col_w + node_w;
            let y1 = y_pos[pid] + heights[pid] / 2;
            let x2 = 18 + n.depth * col_w;
            let y2 = y_pos[n.id] + heights[n.id] / 2;
            let mx = (x1 + x2) / 2;
            svg.push_str(&format!(
                "<path d=\"M {x1} {y1} C {mx} {y1}, {mx} {y2}, {x2} {y2}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.4\" opacity=\"0.7\"/>\n"
            ));
        }
    }
    // Nodes
    for n in &nodes {
        let x = 18 + n.depth * col_w;
        let y = y_pos[n.id];
        let h = heights[n.id];
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{node_w}\" height=\"{h}\" rx=\"9\" fill=\"{surface}\" stroke=\"{border}\"/>\n"
        ));
        svg.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" fill=\"{accent}\" font-size=\"11\" font-weight=\"700\">{}</text>\n",
            x + 10,
            y + 18,
            xml_esc(&n.title.chars().take(24).collect::<String>())
        ));
        for (li, line) in n.lines.iter().take(6).enumerate() {
            let color = if li == 0 && n.depth == 0 { text } else { muted };
            svg.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" fill=\"{color}\" font-size=\"10\">{}</text>\n",
                x + 10,
                y + 34 + li * 14,
                xml_esc(&line.chars().take(27).collect::<String>())
            ));
        }
        let _ = n.row;
    }
    svg.push_str("</svg>");
    svg
}

/// Small JS probe that extracts raw JSON text from an active page (either a raw `application/json`
/// document, our Auto JSON Studio `window.__zenkoRawJson`, or `<script type="application/json">`
/// / `<script type="application/ld+json">` / `<pre>` blocks).
pub const WEB_STUDIO_JSON_PAGE_PROBE_JS: &str = r#"(() => {
  if (typeof window.__zenkoRawJson === 'string' && window.__zenkoRawJson.length > 0) {
    return { ok: true, source: 'auto_json_viewer', url: location.href, raw: window.__zenkoRawJson.slice(0, 524288) };
  }
  var ct = String(document.contentType || '').toLowerCase();
  if (ct.indexOf('json') >= 0) {
    var pre = document.body && document.body.querySelector('pre');
    var txt = pre ? (pre.textContent || '') : (document.body ? (document.body.innerText || '') : '');
    return { ok: true, source: 'document', url: location.href, raw: txt.trim().slice(0, 524288) };
  }
  var bodyTxt = document.body ? (document.body.innerText || '').trim() : '';
  if ((bodyTxt.startsWith('{') && bodyTxt.endsWith('}')) || (bodyTxt.startsWith('[') && bodyTxt.endsWith(']'))) {
    try { JSON.parse(bodyTxt); return { ok: true, source: 'body', url: location.href, raw: bodyTxt.slice(0, 524288) }; } catch(_) {}
  }
  var scripts = document.querySelectorAll('script[type="application/json"],script[type="application/ld+json"]');
  for (var i = 0; i < scripts.length; i++) {
    var s = (scripts[i].textContent || '').trim();
    if (s.length > 1) {
      try { JSON.parse(s); return { ok: true, source: scripts[i].getAttribute('type') || 'script', url: location.href, raw: s.slice(0, 524288) }; } catch(_) {}
    }
  }
  return { ok: false, source: 'none', url: location.href, raw: '' };
})()"#;

/// Builds a safe, Trusted-Types/DOM-only, zero-dependency 60/30/10 Auto JSON Studio script
/// injected at `DOCUMENT_END` that upgrades raw `application/json` pages into an interactive
/// Tree / Table / Raw viewer with JSONPath filter, semantic badges (Color/URL/JWT), and
/// 1-click Copy Path / Formatted JSON — strictly avoiding `innerHTML` to prevent XSS.
#[must_use]
pub fn build_auto_json_viewer_js(
    bg: &str,
    surface: &str,
    border: &str,
    text: &str,
    muted: &str,
    accent: &str,
) -> String {
    let pal = serde_json::json!({
        "bg": bg,
        "surface": surface,
        "border": border,
        "text": text,
        "muted": muted,
        "accent": accent,
    });
    let pal_json = serde_json::to_string(&pal).unwrap_or_else(|_| "{}".into());
    format!(
        r##"(() => {{
  try {{
    if (window.__zenkoJsonViewerInit) return;
    var ct = String(document.contentType || '').toLowerCase();
    var body = document.body;
    if (!body) return;
    var onlyPre = body.children.length === 1 && body.children[0].tagName === 'PRE';
    var isJsonDoc = ct.indexOf('json') >= 0 || (ct === 'text/plain' && onlyPre);
    if (!isJsonDoc) return;
    var rawEl = onlyPre ? body.children[0] : body;
    var rawText = (rawEl.textContent || '').trim();
    if (!rawText || rawText.length > 2097152) return;
    if (!((rawText[0] === '{{' && rawText[rawText.length - 1] === '}}') || (rawText[0] === '[' && rawText[rawText.length - 1] === ']'))) return;
    var parsed;
    try {{ parsed = JSON.parse(rawText); }} catch(_) {{ return; }}
    window.__zenkoJsonViewerInit = true;
    window.__zenkoRawJson = rawText;

    var P = {pal_json};
    document.documentElement.style.background = P.bg;
    body.style.cssText = 'margin:0;background:'+P.bg+';color:'+P.text+';font:13px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace;';

    var rawPre = document.createElement('pre');
    rawPre.id = '__zenko_json_raw';
    rawPre.style.cssText = 'display:none;margin:0;padding:16px 20px;white-space:pre-wrap;word-break:break-word;color:'+P.text+';font:12.5px/1.55 ui-monospace,monospace;';
    rawPre.textContent = rawText;

    var shell = document.createElement('div');
    shell.id = '__zenko_json_studio';
    shell.style.cssText = 'min-height:100vh;display:flex;flex-direction:column;background:'+P.bg+';color:'+P.text+';';

    var bar = document.createElement('div');
    bar.style.cssText = 'position:sticky;top:0;z-index:10;display:flex;flex-wrap:wrap;align-items:center;gap:6px;padding:10px 14px;background:'+P.surface+';border-bottom:1px solid '+P.border+';font-family:ui-sans-serif,system-ui,sans-serif;';

    function mkBtn(lbl, active) {{
      var b = document.createElement('button');
      b.type = 'button';
      b.textContent = lbl;
      b.style.cssText = 'height:28px;padding:0 10px;border-radius:999px;border:1px solid '+(active?P.accent:P.border)+';background:'+(active?P.bg:'transparent')+';color:'+(active?P.accent:P.text)+';font:600 11.5px inherit;cursor:pointer;';
      return b;
    }}

    var bTree = mkBtn('Tree', true);
    var bTable = mkBtn('Table', false);
    var bRaw = mkBtn('Raw', false);
    var bExp = mkBtn('Expand All', false);
    var bCol = mkBtn('Collapse', false);
    var qIn = document.createElement('input');
    qIn.type = 'text';
    qIn.placeholder = 'Filter keys / values or $.path...';
    qIn.style.cssText = 'flex:1;min-width:160px;max-width:340px;height:28px;padding:0 11px;border-radius:999px;border:1px solid '+P.border+';background:'+P.bg+';color:'+P.text+';font:12px ui-monospace,monospace;outline:none;';
    var bCopy = mkBtn('Copy Pretty', false);
    var bMin = mkBtn('Minify', false);
    var bDl = mkBtn('Download', false);
    var nodeCount = 0, maxDepth = 0;
    (function countStats(v, d) {{
      if (nodeCount > 25000) return;
      nodeCount++;
      if (d > maxDepth) maxDepth = d;
      if (v && typeof v === 'object') {{
        var arr = Array.isArray(v) ? v : Object.values(v);
        for (var i = 0; i < arr.length && nodeCount <= 25000; i++) countStats(arr[i], d + 1);
      }}
    }})(parsed, 0);
    var stat = document.createElement('span');
    stat.style.cssText = 'margin-left:auto;font:500 11px ui-monospace,monospace;color:'+P.muted+';';
    stat.textContent = (rawText.length >= 1024 ? (rawText.length / 1024).toFixed(1) + ' KB' : rawText.length + ' B') + ' · ' + nodeCount + ' nodes · depth ' + maxDepth;

    bar.appendChild(bTree); bar.appendChild(bTable); bar.appendChild(bRaw);
    bar.appendChild(bExp); bar.appendChild(bCol);
    bar.appendChild(qIn); bar.appendChild(bCopy); bar.appendChild(bMin); bar.appendChild(bDl); bar.appendChild(stat);

    var main = document.createElement('div');
    main.style.cssText = 'padding:14px 18px;flex:1;overflow:auto;';

    var mode = 'tree';
    var expanded = Object.create(null);
    var defaultExpandDepth = 2;

    function setActiveBtn(m) {{
      [[bTree, 'tree'], [bTable, 'table'], [bRaw, 'raw']].forEach(function(pair) {{
        var on = pair[1] === m;
        pair[0].style.borderColor = on ? P.accent : P.border;
        pair[0].style.color = on ? P.accent : P.text;
        pair[0].style.background = on ? P.bg : 'transparent';
      }});
    }}

    function copyText(str, btn) {{
      if (navigator.clipboard && navigator.clipboard.writeText) {{
        navigator.clipboard.writeText(str).catch(function(){{}});
      }}
      if (btn) {{ var o = btn.textContent; btn.textContent = 'Copied'; setTimeout(function(){{ btn.textContent = o; }}, 900); }}
    }}

    function isHexColor(s) {{
      if (typeof s !== 'string' || s[0] !== '#') return false;
      var n = s.length;
      if (n !== 4 && n !== 5 && n !== 7 && n !== 9) return false;
      for (var i = 1; i < n; i++) {{
        var c = s.charCodeAt(i);
        var ok = (c >= 48 && c <= 57) || (c >= 65 && c <= 70) || (c >= 97 && c <= 102);
        if (!ok) return false;
      }}
      return true;
    }}

    function appendSemanticBadge(row, s) {{
      if (typeof s !== 'string') return;
      if (isHexColor(s)) {{
        var sw = document.createElement('span');
        sw.style.cssText = 'display:inline-block;width:11px;height:11px;border-radius:3px;vertical-align:middle;margin-left:6px;border:1px solid '+P.border+';background:'+s+';';
        row.appendChild(sw);
      }} else if (s.indexOf('https://') === 0 || s.indexOf('http://') === 0) {{
        var a = document.createElement('a');
        a.href = s; a.target = '_blank'; a.rel = 'noopener noreferrer';
        a.textContent = 'open ↗';
        a.style.cssText = 'margin-left:6px;font:600 10px ui-sans-serif,sans-serif;color:'+P.accent+';text-decoration:none;border:1px solid '+P.border+';padding:0 5px;border-radius:999px;';
        row.appendChild(a);
      }} else if (s.split('.').length === 3 && s.length > 28 && s.indexOf(' ') < 0) {{
        try {{
          var parts = s.split('.');
          var pl = JSON.parse(atob(parts[1].replace(/-/g,'+').replace(/_/g,'/')));
          if (pl && typeof pl === 'object') {{
            var jb = document.createElement('span');
            jb.textContent = 'JWT';
            jb.title = JSON.stringify(pl, null, 2);
            jb.style.cssText = 'margin-left:6px;font:700 9.5px ui-monospace,monospace;color:'+P.accent+';border:1px solid '+P.accent+';padding:0 5px;border-radius:999px;cursor:help;';
            row.appendChild(jb);
          }}
        }} catch(_) {{}}
      }}
    }}

    function renderTree() {{
      main.textContent = '';
      var q = (qIn.value || '').trim().toLowerCase();
      var rendered = 0;
      var LIMIT = 2500;
      function buildNode(key, val, path, depth) {{
        if (rendered >= LIMIT) return null;
        var isObj = val !== null && typeof val === 'object';
        var isArr = Array.isArray(val);
        if (q && !isObj) {{
          var hay = (String(key || '') + ' ' + String(val)).toLowerCase();
          if (hay.indexOf(q) < 0) return null;
        }}
        var wrap = document.createElement('div');
        wrap.style.paddingLeft = depth > 0 ? '18px' : '0px';
        var row = document.createElement('div');
        row.style.cssText = 'display:flex;align-items:baseline;gap:6px;padding:2px 4px;border-radius:6px;';
        rendered++;

        if (isObj) {{
          var keys = isArr ? val : Object.keys(val);
          var count = keys.length;
          var isOpen = q ? true : (expanded[path] !== undefined ? expanded[path] : depth < defaultExpandDepth);
          var tog = document.createElement('span');
          tog.textContent = count > 0 ? (isOpen ? '▾' : '▸') : '·';
          tog.style.cssText = 'cursor:pointer;color:'+P.muted+';width:12px;display:inline-block;user-select:none;';
          row.appendChild(tog);
          if (key !== null) {{
            var ks = document.createElement('span');
            ks.textContent = String(key) + ':';
            ks.style.cssText = 'color:'+P.accent+';font-weight:600;cursor:pointer;';
            ks.title = 'Click to copy path ' + path;
            ks.onclick = function() {{ copyText(path); }};
            row.appendChild(ks);
          }}
          var br = document.createElement('span');
          br.textContent = isArr ? ('[' + count + ']') : ('{{' + count + '}}');
          br.style.color = P.muted;
          row.appendChild(br);
          wrap.appendChild(row);

          var kidsBox = document.createElement('div');
          var anyKid = false;
          if (isOpen && count > 0) {{
            if (isArr) {{
              for (var i = 0; i < val.length && rendered < LIMIT; i++) {{
                var ch = buildNode(i, val[i], path + '[' + i + ']', depth + 1);
                if (ch) {{ kidsBox.appendChild(ch); anyKid = true; }}
              }}
            }} else {{
              var ksList = Object.keys(val);
              for (var j = 0; j < ksList.length && rendered < LIMIT; j++) {{
                var k = ksList[j];
                var ch2 = buildNode(k, val[k], path + '.' + k, depth + 1);
                if (ch2) {{ kidsBox.appendChild(ch2); anyKid = true; }}
              }}
            }}
          }}
          if (q && !anyKid && String(key || '').toLowerCase().indexOf(q) < 0) return null;
          wrap.appendChild(kidsBox);
          tog.onclick = function() {{ expanded[path] = !isOpen; renderTree(); }};
          return wrap;
        }} else {{
          var sp = document.createElement('span');
          sp.textContent = ' '; sp.style.width = '12px'; sp.style.display = 'inline-block';
          row.appendChild(sp);
          if (key !== null) {{
            var ks2 = document.createElement('span');
            ks2.textContent = String(key) + ':';
            ks2.style.cssText = 'color:'+P.muted+';cursor:pointer;';
            ks2.title = 'Click to copy path ' + path;
            ks2.onclick = function() {{ copyText(path); }};
            row.appendChild(ks2);
          }}
          var vs = document.createElement('span');
          vs.textContent = typeof val === 'string' ? JSON.stringify(val) : String(val);
          vs.style.color = typeof val === 'string' ? P.text : P.accent;
          vs.style.wordBreak = 'break-word';
          row.appendChild(vs);
          appendSemanticBadge(row, val);
          wrap.appendChild(row);
          return wrap;
        }}
      }}
      var rootNode = buildNode(null, parsed, '$', 0);
      if (rootNode) main.appendChild(rootNode);
      else {{
        var em = document.createElement('div');
        em.textContent = 'No matching nodes.';
        em.style.color = P.muted;
        main.appendChild(em);
      }}
    }}

    function renderTable() {{
      main.textContent = '';
      var arr = Array.isArray(parsed) ? parsed : null;
      if (!arr && parsed && typeof parsed === 'object') {{
        var ks = Object.keys(parsed);
        for (var i = 0; i < ks.length; i++) {{
          if (Array.isArray(parsed[ks[i]]) && parsed[ks[i]].length && typeof parsed[ks[i]][0] === 'object') {{
            arr = parsed[ks[i]]; break;
          }}
        }}
      }}
      if (!arr || !arr.length) {{
        var em = document.createElement('div');
        em.textContent = 'No array of objects detected for table view.';
        em.style.color = P.muted;
        main.appendChild(em); return;
      }}
      var cols = [];
      arr.slice(0, 200).forEach(function(r) {{
        if (r && typeof r === 'object' && !Array.isArray(r)) {{
          Object.keys(r).forEach(function(k) {{ if (cols.indexOf(k) < 0 && cols.length < 24) cols.push(k); }});
        }}
      }});
      var tbl = document.createElement('table');
      tbl.style.cssText = 'width:100%;border-collapse:collapse;font:12px ui-monospace,monospace;';
      var thead = document.createElement('thead');
      var htr = document.createElement('tr');
      cols.forEach(function(c) {{
        var th = document.createElement('th');
        th.textContent = c;
        th.style.cssText = 'text-align:left;padding:6px 8px;border-bottom:1px solid '+P.border+';color:'+P.accent+';';
        htr.appendChild(th);
      }});
      thead.appendChild(htr); tbl.appendChild(thead);
      var tbody = document.createElement('tbody');
      arr.slice(0, 200).forEach(function(r) {{
        var tr = document.createElement('tr');
        cols.forEach(function(c) {{
          var td = document.createElement('td');
          var v = r && typeof r === 'object' ? r[c] : '';
          td.textContent = (v && typeof v === 'object') ? JSON.stringify(v) : String(v === undefined ? '' : v);
          td.style.cssText = 'padding:5px 8px;border-bottom:1px solid '+P.border+';max-width:320px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
          tr.appendChild(td);
        }});
        tbody.appendChild(tr);
      }});
      tbl.appendChild(tbody);
      main.appendChild(tbl);
    }}

    function render() {{
      setActiveBtn(mode);
      if (mode === 'raw') {{
        main.style.display = 'none';
        rawPre.style.display = 'block';
      }} else {{
        rawPre.style.display = 'none';
        main.style.display = 'block';
        if (mode === 'table') renderTable();
        else renderTree();
      }}
    }}

    bTree.onclick = function() {{ mode = 'tree'; render(); }};
    bTable.onclick = function() {{ mode = 'table'; render(); }};
    bRaw.onclick = function() {{ mode = 'raw'; render(); }};
    bExp.onclick = function() {{ expanded = Object.create(null); defaultExpandDepth = 12; mode = 'tree'; render(); }};
    bCol.onclick = function() {{ expanded = Object.create(null); defaultExpandDepth = 1; mode = 'tree'; render(); }};
    qIn.oninput = function() {{ if (mode !== 'tree') mode = 'tree'; render(); }};
    bCopy.onclick = function() {{ copyText(JSON.stringify(parsed, null, 2), bCopy); }};
    bMin.onclick = function() {{ copyText(JSON.stringify(parsed), bMin); }};
    bDl.onclick = function() {{
      try {{
        var blob = new Blob([JSON.stringify(parsed, null, 2)], {{ type: 'application/json' }});
        var a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = 'zenko-data.json';
        a.click();
        setTimeout(function() {{ URL.revokeObjectURL(a.href); }}, 2000);
      }} catch(_) {{}}
    }};

    shell.appendChild(bar);
    shell.appendChild(main);
    shell.appendChild(rawPre);
    body.textContent = '';
    body.appendChild(shell);
    render();
  }} catch(_) {{}}
}})();"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonpath_queries_smart_inference_table_csv_and_codegen_work() {
        let doc = json!({
            "user": {
                "id": "550e8400-e29b-41d4-a716-446655440000",
                "email": "dev@zenko.test",
                "accent": "#ea5829",
                "created_at": "2026-12-27T12:00:00Z",
                "avatar": "https://cdn.zenko.test/icon.png",
                "jwt": "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjMifQ.signature123"
            },
            "items": [
                {"name": "alpha", "price": 12, "active": true},
                {"name": "beta", "price": 45, "active": false},
                {"name": "gamma", "price": 99, "active": true}
            ]
        });

        let prices = query_jsonpath(&doc, "$.items[*].price").expect("wildcard");
        assert_eq!(prices.len(), 3);
        let expensive = query_jsonpath(&doc, "$.items[?(@.price > 20)].name").expect("filter");
        assert_eq!(expensive.len(), 2);
        assert_eq!(expensive[0].value, json!("beta"));
        let last = query_jsonpath(&doc, "$.items[-1].name").expect("neg idx");
        assert_eq!(last[0].value, json!("gamma"));
        let deep = query_jsonpath(&doc, "$..email").expect("recursive");
        assert_eq!(deep[0].value, json!("dev@zenko.test"));

        assert_eq!(
            infer_json_semantic_hint("550e8400-e29b-41d4-a716-446655440000"),
            Some(JsonSemanticHint::Uuid)
        );
        assert_eq!(
            infer_json_semantic_hint("https://cdn.zenko.test/icon.png"),
            Some(JsonSemanticHint::ImageUrl)
        );
        assert!(matches!(
            infer_json_semantic_hint("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjMifQ.signature123"),
            Some(JsonSemanticHint::Jwt { .. })
        ));
        assert_eq!(
            infer_json_semantic_hint("#ea5829"),
            Some(JsonSemanticHint::CssColor {
                hex: "#ea5829".into()
            })
        );

        let tbl = flatten_json_table(&doc, 50).expect("table");
        assert_eq!(tbl.rows.len(), 3);
        let csv = json_table_to_csv(&tbl);
        assert!(csv.contains("active,name,price"));

        let ts = generate_typescript_interfaces(&doc, "ApiPayload");
        assert!(ts.contains("export interface ApiPayload"));
        let rs = generate_rust_serde_structs(&doc, "ApiPayload");
        assert!(rs.contains("pub struct ApiPayload"));
        let schema = generate_json_schema(&doc);
        assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");

        let svg = generate_json_graph_svg(&doc, "#0a0a0b", "#141417", "#26262b", "#f5f5f6", "#a1a1aa", "#ea5829");
        assert!(svg.starts_with("<svg ") && svg.contains("$ (root)") && svg.contains("items"));

        let diffs = diff_json(&json!({"a": 1, "b": 2}), &json!({"a": 1, "b": 3, "c": 4}));
        assert_eq!(diffs.len(), 2);
        assert!(diffs.iter().any(|d| d.path == "$.b" && d.kind == "changed"));
        assert!(diffs.iter().any(|d| d.path == "$.c" && d.kind == "added"));
    }
}
