use std::collections::BTreeMap;
use std::path::Path;

use oxc_ast::ast::Program;
use walkdir::WalkDir;

use auon_ir::{
    ApiMethodSchema, ApiParamSchema, ApiRouteSpec, PageRoute, ProjectSpec, RuntimeInfo,
    RuntimeModuleInfo, RuntimeWatchConfig, SourceLocation,
};

use super::{RuntimeOptions, RuntimePlugin, WatchImpact};

/// Modulares Runtime-Plugin für moderne Python-Web-Backends (FastAPI & Django).
/// - Auto-Erkennung via `pyproject.toml`, `requirements.txt`, `manage.py`, `Pipfile`
/// - Extrahiert FastAPI-Endpunkte (`@app.get(...)`, `@router.post(...)`, `APIRouter(prefix=...)`)
/// - Extrahiert Django-Routen (`path("...", ...)`, `re_path(...)` in `urls.py`)
pub struct PythonRuntimePlugin;

impl PythonRuntimePlugin {
    fn detect_python_frameworks(root: &Path) -> (bool, bool, Vec<String>, Option<String>) {
        let mut has_fastapi = false;
        let mut has_django = false;
        let mut signals = Vec::new();
        let mut version: Option<String> = None;

        if root.join("manage.py").exists() {
            has_django = true;
            signals.push("manage.py (Django CLI)".to_string());
        }

        for dep_file in ["pyproject.toml", "requirements.txt", "Pipfile"] {
            let p = root.join(dep_file);
            if let Ok(text) = std::fs::read_to_string(&p) {
                let low = text.to_lowercase();
                if low.contains("fastapi") {
                    has_fastapi = true;
                    let ver = extract_dep_version(&text, "fastapi");
                    if version.is_none() {
                        version = ver.clone();
                    }
                    signals.push(match ver {
                        Some(v) => format!("{dep_file}: fastapi@{v}"),
                        None => format!("{dep_file}: fastapi"),
                    });
                }
                if low.contains("django") {
                    has_django = true;
                    let ver = extract_dep_version(&text, "django");
                    if version.is_none() {
                        version = ver.clone();
                    }
                    signals.push(match ver {
                        Some(v) => format!("{dep_file}: django@{v}"),
                        None => format!("{dep_file}: django"),
                    });
                }
            }
        }

        (has_fastapi, has_django, signals, version)
    }

    fn build_modules(&self, has_fastapi: bool, has_django: bool) -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "python.fastapi_routes".to_string(),
                name: "FastAPI Route & Param Extraktor".to_string(),
                description: "Erkennt @app.* / @router.* Decorators, APIRouter(prefix=...) und {param}-Pfade"
                    .to_string(),
                enabled: has_fastapi || !has_django,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "python.django_urls".to_string(),
                name: "Django URLconf Extraktor".to_string(),
                description: "Erkennt path(...) und re_path(...) Definitionen aus urls.py-Dateien"
                    .to_string(),
                enabled: has_django || !has_fastapi,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "python.auth_guards".to_string(),
                name: "Python Auth-Guard Erkennung".to_string(),
                description: "Erkennt Depends(...auth/user...), OAuth2PasswordBearer, @login_required & IsAuthenticated"
                    .to_string(),
                enabled: true,
                stats: None,
            },
        ]
    }

    fn build_watch_config() -> RuntimeWatchConfig {
        RuntimeWatchConfig {
            watch_paths: vec![
                "app".to_string(),
                "src".to_string(),
                "api".to_string(),
                "config".to_string(),
            ],
            ignore_patterns: vec![
                ".venv".to_string(),
                "venv".to_string(),
                "__pycache__".to_string(),
                ".pytest_cache".to_string(),
                ".git".to_string(),
                ".auon".to_string(),
            ],
            extensions: vec![".py".to_string(), ".toml".to_string(), ".html".to_string()],
            strategy_description:
                "Überwacht Python-Module (*.py) & pyproject.toml und triggert gezielt HTTP / API oder Browser E2E."
                    .to_string(),
        }
    }
}

