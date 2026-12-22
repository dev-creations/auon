use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Response, StatusCode};
use yanluo_driver_proto::BranchManifest;
use yanluo_ir::YanluoProjectConfig;

use crate::{driver_runner, EngineError};
use super::WorkbenchShared;

pub(super) const MAX_JSON_BODY_BYTES: usize = 2 * 1024 * 1024; // 2 MiB

pub(super) fn lock_or_recover<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn read_or_recover<T>(l: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn write_or_recover<T>(l: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn generate_csrf_token() -> Result<String, EngineError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| EngineError::Server(format!("Failed to generate CSRF token: {e}")))?;
    Ok(hex::encode(bytes))
}

pub(super) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn header_value<'a>(request: &'a tiny_http::Request, name: &str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str().trim())
}

pub(super) fn is_allowed_host(host: &str, port: u16) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h == format!("127.0.0.1:{port}")
        || h == format!("localhost:{port}")
        || h == format!("[::1]:{port}")
    {
        return true;
    }
    port == 80 && matches!(h.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

pub(super) fn is_allowed_origin(origin: &str, port: u16) -> bool {
    let o = origin.trim().to_ascii_lowercase();
    if o == format!("http://127.0.0.1:{port}")
        || o == format!("http://localhost:{port}")
        || o == format!("http://[::1]:{port}")
    {
        return true;
    }
    port == 80 && matches!(o.as_str(), "http://127.0.0.1" | "http://localhost" | "http://[::1]")
}

/// Validates Host (DNS-rebinding defense) and Origin / Sec-Fetch-Site / CSRF token / Content-Type
/// on mutating requests.
pub(super) fn validate_workbench_request(
    request: &tiny_http::Request,
    port: u16,
    csrf_token: &str,
) -> Result<(), (u16, &'static str)> {
    match header_value(request, "Host") {
        Some(host) if is_allowed_host(host, port) => {}
        _ => return Err((403, "Forbidden: invalid Host header")),
    }

    let is_mutating = matches!(
        request.method(),
        Method::Post | Method::Put | Method::Delete | Method::Patch
    );
    if !is_mutating {
        return Ok(());
    }

    if let Some(origin) = header_value(request, "Origin") {
        if !is_allowed_origin(origin, port) {
            return Err((403, "Forbidden: invalid Origin header"));
        }
    }

    if let Some(sfs) = header_value(request, "Sec-Fetch-Site") {
        if !sfs.eq_ignore_ascii_case("same-origin") && !sfs.eq_ignore_ascii_case("none") {
            return Err((403, "Forbidden: cross-site request blocked"));
        }
    }

    match header_value(request, "X-Yanluo-Token") {
        Some(tok) if constant_time_eq(tok.as_bytes(), csrf_token.as_bytes()) => {}
        _ => return Err((403, "Forbidden: missing or invalid CSRF token")),
    }

    let has_body = request.body_length().map(|n| n > 0).unwrap_or(false)
        || header_value(request, "Transfer-Encoding").is_some();
    if has_body {
        let ct_ok = header_value(request, "Content-Type")
            .map(|ct| ct.to_ascii_lowercase().starts_with("application/json"))
            .unwrap_or(false);
        if !ct_ok {
            return Err((415, "Unsupported Media Type: expected application/json"));
        }
    }

    Ok(())
}

/// Reads request body up to `max_bytes`, rejecting oversized payloads with HTTP 413.
pub(super) fn read_body_limited(
    request: &mut tiny_http::Request,
    max_bytes: usize,
) -> Result<String, (u16, &'static str)> {
    if let Some(len) = request.body_length() {
        if len > max_bytes {
            return Err((413, "Request body too large"));
        }
    }
    let mut buf = Vec::new();
    let limit = (max_bytes as u64).saturating_add(1);
    request
        .as_reader()
        .take(limit)
        .read_to_end(&mut buf)
        .map_err(|_| (400, "Failed to read request body"))?;
    if buf.len() > max_bytes {
        return Err((413, "Request body too large"));
    }
    String::from_utf8(buf).map_err(|_| (400, "Request body must be valid UTF-8"))
}

pub(super) fn add_security_headers<R: Read>(resp: &mut Response<R>, allow_same_origin_frame: bool) {
    if let Ok(h) = Header::from_bytes("X-Content-Type-Options", "nosniff") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Referrer-Policy", "no-referrer") {
        resp.add_header(h);
    }
    if allow_same_origin_frame {
        if let Ok(h) = Header::from_bytes("X-Frame-Options", "SAMEORIGIN") {
            resp.add_header(h);
        }
        if let Ok(h) = Header::from_bytes("Content-Security-Policy", "frame-ancestors 'self'") {
            resp.add_header(h);
        }
    } else {
        if let Ok(h) = Header::from_bytes("X-Frame-Options", "DENY") {
            resp.add_header(h);
        }
        if let Ok(h) = Header::from_bytes("Content-Security-Policy", "frame-ancestors 'none'") {
            resp.add_header(h);
        }
    }
}

