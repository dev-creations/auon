use std::collections::{BTreeMap, BTreeSet};

use yanluo_ir::{
    FunctionContract, LogicCaseSpec, ParamSpec, ProjectSpec, SourceLocation, StateContract,
};

use crate::jsdoc::parse_jsdoc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentLang {
    JsTs,
    Go,
    Rust,
    Php,
    Python,
    Elixir,
}

#[derive(Debug, Clone)]
pub struct ExtractedComment {
    pub raw: String,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Clone)]
pub struct FunctionSpan {
    pub name: String,
    pub container: Option<String>,
    pub route: Option<String>,
    pub start_line: usize,
    pub end_line: usize,
}

/// Optional route hints provided by each runtime plugin so `@story` blocks placed inside (at the end)
/// or above handler/controller/LiveView functions can omit `@target` and inherit the route automatically.
#[derive(Debug, Clone, Default)]
pub struct RouteHints {
    /// Function/handler name (e.g. `decks_page`, `HandleDecks`, `index`) -> route
    pub by_handler: BTreeMap<String, String>,
    /// Qualified `Container::method` or `Module.func` (e.g. `DeckController::index`, `DecksLive.mount`) -> route
    pub by_qualified: BTreeMap<String, String>,
    /// Enclosing class/module name (e.g. `DecksLive`, `DeckController`) -> route
    pub by_container: BTreeMap<String, String>,
    /// File relative path -> default route
    pub by_file: BTreeMap<String, String>,
    /// File-level URL prefix (e.g. Python `APIRouter(prefix="/api")` or Axum `.nest("/api", ...)`)
    pub file_prefix: Option<String>,
}

impl RouteHints {
    pub fn add_handler(&mut self, handler: &str, route: &str) {
        let key = handler.trim().to_string();
        if !key.is_empty() && !route.is_empty() {
            self.by_handler.entry(key).or_insert_with(|| route.to_string());
        }
    }

    pub fn add_qualified(&mut self, container: &str, method: &str, route: &str) {
        let c = container.trim();
        let m = method.trim();
        if !c.is_empty() && !m.is_empty() && !route.is_empty() {
            self.by_qualified
                .entry(format!("{c}::{m}"))
                .or_insert_with(|| route.to_string());
            self.by_qualified
                .entry(format!("{c}.{m}"))
                .or_insert_with(|| route.to_string());
        }
    }

    pub fn add_container(&mut self, container: &str, route: &str) {
        let c = container.trim();
        if !c.is_empty() && !route.is_empty() {
            self.by_container
                .entry(c.to_string())
                .or_insert_with(|| route.to_string());
            if c.contains('\\') {
                if let Some(short) = c.rsplit('\\').next() {
                    self.by_container
                        .entry(short.to_string())
                        .or_insert_with(|| route.to_string());
                }
            }
        }
    }

    pub fn resolve(
        &self,
        span: Option<&FunctionSpan>,
        rel_path: &str,
    ) -> Option<String> {
        if let Some(sp) = span {
            if let Some(r) = &sp.route {
                return Some(apply_prefix(self.file_prefix.as_deref(), r));
            }
            if let Some(c) = &sp.container {
                for cand in container_suffixes(c) {
                    if let Some(r) = self.by_qualified.get(&format!("{cand}::{}", sp.name)) {
                        return Some(r.clone());
                    }
                    if let Some(r) = self.by_qualified.get(&format!("{cand}.{}", sp.name)) {
                        return Some(r.clone());
                    }
                }
            }
            if let Some(r) = self.by_handler.get(&sp.name) {
                return Some(r.clone());
            }
            if let Some(c) = &sp.container {
                for cand in container_suffixes(c) {
                    if let Some(r) = self.by_container.get(cand) {
                        return Some(r.clone());
                    }
                }
            }
        }
        self.by_file.get(rel_path).cloned()
    }
}

/// Returns container name candidates ordered from most-specific to least-specific, e.g.
/// `"DemoWeb.TasksLive.Index"` -> `["DemoWeb.TasksLive.Index", "TasksLive.Index", "Index"]`,
/// `"App\\Http\\Controllers\\TaskController"` -> `[..., "TaskController"]`.
fn container_suffixes(c: &str) -> Vec<&str> {
    let mut out = vec![c];
    for (idx, ch) in c.char_indices() {
        if ch == '.' || ch == '\\' {
            let suffix = &c[idx + 1..];
            if !suffix.is_empty() {
                out.push(suffix);
            }
        }
    }
    out
}

fn apply_prefix(prefix: Option<&str>, route: &str) -> String {
    let Some(p) = prefix.map(str::trim).filter(|s| !s.is_empty()) else {
        return normalize_url_path(route);
    };
    if route.starts_with(p) {
        normalize_url_path(route)
    } else {
        normalize_url_path(&format!("{}/{}", p.trim_end_matches('/'), route.trim_start_matches('/')))
    }
}

fn normalize_url_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "/".to_string();
    }
    let mut out = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    };
    while out.contains("//") {
        out = out.replace("//", "/");
    }
    if out.len() > 1 {
        out = out.trim_end_matches('/').to_string();
    }
    out
}

pub fn contains_yanluo_tag(raw: &str) -> bool {
    const TAGS: &[&str] = &[
        "@story",
        "@http",
        "@state",
        "@always",
        "@invariant",
        "@eventually",
        "@assumes",
        "@case",
        "@effect",
        "@ui.action",
        "@ui.component",
        "@returns",
        "@return.async",
        "@throws",
    ];
    TAGS.iter().any(|t| raw.contains(t))
}

