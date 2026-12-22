use std::collections::BTreeMap;
use std::path::Path;

use oxc_ast::ast::Program;
use walkdir::WalkDir;

use yanluo_ir::{
    ApiMethodSchema, ApiParamSchema, ApiRouteSpec, PageRoute, ProjectSpec, RuntimeInfo,
    RuntimeModuleInfo, RuntimeWatchConfig, SourceLocation,
};

use super::{RuntimeOptions, RuntimePlugin, WatchImpact};
use crate::native_comments::{extract_native_contracts_into_spec, CommentLang, RouteHints};

/// Modular runtime plugin for Go HTTP services (`net/http`, Chi, Gin, Echo, Fiber)
/// with optional embedded SPA frontend (e.g. `web/`).
pub struct GoRuntimePlugin;

impl GoRuntimePlugin {
    fn detect_go(root: &Path) -> Option<(Vec<String>, Option<String>)> {
        let go_mod_path = root.join("go.mod");
        let raw = std::fs::read_to_string(&go_mod_path).ok()?;
        let mut signals = vec!["go.mod found".to_string()];
        let mut version: Option<String> = None;

        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("module ") {
                signals.push(format!("module {}", rest.trim()));
            } else if let Some(rest) = trimmed.strip_prefix("go ") {
                let ver = rest.trim().to_string();
                if !ver.is_empty() {
                    version = Some(ver.clone());
                    signals.push(format!("go {ver}"));
                }
            }
        }
        if root.join("web").join("package.json").exists() {
            signals.push("Embedded SPA detected (web/)".to_string());
        }
        Some((signals, version))
    }

    fn build_modules() -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "go.http_routes".to_string(),
                name: "Go HTTP Route Extraction".to_string(),
                description: "Extracts net/http HandleFunc/Handle & Chi/Gin/Echo/Fiber routes from *.go"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "go.auth_mux".to_string(),
                name: "Auth Middleware & Guard Detection".to_string(),
                description: "Detects protected sub-muxes (authed, protected, auth.Middleware)"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "go.web_spa".to_string(),
                name: "Embedded Web UI Discovery".to_string(),
                description: "Discovers embedded SPA entrypoints (web/, frontend/) for browser checks"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "go.native_comments".to_string(),
                name: "Native Go Contract Comments".to_string(),
                description: "Extracts @http, @state, @always and end-of-function @story from // and /* */ comments"
                    .to_string(),
                enabled: true,
                stats: None,
            },
        ]
    }

    fn build_watch_config() -> RuntimeWatchConfig {
        RuntimeWatchConfig {
            watch_paths: vec![
                "cmd".to_string(),
                "internal".to_string(),
                "pkg".to_string(),
                "web/src".to_string(),
            ],
            ignore_patterns: vec![
                "vendor".to_string(),
                "node_modules".to_string(),
                "dist".to_string(),
                ".git".to_string(),
                ".yanluo".to_string(),
            ],
            extensions: vec![
                ".go".to_string(),
                ".ts".to_string(),
                ".tsx".to_string(),
            ],
            strategy_description:
                "Watches *.go handlers and web/src/** and targets HTTP / API or Browser checks."
                    .to_string(),
        }
    }
}