pub(super) fn sanitize_filename_stem(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '_');
    if trimmed.is_empty() {
        "yanluo".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(super) fn extract_http_origin(raw: &str) -> Option<(String, String, u16)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\r')
        || trimmed.contains('\n')
        || trimmed.contains('\0')
        || trimmed.chars().any(|c| c.is_whitespace())
    {
        return None;
    }
    let (scheme, default_port, rest) = if let Some(r) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("HTTP://"))
    {
        ("http".to_string(), 80u16, r)
    } else if let Some(r) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
    {
        ("https".to_string(), 443u16, r)
    } else {
        return None;
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }

    let (host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let (ipv6, tail) = after_bracket.split_once(']')?;
        if ipv6.is_empty() {
            return None;
        }
        let port = if let Some(p_str) = tail.strip_prefix(':') {
            p_str.parse::<u16>().ok()?
        } else if tail.is_empty() {
            default_port
        } else {
            return None;
        };
        (format!("[{}]", ipv6.to_ascii_lowercase()), port)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        if h.is_empty() || h.contains(':') {
            return None;
        }
        let port = p_str.parse::<u16>().ok()?;
        (h.to_ascii_lowercase(), port)
    } else {
        (authority.to_ascii_lowercase(), default_port)
    };

    if host.is_empty() {
        return None;
    }
    Some((scheme, host, port))
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Validates that a `base_url` passed to live auth / API / browser endpoints targets either a
/// local loopback service or an origin explicitly configured in `yanluo.config.json`.
pub(super) fn validate_target_base_url(
    base_url: &str,
    cfg: &YanluoProjectConfig,
) -> Result<String, String> {
    let trimmed = base_url.trim();
    let target_origin = extract_http_origin(trimmed)
        .ok_or_else(|| "Invalid base_url: must be an http:// or https:// URL without credentials".to_string())?;

    if is_loopback_host(&target_origin.1) {
        return Ok(trimmed.to_string());
    }

    if let Some(auth_origin) = extract_http_origin(&cfg.plugins.auth.base_url) {
        if auth_origin == target_origin {
            return Ok(trimmed.to_string());
        }
    }

    for eng in &cfg.plugins.engines {
        if let Some(eng_url) = eng.base_url.as_deref() {
            if let Some(eng_origin) = extract_http_origin(eng_url) {
                if eng_origin == target_origin {
                    return Ok(trimmed.to_string());
                }
            }
        }
    }

    Err(format!(
        "Disallowed base_url origin '{trimmed}': only localhost/127.0.0.1 or origins configured in yanluo.config.json are allowed"
    ))
}