/// Extracts all native Yanluo contract comments from a source file (both leading above functions
/// and trailing inside functions at the end of their body) and registers them in `spec`.
pub fn extract_native_contracts_into_spec(
    lang: CommentLang,
    rel_path: &str,
    source: &str,
    route_hints: &RouteHints,
    spec: &mut ProjectSpec,
) {
    let comments = extract_comment_blocks(source, lang);
    if comments.is_empty() {
        return;
    }
    let spans = extract_function_spans(source, lang);

    // Track already-seen items to avoid duplicates when combining AST & native extraction
    let mut seen_http: BTreeSet<(String, String, String, usize)> = spec
        .http_contracts
        .iter()
        .map(|h| (h.method.clone(), h.path.clone(), h.location.file.clone(), h.location.line))
        .collect();
    let mut seen_stories: BTreeSet<(String, String, usize)> = spec
        .stories
        .iter()
        .map(|s| (s.id.clone(), s.location.file.clone(), s.location.line))
        .collect();
    let mut seen_states: BTreeSet<(String, String, usize)> = spec
        .states
        .iter()
        .map(|s| (s.name.clone(), s.location.file.clone(), s.location.line))
        .collect();
    let mut seen_cases: BTreeSet<(String, String, String)> = spec
        .logic_cases
        .iter()
        .map(|c| (c.module_path.clone(), c.function_name.clone(), c.case_name.clone()))
        .collect();

    for c in &comments {
        if !contains_yanluo_tag(&c.raw) {
            continue;
        }
        let parsed = parse_jsdoc(&c.raw, rel_path, c.start_line);
        if !parsed.has_contracts() {
            continue;
        }

        let fn_span = find_associated_function(c, &spans, source);

        for hc in parsed.http_contracts {
            let key = (
                hc.method.clone(),
                hc.path.clone(),
                hc.location.file.clone(),
                hc.location.line,
            );
            if seen_http.insert(key) {
                spec.http_contracts.push(hc);
            }
        }

        for mut st in parsed.stories {
            if st.target_file.is_none() {
                st.target_file = Some(rel_path.to_string());
            }
            if st.target.is_empty() {
                if let Some(route) = route_hints.resolve(fn_span, rel_path) {
                    st.target_kind = "page".to_string();
                    st.target = route;
                }
            }
            if st.feature == "General" {
                st.feature = infer_feature_from_path(&st.target, rel_path);
            }
            let key = (st.id.clone(), st.location.file.clone(), st.location.line);
            if seen_stories.insert(key) {
                spec.stories.push(st);
            } else if !st.target.is_empty() {
                if let Some(existing) = spec.stories.iter_mut().find(|e| {
                    e.id == st.id
                        && e.location.file == st.location.file
                        && e.location.line == st.location.line
                        && e.target.is_empty()
                }) {
                    existing.target = st.target;
                    existing.target_kind = st.target_kind;
                    if existing.feature == "General" || existing.feature == "App" {
                        existing.feature = st.feature;
                    }
                }
            }
        }

        if parsed.state_name.is_some() || !parsed.invariants.is_empty() {
            let name = parsed.state_name.unwrap_or_else(|| {
                fn_span
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "State".to_string())
            });
            let loc = SourceLocation {
                file: rel_path.to_string(),
                line: c.start_line,
                col: 1,
            };
            let key = (name.clone(), rel_path.to_string(), c.start_line);
            if seen_states.insert(key) {
                spec.states.push(StateContract {
                    name,
                    doc: parsed.doc.clone(),
                    fields: Vec::new(),
                    invariants: parsed.invariants,
                    location: loc,
                });
            }
        }

        if !parsed.logic_cases.is_empty() {
            let fn_name = fn_span
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "module".to_string());
            for lc in parsed.logic_cases {
                let key = (rel_path.to_string(), fn_name.clone(), lc.case_name.clone());
                if seen_cases.insert(key) {
                    spec.logic_cases.push(LogicCaseSpec {
                        function_name: fn_name.clone(),
                        module_path: rel_path.to_string(),
                        case_name: lc.case_name,
                        args_json: lc.args_json,
                        expected_json: lc.expected_json,
                        expected_throws: lc.expected_throws,
                        location: lc.location,
                    });
                }
            }
        }

        if let Some(eff_target) = parsed.effect_target {
            let is_fetch = eff_target.starts_with("GET ")
                || eff_target.starts_with("POST ")
                || eff_target.starts_with("PUT ")
                || eff_target.starts_with("PATCH ")
                || eff_target.starts_with("DELETE ")
                || eff_target.starts_with('/');
            let module_path = if is_fetch {
                "__fetch__".to_string()
            } else {
                rel_path.to_string()
            };
            let is_async = parsed.returns.as_ref().map(|r| r.is_async).unwrap_or(true);
            let params = parsed
                .param_constraints
                .iter()
                .map(|(n, c)| ParamSpec {
                    name: n.clone(),
                    ts_type: "string".to_string(),
                    constraint: Some(c.clone()),
                })
                .collect();
            let already = spec
                .functions
                .iter()
                .any(|f| f.name == eff_target && f.location.file == rel_path && f.location.line == c.start_line);
            if !already {
                spec.functions.push(FunctionContract {
                    name: eff_target.clone(),
                    doc: parsed.doc.clone(),
                    module_path,
                    is_async,
                    is_stub: false,
                    is_server_action: false,
                    is_default_export: false,
                    member_target: Some(eff_target),
                    params,
                    return_type: None,
                    throws: parsed.throws,
                    returns: parsed.returns,
                    assumes: parsed.assumes,
                    location: SourceLocation {
                        file: rel_path.to_string(),
                        line: c.start_line,
                        col: 1,
                    },
                });
            }
        }
    }
}

