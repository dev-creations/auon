use std::collections::BTreeMap;
use std::path::Path;

use oxc_ast::ast::Program;
use walkdir::WalkDir;

use yanluo_ir::{
    ApiMethodSchema, ApiParamSchema, ApiRouteSpec, PageRoute, ProjectSpec, RuntimeInfo,
    RuntimeModuleInfo, RuntimeWatchConfig, SourceLocation,
};

use crate::native_comments::{
    extract_first_quoted, extract_native_contracts_into_spec, CommentLang, RouteHints,
};
use super::{RuntimeOptions, RuntimePlugin, WatchImpact};

/// Modular runtime plugin for Rust web backends (Axum, Actix-web, Rocket, Warp, Poem, Salvo, Hyper, tiny_http).
/// - Auto-detection via `Cargo.toml` web framework dependencies
/// - Extracts Axum `.route("/path", get(handler).post(create))` & `.nest(...)`, plus Actix/Rocket `#[get("/path")]`
/// - Extracts native `///`, `//!`, `//`, `/* */` Yanluo contracts (`@http`, `@story`, `@state`, `@case`),
///   including `@story` blocks placed at the end inside handler functions!
pub struct RustRuntimePlugin;

const RUST_WEB_CRATES: &[(&str, &str)] = &[
    ("axum", "Axum"),
    ("actix-web", "Actix-web"),
    ("rocket", "Rocket"),
    ("warp", "Warp"),
    ("poem", "Poem"),
    ("salvo", "Salvo"),
    ("tide", "Tide"),
    ("rouille", "Rouille"),
    ("tower-http", "Tower HTTP"),
    ("tiny_http", "tiny_http"),
];

impl RustRuntimePlugin {
    fn detect_rust_web(root: &Path) -> Option<(String, Vec<String>, Option<String>)> {
        let cargo_path = root.join("Cargo.toml");
        let raw = std::fs::read_to_string(&cargo_path).ok()?;
        let mut signals = Vec::new();
        let mut frameworks = Vec::new();
        let mut version: Option<String> = None;

        for (crate_name, label) in RUST_WEB_CRATES {
            if has_cargo_dep(&raw, crate_name) {
                frameworks.push(*label);
                let ver = extract_cargo_dep_version(&raw, crate_name);
                if version.is_none() {
                    version = ver.clone();
                }
                signals.push(match ver {
                    Some(v) => format!("Cargo.toml: {crate_name}@{v}"),
                    None => format!("Cargo.toml: {crate_name}"),
                });
            }
        }

        if frameworks.is_empty() {
            return None;
        }
        let name = format!("Rust ({})", frameworks.join(" / "));
        Some((name, signals, version))
    }

    fn build_modules() -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "rust.http_routes".to_string(),
                name: "Rust Web Route Extraction".to_string(),
                description: "Extracts Axum .route()/.nest() and Actix-web/Rocket #[get/post/...] routes from *.rs"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "rust.auth_guards".to_string(),
                name: "Auth Extractor & Middleware Detection".to_string(),
                description: "Detects AuthUser, RequireAuth, JwtClaims, Session & auth middleware layers"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "rust.native_comments".to_string(),
                name: "Native Rust Comment Contracts".to_string(),
                description: "Extracts @http, @story (incl. end-of-function), @state & @case from ///, // and /* */"
                    .to_string(),
                enabled: true,
                stats: None,
            },
        ]
    }

    fn build_watch_config() -> RuntimeWatchConfig {
        RuntimeWatchConfig {
            watch_paths: vec!["src".to_string(), "crates".to_string(), "templates".to_string()],
            ignore_patterns: vec![
                "target".to_string(),
                ".git".to_string(),
                ".yanluo".to_string(),
                "node_modules".to_string(),
            ],
            extensions: vec![".rs".to_string(), ".toml".to_string(), ".html".to_string()],
            strategy_description:
                "Watches *.rs handlers & Cargo.toml and targets HTTP / API or Browser checks."
                    .to_string(),
        }
    }
}

