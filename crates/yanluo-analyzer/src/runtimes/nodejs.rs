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

/// Modular runtime plugin for Node.js web & API servers (Express, Fastify, Hono, Koa, Elysia, NestJS, node:http).
/// Supports both plain JavaScript (`.js`, `.mjs`, `.cjs`) and TypeScript (`.ts`, `.tsx`),
/// extracting routes and native `//` / `/* */` / `/** */` contracts (including `@story` at the end of handlers).
pub struct NodeJsRuntimePlugin;

const NODE_SERVER_DEPS: &[(&str, &str)] = &[
    ("express", "Express"),
    ("fastify", "Fastify"),
    ("hono", "Hono"),
    ("koa", "Koa"),
    ("elysia", "Elysia"),
    ("@nestjs/core", "NestJS"),
];

impl NodeJsRuntimePlugin {
    fn detect_nodejs(
        root: &Path,
        pkg_json: Option<&serde_json::Value>,
    ) -> Option<(String, Vec<String>, Option<String>)> {
        let pkg = pkg_json?;
        // Never steal Next.js projects from NextJsRuntimePlugin
        if has_pkg_dep(pkg, "next").is_some() {
            return None;
        }

        let mut signals = Vec::new();
        let mut frameworks = Vec::new();
        let mut version: Option<String> = None;

        for (dep, label) in NODE_SERVER_DEPS {
            if let Some(ver) = has_pkg_dep(pkg, dep) {
                frameworks.push(*label);
                if version.is_none() {
                    version = Some(ver.trim_start_matches(&['^', '~', '>', '=', ' '][..]).to_string());
                }
                signals.push(format!("package.json: {dep}@{ver}"));
            }
        }

        // Also detect plain `node:http` / `http.createServer` Node.js server projects (without React/Next)
        if frameworks.is_empty() && has_pkg_dep(pkg, "react").is_none() {
            let server_candidates = [
                "server.mjs",
                "server.js",
                "server.ts",
                "src/server.mjs",
                "src/server.js",
                "src/server.ts",
                "app.mjs",
                "app.js",
                "src/app.js",
                "src/index.mjs",
            ];
            for cand in server_candidates {
                let p = root.join(cand);
                if let Ok(src) = std::fs::read_to_string(&p) {
                    if src.contains("createServer")
                        || src.contains("node:http")
                        || src.contains(".listen(")
                    {
                        frameworks.push("node:http");
                        signals.push(format!("Node.js HTTP server detected ({cand})"));
                        break;
                    }
                }
            }
        }

        if frameworks.is_empty() {
            return None;
        }
        let label = format!("Node.js ({})", frameworks.join(" / "));
        Some((label, signals, version))
    }

    fn build_modules() -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "nodejs.http_routes".to_string(),
                name: "Node.js Route Extraction".to_string(),
                description: "Extracts Express/Fastify/Hono/Koa/NestJS/node:http routes from *.js, *.mjs & *.ts"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "nodejs.auth_middleware".to_string(),
                name: "Middleware Auth Detection".to_string(),
                description: "Detects requireAuth, authenticate, passport, jwt & bearer guard middleware"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "nodejs.native_comments".to_string(),
                name: "Native JS/TS Comment Contracts".to_string(),
                description: "Extracts @http, @story (incl. end-of-function), @state & @case from // and /* */"
                    .to_string(),
                enabled: true,
                stats: None,
            },
        ]
    }

    fn build_watch_config() -> RuntimeWatchConfig {
        RuntimeWatchConfig {
            watch_paths: vec![
                "src".to_string(),
                "routes".to_string(),
                "views".to_string(),
                "server.mjs".to_string(),
                "server.js".to_string(),
            ],
            ignore_patterns: vec![
                "node_modules".to_string(),
                "dist".to_string(),
                "build".to_string(),
                ".git".to_string(),
                ".yanluo".to_string(),
            ],
            extensions: vec![
                ".js".to_string(),
                ".mjs".to_string(),
                ".cjs".to_string(),
                ".ts".to_string(),
                ".tsx".to_string(),
            ],
            strategy_description:
                "Watches Node.js routes/handlers (*.js, *.mjs, *.ts) and targets HTTP / API or Browser checks."
                    .to_string(),
        }
    }
}