/// Finds the enclosing function span (innermost match — covers stories placed inside a function at the end!)
/// or falls back to the immediately following function span (classic leading doc comment).
pub fn find_associated_function<'a>(
    comment: &ExtractedComment,
    spans: &'a [FunctionSpan],
    source: &str,
) -> Option<&'a FunctionSpan> {
    // 1. Prefer innermost enclosing function (in-function / end-of-function stories & docstrings!)
    let enclosing = spans
        .iter()
        .filter(|s| s.start_line <= comment.start_line && comment.end_line <= s.end_line)
        .min_by_key(|s| s.end_line.saturating_sub(s.start_line));
    if enclosing.is_some() {
        return enclosing;
    }

    // 2. Otherwise check immediately following function (allowing blank lines, decorators, attributes)
    let lines: Vec<&str> = source.lines().collect();
    spans
        .iter()
        .filter(|s| s.start_line > comment.end_line && s.start_line <= comment.end_line + 8)
        .find(|s| {
            for ln in (comment.end_line + 1)..s.start_line {
                let text = lines.get(ln.saturating_sub(1)).copied().unwrap_or("").trim();
                if text.is_empty()
                    || text.starts_with('@')
                    || text.starts_with("#[")
                    || text.starts_with("//")
                    || text.starts_with('#')
                {
                    continue;
                }
                return false;
            }
            true
        })
}

/// Extracts all native comment blocks (and Python/Elixir triple-quoted docstrings) while accurately
/// skipping string literals so `http://...`, `/*` or `#` inside strings never cause false matches.
pub fn extract_comment_blocks(source: &str, lang: CommentLang) -> Vec<ExtractedComment> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;

    let mut raw_blocks: Vec<(bool, usize, usize, String)> = Vec::new(); // (is_line_comment, start_line, end_line, text)

    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
            continue;
        }

        match lang {
            CommentLang::Rust => {
                // Raw string literals: r"...", r#"..."#, br#"..."#, cr#"..."#
                if let Some((next_i, added_lines)) = try_skip_rust_raw_string(bytes, i) {
                    i = next_i;
                    line += added_lines;
                    continue;
                }
                // Normal string literal
                if b == b'"' {
                    let (next_i, added) = skip_quoted(bytes, i, b'"', true);
                    i = next_i;
                    line += added;
                    continue;
                }
                // Char literal (must NOT eat Rust lifetimes like `'a` or `'static`)
                if b == b'\'' {
                    if let Some(next_i) = try_skip_rust_char_literal(bytes, i) {
                        i = next_i;
                        continue;
                    }
                    i += 1;
                    continue;
                }
                // Line comment (`//`, `///`, `//!`)
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                    let start = i;
                    let start_ln = line;
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    raw_blocks.push((true, start_ln, start_ln, source[start..i].to_string()));
                    continue;
                }
                // Nested block comment (`/* ... */`)
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    let start = i;
                    let start_ln = line;
                    i += 2;
                    let mut depth = 1usize;
                    while i < len && depth > 0 {
                        if bytes[i] == b'\n' {
                            line += 1;
                            i += 1;
                        } else if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                            depth += 1;
                            i += 2;
                        } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                            depth -= 1;
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                    raw_blocks.push((false, start_ln, line, source[start..i].to_string()));
                    continue;
                }
                i += 1;
            }
            CommentLang::Go => {
                if b == b'"' {
                    let (next_i, added) = skip_quoted(bytes, i, b'"', true);
                    i = next_i;
                    line += added;
                    continue;
                }
                if b == b'`' {
                    let (next_i, added) = skip_quoted(bytes, i, b'`', false);
                    i = next_i;
                    line += added;
                    continue;
                }
                if b == b'\'' {
                    let (next_i, added) = skip_quoted(bytes, i, b'\'', true);
                    i = next_i;
                    line += added;
                    continue;
                }
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                    let start = i;
                    let start_ln = line;
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    raw_blocks.push((true, start_ln, start_ln, source[start..i].to_string()));
                    continue;
                }
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    let (next_i, start_ln, end_ln) = scan_block_comment(bytes, i, line);
                    raw_blocks.push((false, start_ln, end_ln, source[i..next_i].to_string()));
                    i = next_i;
                    line = end_ln;
                    continue;
                }
                i += 1;
            }
            CommentLang::JsTs => {
                if b == b'"' || b == b'\'' || b == b'`' {
                    let (next_i, added) = skip_quoted(bytes, i, b, true);
                    i = next_i;
                    line += added;
                    continue;
                }
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                    let start = i;
                    let start_ln = line;
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    raw_blocks.push((true, start_ln, start_ln, source[start..i].to_string()));
                    continue;
                }
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    let (next_i, start_ln, end_ln) = scan_block_comment(bytes, i, line);
                    raw_blocks.push((false, start_ln, end_ln, source[i..next_i].to_string()));
                    i = next_i;
                    line = end_ln;
                    continue;
                }
                i += 1;
            }
            CommentLang::Php => {
                if b == b'"' || b == b'\'' {
                    let (next_i, added) = skip_quoted(bytes, i, b, true);
                    i = next_i;
                    line += added;
                    continue;
                }
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                    let start = i;
                    let start_ln = line;
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    raw_blocks.push((true, start_ln, start_ln, source[start..i].to_string()));
                    continue;
                }
                // PHP `#` line comment, but NEVER treat PHP 8 `#[Attribute]` as a comment!
                if b == b'#' && (i + 1 >= len || bytes[i + 1] != b'[') {
                    let start = i;
                    let start_ln = line;
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    raw_blocks.push((true, start_ln, start_ln, source[start..i].to_string()));
                    continue;
                }
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    let (next_i, start_ln, end_ln) = scan_block_comment(bytes, i, line);
                    raw_blocks.push((false, start_ln, end_ln, source[i..next_i].to_string()));
                    i = next_i;
                    line = end_ln;
                    continue;
                }
                i += 1;
            }
            CommentLang::Python => {
                if (b == b'"' || b == b'\'')
                    && i + 2 < len
                    && bytes[i + 1] == b
                    && bytes[i + 2] == b
                {
                    let start = i;
                    let start_ln = line;
                    let (next_i, added) = skip_triple_quoted(bytes, i, b);
                    let end_ln = line + added;
                    raw_blocks.push((false, start_ln, end_ln, source[start..next_i].to_string()));
                    i = next_i;
                    line = end_ln;
                    continue;
                }
                if b == b'"' || b == b'\'' {
                    let (next_i, added) = skip_quoted(bytes, i, b, true);
                    i = next_i;
                    line += added;
                    continue;
                }
                if b == b'#' {
                    let start = i;
                    let start_ln = line;
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    raw_blocks.push((true, start_ln, start_ln, source[start..i].to_string()));
                    continue;
                }
                i += 1;
            }
            CommentLang::Elixir => {
                if b == b'"' && i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
                    let start = i;
                    let start_ln = line;
                    let (next_i, added) = skip_triple_quoted(bytes, i, b'"');
                    let end_ln = line + added;
                    raw_blocks.push((false, start_ln, end_ln, source[start..next_i].to_string()));
                    i = next_i;
                    line = end_ln;
                    continue;
                }
                if b == b'"' || b == b'\'' {
                    let (next_i, added) = skip_quoted(bytes, i, b, true);
                    i = next_i;
                    line += added;
                    continue;
                }
                if b == b'#' {
                    let start = i;
                    let start_ln = line;
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    raw_blocks.push((true, start_ln, start_ln, source[start..i].to_string()));
                    continue;
                }
                i += 1;
            }
        }
    }

    // Merge consecutive single-line comments into logical comment blocks
    let mut merged: Vec<ExtractedComment> = Vec::new();
    let mut prev_was_line = false;
    for (is_line, start_ln, end_ln, text) in raw_blocks {
        if is_line && prev_was_line {
            if let Some(last) = merged.last_mut() {
                if start_ln == last.end_line + 1 {
                    last.raw.push('\n');
                    last.raw.push_str(&text);
                    last.end_line = end_ln;
                    continue;
                }
            }
        }
        merged.push(ExtractedComment {
            raw: text,
            start_line: start_ln,
            end_line: end_ln,
        });
        prev_was_line = is_line;
    }

    merged
}

