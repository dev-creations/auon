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

/// Modular runtime plugin for modern Python web backends (FastAPI & Django).
/// - Auto-detection via `pyproject.toml`, `requirements.txt`, `manage.py`, `Pipfile`
/// - Extracts FastAPI endpoints (`@app.get(...)`, `@router.post(...)`, `APIRouter(prefix=...)`)
/// - Extracts Django routes (`path("...", ...)`, `re_path(...)` in `urls.py`)
pub struct PythonRuntimePlugin;

impl PythonRuntimePlugin {
    fn detect_python_frameworks(root: &Path) -> (bool, bool, bool, Vec<String>, Option<String>) {
        let mut has_fastapi = false;
        let mut has_django = false;
        let mut has_flask = false;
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
                if low.contains("flask") {
                    has_flask = true;
                    let ver = extract_dep_version(&text, "flask");
                    if version.is_none() {
                        version = ver.clone();
                    }
                    signals.push(match ver {
                        Some(v) => format!("{dep_file}: flask@{v}"),
                        None => format!("{dep_file}: flask"),
                    });
                }
            }
        }

        (has_fastapi, has_django, has_flask, signals, version)
    }

    fn build_modules(&self, has_fastapi: bool, has_django: bool) -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "python.fastapi_routes".to_string(),
                name: "FastAPI / Flask Route & Param Extractor".to_string(),
                description: "Detects @app.* / @router.* decorators, APIRouter(prefix=...), and {param} paths"
                    .to_string(),
                enabled: has_fastapi || !has_django,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "python.django_urls".to_string(),
                name: "Django URLconf Extractor".to_string(),
                description: "Detects path(...) and re_path(...) definitions from urls.py files"
                    .to_string(),
                enabled: has_django || !has_fastapi,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "python.auth_guards".to_string(),
                name: "Python Auth Guard Detection".to_string(),
                description: "Detects Depends(...auth/user...), OAuth2PasswordBearer, @login_required & IsAuthenticated"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "python.native_comments".to_string(),
                name: "Native Python Contract Comments".to_string(),
                description: "Extracts @http, @state, @always and end-of-function @story from # comments and docstrings"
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
                ".yanluo".to_string(),
            ],
            extensions: vec![".py".to_string(), ".toml".to_string(), ".html".to_string()],
            strategy_description:
                "Watches Python modules (*.py) & pyproject.toml and targets HTTP / API or Browser E2E."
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
        let (has_fastapi, has_django, has_flask, signals, version) =
            Self::detect_python_frameworks(root);
        if !has_fastapi && !has_django && !has_flask {
            return None;
        }
        let label = match (has_fastapi, has_django, has_flask) {
            (true, true, _) => "Python (FastAPI + Django)",
            (true, false, false) => "Python (FastAPI)",
            (false, true, false) => "Python (Django)",
            (false, false, true) => "Python (Flask)",
            _ => "Python (FastAPI / Django / Flask)",
        };
        Some(RuntimeInfo {
            id: self.id().to_string(),
            name: label.to_string(),
            version,
            signals,
            modules: self.build_modules(has_fastapi || has_flask, has_django),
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
        let scan_comments = opts.is_module_enabled("python.native_comments");

        let mut py_files: Vec<(String, String)> = Vec::new();
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | ".venv" | "venv" | "__pycache__" | "node_modules" | ".yanluo" | ".pytest_cache" | "dist" | "tests"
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
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if fname.starts_with("test_") || fname.ends_with("_test.py") || fname == "conftest.py" {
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
            py_files.push((rel, src));
        }
        py_files.sort_by(|a, b| a.0.cmp(&b.0));

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();
        let mut route_hints = RouteHints::default();
        let mut per_file_prefix: BTreeMap<String, String> = BTreeMap::new();

        for (rel, src) in &py_files {
            if scan_fastapi {
                let prefix = extract_fastapi_router_prefix(src).unwrap_or_default();
                if !prefix.is_empty() {
                    per_file_prefix.insert(rel.clone(), prefix.clone());
                }
                let router_has_auth = detect_auth && fastapi_router_has_auth(src);
                let lines: Vec<&str> = src.lines().collect();
                for (line_idx, line) in lines.iter().enumerate() {
                    let trimmed = line.trim();
                    if let Some((methods, raw_path)) = parse_fastapi_or_flask_decorator(trimmed) {
                        let full_route = normalize_route(&format!("{prefix}{raw_path}"));
                        let handler_name = find_next_py_def_name(&lines, line_idx);
                        let route_has_auth = detect_auth
                            && (router_has_auth || py_route_has_auth(&lines, line_idx));
                        if let Some(ref h) = handler_name {
                            route_hints.add_handler(h, &full_route);
                        }
                        let is_page = methods.len() == 1
                            && methods[0] == "GET"
                            && !full_route.starts_with("/api")
                            && !matches!(full_route.as_str(), "/health" | "/healthz" | "/readyz" | "/metrics");
                        if is_page {
                            if !spec.pages.iter().any(|p| p.route == full_route) {
                                let dyn_params = extract_brace_params(&full_route)
                                    .into_iter()
                                    .map(|p| p.name)
                                    .collect();
                                spec.pages.push(PageRoute {
                                    route: full_route,
                                    file_path: rel.clone(),
                                    component_name: handler_name,
                                    imported_components: Vec::new(),
                                    dynamic_imports: Vec::new(),
                                    dynamic_params: dyn_params,
                                    is_async_rsc: false,
                                    is_client: false,
                                });
                            }
                        } else {
                            let params = extract_brace_params(&full_route);
                            let entry_spec = api_by_route.entry(full_route.clone()).or_insert_with(|| ApiRouteSpec {
                                route: full_route.clone(),
                                file_path: rel.clone(),
                                methods: Vec::new(),
                                observed_statuses: Vec::new(),
                                observed_error_codes: Vec::new(),
                                observed_json_keys: Vec::new(),
                                requires_auth: route_has_auth,
                                has_rate_limit: src.to_ascii_lowercase().contains("limiter"),
                                uses_validation: src.contains("BaseModel") || src.contains("pydantic"),
                                method_schemas: Vec::new(),
                                location: SourceLocation {
                                    file: rel.clone(),
                                    line: line_idx + 1,
                                    col: 1,
                                },
                            });
                            entry_spec.requires_auth |= route_has_auth;
                            for method in methods {
                                if !entry_spec.methods.contains(&method) {
                                    entry_spec.methods.push(method.clone());
                                    entry_spec.method_schemas.push(ApiMethodSchema {
                                        method,
                                        requires_auth: route_has_auth,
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

            if scan_django && rel.ends_with("urls.py") {
                let has_auth = detect_auth
                    && (src.contains("login_required") || src.contains("IsAuthenticated"));
                for (line_idx, line) in src.lines().enumerate() {
                    let trimmed = line.trim();
                    if let Some((raw_route, handler_opt)) = parse_django_path_call(trimmed) {
                        let route = normalize_django_route(&raw_route);
                        if let Some(h) = handler_opt {
                            route_hints.add_handler(&h, &route);
                            route_hints.add_container(&h, &route);
                        }
                        if route.starts_with("/api") {
                            let params = extract_brace_params(&route);
                            api_by_route.entry(route.clone()).or_insert_with(|| ApiRouteSpec {
                                route: route.clone(),
                                file_path: rel.clone(),
                                methods: vec!["GET".to_string()],
                                observed_statuses: Vec::new(),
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

        if scan_comments {
            for (rel, src) in &py_files {
                let mut file_hints = route_hints.clone();
                if let Some(p) = per_file_prefix.get(rel) {
                    file_hints.file_prefix = Some(p.clone());
                }
                extract_native_contracts_into_spec(
                    CommentLang::Python,
                    rel,
                    src,
                    &file_hints,
                    spec,
                );
            }
        }
    }

    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, _opts: &RuntimeOptions) {
        for m in &mut info.modules {
            match m.id.as_str() {
                "python.fastapi_routes" => {
                    m.stats = Some(format!("{} API routes detected", spec.api_routes.len()));
                }
                "python.django_urls" => {
                    m.stats = Some(format!("{} pages detected", spec.pages.len()));
                }
                "python.auth_guards" => {
                    let authed = spec.api_routes.iter().filter(|a| a.requires_auth).count();
                    m.stats = Some(format!("{authed} auth-protected routes"));
                }
                "python.native_comments" => {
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
        if low.ends_with(".py") {
            if low.contains("urls.py") || low.contains("templates/") {
                return Some(WatchImpact {
                    rule: "Python Route / Template".to_string(),
                    engine_filter: "browser".to_string(),
                    reason: "Python URL/template changed → run browser & API checks".to_string(),
                });
            }
            return Some(WatchImpact {
                rule: "Python Backend Module".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Python endpoint/logic changed → verify HTTP / API engine".to_string(),
            });
        }
        None
    }
}

fn has_python_auth_dependency(snippet: &str) -> bool {
    if snippet.contains("HTTPBearer")
        || snippet.contains("HTTPBasic")
        || snippet.contains("HTTPDigest")
        || snippet.contains("APIKeyHeader")
        || snippet.contains("APIKeyQuery")
        || snippet.contains("APIKeyCookie")
        || snippet.contains("OAuth2")
        || snippet.contains("Security(")
        || snippet.contains("login_required")
        || snippet.contains("jwt_required")
        || snippet.contains("requires_auth")
        || snippet.contains("IsAuthenticated")
    {
        return true;
    }

    let mut rest = snippet;
    while let Some(pos) = rest.find("Depends(") {
        let after = &rest[pos + "Depends(".len()..];
        let mut depth = 1usize;
        let mut end = after.len();
        for (idx, ch) in after.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = idx;
                        break;
                    }
                }
                _ => {}
            }
        }
        let inner_low = after[..end].to_ascii_lowercase();
        const AUTH_KEYWORDS: &[&str] = &[
            "auth",
            "user",
            "session",
            "token",
            "jwt",
            "role",
            "perm",
            "login",
            "security",
            "bearer",
            "oauth",
            "admin",
            "credential",
            "api_key",
            "apikey",
        ];
        if AUTH_KEYWORDS.iter().any(|kw| inner_low.contains(kw)) {
            return true;
        }
        rest = if end < after.len() {
            &after[end + 1..]
        } else {
            ""
        };
    }
    false
}

fn fastapi_router_has_auth(src: &str) -> bool {
    let mut rest = src;
    while let Some(idx) = rest.find("APIRouter(") {
        let after = &rest[idx + "APIRouter(".len()..];
        let mut depth = 1usize;
        let mut end = after.len();
        for (i, ch) in after.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        if has_python_auth_dependency(&after[..end]) {
            return true;
        }
        rest = if end < after.len() {
            &after[end + 1..]
        } else {
            ""
        };
    }
    false
}

fn py_route_has_auth(lines: &[&str], decorator_idx: usize) -> bool {
    let mut snippet = String::new();
    // Inspect adjacent decorators right above `decorator_idx`
    let mut k = decorator_idx;
    while k > 0 && decorator_idx - k <= 4 {
        k -= 1;
        let t = lines[k].trim();
        if t.starts_with('@') {
            snippet.push_str(t);
            snippet.push('\n');
        } else if !t.is_empty() && !t.starts_with('#') {
            break;
        }
    }
    // Inspect this decorator line, stacked decorators below, and the handler `def` signature
    let mut saw_def = false;
    let mut paren_depth = 0i32;
    for line in lines
        .iter()
        .take(std::cmp::min(lines.len(), decorator_idx + 16))
        .skip(decorator_idx)
    {
        let t = line.trim();
        snippet.push_str(t);
        snippet.push('\n');
        if t.starts_with("async def ") || t.starts_with("def ") {
            saw_def = true;
        }
        if saw_def {
            for ch in t.chars() {
                match ch {
                    '(' => paren_depth += 1,
                    ')' => paren_depth -= 1,
                    _ => {}
                }
            }
            if paren_depth <= 0 && t.ends_with(':') {
                break;
            }
        }
    }
    has_python_auth_dependency(&snippet)
}

fn extract_dep_version(text: &str, pkg: &str) -> Option<String> {
    let pkg_low = pkg.to_ascii_lowercase();
    for line in text.lines() {
        let low = line.to_ascii_lowercase();
        if let Some(pos) = low.find(&pkg_low) {
            let after = &line[pos + pkg_low.len()..];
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
    let mut end = std::cmp::min(src.len(), idx + 200);
    while end > idx && !src.is_char_boundary(end) {
        end -= 1;
    }
    let slice = &src[idx..end];
    let p_idx = slice.find("prefix")?;
    extract_first_quoted(&slice[p_idx..])
}

fn parse_fastapi_or_flask_decorator(trimmed: &str) -> Option<(Vec<String>, String)> {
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
                return Some((vec![method.to_string()], normalize_django_route(&path)));
            }
        }
    }
    for needle in [".route(", ".api_route("] {
        if let Some(pos) = trimmed.find(needle) {
            let args = &trimmed[pos + needle.len()..];
            if let Some(path) = extract_first_quoted(args) {
                let mut methods = Vec::new();
                if let Some(m_pos) = args.find("methods") {
                    let slice = &args[m_pos..];
                    for verb in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
                        if slice.contains(&format!("\"{verb}\""))
                            || slice.contains(&format!("'{verb}'"))
                        {
                            methods.push(verb.to_string());
                        }
                    }
                }
                if methods.is_empty() {
                    methods.push("GET".to_string());
                }
                return Some((methods, normalize_django_route(&path)));
            }
        }
    }
    None
}

fn find_next_py_def_name(lines: &[&str], decorator_idx: usize) -> Option<String> {
    for line in lines
        .iter()
        .take(std::cmp::min(lines.len(), decorator_idx + 8))
        .skip(decorator_idx + 1)
    {
        let t = line.trim();
        if t.is_empty() || t.starts_with('@') || t.starts_with('#') {
            continue;
        }
        let rest = t.strip_prefix("async def ").or_else(|| t.strip_prefix("def "))?;
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        return if name.is_empty() { None } else { Some(name) };
    }
    None
}

fn parse_django_path_call(trimmed: &str) -> Option<(String, Option<String>)> {
    if trimmed.starts_with("path(") || trimmed.starts_with("re_path(") {
        let open = trimmed.find('(')?;
        let args = &trimmed[open + 1..];
        let route = extract_first_quoted(args)?;
        let handler = args.find(',').and_then(|comma| {
            let second = args[comma + 1..].trim();
            let token = second
                .split(|c: char| c == ',' || c == ')' || c.is_whitespace())
                .next()
                .unwrap_or("")
                .trim();
            let without_as_view = token.strip_suffix(".as_view()").unwrap_or(token);
            let ident = without_as_view.rsplit('.').next().unwrap_or("").trim();
            let clean: String = ident
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if clean.is_empty() || clean == "include" {
                None
            } else {
                Some(clean)
            }
        });
        return Some((route, handler));
    }
    None
}

fn extract_first_quoted(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'"' || q == b'\'' {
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
                return Some(s[start..j].to_string());
            }
            return None;
        }
        i += 1;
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
        let dir = std::env::temp_dir().join(format!("yanluo_py_rt_{ts}"));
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

    #[test]
    fn extracts_python_native_comments_and_end_of_function_stories() {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("yanluo_py_native_{ts}"));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(
            dir.join("pyproject.toml"),
            "[project]\ndependencies = [\"fastapi>=0.115.0\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("app/main.py"),
            r#"from fastapi import FastAPI
app = FastAPI()

# @state TaskItem
# @always status == "done" => title != ""

@app.get("/tasks")
async def tasks_page():
    return "<h1>Tasks</h1>"
    # @story Manage tasks in FastAPI
    # @step expect visible "tasks-heading"
    # @cleanup api DELETE /api/tasks/{{run_id}} -> 204

@app.get("/api/health")
async def health():
    """
    @http GET /api/health within 1s
      ok: status 200, fields { status }
    """
    return {"status": "ok"}
"#,
        )
        .unwrap();

        let plugin = PythonRuntimePlugin;
        let mut spec = ProjectSpec {
            project_name: "py-tasks".into(),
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

        assert!(spec.pages.iter().any(|p| p.route == "/tasks"));
        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.states.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn distinguishes_db_depends_from_auth_depends_and_handles_utf8_and_earliest_quote() {
        // UTF-8 safety: Turkish 'İ' changes byte length in Unicode to_lowercase()
        assert_eq!(
            extract_dep_version("# İstanbul comment\n# İ fastapi==0.115.0\n", "fastapi").as_deref(),
            Some("0.115.0")
        );
        // UTF-8 char-boundary safety around 200-byte slice in extract_fastapi_router_prefix
        let mut long_src = String::from("router = APIRouter(prefix='/api/utf8', ");
        while long_src.len() < 198 {
            long_src.push('a');
        }
        long_src.push_str("你好世界)");
        assert_eq!(
            extract_fastapi_router_prefix(&long_src).as_deref(),
            Some("/api/utf8")
        );
        // Earliest quote wins: single-quoted route before double-quoted tags
        assert_eq!(
            extract_first_quoted("'/api/items', tags=[\"items\"]").as_deref(),
            Some("/api/items")
        );

        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("yanluo_py_auth_dep_{ts}"));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(
            dir.join("pyproject.toml"),
            "[project]\ndependencies = [\"fastapi>=0.115.0\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("app/routes.py"),
            r#"from fastapi import APIRouter, Depends
router = APIRouter(prefix='/api', tags=["main"])

@router.get('/public', tags=["public"])
async def public_items(db=Depends(get_db)):
    return []

@router.get('/private', tags=["private"])
async def private_items(db=Depends(get_db), user=Depends(get_current_user)):
    return []
"#,
        )
        .unwrap();

        let plugin = PythonRuntimePlugin;
        let mut spec = ProjectSpec {
            project_name: "py-auth".into(),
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

        let public_r = spec
            .api_routes
            .iter()
            .find(|r| r.route == "/api/public")
            .expect("/api/public extracted");
        assert!(!public_r.requires_auth, "Depends(get_db) must NOT mark route as auth");

        let private_r = spec
            .api_routes
            .iter()
            .find(|r| r.route == "/api/private")
            .expect("/api/private extracted");
        assert!(private_r.requires_auth, "Depends(get_current_user) MUST mark route as auth");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