impl RuntimePlugin for NodeJsRuntimePlugin {
    fn id(&self) -> &'static str {
        "nodejs"
    }

    fn name(&self) -> &'static str {
        "Node.js (Express / Fastify / Hono)"
    }

    fn detect(&self, root: &Path, pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        let (label, signals, version) = Self::detect_nodejs(root, pkg_json)?;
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
        let scan_routes = opts.is_module_enabled("nodejs.http_routes");
        let detect_auth = opts.is_module_enabled("nodejs.auth_middleware");
        let scan_comments = opts.is_module_enabled("nodejs.native_comments");

        let mut js_files: Vec<(String, String)> = Vec::new();
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | "node_modules" | "dist" | "build" | "coverage" | ".yanluo" | "tests" | "__tests__"
                )
            })
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let is_js_ts = fname.ends_with(".js")
                || fname.ends_with(".mjs")
                || fname.ends_with(".cjs")
                || fname.ends_with(".ts")
                || fname.ends_with(".tsx");
            if !is_js_ts
                || fname.ends_with(".d.ts")
                || fname.ends_with(".test.js")
                || fname.ends_with(".test.ts")
                || fname.ends_with(".spec.js")
                || fname.ends_with(".spec.ts")
                || fname.contains(".config.")
            {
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
            js_files.push((rel, src));
        }
        js_files.sort_by(|a, b| a.0.cmp(&b.0));

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();
        let mut page_routes: BTreeMap<String, PageRoute> = BTreeMap::new();
        let mut route_hints = RouteHints::default();

        if scan_routes {
            for (rel, src) in &js_files {
                extract_nodejs_routes(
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
            for (rel, src) in &js_files {
                extract_native_contracts_into_spec(
                    CommentLang::JsTs,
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
                "nodejs.http_routes" => {
                    m.stats = Some(format!(
                        "{} API routes, {} pages",
                        spec.api_routes.len(),
                        spec.pages.len()
                    ));
                }
                "nodejs.auth_middleware" => {
                    m.stats = Some(format!("{auth_count} protected routes"));
                }
                "nodejs.native_comments" => {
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
        if low.ends_with(".js") || low.ends_with(".mjs") || low.ends_with(".ts") {
            return Some(WatchImpact {
                rule: "Node.js Handler".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Node.js source changed → verify HTTP / API routes & stories".to_string(),
            });
        }
        if low.ends_with(".html") || low.ends_with(".ejs") || low.ends_with(".hbs") {
            return Some(WatchImpact {
                rule: "Node.js View Template".to_string(),
                engine_filter: "browser".to_string(),
                reason: "Template changed → verify Browser E2E checks".to_string(),
            });
        }
        None
    }
}

fn has_pkg_dep<'a>(pkg: &'a serde_json::Value, name: &str) -> Option<&'a str> {
    pkg.get("dependencies")
        .and_then(|d| d.get(name))
        .and_then(|v| v.as_str())
        .or_else(|| {
            pkg.get("devDependencies")
                .and_then(|d| d.get(name))
                .and_then(|v| v.as_str())
        })
}

fn extract_nodejs_routes(
    rel: &str,
    src: &str,
    detect_auth: bool,
    api_by_route: &mut BTreeMap<String, ApiRouteSpec>,
    page_routes: &mut BTreeMap<String, PageRoute>,
    route_hints: &mut RouteHints,
) {
    let lines: Vec<&str> = src.lines().collect();
    let mut nest_prefix = String::new();
    let mut has_pending_controller = false;
    let mut brace_depth = 0i32;
    let mut controller_close_depth: Option<i32> = None;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            continue;
        }

        // NestJS `@Controller('/api/tasks')` or `@Controller()`
        if trimmed.starts_with("@Controller(") {
            nest_prefix = extract_first_quoted(trimmed)
                .map(|p| normalize_node_route(&p))
                .unwrap_or_default();
            has_pending_controller = true;
            controller_close_depth = None;
            continue;
        }

        // Track class boundaries so `nest_prefix` resets per controller class
        if is_ts_class_decl(trimmed) {
            if has_pending_controller {
                has_pending_controller = false;
                controller_close_depth = Some(brace_depth);
            } else {
                nest_prefix.clear();
                controller_close_depth = None;
            }
        }

        // NestJS `@Get('/...')`, `@Post('/...')`, etc.
        if let Some((method, sub_path)) = parse_nestjs_decorator(trimmed) {
            let full = join_prefix(&nest_prefix, &sub_path);
            let look_start = idx.saturating_sub(4);
            let look_end = (idx + 5).min(lines.len() - 1);
            let requires_auth = detect_auth
                && lines[look_start..=look_end]
                    .iter()
                    .any(|l| l.contains("UseGuards") || l.contains("AuthGuard"));
            let handler_name = find_nestjs_handler_name(&lines, idx);
            if let Some(h) = &handler_name {
                route_hints.add_handler(h, &full);
            }
            register_node_route(
                rel,
                idx + 1,
                &full,
                &method,
                handler_name.as_deref(),
                false,
                requires_auth,
                api_by_route,
                page_routes,
            );
            continue;
        }

        // Express / Fastify / Hono / Koa: `app.get("/tasks", ...)` / `router.post("/api/tasks", requireAuth, createTask)`
        if let Some((method, raw_route, handler_name, line_auth)) = parse_node_route_call(trimmed) {
            let route = normalize_node_route(&raw_route);
            let look_end = (idx + 10).min(lines.len());
            let snippet = lines[idx..look_end].join("\n");
            let is_html = snippet.contains("res.render(")
                || snippet.contains("text/html")
                || snippet.contains("c.html(")
                || snippet.contains("reply.type(\"text/html")
                || snippet.contains("sendFile(");
            let requires_auth = detect_auth
                && (line_auth
                    || (route.starts_with("/api/")
                        && (snippet.contains("requireAuth")
                            || snippet.contains("req.user")
                            || snippet.contains("401"))));
            if let Some(h) = &handler_name {
                route_hints.add_handler(h, &route);
            }
            register_node_route(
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

        // Update brace depth (ignoring strings/comments) to detect when the current controller class closes
        let (opens, closes) = count_unquoted_js_braces(trimmed);
        brace_depth += opens;
        if closes > 0 {
            brace_depth = (brace_depth - closes).max(0);
            if let Some(target_depth) = controller_close_depth {
                if brace_depth <= target_depth {
                    nest_prefix.clear();
                    controller_close_depth = None;
                }
            }
        }
    }
}

fn count_unquoted_js_braces(line: &str) -> (i32, i32) {
    let bytes = line.as_bytes();
    let mut opens = 0i32;
    let mut closes = 0i32;
    let mut in_quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            break;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            in_quote = Some(b);
        } else if b == b'{' {
            opens += 1;
        } else if b == b'}' {
            closes += 1;
        }
        i += 1;
    }
    (opens, closes)
}