impl RuntimePlugin for PythonRuntimePlugin {
    fn id(&self) -> &'static str {
        "python-fastapi-django"
    }

    fn name(&self) -> &'static str {
        "Python (FastAPI / Django)"
    }

    fn detect(&self, root: &Path, _pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        let (has_fastapi, has_django, signals, version) = Self::detect_python_frameworks(root);
        if !has_fastapi && !has_django {
            return None;
        }
        let label = match (has_fastapi, has_django) {
            (true, true) => "Python (FastAPI + Django)",
            (true, false) => "Python (FastAPI)",
            (false, true) => "Python (Django)",
            _ => self.name(),
        };
        Some(RuntimeInfo {
            id: self.id().to_string(),
            name: label.to_string(),
            version,
            signals,
            modules: self.build_modules(has_fastapi, has_django),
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
            modules: self.build_modules(true, true),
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
        let scan_fastapi = opts.is_module_enabled("python.fastapi_routes");
        let scan_django = opts.is_module_enabled("python.django_urls");
        let detect_auth = opts.is_module_enabled("python.auth_guards");

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();

        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | ".venv" | "venv" | "__pycache__" | "node_modules" | ".auon" | ".pytest_cache" | "dist"
                )
            })
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("py") {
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

            if scan_fastapi {
                let prefix = extract_fastapi_router_prefix(&src).unwrap_or_default();
                let file_has_auth = detect_auth
                    && (src.contains("Depends(")
                        || src.contains("OAuth2PasswordBearer")
                        || src.contains("get_current_user"));
                for (line_idx, line) in src.lines().enumerate() {
                    let trimmed = line.trim();
                    if let Some((method, raw_path)) = parse_fastapi_decorator(trimmed) {
                        let full_route = normalize_route(&format!("{prefix}{raw_path}"));
                        let params = extract_brace_params(&full_route);
                        let entry_spec = api_by_route.entry(full_route.clone()).or_insert_with(|| ApiRouteSpec {
                            route: full_route.clone(),
                            file_path: rel.clone(),
                            methods: Vec::new(),
                            observed_statuses: vec![200],
                            observed_error_codes: Vec::new(),
                            observed_json_keys: Vec::new(),
                            requires_auth: file_has_auth,
                            has_rate_limit: src.to_lowercase().contains("limiter"),
                            uses_validation: src.contains("BaseModel") || src.contains("pydantic"),
                            method_schemas: Vec::new(),
                            location: SourceLocation {
                                file: rel.clone(),
                                line: line_idx + 1,
                                col: 1,
                            },
                        });
                        if !entry_spec.methods.contains(&method) {
                            entry_spec.methods.push(method.clone());
                            entry_spec.method_schemas.push(ApiMethodSchema {
                                method,
                                requires_auth: file_has_auth,
                                path_params: params,
                                query_params: Vec::new(),
                                body_fields: Vec::new(),
                                responses: Vec::new(),
                            });
                        }
                    }
                }
            }

            if scan_django && rel.ends_with("urls.py") {
                let has_auth = detect_auth
                    && (src.contains("login_required") || src.contains("IsAuthenticated"));
                for (line_idx, line) in src.lines().enumerate() {
                    let trimmed = line.trim();
                    if let Some(raw_route) = parse_django_path_call(trimmed) {
                        let route = normalize_django_route(&raw_route);
                        if route.starts_with("/api") {
                            let params = extract_brace_params(&route);
                            api_by_route.entry(route.clone()).or_insert_with(|| ApiRouteSpec {
                                route: route.clone(),
                                file_path: rel.clone(),
                                methods: vec!["GET".to_string()],
                                observed_statuses: vec![200],
                                observed_error_codes: Vec::new(),
                                observed_json_keys: Vec::new(),
                                requires_auth: has_auth,
                                has_rate_limit: false,
                                uses_validation: src.contains("Serializer") || src.contains("Form"),
                                method_schemas: vec![ApiMethodSchema {
                                    method: "GET".to_string(),
                                    requires_auth: has_auth,
                                    path_params: params,
                                    query_params: Vec::new(),
                                    body_fields: Vec::new(),
                                    responses: Vec::new(),
                                }],
                                location: SourceLocation {
                                    file: rel.clone(),
                                    line: line_idx + 1,
                                    col: 1,
                                },
                            });
                        } else if !spec.pages.iter().any(|p| p.route == route) {
                            let dyn_params = extract_brace_params(&route)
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
    }

    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, _opts: &RuntimeOptions) {
        for m in &mut info.modules {
            match m.id.as_str() {
                "python.fastapi_routes" => {
                    m.stats = Some(format!("{} API-Routen erkannt", spec.api_routes.len()));
                }
                "python.django_urls" => {
                    m.stats = Some(format!("{} Pages erkannt", spec.pages.len()));
                }
                "python.auth_guards" => {
                    let authed = spec.api_routes.iter().filter(|a| a.requires_auth).count();
                    m.stats = Some(format!("{authed} Auth-geschützte Routen"));
                }
                _ => {}
            }
        }
    }

    fn classify_watch_change(&self, rel_path: &str) -> Option<WatchImpact> {
        let low = rel_path.replace('\\', "/").to_lowercase();
        if low.ends_with(".py") {
            if low.contains("urls.py") || low.contains("templates/") {
                return Some(WatchImpact {
                    rule: "Python Route / Template".to_string(),
                    engine_filter: "browser".to_string(),
                    reason: "Python-URL/Template geändert → Browser- & API-Checks prüfen".to_string(),
                });
            }
            return Some(WatchImpact {
                rule: "Python Backend-Modul".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Python-Endpunkt/-Logik geändert → HTTP / API Engine prüfen".to_string(),
            });
        }
        None
    }
}

fn extract_dep_version(text: &str, pkg: &str) -> Option<String> {
    let pkg_low = pkg.to_lowercase();
    for line in text.lines() {
        let low = line.to_lowercase();
        if let Some(pos) = low.find(&pkg_low) {
            let after = &line[pos + pkg.len()..];
            for sep in ["==", ">=", "~=", "^", "="] {
                if let Some(idx) = after.find(sep) {
                    let cand = after[idx + sep.len()..]
                        .trim()
                        .trim_matches(&['"', '\'', ',', ')', ']'][..]);
                    let ver: String = cand
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    if !ver.is_empty() {
                        return Some(ver);
                    }
                }
            }
        }
    }
    None
}

fn extract_fastapi_router_prefix(src: &str) -> Option<String> {
    let idx = src.find("APIRouter(")?;
    let slice = &src[idx..std::cmp::min(src.len(), idx + 200)];
    let p_idx = slice.find("prefix")?;
    extract_first_quoted(&slice[p_idx..])
}

fn parse_fastapi_decorator(trimmed: &str) -> Option<(String, String)> {
    if !trimmed.starts_with('@') {
        return None;
    }
    for (needle, method) in [
        (".get(", "GET"),
        (".post(", "POST"),
        (".put(", "PUT"),
        (".patch(", "PATCH"),
        (".delete(", "DELETE"),
    ] {
        if let Some(pos) = trimmed.find(needle) {
            let args = &trimmed[pos + needle.len()..];
            if let Some(path) = extract_first_quoted(args) {
                return Some((method.to_string(), path));
            }
        }
    }
    None
}

fn parse_django_path_call(trimmed: &str) -> Option<String> {
    if trimmed.starts_with("path(") || trimmed.starts_with("re_path(") {
        let open = trimmed.find('(')?;
        return extract_first_quoted(&trimmed[open + 1..]);
    }
    None
}

fn extract_first_quoted(s: &str) -> Option<String> {
    for q in ['"', '\''] {
        if let Some(start) = s.find(q) {
            let rest = &s[start + 1..];
            if let Some(end) = rest.find(q) {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

fn normalize_route(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if !s.starts_with('/') {
        s.insert(0, '/');
    }
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    if s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

fn normalize_django_route(raw: &str) -> String {
    // Convert Django `<int:id>` / `<slug:slug>` to `/{id}` / `/{slug}`
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut inner = String::new();
            for ch in chars.by_ref() {
                if ch == '>' {
                    break;
                }
                inner.push(ch);
            }
            let param = inner.rsplit(':').next().unwrap_or(&inner).trim();
            out.push('{');
            out.push_str(param);
            out.push('}');
        } else {
            out.push(c);
        }
    }
    normalize_route(&out)
}

fn extract_brace_params(route: &str) -> Vec<ApiParamSchema> {
    let mut out = Vec::new();
    let mut rest = route;
    while let Some(start) = rest.find('{') {
        rest = &rest[start + 1..];
        if let Some(end) = rest.find('}') {
            let name = rest[..end].trim().to_string();
            if !name.is_empty() {
                out.push(ApiParamSchema {
                    name,
                    ty: "string".to_string(),
                    required: true,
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
    fn detects_fastapi_and_django_and_extracts_routes() {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("auon_py_rt_{ts}"));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(
            dir.join("pyproject.toml"),
            "[project]\ndependencies = [\"fastapi>=0.115.0\", \"django==5.1.2\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("app").join("decks.py"),
            "from fastapi import APIRouter, Depends\nrouter = APIRouter(prefix=\"/api/decks\")\n@router.get(\"/{deck_id}\")\nasync def get_deck(deck_id: str, user=Depends(get_current_user)):\n    return {}\n@router.post(\"\")\nasync def create_deck():\n    return {}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("app").join("urls.py"),
            "from django.urls import path\nurlpatterns = [\n    path('dashboard/', views.dashboard),\n    path('api/items/<int:item_id>/', views.item),\n]\n",
        )
        .unwrap();

        let plugin = PythonRuntimePlugin;
        let info = plugin.detect(&dir, None).expect("python detected");
        assert_eq!(info.id, "python-fastapi-django");
        assert!(info.name.contains("FastAPI"));
        assert!(info.name.contains("Django"));

        let mut spec = ProjectSpec {
            project_name: "py-demo".into(),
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

        assert!(spec.api_routes.iter().any(|r| r.route == "/api/decks/{deck_id}" && r.requires_auth));
        assert!(spec.api_routes.iter().any(|r| r.route == "/api/decks" && r.methods.contains(&"POST".to_string())));
        assert!(spec.api_routes.iter().any(|r| r.route == "/api/items/{item_id}"));
        assert!(spec.pages.iter().any(|p| p.route == "/dashboard"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
