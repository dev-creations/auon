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

/// Modular runtime plugin for PHP Laravel.
/// - Auto-detection via `artisan` + `composer.json` (`laravel/framework`)
/// - Extracts `Route::get/post/put/patch/delete/apiResource/resource` from `routes/api.php` & `routes/web.php`
/// - Detects auth middleware (`auth`, `auth:sanctum`, `auth:api`) and `{param}` segments
pub struct LaravelRuntimePlugin;

impl LaravelRuntimePlugin {
    fn detect_laravel(root: &Path) -> Option<(Vec<String>, Option<String>)> {
        let mut signals = Vec::new();
        let mut version: Option<String> = None;
        let has_artisan = root.join("artisan").exists();
        if has_artisan {
            signals.push("artisan CLI found".to_string());
        }

        let mut has_composer_php_web = false;
        if let Ok(raw) = std::fs::read_to_string(root.join("composer.json")) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(req) = json.get("require").and_then(|r| r.as_object()) {
                    for pkg in [
                        "laravel/framework",
                        "symfony/framework-bundle",
                        "slim/slim",
                    ] {
                        if let Some(ver) = req.get(pkg).and_then(|v| v.as_str()) {
                            has_composer_php_web = true;
                            if version.is_none() {
                                version = Some(
                                    ver.trim_start_matches(&['^', '~', '>', '=', ' '][..])
                                        .to_string(),
                                );
                            }
                            signals.push(format!("composer.json: {pkg}@{ver}"));
                        }
                    }
                }
            }
        }

        if has_composer_php_web || (has_artisan && root.join("routes").exists()) {
            Some((signals, version))
        } else {
            None
        }
    }

    fn build_modules() -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "laravel.api_routes".to_string(),
                name: "Laravel API Routes (routes/api.php)".to_string(),
                description: "Extracts Route::get/post/put/patch/delete & apiResource including /api prefix"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "laravel.web_routes".to_string(),
                name: "Laravel Web Routes (routes/web.php)".to_string(),
                description: "Extracts Blade/Inertia pages from routes/web.php for browser & story tests"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "laravel.middleware_auth".to_string(),
                name: "Sanctum / Auth Middleware Detection".to_string(),
                description: "Detects ->middleware('auth...'), auth:sanctum & auth:api protection boundaries"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "laravel.native_comments".to_string(),
                name: "Native PHP Contract Comments".to_string(),
                description: "Extracts @http, @state, @always and end-of-function @story from /** */, // and # comments"
                    .to_string(),
                enabled: true,
                stats: None,
            },
        ]
    }

    fn build_watch_config() -> RuntimeWatchConfig {
        RuntimeWatchConfig {
            watch_paths: vec![
                "routes".to_string(),
                "app/Http".to_string(),
                "resources/views".to_string(),
                "resources/js".to_string(),
            ],
            ignore_patterns: vec![
                "vendor".to_string(),
                "storage".to_string(),
                "bootstrap/cache".to_string(),
                "node_modules".to_string(),
                ".git".to_string(),
                ".yanluo".to_string(),
            ],
            extensions: vec![
                ".php".to_string(),
                ".blade.php".to_string(),
                ".ts".to_string(),
                ".tsx".to_string(),
                ".vue".to_string(),
            ],
            strategy_description:
                "Watches routes/*.php, app/Http/** & resources/views/** and targets HTTP / API or Browser E2E."
                    .to_string(),
        }
    }
}