fn scan_block_comment(bytes: &[u8], start: usize, start_line: usize) -> (usize, usize, usize) {
    let mut i = start + 2;
    let mut line = start_line;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            line += 1;
            i += 1;
        } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            break;
        } else {
            i += 1;
        }
    }
    (i, start_line, line)
}

fn skip_quoted(bytes: &[u8], start: usize, quote: u8, allow_escape: bool) -> (usize, usize) {
    let mut i = start + 1;
    let mut added_lines = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            added_lines += 1;
            i += 1;
            continue;
        }
        if allow_escape && b == b'\\' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'\n' {
                added_lines += 1;
            }
            i += 2;
            continue;
        }
        if b == quote {
            i += 1;
            break;
        }
        i += 1;
    }
    (i, added_lines)
}

fn skip_triple_quoted(bytes: &[u8], start: usize, quote: u8) -> (usize, usize) {
    let mut i = start + 3;
    let mut added_lines = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            added_lines += 1;
            i += 1;
            continue;
        }
        if b == b'\\' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'\n' {
                added_lines += 1;
            }
            i += 2;
            continue;
        }
        if b == quote && i + 2 < bytes.len() && bytes[i + 1] == quote && bytes[i + 2] == quote {
            i += 3;
            break;
        }
        i += 1;
    }
    (i, added_lines)
}

fn try_skip_rust_raw_string(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let len = bytes.len();
    let r_pos = if bytes[i] == b'r' {
        i
    } else if (bytes[i] == b'b' || bytes[i] == b'c') && i + 1 < len && bytes[i + 1] == b'r' {
        i + 1
    } else {
        return None;
    };
    // Ensure not part of an identifier (e.g. `foo_r#type`)
    if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
        return None;
    }
    let mut p = r_pos + 1;
    let mut hashes = 0usize;
    while p < len && bytes[p] == b'#' {
        hashes += 1;
        p += 1;
    }
    if p >= len || bytes[p] != b'"' {
        return None;
    }
    p += 1;
    let mut added = 0usize;
    while p < len {
        if bytes[p] == b'\n' {
            added += 1;
            p += 1;
            continue;
        }
        if bytes[p] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && p + 1 + matched < len && bytes[p + 1 + matched] == b'#' {
                matched += 1;
            }
            if matched == hashes {
                return Some((p + 1 + hashes, added));
            }
        }
        p += 1;
    }
    Some((len, added))
}

fn try_skip_rust_char_literal(bytes: &[u8], i: usize) -> Option<usize> {
    let len = bytes.len();
    if i + 2 >= len {
        return None;
    }
    if bytes[i + 1] == b'\\' {
        // Escaped char like `'\n'`, `'\''`, `'\x7f'`, `'\u{1234}'`
        let mut p = i + 2;
        while p < len && p < i + 12 && bytes[p] != b'\n' {
            if bytes[p] == b'\'' {
                return Some(p + 1);
            }
            p += 1;
        }
        return None;
    }
    // Single UTF-8 char followed immediately by `'`
    let rest = std::str::from_utf8(&bytes[i + 1..]).ok()?;
    let ch = rest.chars().next()?;
    let next = i + 1 + ch.len_utf8();
    if next < len && bytes[next] == b'\'' {
        Some(next + 1)
    } else {
        None
    }
}

/// Extracts enclosing function / handler spans per language so comments inside a function
/// (including trailing `@story` blocks right before the closing brace/end/dedent) bind cleanly.
pub fn extract_function_spans(source: &str, lang: CommentLang) -> Vec<FunctionSpan> {
    match lang {
        CommentLang::Python => extract_python_function_spans(source),
        CommentLang::Elixir => extract_elixir_function_spans(source),
        CommentLang::Rust | CommentLang::Go | CommentLang::Php | CommentLang::JsTs => {
            extract_brace_function_spans(source, lang)
        }
    }
}

