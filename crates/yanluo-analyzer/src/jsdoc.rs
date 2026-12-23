use std::collections::BTreeMap;
use yanluo_ir::{
    CleanupStep, HttpCaseSpec, HttpContract, InvariantKind, InvariantRule, OutcomeSpec,
    ReturnContract, SourceLocation, StoryAssertion, StoryStep, ThrowSpec, UiActionContract,
    UiBranchExpectation, UiExpectedEffect, UserStorySpec,
};

#[derive(Debug, Clone)]
pub struct ParsedLogicCase {
    pub case_name: String,
    pub args_json: String,
    pub expected_json: Option<String>,
    pub expected_throws: Option<String>,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedJsDoc {
    pub doc: Option<String>,
    pub state_name: Option<String>,
    pub invariants: Vec<InvariantRule>,
    pub param_constraints: Vec<(String, String)>,
    pub throws: Vec<ThrowSpec>,
    pub returns: Option<ReturnContract>,
    pub assumes: Vec<String>,
    pub ui_actions: Vec<UiActionContract>,
    pub ui_component_target: Option<String>,
    pub effect_target: Option<String>,
    pub http_contracts: Vec<HttpContract>,
    pub logic_cases: Vec<ParsedLogicCase>,
    pub stories: Vec<UserStorySpec>,
}

impl ParsedJsDoc {
    pub fn has_contracts(&self) -> bool {
        self.state_name.is_some()
            || !self.invariants.is_empty()
            || !self.throws.is_empty()
            || self.returns.is_some()
            || !self.assumes.is_empty()
            || !self.ui_actions.is_empty()
            || self.ui_component_target.is_some()
            || self.effect_target.is_some()
            || !self.http_contracts.is_empty()
            || !self.logic_cases.is_empty()
            || !self.stories.is_empty()
    }
}

/// Parses a JSDoc comment block (`/** ... */`) including indented outcome/UI blocks.
pub fn parse_jsdoc(raw_comment: &str, file: &str, start_line: usize) -> ParsedJsDoc {
    let mut parsed = ParsedJsDoc::default();
    let lines = normalize_jsdoc_lines(raw_comment);

    let mut doc_lines: Vec<String> = Vec::new();
    let mut seen_tag = false;
    let mut i = 0;

    while i < lines.len() {
        let (indent, text) = &lines[i];
        let trimmed = text.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if !trimmed.starts_with('@') {
            if !seen_tag {
                doc_lines.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }

        seen_tag = true;
        let line_no = start_line + i;
        let loc = SourceLocation {
            file: file.to_string(),
            line: line_no,
            col: *indent + 1,
        };

        let (tag, rest) = split_tag(trimmed);
        match tag {
            "@state" => {
                if !rest.is_empty() {
                    parsed.state_name = Some(rest.to_string());
                }
                i += 1;
            }
            "@always" | "@invariant" => {
                if !rest.is_empty() {
                    parsed.invariants.push(InvariantRule {
                        kind: InvariantKind::Always,
                        expression: rest.to_string(),
                        within_ms: None,
                        location: loc,
                    });
                }
                i += 1;
            }
            "@eventually" => {
                if !rest.is_empty() {
                    let within_ms = extract_within_ms(rest);
                    parsed.invariants.push(InvariantRule {
                        kind: InvariantKind::Eventually,
                        expression: rest.to_string(),
                        within_ms,
                        location: loc,
                    });
                }
                i += 1;
            }
            "@assumes" => {
                if !rest.is_empty() {
                    parsed.assumes.push(rest.to_string());
                }
                i += 1;
            }
            "@param" => {
                if let Some((name, constraint)) = parse_param_tag(rest) {
                    if !constraint.is_empty() {
                        parsed.param_constraints.push((name, constraint));
                    }
                }
                i += 1;
            }
            "@throws" | "@throw" => {
                if !rest.is_empty() {
                    parsed.throws.push(parse_throws_tag(rest));
                }
                i += 1;
            }
            "@returns" | "@return" | "@returns.async" | "@return.async" => {
                let is_async = tag.ends_with(".async");
                let within_ms = extract_within_ms(rest);
                let base_indent = *indent;
                let mut outcomes = Vec::new();

                // Inline outcome on same line ONLY if structured (contains `:`) or single identifier,
                // NOT ordinary prose JSDoc like `@returns The pinyin key if found, or null`.
                let cleaned_rest = strip_within_clause(rest);
                if !cleaned_rest.is_empty()
                    && (cleaned_rest.contains(':') || cleaned_rest.split_whitespace().count() == 1)
                {
                    if let Some(o) = parse_outcome_line(&cleaned_rest) {
                        outcomes.push(o);
                    }
                }

                i += 1;
                while i < lines.len() {
                    let (sub_indent, sub_text) = &lines[i];
                    let sub_trim = sub_text.trim();
                    if sub_trim.is_empty() {
                        i += 1;
                        continue;
                    }
                    if sub_trim.starts_with('@') || *sub_indent <= base_indent {
                        break;
                    }
                    if let Some(o) = parse_outcome_line(sub_trim) {
                        outcomes.push(o);
                    }
                    i += 1;
                }

                if is_async || within_ms.is_some() || !outcomes.is_empty() {
                    parsed.returns = Some(ReturnContract {
                        is_async,
                        within_ms,
                        outcomes,
                    });
                }
            }
            "@ui.component" => {
                if !rest.is_empty() {
                    parsed.ui_component_target = Some(rest.trim().to_string());
                }
                i += 1;
            }
            "@effect" => {
                if !rest.is_empty() {
                    parsed.effect_target = Some(rest.trim().to_string());
                }
                i += 1;
            }
            "@http" => {
                let base_indent = *indent;
                let (method, path, within_ms) = parse_http_header(rest);
                let mut cases = Vec::new();
                i += 1;
                while i < lines.len() {
                    let (sub_indent, sub_text) = &lines[i];
                    let sub_trim = sub_text.trim();
                    if sub_trim.is_empty() {
                        i += 1;
                        continue;
                    }
                    if sub_trim.starts_with('@') || *sub_indent <= base_indent {
                        break;
                    }
                    if let Some(c) = parse_http_case_line(sub_trim) {
                        cases.push(c);
                    }
                    i += 1;
                }
                if !method.is_empty() && !path.is_empty() {
                    parsed.http_contracts.push(HttpContract {
                        name: format!("{method} {path}"),
                        method,
                        path,
                        doc: None,
                        within_ms,
                        cases,
                        location: loc,
                    });
                }
            }
            "@ui.action" => {
                let (trigger, target_function) = parse_ui_action_header(rest);
                let base_indent = *indent;
                let mut branches = Vec::new();

                i += 1;
                while i < lines.len() {
                    let (sub_indent, sub_text) = &lines[i];
                    let sub_trim = sub_text.trim();
                    if sub_trim.is_empty() {
                        i += 1;
                        continue;
                    }
                    if sub_trim.starts_with('@') && !sub_trim.starts_with("@on") {
                        break;
                    }
                    if *sub_indent <= base_indent && !sub_trim.starts_with("@on") {
                        break;
                    }
                    let branch_line = sub_trim.strip_prefix("@on").map(|s| s.trim()).unwrap_or(sub_trim);
                    if let Some(br) = parse_ui_branch_line(branch_line) {
                        branches.push(br);
                    }
                    i += 1;
                }

                if !trigger.is_empty() {
                    parsed.ui_actions.push(UiActionContract {
                        trigger,
                        target_function,
                        branches,
                    });
                }
            }
            "@case" => {
                if let Some(lc) = parse_logic_case_tag(rest, loc) {
                    parsed.logic_cases.push(lc);
                }
                i += 1;
            }
            "@story" => {
                let title = rest.trim().to_string();
                let mut feature = "General".to_string();
                let mut target_kind = "page".to_string();
                let mut target = String::new();
                let mut target_file: Option<String> = None;
                let mut role: Option<String> = None;
                let mut env_overrides = BTreeMap::new();
                let mut props_json: Option<String> = None;
                let mut steps: Vec<StoryStep> = Vec::new();
                let mut cleanup: Vec<CleanupStep> = Vec::new();
                let story_loc = loc;

                i += 1;
                while i < lines.len() {
                    let (_, sub_text) = &lines[i];
                    let sub_trim = sub_text.trim();
                    if sub_trim.is_empty() {
                        i += 1;
                        continue;
                    }
                    if !sub_trim.starts_with('@') {
                        i += 1;
                        continue;
                    }
                    let (sub_tag, sub_rest) = split_tag(sub_trim);
                    match sub_tag {
                        "@feature" => {
                            if !sub_rest.is_empty() {
                                feature = sub_rest.trim().to_string();
                            }
                            i += 1;
                        }
                        "@as" | "@role" => {
                            let r = sub_rest.trim().trim_matches(&['"', '\''][..]).to_lowercase();
                            if !r.is_empty() {
                                role = Some(r);
                            }
                            i += 1;
                        }
                        "@target" => {
                            let raw_t = sub_rest.trim();
                            let (main_t, file_t) = match raw_t.split_once(" in ") {
                                Some((left, right)) => (
                                    left.trim(),
                                    Some(right.trim().trim_matches(&['"', '\''][..]).to_string()),
                                ),
                                None => (raw_t, None),
                            };
                            target_file = file_t.filter(|s| !s.is_empty());
                            if let Some(rest_p) = main_t.strip_prefix("page ") {
                                target_kind = "page".to_string();
                                target = rest_p.trim().trim_matches(&['"', '\''][..]).to_string();
                            } else if let Some(rest_c) = main_t.strip_prefix("component ") {
                                target_kind = "component".to_string();
                                target = rest_c.trim().trim_matches(&['"', '\''][..]).to_string();
                            } else if main_t.starts_with('/') {
                                target_kind = "page".to_string();
                                target = main_t.to_string();
                            } else {
                                target_kind = "component".to_string();
                                target = main_t.to_string();
                            }
                            i += 1;
                        }
                        "@env" => {
                            if let Some((k, v)) = sub_rest.split_once('=') {
                                let kk = k.trim();
                                let vv = v.trim().trim_matches(&['"', '\''][..]);
                                if !kk.is_empty() {
                                    env_overrides.insert(kk.to_string(), vv.to_string());
                                }
                            }
                            i += 1;
                        }
                        "@props" => {
                            let p = sub_rest.trim();
                            if !p.is_empty() {
                                props_json = Some(p.to_string());
                            }
                            i += 1;
                        }
                        "@step" => {
                            if let Some(st) = parse_story_step(sub_rest) {
                                steps.push(st);
                            }
                            i += 1;
                        }
                        "@cleanup" => {
                            if let Some(cl) = parse_cleanup_step(sub_rest) {
                                cleanup.push(cl);
                            }
                            i += 1;
                        }
                        _ => break,
                    }
                }

                if !title.is_empty() && !steps.is_empty() {
                    let slug: String = title
                        .to_lowercase()
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                        .collect::<String>()
                        .split('_')
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("_");
                    parsed.stories.push(UserStorySpec {
                        id: format!("story_{slug}"),
                        title,
                        feature,
                        description: None,
                        target_kind,
                        target,
                        target_file,
                        role,
                        env_overrides,
                        props_json,
                        steps,
                        cleanup,
                        location: story_loc,
                    });
                }
            }
            _ => {
                i += 1;
            }
        }
    }

    if !doc_lines.is_empty() {
        let joined = doc_lines.join("\n");
        for hc in &mut parsed.http_contracts {
            if hc.doc.is_none() {
                hc.doc = Some(joined.clone());
            }
        }
        for st in &mut parsed.stories {
            if st.description.is_none() {
                st.description = Some(joined.clone());
            }
        }
        parsed.doc = Some(joined);
    }

    parsed
}

fn normalize_jsdoc_lines(raw: &str) -> Vec<(usize, String)> {
    let mut inner = raw.trim();
    if let Some(s) = inner.strip_prefix("/**") {
        inner = s;
        if let Some(t) = inner.strip_suffix("*/") {
            inner = t;
        }
    } else if let Some(s) = inner.strip_prefix("/*") {
        inner = s;
        if let Some(t) = inner.strip_suffix("*/") {
            inner = t;
        }
    } else if let Some(s) = inner.strip_prefix("\"\"\"") {
        inner = s;
        if let Some(t) = inner.strip_suffix("\"\"\"") {
            inner = t;
        }
    } else if let Some(s) = inner.strip_prefix("'''") {
        inner = s;
        if let Some(t) = inner.strip_suffix("'''") {
            inner = t;
        }
    }

    let stripped: Vec<String> = inner
        .lines()
        .map(|line| {
            let trimmed_start = line.trim_start();
            let after_marker = if let Some(rest) = trimmed_start.strip_prefix("///") {
                rest.strip_prefix(' ').unwrap_or(rest)
            } else if let Some(rest) = trimmed_start.strip_prefix("//!") {
                rest.strip_prefix(' ').unwrap_or(rest)
            } else if let Some(rest) = trimmed_start.strip_prefix("//") {
                rest.strip_prefix(' ').unwrap_or(rest)
            } else if trimmed_start.starts_with('#') && !trimmed_start.starts_with("#[") {
                let rest = &trimmed_start[1..];
                rest.strip_prefix(' ').unwrap_or(rest)
            } else if let Some(rest) = trimmed_start.strip_prefix('*') {
                // Keep indentation AFTER the single optional space following `*`
                rest.strip_prefix(' ').unwrap_or(rest)
            } else {
                line
            };
            after_marker.to_string()
        })
        .collect();

    // Dedent common leading whitespace across non-empty lines (preserves relative sub-block indents in docstrings/blocks)
    let min_indent = stripped
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').count())
        .min()
        .unwrap_or(0);

    stripped
        .into_iter()
        .map(|line| {
            let dedented: String = if line.trim().is_empty() {
                String::new()
            } else {
                line.chars().skip(min_indent).collect()
            };
            let indent = dedented.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            (indent, dedented)
        })
        .collect()
}

fn split_tag(line: &str) -> (&str, &str) {
    match line.find(char::is_whitespace) {
        Some(idx) => (&line[..idx], line[idx..].trim()),
        None => (line, ""),
    }
}

fn parse_param_tag(rest: &str) -> Option<(String, String)> {
    let mut s = rest.trim();
    if s.starts_with('{') {
        if let Some(close) = s.find('}') {
            s = s[close + 1..].trim();
        }
    }
    let mut parts = s.splitn(2, char::is_whitespace);
    let name = parts.next()?.trim().trim_matches(&['[', ']'][..]).to_string();
    let constraint = parts
        .next()
        .unwrap_or("")
        .trim()
        .trim_start_matches('-')
        .trim()
        .to_string();
    if name.is_empty() {
        None
    } else {
        Some((name, constraint))
    }
}

fn parse_throws_tag(rest: &str) -> ThrowSpec {
    let s = rest.trim();
    if s.starts_with('{') {
        if let Some(close) = s.find('}') {
            let err_type = s[1..close].trim().to_string();
            let cond = s[close + 1..].trim().trim_start_matches("->").trim().to_string();
            return ThrowSpec {
                error_type: if err_type.is_empty() { None } else { Some(err_type) },
                condition: cond,
            };
        }
    }
    if let Some((cond, err)) = s.split_once("->") {
        ThrowSpec {
            error_type: Some(err.trim().to_string()),
            condition: cond.trim().to_string(),
        }
    } else {
        ThrowSpec {
            error_type: None,
            condition: s.to_string(),
        }
    }
}

pub fn extract_within_ms(text: &str) -> Option<u64> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if pair[0] == "within" {
            return parse_duration_ms(pair[1]);
        }
    }
    None
}