impl RuntimePlugin for GoRuntimePlugin {
    fn id(&self) -> &'static str {
        "go-http"
    }

    fn name(&self) -> &'static str {
        "Go (HTTP / SPA)"
    }

    fn detect(&self, root: &Path, _pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        let (signals, version) = Self::detect_go(root)?;
        Some(RuntimeInfo {
            id: self.id().to_string(),
            name: self.name().to_string(),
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
        let scan_routes = opts.is_module_enabled("go.http_routes");
        let detect_auth = opts.is_module_enabled("go.auth_mux");
        let scan_spa = opts.is_module_enabled("go.web_spa");
        let scan_comments = opts.is_module_enabled("go.native_comments");

        let mut go_files: Vec<(String, String)> = Vec::new();
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | "vendor" | "node_modules" | "dist" | "target" | ".yanluo"
                )
            })
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !fname.ends_with(".go") || fname.ends_with("_test.go") {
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
            go_files.push((rel, src));
        }
        go_files.sort_by(|a, b| a.0.cmp(&b.0));

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();
        let mut page_routes: BTreeMap<String, PageRoute> = BTreeMap::new();
        let mut route_hints = RouteHints::default();

        if scan_routes {
            for (rel, src) in &go_files {
                if !src.contains("HandleFunc(")
                    && !src.contains(".GET(")
                    && !src.contains(".POST(")
                    && !src.contains(".PUT(")
                    && !src.contains(".PATCH(")
                    && !src.contains(".DELETE(")
                    && !src.contains(".Get(")
                    && !src.contains(".Post(")
                    && !src.contains(".Put(")
                    && !src.contains(".Patch(")
                    && !src.contains(".Delete(")
                {
                    continue;
                }
                extract_go_routes(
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

        // Discover embedded SPA entrypoints (e.g. web/index.html or web/src/App.tsx)
        if scan_spa && spec.pages.is_empty() {
            let spa_candidates = [
                ("web/src/App.tsx", "/"),
                ("web/index.html", "/"),
                ("frontend/src/App.tsx", "/"),
                ("frontend/index.html", "/"),
            ];
            for (rel_file, route) in spa_candidates {
                if root.join(rel_file).exists() {
                    spec.pages.push(PageRoute {
                        route: route.to_string(),
                        file_path: rel_file.to_string(),
                        component_name: Some("App".to_string()),
                        imported_components: Vec::new(),
                        dynamic_imports: Vec::new(),
                        dynamic_params: Vec::new(),
                        is_async_rsc: false,
                        is_client: true,
                    });
                    break;
                }
            }
        }

        if scan_comments {
            for (rel, src) in &go_files {
                extract_native_contracts_into_spec(
                    CommentLang::Go,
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
                "go.http_routes" => {
                    m.stats = Some(format!("{} API routes", spec.api_routes.len()));
                }
                "go.auth_mux" => {
                    m.stats = Some(format!("{auth_count} protected routes"));
                }
                "go.web_spa" => {
                    m.stats = Some(format!("{} web entrypoints", spec.pages.len()));
                }
                "go.native_comments" => {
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
        if low.ends_with(".go") {
            return Some(WatchImpact {
                rule: "Go Backend Handler".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Go source changed → verify HTTP / API routes".to_string(),
            });
        }
        if low.starts_with("web/") || low.starts_with("frontend/") {
            return Some(WatchImpact {
                rule: "Embedded Web UI".to_string(),
                engine_filter: "browser".to_string(),
                reason: "SPA frontend changed → run Browser checks".to_string(),
            });
        }
        None
    }
}

struct GoRouteCollector<'a> {
    api_by_route: &'a mut BTreeMap<String, ApiRouteSpec>,
    page_routes: &'a mut BTreeMap<String, PageRoute>,
    route_hints: &'a mut RouteHints,
}

struct GoRouteRegistration<'a> {
    rel_file: &'a str,
    line: usize,
    method: &'a str,
    route: &'a str,
    handler: Option<&'a str>,
    auth_required: bool,
}

fn extract_go_routes(
    rel_file: &str,
    src: &str,
    detect_auth: bool,
    api_by_route: &mut BTreeMap<String, ApiRouteSpec>,
    page_routes: &mut BTreeMap<String, PageRoute>,
    route_hints: &mut RouteHints,
) {
    // Detect sub-mux variables wrapped in auth middleware, e.g. `s.auth.Middleware(authed)`
    let mut authed_receivers: Vec<String> = vec!["authed".to_string(), "protected".to_string(), "authMux".to_string()];
    for line in src.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("auth") && low.contains("middleware(") {
            if let Some(idx) = low.find("middleware(") {
                let after = &line[idx + "middleware(".len()..];
                if let Some(end) = after.find(')') {
                    let var = after[..end].trim();
                    if !var.is_empty()
                        && var.chars().all(|c| c.is_alphanumeric() || c == '_')
                        && !authed_receivers.iter().any(|r| r == var)
                    {
                        authed_receivers.push(var.to_string());
                    }
                }
            }
        }
    }

    let mut collector = GoRouteCollector {
        api_by_route,
        page_routes,
        route_hints,
    };

    for (line_idx, raw_line) in src.lines().enumerate() {
        let line = raw_line.trim();
        if line.starts_with("//") {
            continue;
        }

        // Pattern 1: Go 1.22+ ServeMux: `mux.HandleFunc("GET /api/v1/health", handler)`
        if let Some((receiver, method, route, handler)) = parse_go_handlefunc(line) {
            let is_auth = detect_auth
                && authed_receivers
                    .iter()
                    .any(|r| receiver.eq_ignore_ascii_case(r) || receiver.ends_with(&format!(".{r}")));
            register_go_route(
                &mut collector,
                &GoRouteRegistration {
                    rel_file,
                    line: line_idx + 1,
                    method: &method,
                    route: &route,
                    handler: handler.as_deref(),
                    auth_required: is_auth,
                },
            );
            continue;
        }

        // Pattern 2: Chi / Gin / Echo / Fiber: `r.Get("/api/...", handler)` / `r.POST("/api/...", ...)`
        if let Some((receiver, method, route, handler)) = parse_go_router_method(line) {
            let is_auth = detect_auth
                && authed_receivers
                    .iter()
                    .any(|r| receiver.eq_ignore_ascii_case(r) || receiver.ends_with(&format!(".{r}")));
            register_go_route(
                &mut collector,
                &GoRouteRegistration {
                    rel_file,
                    line: line_idx + 1,
                    method: &method,
                    route: &route,
                    handler: handler.as_deref(),
                    auth_required: is_auth,
                },
            );
        }
    }
}

fn register_go_route(collector: &mut GoRouteCollector<'_>, reg: &GoRouteRegistration<'_>) {
    let normalized = normalize_go_route(reg.route);
    if let Some(h) = reg.handler {
        collector.route_hints.add_handler(h, &normalized);
    }
    let is_api = normalized == "/api"
        || normalized.starts_with("/api/")
        || normalized == "/health"
        || normalized == "/healthz"
        || normalized == "/readyz"
        || normalized == "/metrics"
        || reg.method != "GET";
    if is_api {
        insert_go_api_route(
            collector.api_by_route,
            reg.rel_file,
            reg.line,
            reg.method,
            &normalized,
            reg.auth_required,
        );
    } else {
        let dyn_params = extract_path_params(&normalized)
            .into_iter()
            .map(|p| p.name)
            .collect();
        collector
            .page_routes
            .entry(normalized.clone())
            .or_insert_with(|| PageRoute {
                route: normalized,
                file_path: reg.rel_file.to_string(),
                component_name: reg.handler.map(str::to_string),
                imported_components: Vec::new(),
                dynamic_imports: Vec::new(),
                dynamic_params: dyn_params,
                is_async_rsc: false,
                is_client: false,
            });
    }
}

fn parse_go_handlefunc(line: &str) -> Option<(String, String, String, Option<String>)> {
    let call_idx = line.find(".HandleFunc(")?;
    let receiver = line[..call_idx].trim().to_string();
    let args = &line[call_idx + ".HandleFunc(".len()..];
    let (first_str, after_str) = extract_quoted_with_rest(args)?;
    let handler = extract_go_handler_arg(after_str);
    let mut parts = first_str.split_whitespace();
    let first = parts.next()?;
    if let Some(second) = parts.next() {
        let method = first.to_uppercase();
        if matches!(
            method.as_str(),
            "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS"
        ) && second.starts_with('/')
        {
            return Some((receiver, method, second.to_string(), handler));
        }
    } else if first.starts_with('/') {
        return Some((receiver, "GET".to_string(), first.to_string(), handler));
    }
    None
}

fn parse_go_router_method(line: &str) -> Option<(String, String, String, Option<String>)> {
    let methods = [
        (".GET(", "GET"),
        (".Get(", "GET"),
        (".POST(", "POST"),
        (".Post(", "POST"),
        (".PUT(", "PUT"),
        (".Put(", "PUT"),
        (".PATCH(", "PATCH"),
        (".Patch(", "PATCH"),
        (".DELETE(", "DELETE"),
        (".Delete(", "DELETE"),
    ];
    for (needle, method) in methods {
        if let Some(idx) = line.find(needle) {
            let receiver = line[..idx].trim().to_string();
            let args = &line[idx + needle.len()..];
            if let Some((route, after_str)) = extract_quoted_with_rest(args) {
                if route.starts_with('/') {
                    let handler = extract_go_handler_arg(after_str);
                    return Some((receiver, method.to_string(), route, handler));
                }
            }
        }
    }
    None
}

fn extract_quoted_with_rest(s: &str) -> Option<(String, &str)> {
    let trimmed = s.trim_start();
    let quote = trimmed.chars().next()?;
    if quote != '"' && quote != '`' {
        return None;
    }
    let rest = &trimmed[1..];
    let end = rest.find(quote)?;
    Some((rest[..end].to_string(), &rest[end + 1..]))
}

fn extract_go_handler_arg(after_first_arg: &str) -> Option<String> {
    let comma = after_first_arg.find(',')?;
    let rest = after_first_arg[comma + 1..].trim();
    if rest.starts_with("func(") || rest.starts_with("func ") {
        return None;
    }
    // Take the final comma-separated argument (handles middleware chains like `r.GET("/tasks", authMw, h.ListTasks)`)
    let end = rest.rfind(')').unwrap_or(rest.len());
    let arg_slice = rest[..end].trim();
    let last_arg = arg_slice.rsplit(',').next()?.trim();
    // Unwrap simple wrapper call like `withAuth(handleTasks)`
    let unwrapped = if let Some(open) = last_arg.rfind('(') {
        let inner = last_arg[open + 1..].trim_end_matches(')').trim();
        if !inner.is_empty() { inner } else { last_arg }
    } else {
        last_arg
    };
    let ident = unwrapped.rsplit('.').next()?.trim();
    let clean: String = ident
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if clean.is_empty() { None } else { Some(clean) }
}

fn insert_go_api_route(
    api_by_route: &mut BTreeMap<String, ApiRouteSpec>,
    rel_file: &str,
    line: usize,
    method: &str,
    route: &str,
    auth_required: bool,
) {
    let normalized = normalize_go_route(route);
    let path_params = extract_path_params(&normalized);

    let entry = api_by_route
        .entry(normalized.clone())
        .or_insert_with(|| ApiRouteSpec {
            route: normalized.clone(),
            file_path: rel_file.to_string(),
            methods: Vec::new(),
            observed_statuses: Vec::new(),
            observed_error_codes: Vec::new(),
            observed_json_keys: Vec::new(),
            requires_auth: auth_required,
            has_rate_limit: false,
            uses_validation: true,
            method_schemas: Vec::new(),
            location: SourceLocation {
                file: rel_file.to_string(),
                line,
                col: 1,
            },
        });

    if auth_required {
        entry.requires_auth = true;
    }
    if !entry.methods.iter().any(|m| m == method) {
        entry.methods.push(method.to_string());
    }
    if !entry.method_schemas.iter().any(|ms| ms.method == method) {
        entry.method_schemas.push(ApiMethodSchema {
            method: method.to_string(),
            requires_auth: auth_required,
            path_params,
            query_params: Vec::new(),
            body_fields: Vec::new(),
            responses: Vec::new(),
        });
    }
}

fn normalize_go_route(route: &str) -> String {
    let mut segs = Vec::new();
    for seg in route.split('/') {
        if seg.is_empty() {
            continue;
        }
        if let Some(inner) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            let clean = inner.trim_end_matches("...");
            segs.push(format!("[{clean}]"));
        } else if let Some(inner) = seg.strip_prefix(':') {
            segs.push(format!("[{inner}]"));
        } else {
            segs.push(seg.to_string());
        }
    }
    format!("/{}", segs.join("/"))
}

fn extract_path_params(route: &str) -> Vec<ApiParamSchema> {
    let mut out = Vec::new();
    for seg in route.split('/') {
        if let Some(name) = seg.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            out.push(ApiParamSchema {
                name: name.to_string(),
                ty: "string".to_string(),
                required: true,
                example: None,
                source: "segment".to_string(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_go_mod_and_extracts_servemux_routes_and_auth() {
        let tmp = std::env::temp_dir().join(format!("yanluo_go_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("internal/api")).unwrap();
        std::fs::create_dir_all(tmp.join("web/src")).unwrap();
        std::fs::write(
            tmp.join("go.mod"),
            "module github.com/example/demo\n\ngo 1.25\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("internal/api/server.go"),
            r#"package api
func (s *Server) routes() {
    s.mux.HandleFunc("GET /api/v1/health", s.handleHealth)
    authed := http.NewServeMux()
    authed.HandleFunc("GET /api/v1/projects", s.handleListProjects)
    authed.HandleFunc("POST /api/v1/projects/{projectId}/secrets", s.handleUpsertSecret)
    s.mux.Handle("/api/v1/", s.auth.Middleware(authed))
}
"#,
        )
        .unwrap();
        std::fs::write(tmp.join("web/src/App.tsx"), "export default function App() { return null; }").unwrap();

        let plugin = GoRuntimePlugin;
        let info = plugin.detect(&tmp, None).expect("Go should be detected");
        assert_eq!(info.id, "go-http");
        assert_eq!(info.version.as_deref(), Some("1.25"));

        let mut spec = ProjectSpec {
            project_name: "demo".into(),
            root_dir: tmp.to_string_lossy().into(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            stylesheets: vec![],
            env_vars: vec![],
            stories: vec![],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
        };
        plugin.discover_project(&tmp, &mut spec, &RuntimeOptions::default());

        assert_eq!(spec.api_routes.len(), 3);
        let health = spec.api_routes.iter().find(|r| r.route == "/api/v1/health").unwrap();
        assert!(!health.requires_auth);
        let secrets = spec
            .api_routes
            .iter()
            .find(|r| r.route == "/api/v1/projects/[projectId]/secrets")
            .unwrap();
        assert!(secrets.requires_auth);
        assert_eq!(secrets.methods, vec!["POST"]);
        assert_eq!(spec.pages.len(), 1);
        assert_eq!(spec.pages[0].route, "/");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extracts_go_native_comments_and_end_of_function_stories_across_files() {
        let tmp = std::env::temp_dir().join(format!("yanluo_go_native_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("go.mod"), "module example.com/tasks\n\ngo 1.24\n").unwrap();
        std::fs::write(
            tmp.join("main.go"),
            r#"package main
import "net/http"
func main() {
    mux := http.NewServeMux()
    mux.HandleFunc("GET /tasks", HandleTasksPage)
    mux.HandleFunc("GET /api/health", HandleHealth)
    mux.HandleFunc("POST /api/tasks", HandleCreateTask)
}
"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("handlers.go"),
            r#"package main
import "net/http"

// @state TaskWorkflow
// @always status == "done" => title != ""
type TaskWorkflow struct{}

func HandleTasksPage(w http.ResponseWriter, r *http.Request) {
    w.Write([]byte("<h1>Tasks</h1>"))
    // @story Create a task from Go page
    // @step expect visible "tasks-heading"
    // @cleanup api DELETE /api/tasks/{{run_id}} -> 204
}

// @http GET /api/health within 1s
//   ok: status 200, fields { status }
func HandleHealth(w http.ResponseWriter, r *http.Request) {}
"#,
        )
        .unwrap();

        let plugin = GoRuntimePlugin;
        let mut spec = ProjectSpec {
            project_name: "tasks".into(),
            root_dir: tmp.to_string_lossy().into(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            stylesheets: vec![],
            env_vars: vec![],
            stories: vec![],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
        };
        plugin.discover_project(&tmp, &mut spec, &RuntimeOptions::default());

        assert!(spec.pages.iter().any(|p| p.route == "/tasks"));
        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");
        assert_eq!(spec.stories[0].target_kind, "page");
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.states.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn handles_multibyte_utf8_in_auth_middleware_detection() {
        let src = r#"package api
func (s *Server) routes() {
    // İstanbul İ prefix before middleware must not panic
    secureMux := http.NewServeMux()
    secureMux.HandleFunc("GET /api/v1/secret", s.handleSecret)
    s.mux.Handle("/api/v1/İ", s.auth.Middleware(secureMux))
}
"#;
        let mut api_by_route = BTreeMap::new();
        let mut page_routes = BTreeMap::new();
        let mut hints = RouteHints::default();
        extract_go_routes(
            "server.go",
            src,
            true,
            &mut api_by_route,
            &mut page_routes,
            &mut hints,
        );
        let secret = api_by_route
            .get("/api/v1/secret")
            .expect("/api/v1/secret extracted");
        assert!(secret.requires_auth);
    }
}