fn extract_python_function_spans(source: &str) -> Vec<FunctionSpan> {
    let lines: Vec<&str> = source.lines().collect();
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        let def_rest = trimmed
            .strip_prefix("async def ")
            .or_else(|| trimmed.strip_prefix("def "));
        if let Some(rest) = def_rest {
            let fn_indent = line.len() - trimmed.len();
            let name = rest
                .split('(')
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if !name.is_empty() {
                // Look back over immediately preceding decorators for `@app.get("/...")` / `@router.get("/...")` / `@app.route("/...")`
                let mut inline_route: Option<String> = None;
                let mut k = i;
                while k > 0 {
                    k -= 1;
                    let prev = lines[k].trim();
                    if prev.is_empty() {
                        break;
                    }
                    if prev.starts_with('@') {
                        if let Some(r) = extract_python_decorator_route(prev) {
                            inline_route = Some(r);
                        }
                    } else {
                        break;
                    }
                }

                // Scan forward until dedent <= fn_indent on a non-empty line
                let mut end_idx = i;
                let mut j = i + 1;
                while j < lines.len() {
                    let l = lines[j];
                    let t = l.trim();
                    if t.is_empty() {
                        j += 1;
                        continue;
                    }
                    let ind = l.len() - l.trim_start().len();
                    if ind <= fn_indent {
                        break;
                    }
                    end_idx = j;
                    j += 1;
                }
                spans.push(FunctionSpan {
                    name,
                    container: None,
                    route: inline_route,
                    start_line: i + 1,
                    end_line: end_idx + 1,
                });
            }
        }
        i += 1;
    }
    spans
}

fn extract_python_decorator_route(decorator: &str) -> Option<String> {
    if !decorator.starts_with('@') {
        return None;
    }
    let low = decorator.to_lowercase();
    let is_route_dec = low.contains(".get(")
        || low.contains(".post(")
        || low.contains(".put(")
        || low.contains(".patch(")
        || low.contains(".delete(")
        || low.contains(".route(")
        || low.contains(".api_route(");
    if !is_route_dec {
        return None;
    }
    let open = decorator.find('(')?;
    extract_first_quoted(&decorator[open + 1..])
}

fn extract_elixir_function_spans(source: &str) -> Vec<FunctionSpan> {
    let lines: Vec<&str> = source.lines().collect();
    let mut spans = Vec::new();
    let mut current_module: Option<String> = None;

    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(rest) = trimmed.strip_prefix("defmodule ") {
            if let Some(mod_name) = rest.split_whitespace().next() {
                current_module = Some(mod_name.trim().to_string());
            }
        }
        let fn_rest = trimmed
            .strip_prefix("def ")
            .or_else(|| trimmed.strip_prefix("defp "));
        if let Some(rest) = fn_rest {
            // Skip one-liners like `def foo(x), do: x`
            if !trimmed.contains(", do:") {
                let mut header_end = None;
                if trimmed.ends_with(" do") {
                    header_end = Some(i);
                } else {
                    for (k, line_k) in lines
                        .iter()
                        .enumerate()
                        .take(std::cmp::min(lines.len(), i + 8))
                        .skip(i + 1)
                    {
                        let lk = strip_hash_comment(line_k).trim();
                        if lk.contains(", do:") {
                            break;
                        }
                        if lk.ends_with(" do") || lk == "do" {
                            header_end = Some(k);
                            break;
                        }
                    }
                }
                if let Some(body_start) = header_end {
                    let name = rest
                        .split(|c: char| c == '(' || c.is_whitespace() || c == ',')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !name.is_empty() {
                        let mut depth = 1usize;
                        let mut end_idx = body_start;
                        let mut j = body_start + 1;
                        while j < lines.len() && depth > 0 {
                            let code_only = strip_hash_comment(lines[j]).trim();
                            if !code_only.is_empty() {
                                if opens_elixir_block(code_only) {
                                    depth += 1;
                                }
                                if closes_elixir_block(code_only) {
                                    depth = depth.saturating_sub(1);
                                    if depth == 0 {
                                        end_idx = j;
                                        break;
                                    }
                                }
                            }
                            end_idx = j;
                            j += 1;
                        }
                        spans.push(FunctionSpan {
                            name,
                            container: current_module.clone(),
                            route: None,
                            start_line: i + 1,
                            end_line: end_idx + 1,
                        });
                    }
                }
            }
        }
        i += 1;
    }
    spans
}

fn strip_hash_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                in_str = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_str = Some(b);
        } else if b == b'#' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn opens_elixir_block(code: &str) -> bool {
    if code.contains(", do:") {
        return false;
    }
    code.ends_with(" do") || code == "do" || code.contains(" fn ") && code.contains("->") && !code.ends_with("end")
}

fn closes_elixir_block(code: &str) -> bool {
    code == "end" || code.starts_with("end ") || code.starts_with("end)") || code.starts_with("end,")
}