fn strip_within_clause(text: &str) -> String {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] == "within" && i + 1 < tokens.len() && parse_duration_ms(tokens[i + 1]).is_some() {
            i += 2;
            continue;
        }
        out.push(tokens[i]);
        i += 1;
    }
    out.join(" ")
}

fn parse_duration_ms(tok: &str) -> Option<u64> {
    let tok = tok.trim_end_matches(&[',', ';'][..]);
    if let Some(v) = tok.strip_suffix("ms") {
        v.parse::<u64>().ok()
    } else if let Some(v) = tok.strip_suffix('s') {
        v.parse::<u64>().ok().map(|s| s * 1000)
    } else if let Some(v) = tok.strip_suffix('m') {
        v.parse::<u64>().ok().map(|m| m * 60_000)
    } else {
        None
    }
}

fn parse_outcome_line(line: &str) -> Option<OutcomeSpec> {
    let clean = line.trim().trim_start_matches('-').trim();
    if clean.is_empty() {
        return None;
    }
    if let Some((name_part, detail_part)) = clean.split_once(':') {
        let name = name_part.trim().to_string();
        let detail_str = detail_part.trim();
        let mut fields = Vec::new();
        let mut detail = None;

        if detail_str.starts_with('{') && detail_str.ends_with('}') {
            // Distinguish inline JSON payload `{ "addedCount": 2, "unmatched": [] }` from field-list `{ userId, reason }`
            if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(detail_str) {
                for k in map.keys() {
                    fields.push(k.clone());
                }
                detail = Some(detail_str.to_string());
            } else {
                let inner = &detail_str[1..detail_str.len() - 1];
                for f in inner.split(',') {
                    let f = f.trim();
                    if !f.is_empty() {
                        let fname = f.split(':').next().unwrap_or(f).trim();
                        fields.push(fname.to_string());
                    }
                }
            }
        } else if !detail_str.is_empty() {
            detail = Some(detail_str.to_string());
        }

        Some(OutcomeSpec { name, fields, detail })
    } else {
        let name = clean.split_whitespace().next()?.to_string();
        Some(OutcomeSpec {
            name,
            fields: Vec::new(),
            detail: None,
        })
    }
}