fn is_ts_class_decl(trimmed: &str) -> bool {
    let mut s = trimmed;
    loop {
        let next = s
            .strip_prefix("export ")
            .or_else(|| s.strip_prefix("default "))
            .or_else(|| s.strip_prefix("abstract "))
            .map(str::trim_start);
        match next {
            Some(rest) => s = rest,
            None => break,
        }
    }
    s.starts_with("class ")
}

fn find_nestjs_handler_name(lines: &[&str], decorator_idx: usize) -> Option<String> {
    let mut paren_depth = 0i32;
    let mut in_decorator = false;
    for line in lines
        .iter()
        .take(std::cmp::min(lines.len(), decorator_idx + 12))
        .skip(decorator_idx + 1)
    {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') {
            continue;
        }
        if in_decorator {
            for ch in t.chars() {
                match ch {
                    '(' => paren_depth += 1,
                    ')' => paren_depth -= 1,
                    _ => {}
                }
            }
            if paren_depth <= 0 {
                in_decorator = false;
                paren_depth = 0;
            }
            continue;
        }
        if t.starts_with('@') {
            for ch in t.chars() {
                match ch {
                    '(' => paren_depth += 1,
                    ')' => paren_depth -= 1,
                    _ => {}
                }
            }
            if paren_depth > 0 {
                in_decorator = true;
            } else {
                paren_depth = 0;
            }
            continue;
        }
        return extract_ts_method_name(t);
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn register_node_route(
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
        let dyn_params = extract_node_params(route).into_iter().map(|p| p.name).collect();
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
        let params = extract_node_params(route);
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

fn parse_node_route_call(trimmed: &str) -> Option<(String, String, Option<String>, bool)> {
    let receivers = ["app.", "router.", "fastify.", "server.", "hono.", "api."];
    if !receivers.iter().any(|r| trimmed.contains(r)) {
        return None;
    }
    for (pat, method) in [
        (".get(", "GET"),
        (".post(", "POST"),
        (".put(", "PUT"),
        (".patch(", "PATCH"),
        (".delete(", "DELETE"),
    ] {
        if let Some(pos) = trimmed.find(pat) {
            let after = &trimmed[pos + pat.len()..];
            let route = extract_first_quoted(after)?;
            if !route.starts_with('/') {
                continue;
            }
            let low = after.to_lowercase();
            let line_auth = low.contains("requireauth")
                || low.contains("authenticate")
                || low.contains("authmiddleware")
                || low.contains("passport.")
                || low.contains("verifyjwt");
            // Try to extract trailing named handler identifier (`app.get("/tasks", requireAuth, tasksPage)`)
            let handler = extract_named_handler_arg(after);
            return Some((method.to_string(), route, handler, line_auth));
        }
    }
    None
}

fn extract_named_handler_arg(after_open: &str) -> Option<String> {
    if after_open.contains("=>") || after_open.contains("function") {
        return None;
    }
    let before_close = after_open.split(')').next()?;
    let last_arg = before_close.rsplit(',').next()?.trim();
    if !last_arg.is_empty()
        && last_arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    {
        Some(last_arg.to_string())
    } else {
        None
    }
}

fn parse_nestjs_decorator(trimmed: &str) -> Option<(String, String)> {
    for (prefix, verb) in [
        ("@Get(", "GET"),
        ("@Post(", "POST"),
        ("@Put(", "PUT"),
        ("@Patch(", "PATCH"),
        ("@Delete(", "DELETE"),
    ] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let path = extract_first_quoted(rest).unwrap_or_default();
            return Some((verb.to_string(), path));
        }
    }
    None
}