impl RuntimePlugin for LaravelRuntimePlugin {
    fn id(&self) -> &'static str {
        "php-laravel"
    }

    fn name(&self) -> &'static str {
        "PHP (Laravel)"
    }

    fn detect(&self, root: &Path, _pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        let (signals, version) = Self::detect_laravel(root)?;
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
        let scan_api = opts.is_module_enabled("laravel.api_routes");
        let scan_web = opts.is_module_enabled("laravel.web_routes");
        let detect_auth = opts.is_module_enabled("laravel.middleware_auth");
        let scan_comments = opts.is_module_enabled("laravel.native_comments");

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();
        let mut route_hints = RouteHints::default();

        if scan_api {
            let api_file = root.join("routes").join("api.php");
            if let Ok(src) = std::fs::read_to_string(&api_file) {
                let rel = "routes/api.php".to_string();
                let mut brace_depth = 0i32;
                let mut auth_group_depths: Vec<(bool, i32)> = Vec::new();
                let mut pending_auth_middleware = false;
                for (line_idx, line) in src.lines().enumerate() {
                    let trimmed = line.trim();
                    let line_has_auth_mw =
                        detect_auth && trimmed.contains("middleware(") && trimmed.contains("auth");
                    let parsed_route = parse_laravel_route_line(trimmed);

                    if trimmed.contains("group(") {
                        let is_auth_group = detect_auth && (line_has_auth_mw || pending_auth_middleware);
                        pending_auth_middleware = false;
                        if trimmed.contains('{') {
                            auth_group_depths.push((is_auth_group, brace_depth));
                        }
                    } else if line_has_auth_mw && parsed_route.is_none() && !trimmed.ends_with(';') {
                        pending_auth_middleware = true;
                    } else if trimmed.ends_with(';') {
                        pending_auth_middleware = false;
                    }

                    let group_auth = auth_group_depths.iter().any(|(is_auth, _)| *is_auth);

                    if let Some(parsed) = parsed_route {
                        let full_route = normalize_laravel_route("/api", &parsed.path);
                        let requires_auth = detect_auth && (group_auth || parsed.line_auth);
                        if let Some((ref ctrl, ref method_opt)) = parsed.target {
                            if let Some(m) = method_opt {
                                route_hints.add_qualified(ctrl, m, &full_route);
                            } else {
                                route_hints.add_container(ctrl, &full_route);
                                route_hints.add_qualified(ctrl, "index", &full_route);
                                route_hints.add_qualified(ctrl, "__invoke", &full_route);
                            }
                        }
                        insert_laravel_api_route(
                            &mut api_by_route,
                            &rel,
                            line_idx + 1,
                            &full_route,
                            &parsed.methods,
                            requires_auth,
                            src.contains("throttle"),
                        );
                        if parsed.is_resource {
                            let item_route = format!("{full_route}/{{id}}");
                            insert_laravel_api_route(
                                &mut api_by_route,
                                &rel,
                                line_idx + 1,
                                &item_route,
                                &[
                                    "GET".to_string(),
                                    "PUT".to_string(),
                                    "PATCH".to_string(),
                                    "DELETE".to_string(),
                                ],
                                requires_auth,
                                src.contains("throttle"),
                            );
                        }
                    }

                    // Update brace depth and close any route groups ending on this line (e.g. `});`)
                    let (opens, closes) = count_unquoted_braces(trimmed);
                    brace_depth += opens;
                    if closes > 0 {
                        brace_depth = (brace_depth - closes).max(0);
                        while let Some((_, entry_depth)) = auth_group_depths.last() {
                            if brace_depth <= *entry_depth {
                                auth_group_depths.pop();
                            } else {
                                break;
                            }
                        }
                    }
                }
            }
        }

        if scan_web {
            let web_file = root.join("routes").join("web.php");
            if let Ok(src) = std::fs::read_to_string(&web_file) {
                let rel = "routes/web.php".to_string();
                for line in src.lines() {
                    let trimmed = line.trim();
                    if let Some(parsed) = parse_laravel_route_line(trimmed) {
                        let route = normalize_laravel_route("", &parsed.path);
                        if let Some((ref ctrl, ref method_opt)) = parsed.target {
                            if let Some(m) = method_opt {
                                route_hints.add_qualified(ctrl, m, &route);
                            } else {
                                route_hints.add_container(ctrl, &route);
                                route_hints.add_qualified(ctrl, "index", &route);
                                route_hints.add_qualified(ctrl, "__invoke", &route);
                            }
                        }
                        if parsed.methods.iter().any(|m| m == "GET")
                            && !spec.pages.iter().any(|p| p.route == route)
                        {
                            let dyn_params = extract_laravel_params(&route)
                                .into_iter()
                                .map(|p| p.name)
                                .collect();
                            spec.pages.push(PageRoute {
                                route,
                                file_path: rel.clone(),
                                component_name: parsed.target.map(|(c, _)| c),
                                imported_components: Vec::new(),
                                dynamic_imports: Vec::new(),
                                dynamic_params: dyn_params,
                                is_async_rsc: false,
                                is_client: false,
                            });
                        }
                    }
                }
            }
        }

        // Collect all PHP source files for attribute route extraction (Symfony/PHP 8) and native contracts
        let mut php_files: Vec<(String, String)> = Vec::new();
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | "vendor" | "storage" | "bootstrap" | "node_modules" | "tests" | ".yanluo"
                )
            })
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !fname.ends_with(".php") || fname.ends_with("Test.php") {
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
            php_files.push((rel, src));
        }
        php_files.sort_by(|a, b| a.0.cmp(&b.0));

        // Extract PHP 8 `#[Route('/...', methods: ['GET'])]` attributes if present
        if scan_api || scan_web {
            for (rel, src) in &php_files {
                for (line_idx, raw_line) in src.lines().enumerate() {
                    let trimmed = raw_line.trim();
                    if let Some((methods, raw_path)) = parse_php8_route_attribute(trimmed) {
                        let route = normalize_laravel_route("", &raw_path);
                        let is_api = route.starts_with("/api")
                            || matches!(route.as_str(), "/health" | "/healthz")
                            || methods.iter().any(|m| m != "GET");
                        if is_api && scan_api {
                            insert_laravel_api_route(
                                &mut api_by_route,
                                rel,
                                line_idx + 1,
                                &route,
                                &methods,
                                false,
                                false,
                            );
                        } else if !is_api && scan_web && !spec.pages.iter().any(|p| p.route == route) {
                            let dyn_params = extract_laravel_params(&route)
                                .into_iter()
                                .map(|p| p.name)
                                .collect();
                            spec.pages.push(PageRoute {
                                route,
                                file_path: rel.clone(),
                                component_name: None,
                                imported_components: Vec::new(),
                                dynamic_imports: Vec::new(),
                                dynamic_params: dyn_params,
                                is_async_rsc: false,
                                is_client: false,
                            });
                        }
                    }
                }
            }
        }

        for (_, api) in api_by_route {
            if !spec.api_routes.iter().any(|existing| existing.route == api.route) {
                spec.api_routes.push(api);
            }
        }

        if scan_comments {
            for (rel, src) in &php_files {
                extract_native_contracts_into_spec(
                    CommentLang::Php,
                    rel,
                    src,
                    &route_hints,
                    spec,
                );
            }
        }
    }

    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, _opts: &RuntimeOptions) {
        for m in &mut info.modules {
            match m.id.as_str() {
                "laravel.api_routes" => {
                    m.stats = Some(format!("{} API routes detected", spec.api_routes.len()));
                }
                "laravel.web_routes" => {
                    m.stats = Some(format!("{} web pages detected", spec.pages.len()));
                }
                "laravel.middleware_auth" => {
                    let authed = spec.api_routes.iter().filter(|a| a.requires_auth).count();
                    m.stats = Some(format!("{authed} auth-protected APIs"));
                }
                "laravel.native_comments" => {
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
        let low = rel_path.replace('\\', "/").to_lowercase();
        if low.starts_with("routes/api.php") || low.starts_with("app/http/controllers/api") {
            return Some(WatchImpact {
                rule: "Laravel API Route / Controller".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Laravel API changed → verify HTTP / API engine".to_string(),
            });
        }
        if low.starts_with("routes/web.php") || low.ends_with(".blade.php") {
            return Some(WatchImpact {
                rule: "Laravel Web Route / Blade View".to_string(),
                engine_filter: "browser".to_string(),
                reason: "Laravel view/web route changed → verify Browser E2E".to_string(),
            });
        }
        if low.ends_with(".php") {
            return Some(WatchImpact {
                rule: "Laravel PHP Class".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Backend code changed → verify HTTP / API engine".to_string(),
            });
        }
        None
    }
}

fn insert_laravel_api_route(
    api_by_route: &mut BTreeMap<String, ApiRouteSpec>,
    rel: &str,
    line: usize,
    full_route: &str,
    methods: &[String],
    requires_auth: bool,
    has_rate_limit: bool,
) {
    let params = extract_laravel_params(full_route);
    let entry = api_by_route
        .entry(full_route.to_string())
        .or_insert_with(|| ApiRouteSpec {
            route: full_route.to_string(),
            file_path: rel.to_string(),
            methods: Vec::new(),
            observed_statuses: Vec::new(),
            observed_error_codes: Vec::new(),
            observed_json_keys: Vec::new(),
            requires_auth,
            has_rate_limit,
            uses_validation: true,
            method_schemas: Vec::new(),
            location: SourceLocation {
                file: rel.to_string(),
                line,
                col: 1,
            },
        });
    for m in methods {
        if !entry.methods.contains(m) {
            entry.methods.push(m.clone());
            entry.method_schemas.push(ApiMethodSchema {
                method: m.clone(),
                requires_auth,
                path_params: params.clone(),
                query_params: Vec::new(),
                body_fields: Vec::new(),
                responses: Vec::new(),
            });
        }
    }
}

struct ParsedLaravelRoute {
    methods: Vec<String>,
    path: String,
    line_auth: bool,
    is_resource: bool,
    target: Option<(String, Option<String>)>,
}

fn count_unquoted_braces(line: &str) -> (i32, i32) {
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
        if b == b'\'' || b == b'"' {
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

fn parse_laravel_route_line(trimmed: &str) -> Option<ParsedLaravelRoute> {
    let line_auth = trimmed.contains("middleware(") && trimmed.contains("auth");
    for (needle, methods, is_resource) in [
        ("Route::get(", vec!["GET"], false),
        ("Route::post(", vec!["POST"], false),
        ("Route::put(", vec!["PUT"], false),
        ("Route::patch(", vec!["PATCH"], false),
        ("Route::delete(", vec!["DELETE"], false),
        ("Route::view(", vec!["GET"], false),
        ("Route::apiResource(", vec!["GET", "POST"], true),
        ("Route::resource(", vec!["GET", "POST"], true),
    ] {
        if let Some(pos) = trimmed.find(needle) {
            let after = &trimmed[pos + needle.len()..];
            if let Some((path, rest)) = extract_first_quoted_with_rest(after) {
                let target = extract_laravel_controller_target(rest);
                return Some(ParsedLaravelRoute {
                    methods: methods.into_iter().map(|s| s.to_string()).collect(),
                    path,
                    line_auth,
                    is_resource,
                    target,
                });
            }
        }
    }
    None
}

fn extract_laravel_controller_target(after_path: &str) -> Option<(String, Option<String>)> {
    let comma = after_path.find(',')?;
    let rest = after_path[comma + 1..].trim();
    // Pattern 1: `[TaskController::class, 'index']`
    if let Some(bracket) = rest.strip_prefix('[') {
        let close = bracket.find(']')?;
        let inner = &bracket[..close];
        let mut parts = inner.splitn(2, ',');
        let cls_raw = parts.next()?.trim();
        let ctrl = cls_raw
            .strip_suffix("::class")
            .unwrap_or(cls_raw)
            .rsplit('\\')
            .next()?
            .trim()
            .to_string();
        let method = parts.next().and_then(extract_first_quoted);
        if !ctrl.is_empty() {
            return Some((ctrl, method));
        }
    }
    // Pattern 2: `TaskController::class`
    if let Some(cls_pos) = rest.find("::class") {
        let cls_raw = rest[..cls_pos].trim();
        let ctrl = cls_raw.rsplit('\\').next()?.trim().to_string();
        if !ctrl.is_empty() && ctrl.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Some((ctrl, None));
        }
    }
    // Pattern 3: `'TaskController@index'`
    if let Some(quoted) = extract_first_quoted(rest) {
        if let Some((cls, method)) = quoted.split_once('@') {
            let ctrl = cls.rsplit('\\').next().unwrap_or(cls).trim().to_string();
            let m = method.trim().to_string();
            if !ctrl.is_empty() && !m.is_empty() {
                return Some((ctrl, Some(m)));
            }
        }
    }
    None
}

fn parse_php8_route_attribute(trimmed: &str) -> Option<(Vec<String>, String)> {
    if !trimmed.starts_with("#[") || !trimmed.to_lowercase().contains("route(") {
        return None;
    }
    let open = trimmed.find('(')?;
    let args = &trimmed[open + 1..];
    let path = extract_first_quoted(args)?;
    let mut methods = Vec::new();
    for verb in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
        if args.contains(&format!("'{verb}'")) || args.contains(&format!("\"{verb}\"")) {
            methods.push(verb.to_string());
        }
    }
    if methods.is_empty() {
        methods.push("GET".to_string());
    }
    Some((methods, path))
}

fn extract_first_quoted_with_rest(s: &str) -> Option<(String, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'\'' || q == b'"' {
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
                return Some((s[start..j].to_string(), &s[j + 1..]));
            }
            return None;
        }
        i += 1;
    }
    None
}

