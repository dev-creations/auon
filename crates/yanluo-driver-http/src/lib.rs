use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use thiserror::Error;

const MAX_HTTP_RESPONSE_BYTES: usize = 16 * 1024 * 1024; // 16 MiB

use yanluo_driver_proto::{
    BranchExecutionResult, DriverVerificationReport, ObservedUiState, OracleCheck, TraceEvent,
};
use yanluo_ir::{BlameLayer, HttpCaseSpec, HttpContract, ProjectSpec};

#[derive(Debug, Error)]
pub enum HttpDriverError {
    #[error("Invalid base URL `{0}`")]
    InvalidUrl(String),
    #[error("HTTP connection error to {url}: {detail}")]
    Connection { url: String, detail: String },
}

#[derive(Debug, Clone)]
pub struct HttpResponseData {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
    pub duration_ms: u64,
}

/// Executes all `@http` contracts from `spec` against a running target URL (`--base-url`).
/// Clearly reports violations as `BlameLayer::BackendDefect`.
pub fn verify_http_contracts(
    spec: &ProjectSpec,
    base_url: &str,
) -> Result<DriverVerificationReport, HttpDriverError> {
    let base = base_url.trim_end_matches('/');
    let mut results = Vec::new();
    let mut seq = 0usize;

    for contract in &spec.http_contracts {
        for case in &contract.cases {
            seq += 1;
            let flow_id = format!(
                "http_{seq:03}_{}_{}",
                contract.method.to_lowercase(),
                case.name
            );
            let res = run_http_case(base, contract, case, &flow_id);
            results.push(res);
        }
    }

    let passed_branches = results.iter().filter(|r| r.passed).count();
    let total_branches = results.len();
    Ok(DriverVerificationReport {
        driver: "rust-http-driver".to_string(),
        passed: passed_branches == total_branches,
        total_branches,
        passed_branches,
        failed_branches: total_branches - passed_branches,
        results,
    })
}

fn run_http_case(
    base_url: &str,
    contract: &HttpContract,
    case: &HttpCaseSpec,
    flow_id: &str,
) -> BranchExecutionResult {
    let full_url = format!("{base_url}{}", contract.path);
    let scenario_id = format!("{}::{}", contract.name, case.name);
    let mut trace = vec![TraceEvent {
        flow_id: Some(flow_id.to_string()),
        at_ms: 0,
        phase: "sync".into(),
        kind: "http_request".into(),
        message: format!("{} {}", contract.method, full_url),
        data: None,
    }];

    let (content_type, body_bytes) = encode_request_body(case);

    match execute_http_request(
        &contract.method,
        &full_url,
        content_type.as_deref(),
        body_bytes.as_deref(),
        contract.within_ms.unwrap_or(5000).max(2000),
    ) {
        Err(err) => {
            trace.push(TraceEvent {
                flow_id: Some(flow_id.to_string()),
                at_ms: 0,
                phase: "async".into(),
                kind: "error".into(),
                message: err.to_string(),
                data: None,
            });
            BranchExecutionResult {
                scenario_id,
                flow_id: flow_id.to_string(),
                component: contract.name.clone(),
                outcome: case.name.clone(),
                passed: false,
                blame: Some(BlameLayer::BackendDefect),
                duration_ms: 0,
                observed: ObservedUiState {
                    route: contract.path.clone(),
                    uncaught_error: Some(err.to_string()),
                    ..Default::default()
                },
                checks: vec![OracleCheck {
                    label: "http_reachable".into(),
                    passed: false,
                    detail: err.to_string(),
                }],
                trace,
            }
        }
        Ok(resp) => {
            trace.push(TraceEvent {
                flow_id: Some(flow_id.to_string()),
                at_ms: resp.duration_ms,
                phase: "async".into(),
                kind: "http_response".into(),
                message: format!("HTTP {} ({}ms)", resp.status, resp.duration_ms),
                data: None,
            });

            let mut checks = Vec::new();
            let status_ok = resp.status == case.expected_status;
            checks.push(OracleCheck {
                label: format!("status {}", case.expected_status),
                passed: status_ok,
                detail: if status_ok {
                    format!("HTTP status {} as expected", resp.status)
                } else {
                    format!(
                        "Expected status {}, received {} (body: {})",
                        case.expected_status,
                        resp.status,
                        truncate(&resp.body, 160)
                    )
                },
            });

            if let Some(budget) = contract.within_ms {
                let lat_ok = resp.duration_ms <= budget;
                checks.push(OracleCheck {
                    label: format!("within {budget}ms"),
                    passed: lat_ok,
                    detail: format!("Response time {}ms (budget: {budget}ms)", resp.duration_ms),
                });
            }

            for needle in &case.expected_body_contains {
                let ok = resp.body.contains(needle.as_str());
                checks.push(OracleCheck {
                    label: format!("contains \"{needle}\""),
                    passed: ok,
                    detail: if ok {
                        format!("Response body contains \"{needle}\"")
                    } else {
                        format!(
                            "Response body does not contain \"{needle}\" (body: {})",
                            truncate(&resp.body, 160)
                        )
                    },
                });
            }

            if !case.expected_json_fields.is_empty() {
                match serde_json::from_str::<Value>(&resp.body) {
                    Ok(json_val) => {
                        for field_spec in &case.expected_json_fields {
                            let (label, passed, detail) =
                                evaluate_json_field_spec(&json_val, field_spec);
                            checks.push(OracleCheck {
                                label,
                                passed,
                                detail,
                            });
                        }
                    }
                    Err(e) => {
                        checks.push(OracleCheck {
                            label: "valid_json".into(),
                            passed: false,
                            detail: format!("Response is not valid JSON: {e}"),
                        });
                    }
                }
            }

            let passed = checks.iter().all(|c| c.passed);
            BranchExecutionResult {
                scenario_id,
                flow_id: flow_id.to_string(),
                component: contract.name.clone(),
                outcome: case.name.clone(),
                passed,
                blame: if passed {
                    None
                } else {
                    Some(BlameLayer::BackendDefect)
                },
                duration_ms: resp.duration_ms,
                observed: ObservedUiState {
                    route: contract.path.clone(),
                    body_text: Some(truncate(&resp.body, 512)),
                    ..Default::default()
                },
                checks,
                trace,
            }
        }
    }
}

