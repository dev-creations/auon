use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::time::{Duration, Instant};
use thiserror::Error;

use auon_driver_proto::{
    BranchExecutionResult, DriverVerificationReport, ObservedUiState, OracleCheck, TraceEvent,
};
use auon_ir::{BlameLayer, HttpCaseSpec, HttpContract, ProjectSpec};

#[derive(Debug, Error)]
pub enum HttpDriverError {
    #[error("Ungültige Basis-URL `{0}`")]
    InvalidUrl(String),
    #[error("HTTP-Verbindungsfehler zu {url}: {detail}")]
    Connection { url: String, detail: String },
}

#[derive(Debug, Clone)]
pub struct HttpResponseData {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
    pub duration_ms: u64,
}

/// Führt alle `@http`-Contracts aus `spec` gegen eine laufende Ziel-URL (`--base-url`) aus.
/// Meldet bei Verletzungen eindeutig `BlameLayer::BackendDefect`.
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
                    format!("HTTP-Status {} wie erwartet", resp.status)
                } else {
                    format!(
                        "Erwartet Status {}, erhalten {} (Body: {})",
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
                    detail: format!("Antwortzeit {}ms (Budget: {budget}ms)", resp.duration_ms),
                });
            }

            for needle in &case.expected_body_contains {
                let ok = resp.body.contains(needle.as_str());
                checks.push(OracleCheck {
                    label: format!("contains \"{needle}\""),
                    passed: ok,
                    detail: if ok {
                        format!("Response-Body enthält \"{needle}\"")
                    } else {
                        format!(
                            "Response-Body enthält \"{needle}\" nicht (Body: {})",
                            truncate(&resp.body, 160)
                        )
                    },
                });
            }

            if !case.expected_json_fields.is_empty() {
                match serde_json::from_str::<Value>(&resp.body) {
                    Ok(json_val) => {
                        for field_path in &case.expected_json_fields {
                            let found = lookup_json_path(&json_val, field_path).is_some();
                            checks.push(OracleCheck {
                                label: format!("json field `{field_path}`"),
                                passed: found,
                                detail: if found {
                                    format!("JSON-Feld `{field_path}` vorhanden")
                                } else {
                                    format!(
                                        "JSON-Feld `{field_path}` fehlt in Antwort ({})",
                                        truncate(&resp.body, 160)
                                    )
                                },
                            });
                        }
                    }
                    Err(e) => {
                        checks.push(OracleCheck {
                            label: "valid_json".into(),
                            passed: false,
                            detail: format!("Antwort ist kein gültiges JSON: {e}"),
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

/// Konvertiert kompakte JSDoc-Objektliterale wie `{ email: "ada@example.com", locale: "en" }`
/// tolerant in gültiges JSON.
pub fn relax_js_object_to_json(input: &str) -> String {
    if serde_json::from_str::<Value>(input).is_ok() {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len() + 16);
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            out.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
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

fn lookup_json_path<'a>(val: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = val;
    for seg in path.split('.') {
        cur = cur.get(seg)?;
    }
    if cur.is_null() {
        None
    } else {
        Some(cur)
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// Führt eine echte HTTP/1.1-Anfrage nativ in Rust (`TcpStream`) für `http://` aus
/// und weicht für `https://` sauber auf `curl.exe` / `curl` aus.
pub fn execute_http_request(
    method: &str,
    url: &str,
    content_type: Option<&str>,
    body: Option<&[u8]>,
    timeout_ms: u64,
) -> Result<HttpResponseData, HttpDriverError> {
    if url.starts_with("https://") {
        return execute_https_via_curl(method, url, content_type, body, timeout_ms);
    }
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| HttpDriverError::InvalidUrl(url.to_string()))?;

    let (host_port, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().unwrap_or(80)),
        None => (host_port, 80),
    };

    let started = Instant::now();
    let mut stream = TcpStream::connect((host, port)).map_err(|e| HttpDriverError::Connection {
        url: url.to_string(),
        detail: e.to_string(),
    })?;
    let timeout = Duration::from_millis(timeout_ms);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let body_slice = body.unwrap_or(&[]);
    let mut req = format!(
        "{method} {path_and_query} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nUser-Agent: ve-driver-http/0.1\r\n"
    );
    if let Some(ct) = content_type {
        req.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    if !body_slice.is_empty() || matches!(method, "POST" | "PUT" | "PATCH") {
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
        .read_to_end(&mut raw_resp)
        .map_err(|e| HttpDriverError::Connection {
            url: url.to_string(),
            detail: e.to_string(),
        })?;
    let duration_ms = started.elapsed().as_millis() as u64;

    parse_http_response(&raw_resp, duration_ms).ok_or_else(|| HttpDriverError::Connection {
        url: url.to_string(),
        detail: "Ungültige HTTP-Antwort vom Server".to_string(),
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
    while !bytes.is_empty() {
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
        let start = pos + 2;
        if start + len > bytes.len() {
            out.extend_from_slice(&bytes[start..]);
            break;
        }
        out.extend_from_slice(&bytes[start..start + len]);
        bytes = if start + len + 2 <= bytes.len() {
            &bytes[start + len + 2..]
        } else {
            &[]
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
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "-X",
        method,
        "--max-time",
        &((timeout_ms / 1000).max(1)).to_string(),
        "-w",
        "\n__VE_STATUS__:%{http_code}",
    ]);
    if let Some(ct) = content_type {
        cmd.args(["-H", &format!("Content-Type: {ct}")]);
    }
    if let Some(b) = body {
        cmd.args(["--data-raw", &String::from_utf8_lossy(b)]);
    }
    cmd.arg(url);

    let out = cmd.output().map_err(|e| HttpDriverError::Connection {
        url: url.to_string(),
        detail: format!("curl-Fehler: {e}"),
    })?;
    let duration_ms = started.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let (body_part, status_part) = stdout
        .rsplit_once("\n__VE_STATUS__:")
        .ok_or_else(|| HttpDriverError::Connection {
            url: url.to_string(),
            detail: String::from_utf8_lossy(&out.stderr).to_string(),
        })?;
    let status = status_part.trim().parse::<u16>().unwrap_or(0);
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
    use auon_ir::SourceLocation;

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
}