/// Validates that a route path is relative (starts with `/` and not `//`, no control characters).
pub(super) fn validate_relative_route(route: &str) -> Result<(), String> {
    if route.is_empty()
        || !route.starts_with('/')
        || route.starts_with("//")
        || route.contains('\r')
        || route.contains('\n')
        || route.contains('\0')
    {
        return Err(format!(
            "Invalid route '{route}': must be a relative path starting with a single '/'"
        ));
    }
    Ok(())
}

pub(super) fn bundle_cache_key(manifest: &BranchManifest) -> String {
    let json = serde_json::to_string(manifest).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(json.as_bytes());
    let digest = hex::encode(hasher.finalize());
    digest[..16].to_string()
}

pub(super) fn is_js_ts_sandbox_runtime(runtime_id: Option<&str>) -> bool {
    matches!(runtime_id, None | Some("" | "nextjs-app-router" | "generic-ts"))
}

pub(super) fn is_bundleable_react_file(file_path: &str, allow_plain_js_ts: bool) -> bool {
    let low = file_path.to_ascii_lowercase();
    if low.ends_with(".tsx") || low.ends_with(".jsx") {
        return true;
    }
    allow_plain_js_ts
        && (low.ends_with(".ts")
            || low.ends_with(".js")
            || low.ends_with(".mjs")
            || low.ends_with(".cjs"))
}

/// Returns `true` only if the manifest actually points at a JS/TS/React page or component
/// that can be bundled into the deterministic `esbuild` UI sandbox.
/// Prevents invoking `esbuild` on Go/Rust/Python/PHP/Elixir/Node-server routes (e.g. `.go`, `.rs`, `.py`, `.php`, `.ex`).
pub(super) fn manifest_has_bundleable_sandbox_target(
    runtime_id: Option<&str>,
    manifest: &BranchManifest,
) -> bool {
    let is_js_rt = is_js_ts_sandbox_runtime(runtime_id);
    if let Some(sp) = &manifest.selected_page {
        return is_bundleable_react_file(&sp.file_path, is_js_rt);
    }
    if !manifest.components.is_empty() {
        return manifest
            .components
            .iter()
            .any(|c| is_bundleable_react_file(&c.file_path, is_js_rt));
    }
    is_js_rt
        && manifest
            .routes
            .iter()
            .any(|r| !r.is_async_rsc && is_bundleable_react_file(&r.file_path, true))
}

pub(super) fn get_or_build_bundle(
    shared: &WorkbenchShared,
    manifest: &BranchManifest,
    runtime_id: Option<&str>,
) -> Result<PathBuf, EngineError> {
    let key = bundle_cache_key(manifest);
    let out_dir = shared.base_cache_dir.join("wb_bundles").join(&key);
    if !manifest_has_bundleable_sandbox_target(runtime_id, manifest) {
        let _ = std::fs::create_dir_all(&out_dir);
        return Ok(out_dir);
    }
    {
        let cache = lock_or_recover(&shared.bundle_cache);
        if let Some(cached_dir) = cache.get(&key) {
            if cached_dir.join("sandbox-app.js").exists() {
                return Ok(cached_dir.clone());
            }
        }
    }
    let built = driver_runner::build_deterministic_bundle_in_dir(
        &shared.runtime_dir,
        manifest,
        &out_dir,
    )?;
    lock_or_recover(&shared.bundle_cache).insert(key, built.clone());
    Ok(built)
}

pub(super) fn try_serve_public_asset(
    request: tiny_http::Request,
    project_root: &Path,
    url_path: &str,
) -> bool {
    let public_dir = project_root.join("public");
    let rel = url_path.trim_start_matches('/');
    if !rel.is_empty() && !rel.contains("..") && public_dir.exists() {
        let candidate = public_dir.join(rel);
        if let (Ok(canon_pub), Ok(canon_cand)) = (public_dir.canonicalize(), candidate.canonicalize()) {
            if canon_cand.starts_with(&canon_pub) && canon_cand.is_file() {
                let ct = guess_content_type(&canon_cand);
                serve_file(request, &canon_cand, ct);
                return true;
            }
        }
    }
    respond_text(request, 404, "Not Found");
    false
}