impl RuntimePlugin for RustRuntimePlugin {
    fn id(&self) -> &'static str {
        "rust-web"
    }

    fn name(&self) -> &'static str {
        "Rust (Axum / Actix / Rocket)"
    }

    fn detect(&self, root: &Path, _pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        let (label, signals, version) = Self::detect_rust_web(root)?;
        Some(RuntimeInfo {
            id: self.id().to_string(),
            name: label,
            version,
            signals,
            modules: Self::build_modules(),
            watch: Some(Self::build_watch_config()),
            warning_rules: Vec::new(),
        })
    }

    fn default_info(&self, _pkg_json: Option<&serde_json::Value>) -> RuntimeInfo {
        RuntimeInfo {
            id: self.id().to_string(),
            name: self.name().to_string(),
            version: None,
            signals: vec!["Manually enabled (yanluo.config.json)".to_string()],
            modules: Self::build_modules(),
            watch: Some(Self::build_watch_config()),
            warning_rules: Vec::new(),
        }
    }

    fn extract_api_method_schemas(
        &self,
        _route: &str,
        _source: &str,
        _program: &Program<'_>,
        _opts: &RuntimeOptions,
    ) -> Vec<ApiMethodSchema> {
        Vec::new()
    }

    fn discover_project(&self, root: &Path, spec: &mut ProjectSpec, opts: &RuntimeOptions) {
        let scan_routes = opts.is_module_enabled("rust.http_routes");
        let detect_auth = opts.is_module_enabled("rust.auth_guards");
        let scan_comments = opts.is_module_enabled("rust.native_comments");

        let mut rs_files: Vec<(String, String)> = Vec::new();
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | "target" | "node_modules" | ".yanluo" | "tests" | "benches"
                )
            })
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("rs") {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(path) else {
                continue;
            };
            let rel = path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            rs_files.push((rel, src));
        }
        rs_files.sort_by(|a, b| a.0.cmp(&b.0));

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();
        let mut page_routes: BTreeMap<String, PageRoute> = BTreeMap::new();
        let mut route_hints = RouteHints::default();

        if scan_routes {
            for (rel, src) in &rs_files {
                extract_rust_routes(
                    rel,
                    src,
                    detect_auth,
                    &mut api_by_route,
                    &mut page_routes,
                    &mut route_hints,
                );
            }
        }

        for (_, api) in api_by_route {
            if !spec.api_routes.iter().any(|existing| existing.route == api.route) {
                spec.api_routes.push(api);
            }
        }
        for (_, page) in page_routes {
            if !spec.pages.iter().any(|existing| existing.route == page.route) {
                spec.pages.push(page);
            }
        }

        if scan_comments {
            for (rel, src) in &rs_files {
                extract_native_contracts_into_spec(
                    CommentLang::Rust,
                    rel,
                    src,
                    &route_hints,
                    spec,
                );
            }
        }
    }

    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, _opts: &RuntimeOptions) {
        let auth_count = spec.api_routes.iter().filter(|a| a.requires_auth).count();
        for m in &mut info.modules {
            match m.id.as_str() {
                "rust.http_routes" => {
                    m.stats = Some(format!(
                        "{} API routes, {} pages",
                        spec.api_routes.len(),
                        spec.pages.len()
                    ));
                }
                "rust.auth_guards" => {
                    m.stats = Some(format!("{auth_count} protected routes"));
                }
                "rust.native_comments" => {
                    m.stats = Some(format!(
                        "{} @http, {} @story, {} @state",
                        spec.http_contracts.len(),
                        spec.stories.len(),
                        spec.states.len()
                    ));
                }
                _ => {}
            }
        }
    }

    fn classify_watch_change(&self, rel_path: &str) -> Option<WatchImpact> {
        let low = rel_path.to_lowercase();
        if low.ends_with(".rs") {
            return Some(WatchImpact {
                rule: "Rust Web Handler".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Rust source changed → verify HTTP / API routes & stories".to_string(),
            });
        }
        if low.ends_with(".html") || low.starts_with("templates/") {
            return Some(WatchImpact {
                rule: "Rust HTML Template".to_string(),
                engine_filter: "browser".to_string(),
                reason: "Template changed → verify Browser E2E checks".to_string(),
            });
        }
        None
    }
}