fn parse_ui_action_header(rest: &str) -> (String, Option<String>) {
    if let Some((left, right)) = rest.split_once("->") {
        let target = right.trim();
        (
            left.trim().to_string(),
            if target.is_empty() {
                None
            } else {
                Some(target.to_string())
            },
        )
    } else {
        (rest.trim().to_string(), None)
    }
}

fn parse_http_header(rest: &str) -> (String, String, Option<u64>) {
    let within_ms = extract_within_ms(rest);
    let cleaned = strip_within_clause(rest);
    let mut parts = cleaned.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let path = parts
        .next()
        .unwrap_or("")
        .trim_matches(&['"', '\''][..])
        .to_string();
    (method, path, within_ms)
}

fn parse_http_case_line(line: &str) -> Option<HttpCaseSpec> {
    let (name_part, rest_part) = line.split_once(':')?;
    let name = name_part.trim().to_string();
    if name.is_empty() {
        return None;
    }

    let mut expected_status: u16 = 200;
    let mut request_body: Option<String> = None;
    let mut request_content_type: Option<String> = None;
    let mut expected_body_contains = Vec::new();
    let mut expected_json_fields = Vec::new();

    for clause in split_top_level_clauses(rest_part) {
        let c = clause.trim();
        if let Some(s) = c.strip_prefix("status ") {
            if let Ok(code) = s.trim().parse::<u16>() {
                expected_status = code;
            }
        } else if let Some(s) = c.strip_prefix("json ") {
            request_content_type = Some("json".to_string());
            request_body = Some(s.trim().to_string());
        } else if let Some(s) = c.strip_prefix("form ") {
            request_content_type = Some("form".to_string());
            request_body = Some(s.trim().to_string());
        } else if let Some(s) = c.strip_prefix("body ") {
            let trimmed = s.trim();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                request_content_type = Some("json".to_string());
                request_body = Some(trimmed.to_string());
            } else {
                let unquoted = trimmed.trim_matches(&['"', '\''][..]).to_string();
                if !unquoted.is_empty() {
                    expected_body_contains.push(unquoted);
                }
            }
        } else if let Some(s) = c.strip_prefix("contains ") {
            let unquoted = s.trim().trim_matches(&['"', '\''][..]).to_string();
            if !unquoted.is_empty() {
                expected_body_contains.push(unquoted);
            }
        } else if let Some(s) = c.strip_prefix("fields ") {
            let raw_fields = s.trim();
            let inner = raw_fields
                .strip_prefix('{')
                .and_then(|x| x.strip_suffix('}'))
                .unwrap_or(raw_fields);
            for f in split_top_level_commas(inner) {
                let f = f.trim();
                if !f.is_empty() {
                    expected_json_fields.push(f.to_string());
                }
            }
        }
    }

    Some(HttpCaseSpec {
        name,
        expected_status,
        request_body,
        request_content_type,
        expected_body_contains,
        expected_json_fields,
    })
}

