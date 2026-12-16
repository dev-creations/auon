use std::collections::BTreeMap;
use std::path::Path;

use oxc_ast::ast::Program;

use auon_ir::{
    ApiMethodSchema, ApiParamSchema, ApiRouteSpec, PageRoute, ProjectSpec, RuntimeInfo,
    RuntimeModuleInfo, RuntimeWatchConfig, SourceLocation,
};

use super::{RuntimeOptions, RuntimePlugin, WatchImpact};

/// Modulares Runtime-Plugin für PHP Laravel.
/// - Auto-Erkennung via `artisan` + `composer.json` (`laravel/framework`)
/// - Extrahiert `Route::get/post/put/patch/delete/apiResource/resource` aus `routes/api.php` & `routes/web.php`
/// - Erkennt Auth-Middleware (`auth`, `auth:sanctum`, `auth:api`) und `{param}`-Segmente
pub struct LaravelRuntimePlugin;

impl LaravelRuntimePlugin {
    fn detect_laravel(root: &Path) -> Option<(Vec<String>, Option<String>)> {
        let mut signals = Vec::new();
        let mut version: Option<String> = None;
        let has_artisan = root.join("artisan").exists();
        if has_artisan {
            signals.push("artisan CLI gefunden".to_string());
        }

        let mut has_composer_laravel = false;
        if let Ok(raw) = std::fs::read_to_string(root.join("composer.json")) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(ver) = json
                    .get("require")
                    .and_then(|r| r.get("laravel/framework"))
                    .and_then(|v| v.as_str())
                {
                    has_composer_laravel = true;
                    version = Some(ver.trim_start_matches(&['^', '~', '>', '=', ' '][..]).to_string());
                    signals.push(format!("composer.json: laravel/framework@{ver}"));
                }
            }
        }

        if has_composer_laravel || (has_artisan && root.join("routes").exists()) {
            Some((signals, version))
        } else {
            None
        }
    }

    fn build_modules() -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "laravel.api_routes".to_string(),
                name: "Laravel API-Routen (routes/api.php)".to_string(),
                description: "Extrahiert Route::get/post/put/patch/delete & apiResource inkl. /api-Präfix"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "laravel.web_routes".to_string(),
                name: "Laravel Web-Routen (routes/web.php)".to_string(),
                description: "Extrahiert Blade-/Inertia-Seiten aus routes/web.php für Browser- & Story-Tests"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "laravel.middleware_auth".to_string(),
                name: "Sanctum / Auth-Middleware Erkennung".to_string(),
                description: "Erkennt ->middleware('auth...'), auth:sanctum & auth:api Schutzgrenzen"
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
                ".auon".to_string(),
            ],
            extensions: vec![
                ".php".to_string(),
                ".blade.php".to_string(),
                ".ts".to_string(),
                ".tsx".to_string(),
                ".vue".to_string(),
            ],
            strategy_description:
                "Überwacht routes/*.php, app/Http/** & resources/views/** und triggert gezielt HTTP / API oder Browser E2E."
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
            signals: vec!["Manuell aktiviert (auon.config.json)".to_string()],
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

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();

        if scan_api {
            let api_file = root.join("routes").join("api.php");
            if let Ok(src) = std::fs::read_to_string(&api_file) {
                let rel = "routes/api.php".to_string();
                let mut group_auth = false;
                for (line_idx, line) in src.lines().enumerate() {
                    let trimmed = line.trim();
                    if detect_auth && trimmed.contains("middleware(") && trimmed.contains("auth") && trimmed.contains("group(") {
                        group_auth = true;
                    }
                    if let Some((methods, raw_path, line_auth)) = parse_laravel_route_line(trimmed) {
                        let full_route = normalize_laravel_route("/api", &raw_path);
                        let requires_auth = detect_auth && (group_auth || line_auth);
                        let params = extract_laravel_params(&full_route);
                        let entry = api_by_route.entry(full_route.clone()).or_insert_with(|| ApiRouteSpec {
                            route: full_route.clone(),
                            file_path: rel.clone(),
                            methods: Vec::new(),
                            observed_statuses: vec![200],
                            observed_error_codes: Vec::new(),
                            observed_json_keys: Vec::new(),
                            requires_auth,
                            has_rate_limit: src.contains("throttle"),
                            uses_validation: true,
                            method_schemas: Vec::new(),
                            location: SourceLocation {
                                file: rel.clone(),
                                line: line_idx + 1,
                                col: 1,
                            },
                        });
                        for m in methods {
                            if !entry.methods.contains(&m) {
                                entry.methods.push(m.clone());
                                entry.method_schemas.push(ApiMethodSchema {
                                    method: m,
                                    requires_auth,
                                    path_params: params.clone(),
                                    query_params: Vec::new(),
                                    body_fields: Vec::new(),
                                    responses: Vec::new(),
                                });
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
                    if let Some((methods, raw_path, _)) = parse_laravel_route_line(trimmed) {
                        if methods.iter().any(|m| m == "GET") {
                            let route = normalize_laravel_route("", &raw_path);
                            if !spec.pages.iter().any(|p| p.route == route) {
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
        }

        for (_, api) in api_by_route {
            if !spec.api_routes.iter().any(|existing| existing.route == api.route) {
                spec.api_routes.push(api);
            }
        }
    }

    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, _opts: &RuntimeOptions) {
        for m in &mut info.modules {
            match m.id.as_str() {
                "laravel.api_routes" => {
                    m.stats = Some(format!("{} API-Routen erkannt", spec.api_routes.len()));
                }
                "laravel.web_routes" => {
                    m.stats = Some(format!("{} Web-Pages erkannt", spec.pages.len()));
                }
                "laravel.middleware_auth" => {
                    let authed = spec.api_routes.iter().filter(|a| a.requires_auth).count();
                    m.stats = Some(format!("{authed} Auth-geschützte APIs"));
                }
                _ => {}
            }
        }
    }

    fn classify_watch_change(&self, rel_path: &str) -> Option<WatchImpact> {
        let low = rel_path.replace('\\', "/").to_lowercase();
        if low.starts_with("routes/api.php") || low.starts_with("app/http/controllers/api") {
            return Some(WatchImpact {
                rule: "Laravel API-Route / Controller".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Laravel API geändert → HTTP / API Engine prüfen".to_string(),
            });
        }
        if low.starts_with("routes/web.php") || low.ends_with(".blade.php") {
            return Some(WatchImpact {
                rule: "Laravel Web-Route / Blade View".to_string(),
                engine_filter: "browser".to_string(),
                reason: "Laravel View/Web-Route geändert → Browser E2E prüfen".to_string(),
            });
        }
        if low.ends_with(".php") {
            return Some(WatchImpact {
                rule: "Laravel PHP-Klasse".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Backend-Code geändert → HTTP / API Engine prüfen".to_string(),
            });
        }
        None
    }
}

fn parse_laravel_route_line(trimmed: &str) -> Option<(Vec<String>, String, bool)> {
    let line_auth = trimmed.contains("middleware(") && trimmed.contains("auth");
    for (needle, methods) in [
        ("Route::get(", vec!["GET"]),
        ("Route::post(", vec!["POST"]),
        ("Route::put(", vec!["PUT"]),
        ("Route::patch(", vec!["PATCH"]),
        ("Route::delete(", vec!["DELETE"]),
        ("Route::view(", vec!["GET"]),
        ("Route::apiResource(", vec!["GET", "POST", "PUT", "DELETE"]),
        ("Route::resource(", vec!["GET", "POST", "PUT", "DELETE"]),
    ] {
        if let Some(pos) = trimmed.find(needle) {
            let after = &trimmed[pos + needle.len()..];
            if let Some(path) = extract_first_quoted(after) {
                return Some((
                    methods.into_iter().map(|s| s.to_string()).collect(),
                    path,
                    line_auth,
                ));
            }
        }
    }
    None
}

fn extract_first_quoted(s: &str) -> Option<String> {
    for q in ['\'', '"'] {
        if let Some(start) = s.find(q) {
            let rest = &s[start + 1..];
            if let Some(end) = rest.find(q) {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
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
        let dir = std::env::temp_dir().join(format!("auon_laravel_rt_{ts}"));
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
        assert!(spec.api_routes.iter().any(|r| r.route == "/api/cards" && r.methods.contains(&"DELETE".to_string())));
        assert!(spec.pages.iter().any(|p| p.route == "/dashboard"));
        assert!(spec.pages.iter().any(|p| p.route == "/pricing"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