pub(super) fn guess_content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .as_deref()
    {
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("css") => "text/css; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("webmanifest") => "application/manifest+json; charset=utf-8",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub(super) fn serve_file(request: tiny_http::Request, path: &PathBuf, content_type: &str) {
    serve_file_with_frame_policy(request, path, content_type, false);
}

pub(super) fn serve_file_with_frame_policy(
    request: tiny_http::Request,
    path: &PathBuf,
    content_type: &str,
    allow_same_origin_frame: bool,
) {
    match std::fs::read(path) {
        Ok(bytes) => {
            let mut resp = Response::from_data(bytes);
            if let Ok(h) = Header::from_bytes("Content-Type", content_type) {
                resp.add_header(h);
            }
            if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
                resp.add_header(h);
            }
            add_security_headers(&mut resp, allow_same_origin_frame);
            if content_type == "image/svg+xml" {
                if let Ok(h) = Header::from_bytes("Content-Security-Policy", "default-src 'none'; sandbox") {
                    resp.add_header(h);
                }
            }
            let _ = request.respond(resp);
        }
        Err(_) => {
            respond_text(request, 404, "Not Found");
        }
    }
}

pub(super) fn respond_text(request: tiny_http::Request, status: u16, body: &str) {
    let mut resp = Response::from_string(body).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Content-Type", "text/plain; charset=utf-8") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
        resp.add_header(h);
    }
    add_security_headers(&mut resp, false);
    let _ = request.respond(resp);
}