fn extract_ts_method_name(trimmed: &str) -> Option<String> {
    let mut cleaned = trimmed;
    loop {
        let next = cleaned
            .strip_prefix("public ")
            .or_else(|| cleaned.strip_prefix("private "))
            .or_else(|| cleaned.strip_prefix("protected "))
            .or_else(|| cleaned.strip_prefix("async "))
            .or_else(|| cleaned.strip_prefix("static "))
            .map(str::trim_start);
        match next {
            Some(s) => cleaned = s,
            None => break,
        }
    }
    if cleaned.starts_with('@') {
        return None;
    }
    let name: String = cleaned
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() { None } else { Some(name) }
}

fn join_prefix(prefix: &str, sub: &str) -> String {
    if prefix.is_empty() {
        normalize_node_route(sub)
    } else if sub.is_empty() || sub == "/" {
        normalize_node_route(prefix)
    } else {
        normalize_node_route(&format!("{}/{}", prefix.trim_end_matches('/'), sub.trim_start_matches('/')))
    }
}

fn normalize_node_route(raw: &str) -> String {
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

fn extract_node_params(route: &str) -> Vec<ApiParamSchema> {
    let mut params = Vec::new();
    for seg in route.split('/') {
        let name = if let Some(inner) = seg.strip_prefix(':') {
            inner
        } else if let Some(inner) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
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
    fn detects_express_nodejs_app_with_end_of_function_stories_and_http_contracts() {
        let tmp = std::env::temp_dir().join(format!("yanluo_node_rt_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).unwrap();
        std::fs::write(
            tmp.join("package.json"),
            r#"{"name":"demo-node","type":"module","dependencies":{"express":"^5.0.0"}}"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("src/server.mjs"),
            r#"import express from "express";
const app = express();

app.get("/tasks", (req, res) => {
  res.type("text/html").send('<h1 data-testid="tasks-title">Tasks</h1>');
  // @story Browse tasks in Express
  // @step expect visible "tasks-title"
});

// @http GET /api/tasks within 1s
//   ok: status 200, fields { tasks }
app.get("/api/tasks", (req, res) => {
  res.json({ tasks: [] });
});

app.post("/api/tasks", requireAuth, createTask);

// @http POST /api/tasks within 1s
//   ok: status 201, body { "title": "Ship" }, fields { id }
function createTask(req, res) {
  res.status(201).json({ id: "t_1" });
}
"#,
        )
        .unwrap();

        let spec = analyze_project_with_runtime(&tmp, &[], &RuntimeOptions::default()).unwrap();
        let rt = spec.runtime.as_ref().expect("nodejs runtime detected");
        assert_eq!(rt.id, "nodejs");
        assert!(spec.pages.iter().any(|p| p.route == "/tasks"));
        assert!(spec.api_routes.iter().any(|r| r.route == "/api/tasks" && r.methods.contains(&"POST".into()) && r.requires_auth));
        assert_eq!(spec.http_contracts.len(), 2);
        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn nestjs_resets_controller_prefix_and_skips_stacked_decorators() {
        let src = r#"
@Controller('/api/tasks')
export class TasksController {
  @Get(':id')
  @UseGuards(JwtAuthGuard)
  @HttpCode(200)
  public async findOneTask() {
    return {};
  }
}

@Controller()
export class HealthController {
  @Get('/health')
  checkHealth() {
    return { ok: true };
  }
}
"#;
        let mut api_by_route = BTreeMap::new();
        let mut page_routes = BTreeMap::new();
        let mut hints = RouteHints::default();
        extract_nodejs_routes(
            "src/controllers.ts",
            src,
            true,
            &mut api_by_route,
            &mut page_routes,
            &mut hints,
        );

        let task_route = api_by_route
            .get("/api/tasks/:id")
            .expect("/api/tasks/:id extracted");
        assert!(task_route.requires_auth);
        assert_eq!(
            hints.by_handler.get("findOneTask").map(String::as_str),
            Some("/api/tasks/:id"),
            "stacked decorators must be skipped to find handler name `findOneTask`"
        );

        assert!(
            api_by_route.contains_key("/health"),
            "second @Controller() must reset nest_prefix so /health is NOT /api/tasks/health; got {:?}",
            api_by_route.keys().collect::<Vec<_>>()
        );
        assert!(!api_by_route.contains_key("/api/tasks/health"));
    }
}