fn split_top_level_clauses(input: &str) -> Vec<String> {
    split_top_level_commas(input)
}

fn split_top_level_commas(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;

    for ch in input.chars() {
        if let Some(q) = in_quote {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quote = Some(ch);
                current.push(ch);
            }
            '{' | '(' | '[' => {
                depth += 1;
                current.push(ch);
            }
            '}' | ')' | ']' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                if !current.trim().is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

fn parse_ui_branch_line(line: &str) -> Option<UiBranchExpectation> {
    let (outcome_part, effects_part) = line.split_once(':')?;
    let trimmed_head = outcome_part.trim();
    let mut with_effects = BTreeMap::new();
    let outcome = if let Some(open) = trimmed_head.find('(') {
        if let Some(close) = trimmed_head.rfind(')') {
            let inner = trimmed_head[open + 1..close].trim();
            let stripped = inner.strip_prefix("with ").unwrap_or(inner);
            for item in stripped.split(',') {
                if let Some((k, v)) = item.split_once('=') {
                    let kk = k.trim();
                    let vv = v.trim();
                    if !kk.is_empty() && !vv.is_empty() {
                        with_effects.insert(kk.to_string(), vv.to_string());
                    }
                }
            }
        }
        trimmed_head[..open].trim().to_string()
    } else {
        trimmed_head.to_string()
    };

    let mut effects = Vec::new();
    for raw_eff in split_effects(effects_part) {
        let eff = raw_eff.trim();
        if eff.is_empty() {
            continue;
        }
        effects.push(parse_single_ui_effect(eff));
    }

    if outcome.is_empty() {
        None
    } else {
        Some(UiBranchExpectation {
            outcome,
            with_effects,
            effects,
        })
    }
}

fn split_effects(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    let mut paren_depth = 0usize;

    for ch in input.chars() {
        if let Some(q) = in_quote {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quote = Some(ch);
                current.push(ch);
            }
            '(' => {
                paren_depth += 1;
                current.push(ch);
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                current.push(ch);
            }
            ',' | '&' if paren_depth == 0 => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

fn parse_single_ui_effect(eff: &str) -> UiExpectedEffect {
    if let Some(rest) = eff.strip_prefix("route ") {
        let path = rest.trim().trim_matches(&['"', '\''][..]).to_string();
        return UiExpectedEffect::Route { path };
    }
    if let Some(rest) = eff.strip_prefix("show ") {
        let target = rest.trim();
        if let Some(inner) = target
            .strip_prefix("text(")
            .and_then(|s| s.strip_suffix(')'))
        {
            return UiExpectedEffect::ShowText {
                text: inner.trim().trim_matches(&['"', '\''][..]).to_string(),
            };
        }
        if let Some(open) = target.find('(') {
            if let Some(close) = target.rfind(')') {
                let slot = target[..open].trim().to_string();
                let field = target[open + 1..close].trim().to_string();
                return UiExpectedEffect::ShowSlot {
                    slot,
                    contains_field: if field.is_empty() { None } else { Some(field) },
                };
            }
        }
        return UiExpectedEffect::ShowSlot {
            slot: target.to_string(),
            contains_field: None,
        };
    }
    if let Some(rest) = eff.strip_prefix("hide ") {
        return UiExpectedEffect::HideSlot {
            slot: rest.trim().to_string(),
        };
    }
    if let Some(rest) = eff.strip_prefix('!') {
        return UiExpectedEffect::NotCalled {
            function: rest.trim().to_string(),
        };
    }
    if let Some(rest) = eff.strip_prefix("call ") {
        return UiExpectedEffect::Called {
            function: rest.trim().to_string(),
        };
    }
    UiExpectedEffect::Raw {
        expression: eff.to_string(),
    }
}

fn parse_logic_case_tag(rest: &str, location: SourceLocation) -> Option<ParsedLogicCase> {
    // Syntax: `<case_name>: (<json_args...>) => <expected_json>` OR `=> throws "<substring>"`
    let (name_part, rhs) = rest.split_once(':')?;
    let case_name = name_part.trim().to_string();
    let (args_raw, expected_raw) = rhs.split_once("=>")?;
    let args_trimmed = args_raw.trim();
    let inner_args = args_trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(args_trimmed)
        .trim();
    let args_json = format!("[{inner_args}]");
    let exp_trim = expected_raw.trim();
    if let Some(thr) = exp_trim.strip_prefix("throws") {
        let msg = thr.trim().trim_matches(&['"', '\'', '(', ')'][..]).to_string();
        return Some(ParsedLogicCase {
            case_name,
            args_json,
            expected_json: None,
            expected_throws: Some(msg),
            location,
        });
    }
    Some(ParsedLogicCase {
        case_name,
        args_json,
        expected_json: Some(exp_trim.to_string()),
        expected_throws: None,
        location,
    })
}

fn unquote_str(s: &str) -> String {
    let t = s.trim();
    if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
        || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn parse_story_step(raw: &str) -> Option<StoryStep> {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("submit") {
        return Some(StoryStep::Submit);
    }
    if let Some(rest) = s.strip_prefix("fill ") {
        let (target, val) = rest.split_once('=')?;
        return Some(StoryStep::Fill {
            target: unquote_str(target),
            value: unquote_str(val),
        });
    }
    if let Some(rest) = s.strip_prefix("select ") {
        let (target, val) = rest.split_once('=')?;
        return Some(StoryStep::Select {
            target: unquote_str(target),
            value: unquote_str(val),
        });
    }
    if let Some(rest) = s.strip_prefix("click ") {
        return Some(StoryStep::Click {
            target: unquote_str(rest),
        });
    }
    if let Some(rest) = s.strip_prefix("check ") {
        return Some(StoryStep::Check {
            target: unquote_str(rest),
            checked: true,
        });
    }
    if let Some(rest) = s.strip_prefix("uncheck ") {
        return Some(StoryStep::Check {
            target: unquote_str(rest),
            checked: false,
        });
    }
    if let Some(rest) = s.strip_prefix("choose ") {
        let (eff, out) = rest
            .split_once("->")
            .or_else(|| rest.split_once('='))?;
        return Some(StoryStep::Choose {
            effect: eff.trim().to_string(),
            outcome: unquote_str(out),
        });
    }
    if let Some(rest) = s.strip_prefix("locale ") {
        return Some(StoryStep::SetLocale {
            locale: unquote_str(rest),
        });
    }
    if let Some(rest) = s.strip_prefix("goto ") {
        return Some(StoryStep::Navigate {
            route: unquote_str(rest),
        });
    }
    if let Some(rest) = s.strip_prefix("wait ") {
        let ms = rest.trim().trim_end_matches("ms").trim().parse::<u64>().unwrap_or(100);
        return Some(StoryStep::WaitMs { ms });
    }
    if let Some(rest) = s.strip_prefix("mock api ") {
        return parse_mock_api_step(rest);
    }
    if let Some(rest) = s.strip_prefix("expect ") {
        let a = parse_story_assertion(rest.trim())?;
        return Some(StoryStep::Expect { assertion: a });
    }
    None
}

fn parse_mock_api_step(raw: &str) -> Option<StoryStep> {
    let (left, right) = raw.split_once("->")?;
    let mut parts = left.split_whitespace();
    let first = parts.next()?;
    let (method, path) = if let Some(second) = parts.next() {
        (first.to_uppercase(), unquote_str(second))
    } else {
        ("*".to_string(), unquote_str(first))
    };
    if path.is_empty() {
        return None;
    }

    let rhs = right.trim();
    if rhs.is_empty() {
        return None;
    }
    let (first_tok, tail) = match rhs.find(char::is_whitespace) {
        Some(idx) => (&rhs[..idx], rhs[idx..].trim()),
        None => (rhs, ""),
    };

    if let Ok(status) = first_tok.parse::<u16>() {
        let body_json = if tail.is_empty() {
            None
        } else {
            Some(tail.to_string())
        };
        return Some(StoryStep::MockApi {
            method,
            path,
            status,
            body_json,
            network_error: None,
        });
    }

    if first_tok
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Some(StoryStep::MockApi {
            method,
            path,
            status: 0,
            body_json: None,
            network_error: Some(first_tok.to_ascii_lowercase()),
        });
    }

    None
}

fn parse_cleanup_step(raw: &str) -> Option<CleanupStep> {
    let s = raw.trim();
    if let Some(rest_api) = s.strip_prefix("api ") {
        // Syntax:
        //   api DELETE /api/decks/{{deckId}}
        //   api DELETE /api/decks/{{deckId}} -> 204
        //   api POST /api/decks/cleanup { "id": "{{deckId}}" } -> 200
        let (left_all, expected_status) = match rest_api.rsplit_once("->") {
            Some((l, r)) => {
                let st = r
                    .split_whitespace()
                    .next()
                    .and_then(|n| n.parse::<u16>().ok());
                (l.trim(), st)
            }
            None => (rest_api.trim(), None),
        };
        let body_split = left_all
            .char_indices()
            .find(|(idx, ch)| {
                if *ch != '{' || *idx == 0 {
                    return false;
                }
                let prev_ws = left_all[..*idx]
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(false);
                let is_template = left_all[*idx..].starts_with("{{");
                prev_ws && !is_template
            })
            .map(|(idx, _)| idx);
        let (head, body_json) = if let Some(brace_idx) = body_split {
            (
                left_all[..brace_idx].trim(),
                Some(left_all[brace_idx..].trim().to_string()),
            )
        } else {
            (left_all, None)
        };
        let mut parts = head.split_whitespace();
        let first = parts.next()?;
        let (method, path) = if let Some(p) = parts.next() {
            (first.to_uppercase(), unquote_str(p))
        } else {
            ("DELETE".to_string(), unquote_str(first))
        };
        if !path.is_empty() {
            return Some(CleanupStep::Api {
                method,
                path,
                body_json,
                expected_status,
            });
        }
        return None;
    }
    parse_story_step(s).map(|step| CleanupStep::Ui { step })
}

fn parse_save_clause(raw: &str) -> (Option<String>, Option<String>) {
    // Supports: `save deckId = response.deck.id` or `save deckId = deck.id`
    let Some(idx) = raw.find("save ") else {
        return (None, None);
    };
    let rest = raw[idx + 5..].trim();
    let Some((var_part, path_part)) = rest.split_once('=') else {
        return (None, None);
    };
    let var_name = var_part.trim().to_string();
    let mut path_str = path_part
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(&['"', '\''][..])
        .to_string();
    if let Some(stripped) = path_str.strip_prefix("response.") {
        path_str = stripped.to_string();
    } else if let Some(stripped) = path_str.strip_prefix("body.") {
        path_str = stripped.to_string();
    }
    if var_name.is_empty() || path_str.is_empty() {
        (None, None)
    } else {
        (Some(var_name), Some(path_str))
    }
}

fn parse_story_assertion(raw: &str) -> Option<StoryAssertion> {
    let s = raw.trim();
    if s == "not_found" {
        return Some(StoryAssertion::NotFound);
    }
    if s == "error" {
        return Some(StoryAssertion::Error { expected: true });
    }
    if s == "no_error" || s == "!error" {
        return Some(StoryAssertion::Error { expected: false });
    }
    if let Some(rest_api) = s.strip_prefix("api ") {
        // Syntax:
        //   api GET /api/decks -> 200
        //   api POST /api/decks -> 201 save deckId = response.deckId
        //   api POST "/api/decks" 201
        let (save_var, save_path) = parse_save_clause(rest_api);
        let before_save = match rest_api.find("save ") {
            Some(idx) => rest_api[..idx].trim(),
            None => rest_api.trim(),
        };
        let (left, status_str) = match before_save.split_once("->") {
            Some((l, r)) => (l.trim(), r.trim()),
            None => {
                let mut parts = before_save.split_whitespace().collect::<Vec<_>>();
                if parts.len() >= 3 {
                    let st = parts.pop().unwrap_or("200");
                    return Some(StoryAssertion::Api {
                        method: parts[0].to_uppercase(),
                        path: unquote_str(parts[1]),
                        status: st.parse::<u16>().unwrap_or(200),
                        save_var,
                        save_path,
                    });
                }
                (before_save, "200")
            }
        };
        let mut parts = left.split_whitespace();
        let first = parts.next().unwrap_or("GET");
        let (method, path) = if let Some(p) = parts.next() {
            (first.to_uppercase(), unquote_str(p))
        } else {
            ("GET".to_string(), unquote_str(first))
        };
        let status = status_str
            .split_whitespace()
            .next()
            .and_then(|n| n.parse::<u16>().ok())
            .unwrap_or(200);
        if !path.is_empty() {
            return Some(StoryAssertion::Api {
                method,
                path,
                status,
                save_var,
                save_path,
            });
        }
    }
    if let Some(inner) = s
        .strip_prefix("text(")
        .and_then(|x| x.strip_suffix(')'))
        .or_else(|| s.strip_prefix("text "))
    {
        return Some(StoryAssertion::Text {
            text: unquote_str(inner),
            negated: false,
        });
    }
    if let Some(inner) = s
        .strip_prefix("!text(")
        .and_then(|x| x.strip_suffix(')'))
        .or_else(|| s.strip_prefix("!text "))
    {
        return Some(StoryAssertion::Text {
            text: unquote_str(inner),
            negated: true,
        });
    }
    if let Some(inner) = s
        .strip_prefix("disabled(")
        .and_then(|x| x.strip_suffix(')'))
        .or_else(|| s.strip_prefix("disabled "))
    {
        return Some(StoryAssertion::Disabled {
            target: unquote_str(inner),
            expected: true,
        });
    }
    if let Some(inner) = s
        .strip_prefix("enabled(")
        .and_then(|x| x.strip_suffix(')'))
        .or_else(|| s.strip_prefix("enabled "))
    {
        return Some(StoryAssertion::Disabled {
            target: unquote_str(inner),
            expected: false,
        });
    }
    if let Some(inner) = s
        .strip_prefix("visible(")
        .and_then(|x| x.strip_suffix(')'))
        .or_else(|| s.strip_prefix("visible "))
    {
        return Some(StoryAssertion::Visible {
            target: unquote_str(inner),
            expected: true,
        });
    }
    if let Some(inner) = s
        .strip_prefix("!visible(")
        .and_then(|x| x.strip_suffix(')'))
        .or_else(|| s.strip_prefix("!visible "))
    {
        return Some(StoryAssertion::Visible {
            target: unquote_str(inner),
            expected: false,
        });
    }
    if let Some(rest) = s.strip_prefix("route ") {
        return Some(StoryAssertion::Route {
            path: unquote_str(rest),
        });
    }
    if let Some(rest) = s.strip_prefix("called_with ") {
        let brace_idx = rest.find('{')?;
        let effect = rest[..brace_idx].trim().to_string();
        let subset_json = rest[brace_idx..].trim().to_string();
        return Some(StoryAssertion::CalledWith {
            effect,
            subset_json,
        });
    }
    if let Some(rest) = s.strip_prefix("called ") {
        return Some(StoryAssertion::Called {
            effect: rest.trim().to_string(),
            negated: false,
        });
    }
    if let Some(rest) = s.strip_prefix("!called ") {
        return Some(StoryAssertion::Called {
            effect: rest.trim().to_string(),
            negated: true,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_function_jsdoc_with_indented_outcomes() {
        let raw = r#"/**
 * Registers a user.
 *
 * @param email    valid email
 * @param password length >= 8
 *
 * @throws !valid(email)
 * @throws password.length < 8
 *
 * @returns.async within 2s
 *   ok:            { userId }
 *   weak_password: { reason }
 *   email_taken
 *   network_error
 */"#;
        let parsed = parse_jsdoc(raw, "src/lib/auth.ts", 10);
        assert_eq!(parsed.doc.as_deref(), Some("Registers a user."));
        assert_eq!(parsed.param_constraints.len(), 2);
        assert_eq!(parsed.throws.len(), 2);
        let ret = parsed.returns.expect("returns parsed");
        assert!(ret.is_async);
        assert_eq!(ret.within_ms, Some(2000));
        assert_eq!(ret.outcomes.len(), 4);
        assert_eq!(ret.outcomes[0].name, "ok");
        assert_eq!(ret.outcomes[0].fields, vec!["userId"]);
        assert_eq!(ret.outcomes[1].name, "weak_password");
        assert_eq!(ret.outcomes[1].fields, vec!["reason"]);
        assert_eq!(ret.outcomes[2].name, "email_taken");
    }

    #[test]
    fn parses_ui_action_block() {
        let raw = r#"/**
 * Formular.
 *
 * @ui.action submit -> registerUser
 *   ok:            route "/dashboard"
 *   weak_password: show error(reason)
 *   invalid:       show error, !registerUser
 */"#;
        let parsed = parse_jsdoc(raw, "src/app/register/RegisterForm.tsx", 5);
        assert_eq!(parsed.ui_actions.len(), 1);
        let act = &parsed.ui_actions[0];
        assert_eq!(act.trigger, "submit");
        assert_eq!(act.target_function.as_deref(), Some("registerUser"));
        assert_eq!(act.branches.len(), 3);
        assert_eq!(
            act.branches[0].effects,
            vec![UiExpectedEffect::Route { path: "/dashboard".into() }]
        );
        assert_eq!(
            act.branches[1].effects,
            vec![UiExpectedEffect::ShowSlot {
                slot: "error".into(),
                contains_field: Some("reason".into())
            }]
        );
        assert_eq!(
            act.branches[2].effects,
            vec![
                UiExpectedEffect::ShowSlot {
                    slot: "error".into(),
                    contains_field: None
                },
                UiExpectedEffect::NotCalled {
                    function: "registerUser".into()
                }
            ]
        );
    }

    #[test]
    fn parses_colocated_browser_story_with_role_and_api_expectation() {
        let raw = r#"/**
 * @story Dashboard zeigt Lernmodule
 * @as admin
 * @step expect visible "dashboard-practice-modes-title"
 * @step expect text "Your learning modules"
 * @step expect api GET /api/decks -> 200
 */"#;
        let parsed = parse_jsdoc(raw, "app/[lang]/(studio)/dashboard/page.tsx", 12);
        let st = parsed.stories.into_iter().next().expect("story parsed");
        assert_eq!(st.title, "Dashboard zeigt Lernmodule");
        assert_eq!(st.role.as_deref(), Some("admin"));
        assert_eq!(st.target_kind, "page");
        assert!(st.target.is_empty());
        assert_eq!(st.steps.len(), 3);
        assert_eq!(
            st.steps[2],
            StoryStep::Expect {
                assertion: StoryAssertion::Api {
                    method: "GET".into(),
                    path: "/api/decks".into(),
                    status: 200,
                    save_var: None,
                    save_path: None,
                }
            }
        );
    }

    #[test]
    fn parses_mutating_story_with_save_and_api_and_ui_cleanup() {
        let raw = r#"/**
 * @story Create deck and automatically clean up
 * @feature Decks
 * @as admin
 * @step fill "deck-create-input" = "Yanluo Test {{run_id}}"
 * @step click "deck-create-submit"
 * @step expect api POST /api/decks -> 201 save deckId = response.deck.id
 * @cleanup api DELETE /api/decks/{{deckId}} -> 204
 * @cleanup goto "/en/decks"
 * @cleanup click "deck-delete-{{deckId}}"
 */"#;
        let parsed = parse_jsdoc(raw, "app/[lang]/decks/page.tsx", 80);
        let st = parsed.stories.into_iter().next().expect("story parsed");
        assert_eq!(st.steps.len(), 3);
        assert_eq!(
            st.steps[2],
            StoryStep::Expect {
                assertion: StoryAssertion::Api {
                    method: "POST".into(),
                    path: "/api/decks".into(),
                    status: 201,
                    save_var: Some("deckId".into()),
                    save_path: Some("deck.id".into()),
                }
            }
        );
        assert_eq!(st.cleanup.len(), 3);
        assert_eq!(
            st.cleanup[0],
            CleanupStep::Api {
                method: "DELETE".into(),
                path: "/api/decks/{{deckId}}".into(),
                body_json: None,
                expected_status: Some(204),
            }
        );
        assert_eq!(
            st.cleanup[1],
            CleanupStep::Ui {
                step: StoryStep::Navigate {
                    route: "/en/decks".into(),
                }
            }
        );
        assert_eq!(
            st.cleanup[2],
            CleanupStep::Ui {
                step: StoryStep::Click {
                    target: "deck-delete-{{deckId}}".into(),
                }
            }
        );
    }

    #[test]
    fn splits_clauses_and_effects_with_escaped_and_nested_quotes() {
        let clauses = split_top_level_clauses(
            r#"status 200, contains "say \"hello\", world", body { "msg": "don't, split" }"#,
        );
        assert_eq!(clauses.len(), 3);
        assert_eq!(clauses[0].trim(), "status 200");
        assert_eq!(clauses[1].trim(), r#"contains "say \"hello\", world""#);
        assert_eq!(clauses[2].trim(), r#"body { "msg": "don't, split" }"#);

        let effects = split_effects(
            r#"show text("Don't stop, \"now\" & go"), route "/done" & !submitOrder"#,
        );
        assert_eq!(effects.len(), 3);
        assert_eq!(effects[0].trim(), r#"show text("Don't stop, \"now\" & go")"#);
        assert_eq!(effects[1].trim(), r#"route "/done""#);
        assert_eq!(effects[2].trim(), "!submitOrder");
    }

    #[test]
    fn parses_story_mock_api_steps() {
        let raw = r#"/**
 * @story Checkout failure modes
 * @target page /checkout
 * @step mock api POST /api/checkout -> 500 { error: "card_declined" }
 * @step mock api GET /api/items -> 200 { items: [] }
 * @step mock api POST /api/pay -> timeout
 * @step mock api POST /api/pay -> abort
 * @step mock api /api/items -> 503
 */"#;
        let parsed = parse_jsdoc(raw, "app/checkout/page.tsx", 1);
        let st = parsed.stories.into_iter().next().expect("story parsed");
        assert_eq!(st.steps.len(), 5);
        assert_eq!(
            st.steps[0],
            StoryStep::MockApi {
                method: "POST".into(),
                path: "/api/checkout".into(),
                status: 500,
                body_json: Some(r#"{ error: "card_declined" }"#.into()),
                network_error: None,
            }
        );
        assert_eq!(
            st.steps[1],
            StoryStep::MockApi {
                method: "GET".into(),
                path: "/api/items".into(),
                status: 200,
                body_json: Some("{ items: [] }".into()),
                network_error: None,
            }
        );
        assert_eq!(
            st.steps[2],
            StoryStep::MockApi {
                method: "POST".into(),
                path: "/api/pay".into(),
                status: 0,
                body_json: None,
                network_error: Some("timeout".into()),
            }
        );
        assert_eq!(
            st.steps[3],
            StoryStep::MockApi {
                method: "POST".into(),
                path: "/api/pay".into(),
                status: 0,
                body_json: None,
                network_error: Some("abort".into()),
            }
        );
        assert_eq!(
            st.steps[4],
            StoryStep::MockApi {
                method: "*".into(),
                path: "/api/items".into(),
                status: 503,
                body_json: None,
                network_error: None,
            }
        );
    }

    #[test]
    fn parses_http_fields_with_typed_value_and_negative_assertions() {
        let raw = r#"/**
 * @http GET /api/orders
 *   ok: status 200, fields { id: string, count: number, items: array[>0], status = "ok", msg = "a, b", !secret }
 */"#;
        let parsed = parse_jsdoc(raw, "src/orders.ts", 1);
        assert_eq!(parsed.http_contracts.len(), 1);
        let case = &parsed.http_contracts[0].cases[0];
        assert_eq!(case.expected_status, 200);
        assert_eq!(
            case.expected_json_fields,
            vec![
                "id: string",
                "count: number",
                "items: array[>0]",
                r#"status = "ok""#,
                r#"msg = "a, b""#,
                "!secret",
            ]
        );
    }
}