fn extract_brace_function_spans(source: &str, lang: CommentLang) -> Vec<FunctionSpan> {
    // Strip strings & comments to spaces (preserving newlines) so brace counting is 100% accurate
    let masked = mask_strings_and_comments(source, lang);
    let orig_lines: Vec<&str> = source.lines().collect();
    let masked_lines: Vec<&str> = masked.lines().collect();

    let mut spans = Vec::new();
    let mut brace_depth = 0i32;
    let mut container_stack: Vec<(String, i32)> = Vec::new();
    let mut open_fns: Vec<(FunctionSpan, i32)> = Vec::new();

    for (idx, mline) in masked_lines.iter().enumerate() {
        let line_no = idx + 1;
        let orig = orig_lines.get(idx).copied().unwrap_or("");
        let masked_trimmed = mline.trim();

        // Track PHP/JS/TS classes or Rust impl blocks for qualified names (on comment/string-masked code)
        if matches!(lang, CommentLang::Php | CommentLang::JsTs) {
            if let Some(cls) = extract_class_name(masked_trimmed) {
                container_stack.push((cls, brace_depth));
            }
        }

        // Detect function/handler declaration on this line using comment-masked code
        let current_container = container_stack.last().map(|(c, _)| c.clone());
        let detected = if masked_trimmed.is_empty() {
            None
        } else {
            match lang {
                CommentLang::Rust => detect_rust_fn(mline, &orig_lines, &masked_lines, idx),
                CommentLang::Go => detect_go_fn(mline, orig),
                CommentLang::Php => detect_php_fn(mline, orig, &orig_lines, &masked_lines, idx),
                CommentLang::JsTs => detect_js_fn(mline, orig),
                _ => None,
            }
        };

        let opens = mline.bytes().filter(|&b| b == b'{').count() as i32;
        let closes = mline.bytes().filter(|&b| b == b'}').count() as i32;

        if let Some((name, route)) = detected {
            // Find the brace depth where this function opens (either on this line or the next few lines)
            let opens_here = opens > 0;
            let open_depth = if opens_here {
                brace_depth
            } else {
                // Multi-line signature: brace opens on a following line at current brace_depth
                brace_depth
            };
            open_fns.push((
                FunctionSpan {
                    name,
                    container: current_container,
                    route,
                    start_line: line_no,
                    end_line: line_no,
                },
                open_depth,
            ));
        }

        // Update brace depth character-by-character so same-line `{ ... }` closes cleanly
        for b in mline.bytes() {
            if b == b'{' {
                brace_depth += 1;
            } else if b == b'}' {
                brace_depth -= 1;
                while let Some((_, target_depth)) = open_fns.last() {
                    if brace_depth == *target_depth {
                        let (mut sp, _) = open_fns.pop().unwrap();
                        sp.end_line = line_no;
                        spans.push(sp);
                    } else {
                        break;
                    }
                }
                while let Some((_, target_depth)) = container_stack.last() {
                    if brace_depth == *target_depth {
                        container_stack.pop();
                    } else {
                        break;
                    }
                }
            }
        }
        let _ = closes;
    }

    spans
}

fn mask_strings_and_comments(source: &str, lang: CommentLang) -> String {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut out = vec![b' '; len];
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            out[i] = b'\n';
            i += 1;
            continue;
        }
        if lang == CommentLang::Rust {
            if let Some((next_i, _)) = try_skip_rust_raw_string(bytes, i) {
                for k in i..next_i {
                    if bytes[k] == b'\n' {
                        out[k] = b'\n';
                    }
                }
                i = next_i;
                continue;
            }
            if b == b'\'' {
                if let Some(next_i) = try_skip_rust_char_literal(bytes, i) {
                    i = next_i;
                    continue;
                }
            }
        }
        if b == b'"'
            || (b == b'\'' && lang != CommentLang::Rust)
            || (b == b'`' && matches!(lang, CommentLang::Go | CommentLang::JsTs))
        {
            let allow_esc = !(b == b'`' && lang == CommentLang::Go);
            let (next_i, _) = skip_quoted(bytes, i, b, allow_esc);
            for k in i..next_i {
                if bytes[k] == b'\n' {
                    out[k] = b'\n';
                }
            }
            i = next_i;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if lang == CommentLang::Php && b == b'#' && (i + 1 >= len || bytes[i + 1] != b'[') {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            if lang == CommentLang::Rust {
                i += 2;
                let mut depth = 1usize;
                while i < len && depth > 0 {
                    if bytes[i] == b'\n' {
                        out[i] = b'\n';
                        i += 1;
                    } else if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            } else {
                let (next_i, _, _) = scan_block_comment(bytes, start, 1);
                for k in start..next_i {
                    if bytes[k] == b'\n' {
                        out[k] = b'\n';
                    }
                }
                i = next_i;
            }
            continue;
        }
        out[i] = b;
        i += 1;
    }

    String::from_utf8_lossy(&out).to_string()
}

fn extract_class_name(trimmed: &str) -> Option<String> {
    let idx = trimmed.find("class ")?;
    if idx > 0 {
        let prev = trimmed.as_bytes()[idx - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' {
            return None;
        }
    }
    let after = trimmed[idx + 6..].trim_start();
    let name: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() { None } else { Some(name) }
}

fn detect_rust_fn(
    masked_line: &str,
    orig_lines: &[&str],
    masked_lines: &[&str],
    idx: usize,
) -> Option<(String, Option<String>)> {
    let trimmed = masked_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let fn_pos = find_keyword(trimmed, "fn ")?;
    let after = trimmed[fn_pos + 3..].trim_start();
    let name: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        return None;
    }
    // Check preceding Rust route attributes (`#[get("/...")]`, `#[post("/...")]`, `#[route("/...")]`)
    let mut route = None;
    let mut k = idx;
    while k > 0 && idx - k <= 6 {
        k -= 1;
        let prev_orig = orig_lines[k].trim();
        let prev_masked = masked_lines.get(k).copied().unwrap_or("").trim();
        if prev_orig.is_empty() {
            break;
        }
        if prev_masked.starts_with("#[") {
            let low = prev_orig.to_ascii_lowercase();
            if low.starts_with("#[get(")
                || low.starts_with("#[post(")
                || low.starts_with("#[put(")
                || low.starts_with("#[patch(")
                || low.starts_with("#[delete(")
                || low.starts_with("#[route(")
                || low.contains("::get(")
                || low.contains("::post(")
            {
                if let Some(open) = prev_orig.find('(') {
                    route = extract_first_quoted(&prev_orig[open + 1..]);
                }
            }
        } else if !prev_orig.starts_with("///") && !prev_orig.starts_with("//") {
            break;
        }
    }
    Some((name, route))
}

fn detect_go_fn(masked_line: &str, orig_line: &str) -> Option<(String, Option<String>)> {
    let trimmed = masked_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Inline Go route closure: `mux.HandleFunc("GET /decks", func(w http.ResponseWriter, r *http.Request) {`
    if masked_line.contains("func(") {
        for pat in ["HandleFunc(", ".Get(", ".Post(", ".GET(", ".POST("] {
            if let Some(pos) = masked_line.find(pat) {
                let start = pos + pat.len();
                if start <= orig_line.len() && orig_line.is_char_boundary(start) {
                    if let Some(raw) = extract_first_quoted(&orig_line[start..]) {
                        let route = raw
                            .split_whitespace()
                            .last()
                            .unwrap_or(&raw)
                            .to_string();
                        return Some((format!("handler_{route}"), Some(route)));
                    }
                }
            }
        }
    }
    if let Some(rest) = trimmed.strip_prefix("func ") {
        let rest = rest.trim_start();
        // Skip method receiver `(s *Server) `
        let after_recv = if rest.starts_with('(') {
            let close = rest.find(')')?;
            rest[close + 1..].trim_start()
        } else {
            rest
        };
        let name: String = after_recv
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            return Some((name, None));
        }
    }
    None
}