fn encode_request_body(case: &HttpCaseSpec) -> (Option<String>, Option<Vec<u8>>) {
    let Some(raw) = &case.request_body else {
        return (None, None);
    };
    let json_text = relax_js_object_to_json(raw);
    match case.request_content_type.as_deref() {
        Some("form") => {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&json_text) {
                let encoded: Vec<String> = map
                    .iter()
                    .map(|(k, v)| {
                        let v_str = match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        format!("{}={}", url_encode(k), url_encode(&v_str))
                    })
                    .collect();
                return (
                    Some("application/x-www-form-urlencoded".to_string()),
                    Some(encoded.join("&").into_bytes()),
                );
            }
            (
                Some("application/x-www-form-urlencoded".to_string()),
                Some(raw.as_bytes().to_vec()),
            )
        }
        _ => (
            Some("application/json".to_string()),
            Some(json_text.into_bytes()),
        ),
    }
}

/// Tolerantly converts compact JSDoc object literals like `{ email: 'ada@example.com', locale: "en" }`
/// into valid JSON.
pub fn relax_js_object_to_json(input: &str) -> String {
    if serde_json::from_str::<Value>(input).is_ok() {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len() + 16);
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_quote: Option<char> = None;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = in_quote {
            if ch == '\\' && i + 1 < chars.len() {
                let next = chars[i + 1];
                if q == '\'' && next == '\'' {
                    out.push('\'');
                } else {
                    out.push('\\');
                    out.push(next);
                }
                i += 2;
                continue;
            }
            if ch == q {
                in_quote = None;
                out.push('"');
            } else if q == '\'' && ch == '"' {
                out.push_str("\\\"");
            } else {
                out.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
            out.push('"');
            i += 1;
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && chars[j] == ':' {
                out.push('"');
                out.push_str(&ident);
                out.push('"');
            } else {
                out.push_str(&ident);
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn lookup_json_path_raw<'a>(val: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = val;
    for seg in path.split('.') {
        let seg = seg.trim();
        if seg.is_empty() {
            return None;
        }
        cur = cur.get(seg)?;
    }
    Some(cur)
}

fn split_first_field_op(spec: &str) -> Option<(&str, char, &str)> {
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;

    for (idx, ch) in spec.char_indices() {
        if let Some(q) = in_quote {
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
            '"' | '\'' => in_quote = Some(ch),
            '[' | '{' | '(' => depth += 1,
            ']' | '}' | ')' => depth = depth.saturating_sub(1),
            '=' | ':' if depth == 0 => {
                let left = spec[..idx].trim();
                let right = spec[idx + ch.len_utf8()..].trim();
                if !left.is_empty() && !right.is_empty() {
                    return Some((left, ch, right));
                }
                return None;
            }
            _ => {}
        }
    }
    None
}

fn parse_expected_json_literal(raw: &str) -> Value {
    let t = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        return v;
    }
    if t.starts_with('\'') || t.starts_with('{') || t.starts_with('[') {
        let relaxed = relax_js_object_to_json(t);
        if let Ok(v) = serde_json::from_str::<Value>(&relaxed) {
            return v;
        }
    }
    Value::String(t.to_string())
}

fn json_values_equal(actual: &Value, expected: &Value) -> bool {
    if actual == expected {
        return true;
    }
    if let (Value::Number(a), Value::Number(b)) = (actual, expected) {
        if let (Some(fa), Some(fb)) = (a.as_f64(), b.as_f64()) {
            return fa == fb;
        }
    }
    false
}

fn is_json_integer(v: &Value) -> bool {
    let Some(n) = v.as_number() else {
        return false;
    };
    if n.is_i64() || n.is_u64() {
        return true;
    }
    n.as_f64()
        .map(|f| f.is_finite() && f.fract() == 0.0)
        .unwrap_or(false)
}

fn json_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Evaluates a JSON field assertion against a parsed JSON payload.
///
/// Supports:
/// - `!path` — negative assertion (field must be absent or `null`)
/// - `path = <literal>` — exact equality against JSON literal (or bare string fallback)
/// - `path: <type>` — type check (`string`, `number`, `integer`, `boolean`/`bool`, `array`,
///   `array[>N]`, `array[>=N]`, `array[N]`, `object`, `null`, `non_empty`)
/// - `path` — backward-compatible presence check (exists and is not `null`)
pub fn evaluate_json_field_spec(json_val: &Value, spec: &str) -> (String, bool, String) {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return (
            "json field ``".to_string(),
            false,
            "Empty JSON field assertion".to_string(),
        );
    }

    // 1. Negative assertion: `!path`
    if let Some(rest) = trimmed.strip_prefix('!') {
        let path = rest.trim();
        let label = format!("json field `!{path}`");
        return match lookup_json_path_raw(json_val, path) {
            None => (
                label,
                true,
                format!("JSON field `{path}` absent as expected"),
            ),
            Some(Value::Null) => (
                label,
                true,
                format!("JSON field `{path}` is null as expected"),
            ),
            Some(other) => (
                label,
                false,
                format!(
                    "JSON field `{path}` must be absent or null, found {}",
                    truncate(&other.to_string(), 120)
                ),
            ),
        };
    }

    // 2. Equality (`path = <literal>`) or type (`path: <type>`) assertion
    if let Some((path, op, rhs)) = split_first_field_op(trimmed) {
        if op == '=' {
            let label = format!("json field `{path} = {rhs}`");
            let expected = parse_expected_json_literal(rhs);
            return match lookup_json_path_raw(json_val, path) {
                None => (
                    label,
                    false,
                    format!("JSON field `{path}` missing (expected `{expected}`)"),
                ),
                Some(actual) => {
                    if json_values_equal(actual, &expected) {
                        (
                            label,
                            true,
                            format!("JSON field `{path}` equals `{actual}`"),
                        )
                    } else {
                        (
                            label,
                            false,
                            format!(
                                "JSON field `{path}` expected `{expected}`, got `{}`",
                                truncate(&actual.to_string(), 120)
                            ),
                        )
                    }
                }
            };
        }

        // `path: <type>`
        let label = format!("json field `{path}: {rhs}`");
        let Some(actual) = lookup_json_path_raw(json_val, path) else {
            return (
                label,
                false,
                format!("JSON field `{path}` missing (expected `{rhs}`)"),
            );
        };

        let ty_lower = rhs.to_ascii_lowercase();
        if let Some(bound) = ty_lower
            .strip_prefix("array[")
            .and_then(|s| s.strip_suffix(']'))
        {
            let Some(arr) = actual.as_array() else {
                return (
                    label,
                    false,
                    format!(
                        "JSON field `{path}` expected `{rhs}`, got {} ({})",
                        json_type_name(actual),
                        truncate(&actual.to_string(), 120)
                    ),
                );
            };
            let b = bound.trim();
            let check_res = if let Some(n_str) = b.strip_prefix(">=") {
                n_str.trim().parse::<usize>().ok().map(|n| arr.len() >= n)
            } else if let Some(n_str) = b.strip_prefix("<=") {
                n_str.trim().parse::<usize>().ok().map(|n| arr.len() <= n)
            } else if let Some(n_str) = b.strip_prefix('>') {
                n_str.trim().parse::<usize>().ok().map(|n| arr.len() > n)
            } else if let Some(n_str) = b.strip_prefix('<') {
                n_str.trim().parse::<usize>().ok().map(|n| arr.len() < n)
            } else {
                b.parse::<usize>().ok().map(|n| arr.len() == n)
            };
            return match check_res {
                Some(true) => (
                    label,
                    true,
                    format!("JSON field `{path}` matches `{rhs}` (len={})", arr.len()),
                ),
                Some(false) => (
                    label,
                    false,
                    format!(
                        "JSON field `{path}` expected `{rhs}`, got array of length {}",
                        arr.len()
                    ),
                ),
                None => (
                    label,
                    false,
                    format!("Invalid array length constraint `{rhs}` for field `{path}`"),
                ),
            };
        }

        let matched = match ty_lower.as_str() {
            "string" => Some(actual.is_string()),
            "number" => Some(actual.is_number()),
            "integer" | "int" => Some(is_json_integer(actual)),
            "boolean" | "bool" => Some(actual.is_boolean()),
            "array" => Some(actual.is_array()),
            "object" => Some(actual.is_object()),
            "null" => Some(actual.is_null()),
            "non_empty" => Some(match actual {
                Value::String(s) => !s.is_empty(),
                Value::Array(a) => !a.is_empty(),
                Value::Object(m) => !m.is_empty(),
                _ => false,
            }),
            _ => None,
        };

        return match matched {
            Some(true) => (
                label,
                true,
                format!("JSON field `{path}` matches `{rhs}`"),
            ),
            Some(false) => (
                label,
                false,
                format!(
                    "JSON field `{path}` expected `{rhs}`, got {} ({})",
                    json_type_name(actual),
                    truncate(&actual.to_string(), 120)
                ),
            ),
            None => (
                label,
                false,
                format!("Unknown JSON field type `{rhs}` for field `{path}`"),
            ),
        };
    }

    // 3. Plain presence check (`path`): exists and is not null
    let label = format!("json field `{trimmed}`");
    match lookup_json_path_raw(json_val, trimmed) {
        Some(v) if !v.is_null() => (label, true, format!("JSON field `{trimmed}` present")),
        Some(_) => (label, false, format!("JSON field `{trimmed}` is null")),
        None => (
            label,
            false,
            format!("JSON field `{trimmed}` missing in response"),
        ),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

fn has_crlf_or_nul(s: &str) -> bool {
    s.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

fn validate_http_method(method: &str) -> Result<String, HttpDriverError> {
    let m = method.trim().to_ascii_uppercase();
    if m.is_empty() || m.len() > 16 || !m.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(HttpDriverError::InvalidUrl(format!(
            "Invalid HTTP method `{method}`"
        )));
    }
    Ok(m)
}

/// Executes a real HTTP/1.1 request natively in Rust (`TcpStream`) for `http://`
/// and cleanly falls back to `curl.exe` / `curl` for `https://`.
pub fn execute_http_request(
    method: &str,
    url: &str,
    content_type: Option<&str>,
    body: Option<&[u8]>,
    timeout_ms: u64,
) -> Result<HttpResponseData, HttpDriverError> {
    let safe_method = validate_http_method(method)?;
    if has_crlf_or_nul(url) || url.chars().any(|c| c.is_whitespace()) {
        return Err(HttpDriverError::InvalidUrl(url.to_string()));
    }
    if let Some(ct) = content_type {
        if has_crlf_or_nul(ct) {
            return Err(HttpDriverError::InvalidUrl(format!(
                "Invalid Content-Type header `{ct}`"
            )));
        }
    }

    if url.len() >= 8 && url.is_char_boundary(8) && url[..8].eq_ignore_ascii_case("https://") {
        let normalized_url = format!("https://{}", &url[8..]);
        return execute_https_via_curl(&safe_method, &normalized_url, content_type, body, timeout_ms);
    }
    let rest = if url.len() >= 7 && url.is_char_boundary(7) && url[..7].eq_ignore_ascii_case("http://") {
        &url[7..]
    } else {
        return Err(HttpDriverError::InvalidUrl(url.to_string()));
    };

    let rest_no_frag = rest.split('#').next().unwrap_or(rest);
    let slash_idx = rest_no_frag.find('/');
    let query_idx = rest_no_frag.find('?');
    let (host_port, path_and_query_cow): (&str, std::borrow::Cow<'_, str>) = match (slash_idx, query_idx) {
        (Some(s), Some(q)) if q < s => (
            &rest_no_frag[..q],
            std::borrow::Cow::Owned(format!("/{}", &rest_no_frag[q..])),
        ),
        (Some(s), _) => (
            &rest_no_frag[..s],
            std::borrow::Cow::Borrowed(&rest_no_frag[s..]),
        ),
        (None, Some(q)) => (
            &rest_no_frag[..q],
            std::borrow::Cow::Owned(format!("/{}", &rest_no_frag[q..])),
        ),
        (None, None) => (rest_no_frag, std::borrow::Cow::Borrowed("/")),
    };
    let path_and_query = path_and_query_cow.as_ref();
    if host_port.is_empty() || host_port.contains('@') {
        return Err(HttpDriverError::InvalidUrl(url.to_string()));
    }
    let (host, port) = if let Some(after_bracket) = host_port.strip_prefix('[') {
        let (ipv6, tail) = after_bracket
            .split_once(']')
            .ok_or_else(|| HttpDriverError::InvalidUrl(url.to_string()))?;
        let p = if let Some(p_str) = tail.strip_prefix(':') {
            p_str
                .parse::<u16>()
                .map_err(|_| HttpDriverError::InvalidUrl(url.to_string()))?
        } else if tail.is_empty() {
            80
        } else {
            return Err(HttpDriverError::InvalidUrl(url.to_string()));
        };
        (ipv6, p)
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| HttpDriverError::InvalidUrl(url.to_string()))?;
        (h, port)
    } else {
        (host_port, 80)
    };
    if host.is_empty() {
        return Err(HttpDriverError::InvalidUrl(url.to_string()));
    }

    let started = Instant::now();
    let timeout = Duration::from_millis(timeout_ms.max(500));
    let mut addrs: Vec<std::net::SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| HttpDriverError::Connection {
            url: url.to_string(),
            detail: e.to_string(),
        })?
        .collect();
    if addrs.is_empty() {
        return Err(HttpDriverError::Connection {
            url: url.to_string(),
            detail: "DNS resolution returned no addresses".to_string(),
        });
    }
    // Prefer IPv4 addresses first so dual-stack `localhost` on Windows doesn't stall on an unreachable `[::1]`
    // when the target server binds IPv4-only (`127.0.0.1`), while still falling back across every resolved address.
    addrs.sort_by_key(|a| if a.is_ipv4() { 0 } else { 1 });
    let per_addr_timeout = if addrs.len() > 1 {
        Duration::from_millis((timeout.as_millis() as u64 / addrs.len() as u64).max(400))
    } else {
        timeout
    };
    let mut last_err: Option<std::io::Error> = None;
    let mut stream_opt: Option<TcpStream> = None;
    for addr in &addrs {
        match TcpStream::connect_timeout(addr, per_addr_timeout) {
            Ok(s) => {
                stream_opt = Some(s);
                break;
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
    }
    let mut stream = stream_opt.ok_or_else(|| HttpDriverError::Connection {
        url: url.to_string(),
        detail: last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "Unable to connect to any resolved address".to_string()),
    })?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let body_slice = body.unwrap_or(&[]);
    let mut req = format!(
        "{safe_method} {path_and_query} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nUser-Agent: yanluo-driver-http/0.1\r\n"
    );
    if let Some(ct) = content_type {
        req.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    if !body_slice.is_empty() || matches!(safe_method.as_str(), "POST" | "PUT" | "PATCH") {
        req.push_str(&format!("Content-Length: {}\r\n", body_slice.len()));
    }
    req.push_str("\r\n");

    let mut payload = req.into_bytes();
    payload.extend_from_slice(body_slice);
    stream
        .write_all(&payload)
        .map_err(|e| HttpDriverError::Connection {
            url: url.to_string(),
            detail: e.to_string(),
        })?;
    let _ = stream.flush();

    let mut raw_resp = Vec::new();
    stream
        .take((MAX_HTTP_RESPONSE_BYTES as u64).saturating_add(1))
        .read_to_end(&mut raw_resp)
        .map_err(|e| HttpDriverError::Connection {
            url: url.to_string(),
            detail: e.to_string(),
        })?;
    if raw_resp.len() > MAX_HTTP_RESPONSE_BYTES {
        return Err(HttpDriverError::Connection {
            url: url.to_string(),
            detail: format!("HTTP response exceeded maximum size ({MAX_HTTP_RESPONSE_BYTES} bytes)"),
        });
    }
    let duration_ms = started.elapsed().as_millis() as u64;

    parse_http_response(&raw_resp, duration_ms).ok_or_else(|| HttpDriverError::Connection {
        url: url.to_string(),
        detail: "Invalid HTTP response from server".to_string(),
    })
}

fn parse_http_response(raw: &[u8], duration_ms: u64) -> Option<HttpResponseData> {
    let split_idx = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head_str = String::from_utf8_lossy(&raw[..split_idx]);
    let body_raw = &raw[split_idx + 4..];

    let mut lines = head_str.lines();
    let status_line = lines.next()?;
    let status = status_line
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;

    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }

    let is_chunked = headers
        .get("transfer-encoding")
        .map(|v| v.to_lowercase().contains("chunked"))
        .unwrap_or(false);

    let body = if is_chunked {
        decode_chunked(body_raw)
    } else {
        String::from_utf8_lossy(body_raw).to_string()
    };

    Some(HttpResponseData {
        status,
        headers,
        body,
        duration_ms,
    })
}

fn decode_chunked(mut bytes: &[u8]) -> String {
    let mut out = Vec::new();
    while !bytes.is_empty() && out.len() < MAX_HTTP_RESPONSE_BYTES {
        let Some(pos) = bytes.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_hex = String::from_utf8_lossy(&bytes[..pos]);
        let size_part = size_hex.split(';').next().unwrap_or("").trim();
        let Ok(len) = usize::from_str_radix(size_part, 16) else {
            break;
        };
        if len == 0 {
            break;
        }
        let Some(start) = pos.checked_add(2) else {
            break;
        };
        let Some(end) = start.checked_add(len) else {
            break;
        };
        if end > bytes.len() {
            let remaining = MAX_HTTP_RESPONSE_BYTES.saturating_sub(out.len());
            let slice = &bytes[start.min(bytes.len())..];
            out.extend_from_slice(&slice[..slice.len().min(remaining)]);
            break;
        }
        let remaining = MAX_HTTP_RESPONSE_BYTES.saturating_sub(out.len());
        let chunk = &bytes[start..end];
        out.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
        bytes = match end.checked_add(2) {
            Some(next) if next <= bytes.len() => &bytes[next..],
            _ => &[],
        };
    }
    String::from_utf8_lossy(&out).to_string()
}

fn execute_https_via_curl(
    method: &str,
    url: &str,
    content_type: Option<&str>,
    body: Option<&[u8]>,
    timeout_ms: u64,
) -> Result<HttpResponseData, HttpDriverError> {
    let started = Instant::now();
    let max_secs = ((timeout_ms / 1000).max(1)).to_string();
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--globoff",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "-X",
        method,
        "--max-time",
        &max_secs,
        "-w",
        "\n__YANLUO_STATUS__:%{http_code}",
    ]);
    if let Some(ct) = content_type {
        cmd.args(["-H", &format!("Content-Type: {ct}")]);
    }
    let has_body = body.map(|b| !b.is_empty()).unwrap_or(false);
    if has_body {
        cmd.args(["--data-binary", "@-"]);
        cmd.stdin(Stdio::piped());
    }
    cmd.arg("--").arg(url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| HttpDriverError::Connection {
        url: url.to_string(),
        detail: format!("curl error: {e}"),
    })?;
    if let (Some(mut sin), Some(b)) = (child.stdin.take(), body) {
        let bytes = b.to_vec();
        std::thread::spawn(move || {
            let _ = sin.write_all(&bytes);
            let _ = sin.flush();
        });
    }
    let out = child
        .wait_with_output()
        .map_err(|e| HttpDriverError::Connection {
            url: url.to_string(),
            detail: format!("curl error: {e}"),
        })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let code = out
            .status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".to_string());
        let detail = if stderr.is_empty() {
            format!("curl exited with status {code}")
        } else {
            format!("curl exited with status {code}: {stderr}")
        };
        return Err(HttpDriverError::Connection {
            url: url.to_string(),
            detail,
        });
    }
    let duration_ms = started.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let (body_part, status_part) = stdout
        .rsplit_once("\n__YANLUO_STATUS__:")
        .ok_or_else(|| HttpDriverError::Connection {
            url: url.to_string(),
            detail: String::from_utf8_lossy(&out.stderr).to_string(),
        })?;
    let status = status_part.trim().parse::<u16>().unwrap_or(0);
    if status == 0 {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(HttpDriverError::Connection {
            url: url.to_string(),
            detail: if stderr.is_empty() {
                "curl returned HTTP status 0".to_string()
            } else {
                stderr
            },
        });
    }
    Ok(HttpResponseData {
        status,
        headers: BTreeMap::new(),
        body: body_part.to_string(),
        duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;
    use yanluo_ir::SourceLocation;

    fn spawn_mock_http_server(responses: Vec<(u16, &'static str, &'static str)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for (status, ctype, body) in responses {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn verifies_http_contracts_and_detects_backend_defect() {
        let base_url = spawn_mock_http_server(vec![
            (200, "text/plain", "ok"),
            (400, "application/json", r#"{"error":{"code":"invalid_email"}}"#),
            (500, "application/json", r#"{"error":{"code":"boom"}}"#),
        ]);

        let loc = SourceLocation {
            file: "api.ts".into(),
            line: 1,
            col: 1,
        };
        let spec = ProjectSpec {
            project_name: "http-test".into(),
            root_dir: ".".into(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![],
            stylesheets: vec![],
            api_routes: vec![],
            env_vars: vec![],
            stories: vec![],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
            http_contracts: vec![
                HttpContract {
                    name: "GET /api/healthz".into(),
                    method: "GET".into(),
                    path: "/api/healthz".into(),
                    doc: None,
                    within_ms: Some(1000),
                    cases: vec![HttpCaseSpec {
                        name: "ok".into(),
                        expected_status: 200,
                        request_body: None,
                        request_content_type: None,
                        expected_body_contains: vec!["ok".into()],
                        expected_json_fields: vec![],
                    }],
                    location: loc.clone(),
                },
                HttpContract {
                    name: "POST /api/newsletter".into(),
                    method: "POST".into(),
                    path: "/api/newsletter".into(),
                    doc: None,
                    within_ms: Some(1000),
                    cases: vec![
                        HttpCaseSpec {
                            name: "invalid_email".into(),
                            expected_status: 400,
                            request_body: Some(r#"{ email: "", locale: "en" }"#.into()),
                            request_content_type: Some("form".into()),
                            expected_body_contains: vec!["invalid_email".into()],
                            expected_json_fields: vec!["error.code".into()],
                        },
                        HttpCaseSpec {
                            name: "ok_broken_backend".into(),
                            expected_status: 200,
                            request_body: Some(r#"{ email: "ada@example.com" }"#.into()),
                            request_content_type: Some("form".into()),
                            expected_body_contains: vec![],
                            expected_json_fields: vec!["status".into()],
                        },
                    ],
                    location: loc,
                },
            ],
        };

        let report = verify_http_contracts(&spec, &base_url).unwrap();
        assert_eq!(report.total_branches, 3);
        assert_eq!(report.passed_branches, 2);
        assert_eq!(report.failed_branches, 1);
        assert!(!report.passed);
        assert_eq!(report.results[2].blame, Some(BlameLayer::BackendDefect));
    }

    #[test]
    fn rejects_crlf_injection_and_invalid_methods() {
        assert!(execute_http_request(
            "GET",
            "http://127.0.0.1:80/ok\r\nX-Injected: 1",
            None,
            None,
            1000
        )
        .is_err());
        assert!(execute_http_request(
            "GET\r\nX-Evil: 1",
            "http://127.0.0.1:80/",
            None,
            None,
            1000
        )
        .is_err());
        assert!(execute_http_request(
            "POST",
            "http://127.0.0.1:80/",
            Some("application/json\r\nX-Evil: 1"),
            Some(b"{}"),
            1000
        )
        .is_err());
        assert!(execute_http_request("GET", "file:///etc/passwd", None, None, 1000).is_err());
    }

    #[test]
    fn decode_chunked_handles_overflow_and_valid_chunks_safely() {
        assert_eq!(decode_chunked(b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"), "hello world");
        // Malicious huge chunk length must not panic/overflow
        let _ = decode_chunked(b"ffffffffffffffff\r\nabc");
    }

    #[test]
    fn connects_to_ipv4_only_server_via_localhost_fallback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
                );
            }
        });
        let resp = execute_http_request(
            "GET",
            &format!("http://localhost:{port}/health"),
            None,
            None,
            2000,
        )
        .expect("localhost must connect cleanly to IPv4-only listener");
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, "{\"ok\":true}");
    }

    #[test]
    fn handles_query_string_without_leading_slash_and_case_insensitive_scheme() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let captured = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let cap_clone = captured.clone();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                if let Ok(n) = stream.read(&mut buf) {
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if let Some(first_line) = req.lines().next() {
                        *cap_clone.lock().unwrap() = first_line.to_string();
                    }
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
            }
        });
        let resp = execute_http_request(
            "GET",
            &format!("HTTP://127.0.0.1:{port}?a=1&next=/home#frag"),
            None,
            None,
            2000,
        )
        .expect("query without leading slash must succeed");
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, "ok");
        assert_eq!(
            *captured.lock().unwrap(),
            "GET /?a=1&next=/home HTTP/1.1"
        );
    }

    #[test]
    fn relax_js_object_converts_single_quoted_strings_and_escapes() {
        let relaxed = relax_js_object_to_json(
            r#"{ email: 'ada@example.com', 'note': 'O\'Connor says "hi"', path: 'a\\b' }"#,
        );
        let parsed: Value = serde_json::from_str(&relaxed)
            .unwrap_or_else(|e| panic!("expected valid JSON, got `{relaxed}`: {e}"));
        assert_eq!(parsed["email"], "ada@example.com");
        assert_eq!(parsed["note"], r#"O'Connor says "hi""#);
        assert_eq!(parsed["path"], r#"a\b"#);
    }

    #[test]
    fn https_scheme_case_insensitive_and_reports_curl_failure() {
        // Unreachable local port via uppercase HTTPS:// must route through curl and return Err
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = listener.local_addr().unwrap().port();
        drop(listener);
        let err = execute_http_request(
            "GET",
            &format!("HTTPS://127.0.0.1:{closed_port}/health"),
            None,
            None,
            1000,
        )
        .expect_err("unreachable HTTPS endpoint must return Connection error");
        match err {
            HttpDriverError::Connection { .. } => {}
            other => panic!("expected Connection error from curl, got {other:?}"),
        }
    }

    #[test]
    fn evaluate_json_field_spec_supports_presence_negative_equality_and_types() {
        let payload = serde_json::json!({
            "id": "ord_123",
            "status": "ok",
            "count": 42,
            "price": 19.95,
            "wholeFloat": 7.0,
            "active": true,
            "items": [1, 2, 3],
            "emptyItems": [],
            "meta": { "source": "web" },
            "emptyObj": {},
            "emptyStr": "",
            "deletedAt": null,
            "error": { "code": "E_AUTH" },
            "msg": "a, b",
            "url": "http://localhost:3000",
            "leakedSecret": "s3cr3t"
        });

        // Plain presence
        assert!(evaluate_json_field_spec(&payload, "id").1);
        assert!(evaluate_json_field_spec(&payload, "error.code").1);
        assert!(!evaluate_json_field_spec(&payload, "deletedAt").1);
        assert!(!evaluate_json_field_spec(&payload, "missing.path").1);

        // Negative assertions (`!path`)
        assert!(evaluate_json_field_spec(&payload, "!passwordHash").1);
        assert!(evaluate_json_field_spec(&payload, "!deletedAt").1);
        assert!(!evaluate_json_field_spec(&payload, "!leakedSecret").1);

        // Exact equality (`path = <literal>`)
        assert!(evaluate_json_field_spec(&payload, r#"status = "ok""#).1);
        assert!(evaluate_json_field_spec(&payload, "status = 'ok'").1);
        assert!(evaluate_json_field_spec(&payload, "status = ok").1);
        assert!(evaluate_json_field_spec(&payload, "count = 42").1);
        assert!(evaluate_json_field_spec(&payload, "active = true").1);
        assert!(evaluate_json_field_spec(&payload, "deletedAt = null").1);
        assert!(evaluate_json_field_spec(&payload, r#"error.code = "E_AUTH""#).1);
        assert!(evaluate_json_field_spec(&payload, r#"msg = "a, b""#).1);
        assert!(evaluate_json_field_spec(&payload, r#"url = "http://localhost:3000""#).1);
        assert!(!evaluate_json_field_spec(&payload, r#"status = "failed""#).1);
        assert!(!evaluate_json_field_spec(&payload, "count = 99").1);
        assert!(!evaluate_json_field_spec(&payload, "active = false").1);
        assert!(!evaluate_json_field_spec(&payload, "missing = null").1);

        // Typed assertions (`path: <type>`)
        assert!(evaluate_json_field_spec(&payload, "id: string").1);
        assert!(!evaluate_json_field_spec(&payload, "count: string").1);
        assert!(evaluate_json_field_spec(&payload, "count: integer").1);
        assert!(evaluate_json_field_spec(&payload, "wholeFloat: integer").1);
        assert!(!evaluate_json_field_spec(&payload, "price: integer").1);
        assert!(evaluate_json_field_spec(&payload, "price: number").1);
        assert!(evaluate_json_field_spec(&payload, "count: number").1);
        assert!(!evaluate_json_field_spec(&payload, "id: number").1);
        assert!(evaluate_json_field_spec(&payload, "active: boolean").1);
        assert!(evaluate_json_field_spec(&payload, "active: bool").1);
        assert!(!evaluate_json_field_spec(&payload, "count: boolean").1);
        assert!(evaluate_json_field_spec(&payload, "items: array").1);
        assert!(evaluate_json_field_spec(&payload, "items: array[>0]").1);
        assert!(evaluate_json_field_spec(&payload, "items: array[>=3]").1);
        assert!(evaluate_json_field_spec(&payload, "items: array[3]").1);
        assert!(evaluate_json_field_spec(&payload, "emptyItems: array[0]").1);
        assert!(!evaluate_json_field_spec(&payload, "emptyItems: array[>0]").1);
        assert!(!evaluate_json_field_spec(&payload, "items: array[>=4]").1);
        assert!(!evaluate_json_field_spec(&payload, "id: array[>0]").1);
        assert!(evaluate_json_field_spec(&payload, "meta: object").1);
        assert!(evaluate_json_field_spec(&payload, "deletedAt: null").1);
        assert!(!evaluate_json_field_spec(&payload, "id: null").1);
        assert!(evaluate_json_field_spec(&payload, "id: non_empty").1);
        assert!(evaluate_json_field_spec(&payload, "items: non_empty").1);
        assert!(evaluate_json_field_spec(&payload, "meta: non_empty").1);
        assert!(!evaluate_json_field_spec(&payload, "emptyStr: non_empty").1);
        assert!(!evaluate_json_field_spec(&payload, "emptyItems: non_empty").1);
        assert!(!evaluate_json_field_spec(&payload, "emptyObj: non_empty").1);
        assert!(!evaluate_json_field_spec(&payload, "count: non_empty").1);
    }
}