fn extract_first_quoted(s: &str) -> Option<String> {
    extract_first_quoted_with_rest(s).map(|(q, _)| q)
}

fn normalize_laravel_route(prefix: &str, raw: &str) -> String {
    let clean_raw = raw.trim().trim_start_matches('/');
    let mut s = if prefix.is_empty() {
        format!("/{clean_raw}")
    } else if clean_raw.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}/{clean_raw}")
    };
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    if s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

fn extract_laravel_params(route: &str) -> Vec<ApiParamSchema> {
    let mut out = Vec::new();
    let mut rest = route;
    while let Some(start) = rest.find('{') {
        rest = &rest[start + 1..];
        if let Some(end) = rest.find('}') {
            let raw = rest[..end].trim();
            let required = !raw.ends_with('?');
            let name = raw.trim_end_matches('?').to_string();
            if !name.is_empty() {
                out.push(ApiParamSchema {
                    name,
                    ty: "string".to_string(),
                    required,
                    example: None,
                    source: "segment".to_string(),
                });
            }
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn detects_laravel_and_extracts_api_and_web_routes() {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("yanluo_laravel_rt_{ts}"));
        std::fs::create_dir_all(dir.join("routes")).unwrap();
        std::fs::write(dir.join("artisan"), "#!/usr/bin/env php\n").unwrap();
        std::fs::write(
            dir.join("composer.json"),
            r#"{ "require": { "php": "^8.3", "laravel/framework": "^12.0" } }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("routes").join("api.php"),
            "<?php\nRoute::get('/decks/{deck}', [DeckController::class, 'show'])->middleware('auth:sanctum');\nRoute::apiResource('cards', CardController::class);\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("routes").join("web.php"),
            "<?php\nRoute::get('/dashboard', [DashboardController::class, 'index']);\nRoute::view('/pricing', 'pricing');\n",
        )
        .unwrap();

        let plugin = LaravelRuntimePlugin;
        let info = plugin.detect(&dir, None).expect("laravel detected");
        assert_eq!(info.id, "php-laravel");
        assert_eq!(info.version.as_deref(), Some("12.0"));

        let mut spec = ProjectSpec {
            project_name: "laravel-demo".into(),
            root_dir: dir.to_string_lossy().into(),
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
        plugin.discover_project(&dir, &mut spec, &RuntimeOptions::default());

        assert!(spec.api_routes.iter().any(|r| r.route == "/api/decks/{deck}" && r.requires_auth));
        let cards_collection = spec
            .api_routes
            .iter()
            .find(|r| r.route == "/api/cards")
            .expect("/api/cards collection route");
        assert!(cards_collection.methods.contains(&"GET".to_string()));
        assert!(cards_collection.methods.contains(&"POST".to_string()));
        assert!(!cards_collection.methods.contains(&"PUT".to_string()));
        assert!(!cards_collection.methods.contains(&"DELETE".to_string()));
        let cards_item = spec
            .api_routes
            .iter()
            .find(|r| r.route == "/api/cards/{id}")
            .expect("/api/cards/{id} item route");
        assert!(cards_item.methods.contains(&"PUT".to_string()));
        assert!(cards_item.methods.contains(&"PATCH".to_string()));
        assert!(cards_item.methods.contains(&"DELETE".to_string()));
        assert!(spec.pages.iter().any(|p| p.route == "/dashboard"));
        assert!(spec.pages.iter().any(|p| p.route == "/pricing"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_php_native_comments_and_controller_end_of_function_stories() {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("yanluo_laravel_native_{ts}"));
        std::fs::create_dir_all(dir.join("routes")).unwrap();
        std::fs::create_dir_all(dir.join("app/Http/Controllers")).unwrap();
        std::fs::write(dir.join("artisan"), "#!/usr/bin/env php\n").unwrap();
        std::fs::write(
            dir.join("composer.json"),
            r#"{ "require": { "php": "^8.4", "laravel/framework": "^12.0" } }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("routes/web.php"),
            "<?php\nRoute::get('/tasks', [TaskController::class, 'index']);\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("routes/api.php"),
            "<?php\nRoute::get('/health', [TaskController::class, 'health']);\nRoute::post('/tasks', [TaskController::class, 'store']);\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("app/Http/Controllers/TaskController.php"),
            r#"<?php
namespace App\Http\Controllers;

/**
 * @state TaskBoard
 * @always status == "done" => title != ""
 */
class TaskController
{
    public function index()
    {
        return view('tasks.index');
        // @story Manage tasks in Laravel
        // @step expect visible "tasks-heading"
        // @cleanup api DELETE /api/tasks/{{run_id}} -> 204
    }

    /**
     * @http GET /api/health within 1s
     *   ok: status 200, fields { status }
     */
    public function health()
    {
        return response()->json(['status' => 'ok']);
    }
}
"#,
        )
        .unwrap();

        let plugin = LaravelRuntimePlugin;
        let mut spec = ProjectSpec {
            project_name: "laravel-tasks".into(),
            root_dir: dir.to_string_lossy().into(),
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
        plugin.discover_project(&dir, &mut spec, &RuntimeOptions::default());

        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");
        assert_eq!(spec.stories[0].target_kind, "page");
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.states.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resets_group_auth_after_closing_route_group_and_keeps_item_mutations_on_id_route() {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("yanluo_laravel_group_{ts}"));
        std::fs::create_dir_all(dir.join("routes")).unwrap();
        std::fs::write(dir.join("artisan"), "#!/usr/bin/env php\n").unwrap();
        std::fs::write(
            dir.join("routes/api.php"),
            r#"<?php
Route::middleware('auth:sanctum')->group(function () {
    Route::get('/me', [UserController::class, 'me']);
    Route::apiResource('notes', NoteController::class);
});
Route::get('/public-status', [StatusController::class, 'index']);
"#,
        )
        .unwrap();

        let plugin = LaravelRuntimePlugin;
        let mut spec = ProjectSpec {
            project_name: "laravel-groups".into(),
            root_dir: dir.to_string_lossy().into(),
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
        plugin.discover_project(&dir, &mut spec, &RuntimeOptions::default());

        let me = spec.api_routes.iter().find(|r| r.route == "/api/me").unwrap();
        assert!(me.requires_auth);

        let public = spec
            .api_routes
            .iter()
            .find(|r| r.route == "/api/public-status")
            .unwrap();
        assert!(!public.requires_auth, "group_auth must reset after closing group");

        let notes = spec.api_routes.iter().find(|r| r.route == "/api/notes").unwrap();
        assert_eq!(notes.methods, vec!["GET", "POST"]);
        assert!(notes.requires_auth);

        let note_item = spec
            .api_routes
            .iter()
            .find(|r| r.route == "/api/notes/{id}")
            .unwrap();
        assert!(note_item.methods.contains(&"PUT".to_string()));
        assert!(note_item.methods.contains(&"PATCH".to_string()));
        assert!(note_item.methods.contains(&"DELETE".to_string()));
        assert!(note_item.requires_auth);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