fn detect_php_fn(
    masked_line: &str,
    orig_line: &str,
    orig_lines: &[&str],
    masked_lines: &[&str],
    idx: usize,
) -> Option<(String, Option<String>)> {
    let trimmed = masked_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Inline Laravel route closure: `Route::get('/decks', function () {`
    if masked_line.contains("Route::") && masked_line.contains("function") {
        if let Some(open) = masked_line.find('(') {
            let start = open + 1;
            if start <= orig_line.len() && orig_line.is_char_boundary(start) {
                if let Some(raw_route) = extract_first_quoted(&orig_line[start..]) {
                    let norm = normalize_url_path(&raw_route);
                    return Some((format!("route_{norm}"), Some(norm)));
                }
            }
        }
    }
    let pos = find_keyword(trimmed, "function ")?;
    let after = trimmed[pos + 9..].trim_start();
    let name: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        return None;
    }
    // Check PHP 8 `#[Route('/...')]` attribute
    let mut route = None;
    let mut k = idx;
    while k > 0 && idx - k <= 6 {
        k -= 1;
        let prev_orig = orig_lines[k].trim();
        let prev_masked = masked_lines.get(k).copied().unwrap_or("").trim();
        if prev_orig.is_empty() {
            break;
        }
        if prev_masked.starts_with("#[") && prev_orig.to_ascii_lowercase().contains("route") {
            if let Some(open) = prev_orig.find('(') {
                route = extract_first_quoted(&prev_orig[open + 1..]).map(|r| normalize_url_path(&r));
            }
        } else if !prev_orig.starts_with("//") && !prev_orig.starts_with('*') && !prev_orig.starts_with("/*") {
            break;
        }
    }
    Some((name, route))
}

fn detect_js_fn(masked_line: &str, orig_line: &str) -> Option<(String, Option<String>)> {
    let trimmed = masked_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Express / Fastify / Hono / Koa inline route callback: `app.get("/decks", async (req, res) => {`
    let masked_low = masked_line.to_ascii_lowercase();
    for verb in [".get(", ".post(", ".put(", ".patch(", ".delete("] {
        if let Some(pos) = masked_low.find(verb) {
            if masked_line.contains("=>") || masked_line.contains("function") {
                let start = pos + verb.len();
                if start <= orig_line.len() && orig_line.is_char_boundary(start) {
                    if let Some(raw_route) = extract_first_quoted(&orig_line[start..]) {
                        let norm = normalize_url_path(&raw_route);
                        return Some((format!("route_{norm}"), Some(norm)));
                    }
                }
            }
        }
    }
    // Named function declaration: `export default async function DecksPage(`
    if let Some(pos) = find_keyword(trimmed, "function ") {
        let after = trimmed[pos + 9..].trim_start();
        let name: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
            .collect();
        if !name.is_empty() {
            return Some((name, None));
        }
    }
    // Arrow function const: `export const DecksPage = async (...) => {`
    if let Some(pos) = find_keyword(trimmed, "const ") {
        if trimmed.contains("=>") {
            let after = trimmed[pos + 6..].trim_start();
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
                .collect();
            if !name.is_empty() {
                return Some((name, None));
            }
        }
    }
    None
}

fn find_keyword(line: &str, kw: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(rel) = line[offset..].find(kw) {
        let pos = offset + rel;
        let ok_before = pos == 0 || {
            let prev = line.as_bytes()[pos - 1];
            !prev.is_ascii_alphanumeric() && prev != b'_'
        };
        if ok_before {
            return Some(pos);
        }
        offset = pos + 1;
    }
    None
}

pub fn extract_first_quoted(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'"' || q == b'\'' || q == b'`' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != q {
                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                    j += 2;
                    continue;
                }
                j += 1;
            }
            if j < bytes.len() {
                return Some(s[start..j].to_string());
            }
            return None;
        }
        i += 1;
    }
    None
}

pub fn infer_feature_from_path(target: &str, rel_path: &str) -> String {
    let p = format!("{target} {rel_path}").replace('\\', "/").to_lowercase();
    let rules: [(&str, &[&str]); 11] = [
        ("Admin", &["/admin", "admin/"]),
        ("Auth", &["/login", "/register", "(auth)", "/auth"]),
        ("Dashboard", &["/dashboard"]),
        ("Tasks", &["/tasks", "task"]),
        ("Decks", &["/decks", "deck"]),
        ("Goals", &["/goals"]),
        ("Practice", &["/practice"]),
        ("Dictionary", &["/dictionary"]),
        ("Blog & Content", &["/blog"]),
        ("Resources & Grammar", &["/resources", "/grammar", "/courses", "/level"]),
        ("Profile & Billing", &["/profile", "/pricing", "/settings"]),
    ];
    for (name, pats) in rules {
        if pats.iter().any(|k| p.contains(k)) {
            return name.to_string();
        }
    }
    "App".to_string()
}