fn has_cargo_dep(raw: &str, crate_name: &str) -> bool {
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix(crate_name) {
            let next = rest.chars().next();
            if matches!(next, Some(' ') | Some('=') | Some('.')) {
                return true;
            }
        }
    }
    false
}

fn extract_cargo_dep_version(raw: &str, crate_name: &str) -> Option<String> {
    for line in raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(crate_name) {
            if matches!(rest.chars().next(), Some(' ') | Some('=')) {
                if let Some(v) = extract_first_quoted(rest) {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn extract_rust_routes(
    rel: &str,
    src: &str,
    detect_auth: bool,
    api_by_route: &mut BTreeMap<String, ApiRouteSpec>,
    page_routes: &mut BTreeMap<String, PageRoute>,
    route_hints: &mut RouteHints,
) {
    let lines: Vec<&str> = src.lines().collect();
    let file_has_auth = detect_auth
        && (src.contains("AuthUser")
            || src.contains("RequireAuth")
            || src.contains("JwtClaims")
            || src.contains("Bearer")
            || src.contains("from_fn(require_auth")
            || src.contains("from_fn(auth"));

    // Map handler function names -> whether they return Html<...> or require auth
    let mut fn_is_html: BTreeMap<String, bool> = BTreeMap::new();
    let mut fn_is_auth: BTreeMap<String, bool> = BTreeMap::new();
    for line in &lines {
        let t = line.trim();
        if let Some(fn_pos) = t.find("fn ") {
            let after = t[fn_pos + 3..].trim_start();
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                if t.contains("Html<") || t.contains("Html(") || t.contains("Template") {
                    fn_is_html.insert(name.clone(), true);
                }
                if detect_auth
                    && (t.contains("AuthUser")
                        || t.contains("RequireAuth")
                        || t.contains("JwtClaims")
                        || t.contains("Session"))
                {
                    fn_is_auth.insert(name, true);
                }
            }
        }
    }

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") {
            continue;
        }

        // 1. Axum `.route("/path", get(handler).post(create_handler))`
        if let Some(rpos) = trimmed.find(".route(") {
            let after = &trimmed[rpos + 7..];
            if let Some(raw_route) = extract_first_quoted(after) {
                let route = normalize_rust_route(&raw_route);
                let mut method_handlers = extract_axum_method_handlers(after);
                if method_handlers.is_empty() {
                    method_handlers.push(("GET".to_string(), None));
                }
                for (method, handler_opt) in method_handlers {
                    let is_html = handler_opt
                        .as_deref()
                        .and_then(|h| fn_is_html.get(h))
                        .copied()
                        .unwrap_or(false);
                    let requires_auth = handler_opt
                        .as_deref()
                        .and_then(|h| fn_is_auth.get(h))
                        .copied()
                        .unwrap_or(false)
                        || (file_has_auth && route.starts_with("/api/") && !route.contains("/health"));
                    if let Some(h) = &handler_opt {
                        route_hints.add_handler(h, &route);
                    }
                    register_rust_route(
                        rel,
                        idx + 1,
                        &route,
                        &method,
                        handler_opt.as_deref(),
                        is_html,
                        requires_auth,
                        api_by_route,
                        page_routes,
                    );
                }
            }
        }

        // 2. Actix-web / Rocket attribute macros: `#[get("/path")]`, `#[post("/api/tasks")]`, etc.
        if let Some((method, raw_route)) = parse_rust_route_attr(trimmed) {
            let route = normalize_rust_route(&raw_route);
            let mut handler_name: Option<String> = None;
            let mut is_html = false;
            let mut requires_auth = false;
            for lookahead in &lines[(idx + 1)..(idx + 6).min(lines.len())] {
                let lt = lookahead.trim();
                if let Some(fp) = lt.find("fn ") {
                    let after = lt[fp + 3..].trim_start();
                    let name: String = after
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        is_html = fn_is_html.get(&name).copied().unwrap_or(false);
                        requires_auth = fn_is_auth.get(&name).copied().unwrap_or(false);
                        handler_name = Some(name);
                    }
                    break;
                }
            }
            if let Some(h) = &handler_name {
                route_hints.add_handler(h, &route);
            }
            register_rust_route(
                rel,
                idx + 1,
                &route,
                &method,
                handler_name.as_deref(),
                is_html,
                requires_auth,
                api_by_route,
                page_routes,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn register_rust_route(
    rel: &str,
    line: usize,
    route: &str,
    method: &str,
    handler_name: Option<&str>,
    is_html: bool,
    requires_auth: bool,
    api_by_route: &mut BTreeMap<String, ApiRouteSpec>,
    page_routes: &mut BTreeMap<String, PageRoute>,
) {
    let is_page = method == "GET" && (is_html || (!route.starts_with("/api/") && route != "/health" && route != "/healthz"));
    if is_page {
        let dyn_params = extract_rust_params(route).into_iter().map(|p| p.name).collect();
        page_routes.entry(route.to_string()).or_insert_with(|| PageRoute {
            route: route.to_string(),
            file_path: rel.to_string(),
            component_name: handler_name.map(str::to_string),
            imported_components: Vec::new(),
            dynamic_imports: Vec::new(),
            dynamic_params: dyn_params,
            is_async_rsc: false,
            is_client: false,
        });
    }

    if !is_page || route.starts_with("/api/") {
        let params = extract_rust_params(route);
        let entry = api_by_route.entry(route.to_string()).or_insert_with(|| ApiRouteSpec {
            route: route.to_string(),
            file_path: rel.to_string(),
            methods: Vec::new(),
            observed_statuses: Vec::new(),
            observed_error_codes: Vec::new(),
            observed_json_keys: Vec::new(),
            requires_auth,
            has_rate_limit: false,
            uses_validation: true,
            method_schemas: Vec::new(),
            location: SourceLocation {
                file: rel.to_string(),
                line,
                col: 1,
            },
        });
        entry.requires_auth |= requires_auth;
        if !entry.methods.iter().any(|m| m == method) {
            entry.methods.push(method.to_string());
            entry.method_schemas.push(ApiMethodSchema {
                method: method.to_string(),
                requires_auth,
                path_params: params,
                query_params: Vec::new(),
                body_fields: Vec::new(),
                responses: Vec::new(),
            });
        }
    }
}

fn extract_axum_method_handlers(after_route_open: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for (pat, verb) in [
        ("get(", "GET"),
        ("post(", "POST"),
        ("put(", "PUT"),
        ("patch(", "PATCH"),
        ("delete(", "DELETE"),
    ] {
        let mut search_from = 0usize;
        while let Some(rel_idx) = after_route_open[search_from..].find(pat) {
            let pos = search_from + rel_idx;
            let ok_before = pos == 0 || {
                let prev = after_route_open.as_bytes()[pos - 1];
                !prev.is_ascii_alphanumeric() && prev != b'_'
            };
            if ok_before {
                let arg = after_route_open[pos + pat.len()..].trim_start();
                let handler_raw: String = arg
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ':')
                    .collect();
                let handler = handler_raw
                    .rsplit("::")
                    .next()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                out.push((verb.to_string(), handler));
            }
            search_from = pos + pat.len();
        }
    }
    out
}

fn parse_rust_route_attr(trimmed: &str) -> Option<(String, String)> {
    if !trimmed.starts_with("#[") {
        return None;
    }
    let low = trimmed.to_lowercase();
    for (prefix, verb) in [
        ("#[get(", "GET"),
        ("#[post(", "POST"),
        ("#[put(", "PUT"),
        ("#[patch(", "PATCH"),
        ("#[delete(", "DELETE"),
        ("#[actix_web::get(", "GET"),
        ("#[actix_web::post(", "POST"),
        ("#[actix_web::put(", "PUT"),
        ("#[actix_web::patch(", "PATCH"),
        ("#[actix_web::delete(", "DELETE"),
        ("#[rocket::get(", "GET"),
        ("#[rocket::post(", "POST"),
        ("#[rocket::put(", "PUT"),
        ("#[rocket::patch(", "PATCH"),
        ("#[rocket::delete(", "DELETE"),
    ] {
        if low.starts_with(prefix) {
            let open = trimmed.find('(')?;
            let route = extract_first_quoted(&trimmed[open + 1..])?;
            return Some((verb.to_string(), route));
        }
    }
    None
}

fn normalize_rust_route(raw: &str) -> String {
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

fn extract_rust_params(route: &str) -> Vec<ApiParamSchema> {
    let mut params = Vec::new();
    for seg in route.split('/') {
        let name = if let Some(inner) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            inner
        } else if let Some(inner) = seg.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
            inner
        } else if let Some(inner) = seg.strip_prefix(':') {
            inner
        } else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let is_num = name.to_lowercase().ends_with("id");
        params.push(ApiParamSchema {
            name: name.to_string(),
            ty: if is_num { "number" } else { "string" }.to_string(),
            required: true,
            example: Some(if is_num { "1" } else { "sample" }.to_string()),
            source: "segment".to_string(),
        });
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze_project_with_runtime;

    #[test]
    fn detects_axum_project_and_extracts_routes_and_end_of_function_stories() {
        let tmp = std::env::temp_dir().join(format!("yanluo_rust_rt_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).unwrap();
        std::fs::write(
            tmp.join("Cargo.toml"),
            r#"[package]
name = "demo-axum"
version = "0.1.0"
edition = "2021"

[dependencies]
axum = "0.8"
tokio = "1"
"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("src/main.rs"),
            r#"use axum::{routing::{get, post, delete}, Router, response::Html};

pub fn app() -> Router {
    Router::new()
        .route("/tasks", get(tasks_page))
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/{id}", delete(delete_task))
}

async fn tasks_page() -> Html<&'static str> {
    Html("<h1 data-testid=\"tasks-heading\">Tasks</h1>")
    // @story Create and remove a task in Rust
    // @step expect visible "tasks-heading"
    // @step fill "task-input" = "Rust {{run_id}}"
    // @step submit
    // @cleanup api DELETE /api/tasks/{{taskId}} -> 204
}

/// @http GET /api/tasks within 1s
///   ok: status 200, fields { tasks }
async fn list_tasks() {}

/// @http POST /api/tasks within 1s
///   ok: status 201, body { "title": "Ship" }, fields { id }
async fn create_task(_user: AuthUser) {}

async fn delete_task(_user: AuthUser) {}
"#,
        )
        .unwrap();

        let spec = analyze_project_with_runtime(&tmp, &[], &RuntimeOptions::default()).unwrap();
        let rt = spec.runtime.as_ref().expect("rust runtime detected");
        assert_eq!(rt.id, "rust-web");
        assert!(spec.pages.iter().any(|p| p.route == "/tasks"));
        assert!(spec.api_routes.iter().any(|r| r.route == "/api/tasks" && r.methods.contains(&"POST".into())));
        assert!(spec.api_routes.iter().any(|r| r.route == "/api/tasks/{id}" && r.methods.contains(&"DELETE".into())));
        assert_eq!(spec.http_contracts.len(), 2);
        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