pub(super) fn respond_json(request: tiny_http::Request, status: u16, body: String) {
    let mut resp = Response::from_string(body).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Content-Type", "application/json; charset=utf-8") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
        resp.add_header(h);
    }
    add_security_headers(&mut resp, false);
    let _ = request.respond(resp);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_origin_guards_block_dns_rebinding_and_cross_site() {
        assert!(is_allowed_host("127.0.0.1:4173", 4173));
        assert!(is_allowed_host("localhost:4173", 4173));
        assert!(is_allowed_host("[::1]:4173", 4173));
        assert!(!is_allowed_host("evil.attacker.com:4173", 4173));
        assert!(!is_allowed_host("localhost:9999", 4173));
        assert!(!is_allowed_host("127.0.0.1.evil.com:4173", 4173));

        assert!(is_allowed_origin("http://127.0.0.1:4173", 4173));
        assert!(is_allowed_origin("http://localhost:4173", 4173));
        assert!(!is_allowed_origin("https://evil.example", 4173));
        assert!(!is_allowed_origin("http://localhost:3000", 4173));
    }

    #[test]
    fn target_base_url_validator_restricts_ssrf_and_exfiltration() {
        let mut cfg = YanluoProjectConfig::default();
        cfg.plugins.auth.base_url = "https://staging.myapp.internal:8443".into();

        assert!(validate_target_base_url("http://localhost:3000", &cfg).is_ok());
        assert!(validate_target_base_url("http://127.0.0.1:4000", &cfg).is_ok());
        assert!(validate_target_base_url("https://staging.myapp.internal:8443", &cfg).is_ok());

        // Disallowed external / cloud metadata / non-HTTP URLs
        assert!(validate_target_base_url("https://attacker.evil", &cfg).is_err());
        assert!(validate_target_base_url("http://169.254.169.254", &cfg).is_err());
        assert!(validate_target_base_url("file:///etc/passwd", &cfg).is_err());
        assert!(validate_target_base_url("http://user:pass@localhost:3000", &cfg).is_err());
    }

    #[test]
    fn route_and_filename_sanitizers_reject_injection() {
        assert!(validate_relative_route("/api/users").is_ok());
        assert!(validate_relative_route("//evil.com/steal").is_err());
        assert!(validate_relative_route("https://evil.com").is_err());
        assert!(validate_relative_route("/foo\r\nX-Injected: 1").is_err());

        assert_eq!(sanitize_filename_stem("my app/../../evil\"\r\n"), "my-app-evil");
        assert_eq!(sanitize_filename_stem("!!!"), "yanluo");
    }

    #[test]
    fn csrf_token_is_random_hex_and_constant_time_compared() {
        let t1 = generate_csrf_token().unwrap();
        let t2 = generate_csrf_token().unwrap();
        assert_eq!(t1.len(), 64);
        assert_ne!(t1, t2);
        assert!(constant_time_eq(t1.as_bytes(), t1.as_bytes()));
        assert!(!constant_time_eq(t1.as_bytes(), t2.as_bytes()));
    }

    #[test]
    fn skips_esbuild_sandbox_for_non_js_runtimes_and_non_js_routes() {
        use yanluo_driver_proto::{ComponentMountEntry, RouteEntry};
        use std::collections::BTreeMap;

        let empty_manifest = BranchManifest {
            project_name: "demo".into(),
            root_dir: ".".into(),
            default_route: "/".into(),
            selected_page: None,
            routes: vec![RouteEntry {
                route: "/".into(),
                file_path: "cmd/devtarget/main.go".into(),
                component_name: None,
                is_async_rsc: false,
                dynamic_params: vec![],
            }],
            components: vec![],
            stylesheets: vec![],
            effects: vec![],
            scenarios: vec![],
            stories: vec![],
            logic_cases: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            env_vars: BTreeMap::new(),
            config: None,
            runtime: None,
        };

        // Non-JS runtimes (Go, Rust, Python, PHP, Elixir, Node.js server) with no selected React component must NOT trigger esbuild
        for rt in [
            "go-http",
            "rust-web",
            "python-fastapi-django",
            "php-laravel",
            "elixir-phoenix",
            "nodejs",
        ] {
            assert!(
                !manifest_has_bundleable_sandbox_target(Some(rt), &empty_manifest),
                "runtime {rt} with .go route should skip esbuild sandbox"
            );
        }
        // Even in Next.js runtime, a non-JS route alone is never bundleable
        assert!(!manifest_has_bundleable_sandbox_target(
            Some("nextjs-app-router"),
            &empty_manifest
        ));

        // Selecting a .go/.rs/.py/.php/.ex page explicitly must skip esbuild
        let mut go_selected = empty_manifest.clone();
        go_selected.selected_page = Some(RouteEntry {
            route: "/tasks".into(),
            file_path: "cmd/devtarget/main.go".into(),
            component_name: None,
            is_async_rsc: false,
            dynamic_params: vec![],
        });
        assert!(!manifest_has_bundleable_sandbox_target(
            Some("go-http"),
            &go_selected
        ));

        // Next.js .tsx page IS bundleable
        let mut next_manifest = empty_manifest.clone();
        next_manifest.routes = vec![RouteEntry {
            route: "/register".into(),
            file_path: "src/app/register/page.tsx".into(),
            component_name: Some("RegisterPage".into()),
            is_async_rsc: false,
            dynamic_params: vec![],
        }];
        assert!(manifest_has_bundleable_sandbox_target(
            Some("nextjs-app-router"),
            &next_manifest
        ));

        // Explicit .tsx component mount in hybrid Go+SPA project IS bundleable
        let mut hybrid_comp = empty_manifest;
        hybrid_comp.components = vec![ComponentMountEntry {
            name: "LoginForm".into(),
            file_path: "web/src/LoginForm.tsx".into(),
            route: "/__component/LoginForm".into(),
            is_default_export: false,
            props: BTreeMap::new(),
            has_contracts: false,
            inputs: vec![],
            detected_fetches: vec![],
            detected_members: vec![],
        }];
        assert!(manifest_has_bundleable_sandbox_target(
            Some("go-http"),
            &hybrid_comp
        ));
    }
}