/// Helper to create a minimal empty `ProjectSpec` for unit tests.
#[cfg(test)]
fn empty_spec() -> ProjectSpec {
    ProjectSpec {
        project_name: "test".into(),
        root_dir: ".".into(),
        types: BTreeMap::new(),
        states: Vec::new(),
        functions: Vec::new(),
        ui_components: Vec::new(),
        pages: Vec::new(),
        stylesheets: Vec::new(),
        api_routes: Vec::new(),
        http_contracts: Vec::new(),
        env_vars: Vec::new(),
        stories: Vec::new(),
        logic_cases: Vec::new(),
        runtime: None,
        skipped_files: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_in_function_story_and_http_in_rust_without_lifetime_confusion() {
        let src = r##"
use axum::response::Html;

pub async fn decks_page<'a>(_title: &'a str) -> Html<&'static str> {
    let _ignore = "http://not-a-comment /* @story fake */";
    let _raw = r#"// @story fake raw"#;
    Html("<h1>Decks</h1>")
    // @story Browse decks in Rust
    // @feature Decks
    // @step expect visible "decks-title"
    // @cleanup api DELETE /api/decks/{{run_id}} -> 204
}

/// @http GET /api/health within 1s
///   ok: status 200, fields { status }
pub async fn health() {}
"##;
        let mut hints = RouteHints::default();
        hints.add_handler("decks_page", "/decks");
        let mut spec = empty_spec();
        extract_native_contracts_into_spec(CommentLang::Rust, "src/main.rs", src, &hints, &mut spec);

        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].title, "Browse decks in Rust");
        assert_eq!(spec.stories[0].target, "/decks");
        assert_eq!(spec.stories[0].target_kind, "page");
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.http_contracts[0].method, "GET");
        assert_eq!(spec.http_contracts[0].path, "/api/health");
    }

    #[test]
    fn extracts_in_function_story_in_python_with_decorator_route_resolution() {
        let src = r#"
@app.get("/tasks")
async def tasks_page():
    url = "https://example.com/#not-a-comment"
    return render_tasks()
    # @story View and create task in Python
    # @step expect visible "tasks-heading"
    # @step fill "task-title" = "Ship {{run_id}}"
    # @step submit
    # @cleanup api DELETE /api/tasks/{{run_id}} -> 204

@app.post("/api/tasks")
async def create_task():
    """
    @http POST /api/tasks within 2s
      ok: status 201, body { "title": "Ship" }, fields { id }
    """
    return {"id": 1}
"#;
        let mut spec = empty_spec();
        extract_native_contracts_into_spec(
            CommentLang::Python,
            "app/main.py",
            src,
            &RouteHints::default(),
            &mut spec,
        );

        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");
        assert_eq!(spec.stories[0].steps.len(), 3);
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.http_contracts[0].path, "/api/tasks");
    }

    #[test]
    fn extracts_in_function_story_in_php_ignoring_php8_attributes() {
        let src = r#"<?php
class TaskController {
    #[Route('/tasks', methods: ['GET'])]
    public function index()
    {
        return view('tasks.index');
        // @story View tasks in PHP
        // @step expect visible "tasks-list"
    }

    /**
     * @http POST /api/tasks within 2s
     *   ok: status 201, body { "title": "Buy milk" }, fields { id }
     */
    public function store()
    {
        return response()->json(['id' => 1], 201);
    }
}
"#;
        let mut spec = empty_spec();
        extract_native_contracts_into_spec(
            CommentLang::Php,
            "app/Http/Controllers/TaskController.php",
            src,
            &RouteHints::default(),
            &mut spec,
        );

        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.http_contracts[0].method, "POST");
    }

    #[test]
    fn extracts_in_function_story_in_elixir_liveview() {
        let src = r#"
defmodule DemoWeb.TasksLive do
  use DemoWeb, :live_view

  def mount(_params, _session, socket) do
    {:ok, assign(socket, tasks: [])}
    # @story Open LiveView tasks board
    # @step expect visible "tasks-board"
  end

  @doc """
  @http GET /api/tasks within 2s
    ok: status 200, fields { tasks }
  """
  def index(conn, _params) do
    conn
  end
end
"#;
        let mut hints = RouteHints::default();
        hints.add_container("TasksLive", "/tasks");
        let mut spec = empty_spec();
        extract_native_contracts_into_spec(
            CommentLang::Elixir,
            "lib/demo_web/live/tasks_live.ex",
            src,
            &hints,
            &mut spec,
        );

        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.http_contracts[0].path, "/api/tasks");
    }

    #[test]
    fn extracts_in_function_story_and_state_in_go() {
        let src = r#"
package main

// @state AuthSession
// @always route == "/dashboard" => user != null
type AuthSession struct{}

func HandleDashboard(w http.ResponseWriter, r *http.Request) {
    render(w, "dashboard.html")
    // @story Open dashboard in Go
    // @step expect visible "dashboard-title"
}
"#;
        let mut hints = RouteHints::default();
        hints.add_handler("HandleDashboard", "/dashboard");
        let mut spec = empty_spec();
        extract_native_contracts_into_spec(CommentLang::Go, "handlers.go", src, &hints, &mut spec);

        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/dashboard");
        assert_eq!(spec.states.len(), 1);
        assert_eq!(spec.states[0].name, "AuthSession");
        assert_eq!(spec.states[0].invariants.len(), 1);
    }

    #[test]
    fn handles_multibyte_utf8_and_ignores_commented_out_declarations() {
        // Turkish dotted capital 'İ' expands in Unicode to_lowercase() (2 bytes -> 3 bytes);
        // must not panic when slicing JS inline route callbacks.
        let src = r#"
/*
class CommentedOutController {
  function fakeHandler() {
    // @story Should not attach to commented class
  }
}
*/
const İlabel = "İstanbul"; app.get("/utf8-route", (req, res) => {
  res.send(İlabel);
  // @story UTF-8 inline route story
  // @step expect visible "utf8-title"
});
"#;
        let spans = extract_brace_function_spans(src, CommentLang::JsTs);
        assert!(
            !spans.iter().any(|s| s.name == "fakeHandler" || s.container.as_deref() == Some("CommentedOutController")),
            "commented-out class/function declarations must be ignored, got {spans:?}"
        );
        assert!(
            spans.iter().any(|s| s.route.as_deref() == Some("/utf8-route")),
            "real UTF-8 inline route must be detected without panicking, got {spans:?}"
        );
    }
}
