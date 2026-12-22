use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use oxc_ast::ast::Program;
use walkdir::WalkDir;

use yanluo_ir::{
    ApiMethodSchema, ApiParamSchema, ApiRouteSpec, PageRoute, ProjectSpec, RuntimeInfo,
    RuntimeModuleInfo, RuntimeWatchConfig, SourceLocation,
};

use super::{RuntimeOptions, RuntimePlugin, WatchImpact};
use crate::native_comments::{extract_native_contracts_into_spec, CommentLang, RouteHints};

/// Modular runtime plugin for Elixir / Phoenix (including LiveView and umbrella/monorepo `apps/web`).
pub struct PhoenixRuntimePlugin;

impl PhoenixRuntimePlugin {
    fn find_mix_files(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let root_mix = root.join("mix.exs");
        if root_mix.exists() {
            found.push(root_mix);
        }
        let apps_dir = root.join("apps");
        if let Ok(entries) = std::fs::read_dir(&apps_dir) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("mix.exs");
                if candidate.exists() {
                    found.push(candidate);
                }
            }
        }
        found
    }

    fn detect_phoenix(root: &Path) -> Option<(Vec<String>, Option<String>)> {
        let mix_files = Self::find_mix_files(root);
        if mix_files.is_empty() {
            return None;
        }
        let mut signals = Vec::new();
        let mut version: Option<String> = None;
        let mut has_phoenix = false;

        for mf in &mix_files {
            let Ok(raw) = std::fs::read_to_string(mf) else {
                continue;
            };
            if raw.contains("{:phoenix,") || raw.contains("phoenix_live_view") {
                has_phoenix = true;
                let rel = mf
                    .strip_prefix(root)
                    .unwrap_or(mf)
                    .to_string_lossy()
                    .replace('\\', "/");
                signals.push(format!("{rel}: Phoenix detected"));
                if version.is_none() {
                    for line in raw.lines() {
                        if let Some(idx) = line.find("{:phoenix,") {
                            let after = &line[idx + "{:phoenix,".len()..];
                            if let Some(v) = extract_quoted(after) {
                                version = Some(
                                    v.trim_start_matches(&['~', '>', '=', ' '][..]).to_string(),
                                );
                                break;
                            }
                        }
                    }
                }
                if raw.contains("phoenix_live_view") {
                    signals.push("Phoenix LiveView enabled".to_string());
                }
            }
        }

        if has_phoenix {
            Some((signals, version))
        } else {
            None
        }
    }

    fn build_modules() -> Vec<RuntimeModuleInfo> {
        vec![
            RuntimeModuleInfo {
                id: "phoenix.live_routes".to_string(),
                name: "Phoenix LiveView & Browser Routes".to_string(),
                description: "Extracts live/get routes and scope prefixes from router.ex for browser checks"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "phoenix.api_routes".to_string(),
                name: "Phoenix API & Webhook Routes".to_string(),
                description: "Extracts /api, resources, webhooks & MCP endpoints from router.ex"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "phoenix.auth_pipelines".to_string(),
                name: "Pipeline & LiveSession Auth Detection".to_string(),
                description: "Detects require_authenticated_user, api_key, crawler & admin guards"
                    .to_string(),
                enabled: true,
                stats: None,
            },
            RuntimeModuleInfo {
                id: "phoenix.native_comments".to_string(),
                name: "Native Elixir Contract Comments".to_string(),
                description: "Extracts @http, @state, @always and end-of-function @story from # comments and @doc blocks"
                    .to_string(),
                enabled: true,
                stats: None,
            },
        ]
    }

    fn build_watch_config() -> RuntimeWatchConfig {
        RuntimeWatchConfig {
            watch_paths: vec![
                "lib".to_string(),
                "apps/web/lib".to_string(),
                "apps/web/assets".to_string(),
            ],
            ignore_patterns: vec![
                "_build".to_string(),
                "deps".to_string(),
                "node_modules".to_string(),
                ".git".to_string(),
                ".yanluo".to_string(),
            ],
            extensions: vec![
                ".ex".to_string(),
                ".heex".to_string(),
                ".js".to_string(),
                ".ts".to_string(),
            ],
            strategy_description:
                "Watches Phoenix router/controllers/LiveViews and targets Browser or HTTP / API checks."
                    .to_string(),
        }
    }
}

impl RuntimePlugin for PhoenixRuntimePlugin {
    fn id(&self) -> &'static str {
        "elixir-phoenix"
    }

    fn name(&self) -> &'static str {
        "Elixir (Phoenix / LiveView)"
    }

    fn detect(&self, root: &Path, _pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        let (signals, version) = Self::detect_phoenix(root)?;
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
        let scan_live = opts.is_module_enabled("phoenix.live_routes");
        let scan_api = opts.is_module_enabled("phoenix.api_routes");
        let detect_auth = opts.is_module_enabled("phoenix.auth_pipelines");
        let scan_comments = opts.is_module_enabled("phoenix.native_comments");

        let mut ex_files: Vec<(String, String)> = Vec::new();
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | "_build" | "deps" | "node_modules" | "test" | "e2e" | "priv" | ".yanluo"
                )
            })
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("ex") {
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
            ex_files.push((rel, src));
        }
        ex_files.sort_by(|a, b| a.0.cmp(&b.0));

        let mut api_by_route: BTreeMap<String, ApiRouteSpec> = BTreeMap::new();
        let mut page_routes: BTreeMap<String, PageRoute> = BTreeMap::new();
        let mut route_hints = RouteHints::default();

        let scan_cfg = PhoenixScanConfig {
            scan_live,
            scan_api,
            detect_auth,
        };
        let mut collector = PhoenixRouteCollector {
            api_by_route: &mut api_by_route,
            page_routes: &mut page_routes,
            route_hints: &mut route_hints,
        };
        for (rel, src) in &ex_files {
            let fname = rel.rsplit('/').next().unwrap_or(rel);
            if fname != "router.ex" {
                continue;
            }
            parse_phoenix_router(rel, src, &scan_cfg, &mut collector);
        }

        for (_, api) in api_by_route {
            if !spec.api_routes.iter().any(|r| r.route == api.route) {
                spec.api_routes.push(api);
            }
        }
        for (_, page) in page_routes {
            if !spec.pages.iter().any(|p| p.route == page.route) {
                spec.pages.push(page);
            }
        }

        if scan_comments {
            for (rel, src) in &ex_files {
                extract_native_contracts_into_spec(
                    CommentLang::Elixir,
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
                "phoenix.live_routes" => {
                    m.stats = Some(format!("{} pages / LiveViews", spec.pages.len()));
                }
                "phoenix.api_routes" => {
                    m.stats = Some(format!("{} API endpoints", spec.api_routes.len()));
                }
                "phoenix.auth_pipelines" => {
                    m.stats = Some(format!("{auth_count} protected API routes"));
                }
                "phoenix.native_comments" => {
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
        if low.contains("/api/") || low.contains("controller.ex") {
            return Some(WatchImpact {
                rule: "Phoenix Controller / API".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Phoenix controller changed → verify HTTP / API routes".to_string(),
            });
        }
        if low.ends_with(".heex") || low.contains("_live") || low.contains("/live/") {
            return Some(WatchImpact {
                rule: "Phoenix LiveView / Template".to_string(),
                engine_filter: "browser".to_string(),
                reason: "LiveView template/module changed → run Browser checks".to_string(),
            });
        }
        None
    }
}

#[derive(Debug, Clone)]
struct ScopeFrame {
    prefix: String,
    is_api: bool,
    is_auth: bool,
    is_dev: bool,
    kind: &'static str,
}

struct PhoenixScanConfig {
    scan_live: bool,
    scan_api: bool,
    detect_auth: bool,
}

struct PhoenixRouteCollector<'a> {
    api_by_route: &'a mut BTreeMap<String, ApiRouteSpec>,
    page_routes: &'a mut BTreeMap<String, PageRoute>,
    route_hints: &'a mut RouteHints,
}

fn strip_elixir_inline_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                in_str = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_str = Some(b);
        } else if b == b'#' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn extract_elixir_atom_list_after(s: &str, key: &str) -> Option<Vec<String>> {
    let idx = s.find(key)?;
    let after = s[idx + key.len()..].trim_start();
    let bracket = after.strip_prefix('[')?;
    let close = bracket.find(']')?;
    let inner = &bracket[..close];
    let atoms: Vec<String> = inner
        .split(',')
        .filter_map(|item| {
            let tok = item.trim().strip_prefix(':')?;
            let clean: String = tok
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if clean.is_empty() { None } else { Some(clean) }
        })
        .collect();
    Some(atoms)
}

fn parse_phoenix_resource_actions(after_path: &str) -> Vec<&'static str> {
    let mut actions = vec!["index", "create", "show", "update", "delete"];
    if let Some(only) = extract_elixir_atom_list_after(after_path, "only:") {
        actions.retain(|act| only.iter().any(|o| o == act));
    }
    if let Some(except) = extract_elixir_atom_list_after(after_path, "except:") {
        actions.retain(|act| !except.iter().any(|e| e == act));
    }
    actions
}

fn parse_phoenix_router(
    rel_file: &str,
    src: &str,
    cfg: &PhoenixScanConfig,
    collector: &mut PhoenixRouteCollector<'_>,
) {
    let scan_live = cfg.scan_live;
    let scan_api = cfg.scan_api;
    let detect_auth = cfg.detect_auth;
    let mut stack: Vec<ScopeFrame> = Vec::new();
    let mut pending_live_session_auth = false;

    for (line_idx, raw_line) in src.lines().enumerate() {
        let trimmed = strip_elixir_inline_comment(raw_line).trim();
        if trimmed.is_empty() {
            continue;
        }

        // Track block opens (`do` at end of line)
        if trimmed.starts_with("scope ") && trimmed.ends_with(" do") {
            let prefix = extract_quoted(trimmed.strip_prefix("scope ").unwrap_or(""))
                .unwrap_or_else(|| "/".to_string());
            let parent = stack.last();
            let full_prefix = join_paths(parent.map(|p| p.prefix.as_str()).unwrap_or(""), &prefix);
            let is_api = parent.map(|p| p.is_api).unwrap_or(false)
                || full_prefix == "/api"
                || full_prefix.starts_with("/api/")
                || full_prefix == "/hb";
            let is_dev = parent.map(|p| p.is_dev).unwrap_or(false) || full_prefix.starts_with("/dev");
            let is_auth = parent.map(|p| p.is_auth).unwrap_or(false);
            stack.push(ScopeFrame {
                prefix: full_prefix,
                is_api,
                is_auth,
                is_dev,
                kind: "scope",
            });
            continue;
        }

        if trimmed.starts_with("live_session ") {
            let is_auth = trimmed.contains(":require_authenticated_user")
                || trimmed.contains(":platform_admin")
                || trimmed.contains("ensure_authenticated");
            if trimmed.ends_with(" do") {
                let parent = stack.last();
                stack.push(ScopeFrame {
                    prefix: parent.map(|p| p.prefix.clone()).unwrap_or_default(),
                    is_api: false,
                    is_auth: parent.map(|p| p.is_auth).unwrap_or(false) || is_auth,
                    is_dev: parent.map(|p| p.is_dev).unwrap_or(false),
                    kind: "live_session",
                });
            } else {
                pending_live_session_auth = is_auth;
            }
            continue;
        }

        // Multiline `live_session ... do` closing header line
        if trimmed.ends_with(" do")
            && !trimmed.starts_with("defmodule ")
            && !trimmed.starts_with("pipeline ")
            && !trimmed.starts_with("if ")
        {
            let parent = stack.last();
            stack.push(ScopeFrame {
                prefix: parent.map(|p| p.prefix.clone()).unwrap_or_default(),
                is_api: parent.map(|p| p.is_api).unwrap_or(false),
                is_auth: parent.map(|p| p.is_auth).unwrap_or(false) || pending_live_session_auth,
                is_dev: parent.map(|p| p.is_dev).unwrap_or(false),
                kind: "block",
            });
            pending_live_session_auth = false;
            continue;
        }

        if (trimmed.starts_with("pipeline ") || trimmed.starts_with("if ")) && trimmed.ends_with(" do") {
            let parent = stack.last();
            let is_dev = parent.map(|p| p.is_dev).unwrap_or(false) || trimmed.contains(":dev_routes");
            stack.push(ScopeFrame {
                prefix: parent.map(|p| p.prefix.clone()).unwrap_or_default(),
                is_api: parent.map(|p| p.is_api).unwrap_or(false),
                is_auth: parent.map(|p| p.is_auth).unwrap_or(false),
                is_dev,
                kind: "other",
            });
            continue;
        }

        if trimmed == "end" {
            stack.pop();
            continue;
        }

        if trimmed.starts_with("pipe_through ") {
            if let Some(frame) = stack.last_mut() {
                if trimmed.contains(":api") || trimmed.contains(":mcp") || trimmed.contains(":crawler") {
                    frame.is_api = true;
                }
                if trimmed.contains(":require_authenticated_user")
                    || trimmed.contains(":api_key")
                    || trimmed.contains(":crawler")
                    || trimmed.contains(":platform_admin")
                {
                    frame.is_auth = true;
                }
            }
            continue;
        }

        let Some(frame) = stack.last().cloned() else {
            continue;
        };
        if frame.is_dev || frame.kind == "other" {
            continue;
        }

        // `live "/app/uptime", MonitorLive.Index, :index`
        if let Some(rest) = trimmed.strip_prefix("live ") {
            if scan_live {
                if let Some((sub, after_path)) = extract_quoted_with_rest(rest) {
                    let full = normalize_phoenix_route(&join_paths(&frame.prefix, &sub));
                    let lv_mod = extract_phoenix_target_module(after_path);
                    if let Some(ref m) = lv_mod {
                        collector.route_hints.add_container(m, &full);
                    }
                    let dyn_params = extract_path_params(&full)
                        .into_iter()
                        .map(|p| p.name)
                        .collect();
                    collector.page_routes.entry(full.clone()).or_insert_with(|| PageRoute {
                        route: full,
                        file_path: rel_file.to_string(),
                        component_name: lv_mod,
                        imported_components: Vec::new(),
                        dynamic_imports: Vec::new(),
                        dynamic_params: dyn_params,
                        is_async_rsc: false,
                        is_client: true,
                    });
                }
            }
            continue;
        }

        // `resources "/monitors", MonitorController, only: [:index, :show, :create, :update, :delete]`
        if let Some(rest) = trimmed.strip_prefix("resources ") {
            if scan_api && frame.is_api {
                if let Some((sub, after_path)) = extract_quoted_with_rest(rest) {
                    let base = normalize_phoenix_route(&join_paths(&frame.prefix, &sub));
                    let item = normalize_phoenix_route(&format!("{base}/[id]"));
                    let actions = parse_phoenix_resource_actions(after_path);
                    if let Some(ctrl) = extract_phoenix_target_module(after_path) {
                        collector.route_hints.add_container(&ctrl, &base);
                        for act in &actions {
                            let target = if matches!(*act, "index" | "create") {
                                &base
                            } else {
                                &item
                            };
                            collector.route_hints.add_qualified(&ctrl, act, target);
                        }
                    }
                    let is_auth = detect_auth && frame.is_auth;
                    for act in actions {
                        match act {
                            "index" => insert_phoenix_api(
                                collector.api_by_route,
                                rel_file,
                                line_idx + 1,
                                "GET",
                                &base,
                                is_auth,
                            ),
                            "create" => insert_phoenix_api(
                                collector.api_by_route,
                                rel_file,
                                line_idx + 1,
                                "POST",
                                &base,
                                is_auth,
                            ),
                            "show" => insert_phoenix_api(
                                collector.api_by_route,
                                rel_file,
                                line_idx + 1,
                                "GET",
                                &item,
                                is_auth,
                            ),
                            "update" => {
                                insert_phoenix_api(
                                    collector.api_by_route,
                                    rel_file,
                                    line_idx + 1,
                                    "PUT",
                                    &item,
                                    is_auth,
                                );
                                insert_phoenix_api(
                                    collector.api_by_route,
                                    rel_file,
                                    line_idx + 1,
                                    "PATCH",
                                    &item,
                                    is_auth,
                                );
                            }
                            "delete" => insert_phoenix_api(
                                collector.api_by_route,
                                rel_file,
                                line_idx + 1,
                                "DELETE",
                                &item,
                                is_auth,
                            ),
                            _ => {}
                        }
                    }
                }
            }
            continue;
        }

        // HTTP verb lines: `get "/...", ...`, `post "/...", ...`, etc.
        let verb_map = [
            ("get ", "GET"),
            ("post ", "POST"),
            ("put ", "PUT"),
            ("patch ", "PATCH"),
            ("delete ", "DELETE"),
        ];
        for (prefix, method) in verb_map {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                if let Some((sub, after_path)) = extract_quoted_with_rest(rest) {
                    let full = normalize_phoenix_route(&join_paths(&frame.prefix, &sub));
                    let (ctrl_opt, action_opt) = extract_phoenix_controller_action(after_path);
                    if let Some(ref ctrl) = ctrl_opt {
                        if let Some(ref act) = action_opt {
                            collector.route_hints.add_qualified(ctrl, act, &full);
                        } else {
                            collector.route_hints.add_container(ctrl, &full);
                        }
                    }
                    let is_auth = detect_auth && frame.is_auth;
                    let is_api_route = frame.is_api
                        || full.starts_with("/api/")
                        || full.starts_with("/.well-known/")
                        || full == "/mcp"
                        || full.starts_with("/oauth/");

                    if is_api_route {
                        if scan_api {
                            insert_phoenix_api(
                                collector.api_by_route,
                                rel_file,
                                line_idx + 1,
                                method,
                                &full,
                                is_auth,
                            );
                        }
                    } else if method == "GET"
                        && scan_live
                        && !full.ends_with(".pdf")
                        && !full.ends_with(".txt")
                        && !full.ends_with(".xml")
                        && !full.contains("/callback")
                        && !full.contains("/og-image")
                    {
                        let dyn_params = extract_path_params(&full)
                            .into_iter()
                            .map(|p| p.name)
                            .collect();
                        collector.page_routes.entry(full.clone()).or_insert_with(|| PageRoute {
                            route: full,
                            file_path: rel_file.to_string(),
                            component_name: ctrl_opt,
                            imported_components: Vec::new(),
                            dynamic_imports: Vec::new(),
                            dynamic_params: dyn_params,
                            is_async_rsc: false,
                            is_client: false,
                        });
                    }
                }
                break;
            }
        }
    }
}

fn insert_phoenix_api(
    api_by_route: &mut BTreeMap<String, ApiRouteSpec>,
    rel_file: &str,
    line: usize,
    method: &str,
    route: &str,
    auth_required: bool,
) {
    let path_params = extract_path_params(route);
    let entry = api_by_route
        .entry(route.to_string())
        .or_insert_with(|| ApiRouteSpec {
            route: route.to_string(),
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

fn join_paths(prefix: &str, sub: &str) -> String {
    let p = prefix.trim_end_matches('/');
    let s = sub.trim_start_matches('/');
    if p.is_empty() && s.is_empty() {
        "/".to_string()
    } else if s.is_empty() {
        if p.starts_with('/') { p.to_string() } else { format!("/{p}") }
    } else if p.is_empty() {
        format!("/{s}")
    } else {
        format!("{p}/{s}")
    }
}

fn normalize_phoenix_route(route: &str) -> String {
    let mut segs = Vec::new();
    for seg in route.split('/') {
        if seg.is_empty() {
            continue;
        }
        if let Some(inner) = seg.strip_prefix(':') {
            segs.push(format!("[{inner}]"));
        } else {
            segs.push(seg.to_string());
        }
    }
    if segs.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", segs.join("/"))
    }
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

fn extract_quoted_with_rest(s: &str) -> Option<(String, &str)> {
    let start = s.find('"')?;
    let rest = &s[start + 1..];
    let end = rest.find('"')?;
    Some((rest[..end].to_string(), &rest[end + 1..]))
}

fn extract_quoted(s: &str) -> Option<String> {
    extract_quoted_with_rest(s).map(|(q, _)| q)
}

fn extract_phoenix_target_module(after_path: &str) -> Option<String> {
    let comma = after_path.find(',')?;
    let rest = after_path[comma + 1..].trim();
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
        .collect();
    if token.is_empty() { None } else { Some(token) }
}

fn extract_phoenix_controller_action(after_path: &str) -> (Option<String>, Option<String>) {
    let Some(comma1) = after_path.find(',') else {
        return (None, None);
    };
    let rest1 = after_path[comma1 + 1..].trim();
    let module: String = rest1
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
        .collect();
    let action = rest1.find(',').and_then(|comma2| {
        let rest2 = rest1[comma2 + 1..].trim();
        let after_colon = rest2.strip_prefix(':')?;
        let name: String = after_colon
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() { None } else { Some(name) }
    });
    (
        if module.is_empty() { None } else { Some(module) },
        action,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_phoenix_umbrella_and_extracts_live_and_api_routes() {
        let tmp = std::env::temp_dir().join(format!("yanluo_phx_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("apps/web/lib/demo_web")).unwrap();
        std::fs::write(
            tmp.join("apps/web/mix.exs"),
            r#"defmodule Demo.MixProject do
  def deps do
    [{:phoenix, "~> 1.7.14"}, {:phoenix_live_view, "~> 1.0"}]
  end
end
"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("apps/web/lib/demo_web/router.ex"),
            r#"defmodule DemoWeb.Router do
  scope "/", DemoWeb do
    pipe_through :browser
    get "/", PageController, :home
    get "/pricing", MarketingController, :pricing
  end
  scope "/", DemoWeb do
    pipe_through [:browser, :require_authenticated_user]
    live_session :require_authenticated_user do
      live "/app", DashboardLive, :index
      live "/app/uptime/:id", MonitorLive.Show, :show
    end
  end
  scope "/api", DemoWeb.API do
    pipe_through :api
    get "/v1/openapi.json", ApiDocsController, :openapi
    scope "/v1" do
      pipe_through :api_key
      resources "/monitors", MonitorController, only: [:index, :show, :create]
    end
  end
end
"#,
        )
        .unwrap();

        let plugin = PhoenixRuntimePlugin;
        let info = plugin.detect(&tmp, None).expect("Phoenix should be detected");
        assert_eq!(info.id, "elixir-phoenix");
        assert_eq!(info.version.as_deref(), Some("1.7.14"));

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

        assert!(spec.pages.iter().any(|p| p.route == "/"));
        assert!(spec.pages.iter().any(|p| p.route == "/pricing"));
        assert!(spec.pages.iter().any(|p| p.route == "/app"));
        assert!(spec.pages.iter().any(|p| p.route == "/app/uptime/[id]"));

        let openapi = spec.api_routes.iter().find(|a| a.route == "/api/v1/openapi.json").unwrap();
        assert!(!openapi.requires_auth);
        let monitors = spec.api_routes.iter().find(|a| a.route == "/api/v1/monitors").unwrap();
        assert!(monitors.requires_auth);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extracts_elixir_native_comments_and_liveview_end_of_function_stories() {
        let tmp = std::env::temp_dir().join(format!("yanluo_phx_native_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("lib/demo_web/live")).unwrap();
        std::fs::create_dir_all(tmp.join("lib/demo_web/controllers")).unwrap();
        std::fs::write(
            tmp.join("mix.exs"),
            r#"defmodule Demo.MixProject do
  def deps do
    [{:phoenix, "~> 1.7.14"}, {:phoenix_live_view, "~> 1.0"}]
  end
end
"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("lib/demo_web/router.ex"),
            r#"defmodule DemoWeb.Router do
  scope "/", DemoWeb do
    pipe_through :browser
    live "/tasks", TasksLive.Index, :index
  end
  scope "/api", DemoWeb do
    pipe_through :api
    get "/health", TaskController, :health
    resources "/tasks", TaskController, only: [:index, :create, :delete]
  end
end
"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("lib/demo_web/live/tasks_live.ex"),
            r#"defmodule DemoWeb.TasksLive.Index do
  use DemoWeb, :live_view

  def mount(_params, _session, socket) do
    {:ok, assign(socket, tasks: [])}
    # @story Manage tasks in Phoenix LiveView
    # @step expect visible "tasks-heading"
    # @cleanup api DELETE /api/tasks/{{run_id}} -> 204
  end
end
"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("lib/demo_web/controllers/task_controller.ex"),
            r#"defmodule DemoWeb.TaskController do
  # @state TaskState
  # @always status == "done" => title != ""

  @doc """
  @http GET /api/health within 1s
    ok: status 200, fields { status }
  """
  def health(conn, _params) do
    json(conn, %{status: "ok"})
  end
end
"#,
        )
        .unwrap();

        let plugin = PhoenixRuntimePlugin;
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

        assert_eq!(spec.stories.len(), 1);
        assert_eq!(spec.stories[0].target, "/tasks");
        assert_eq!(spec.stories[0].target_kind, "page");
        assert_eq!(spec.http_contracts.len(), 1);
        assert_eq!(spec.states.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn respects_resources_only_except_and_inline_hash_comments() {
        let router_src = r#"defmodule DemoWeb.Router do
  scope "/api", DemoWeb.API do # api root scope
    pipe_through :api # JSON pipeline
    resources "/monitors", MonitorController, only: [:index, :show] # read-only
    resources "/alerts", AlertController, except: [:delete, :update] # create/read
  end # close api scope

  scope "/", DemoWeb do # browser scope
    pipe_through :browser
    get "/about", PageController, :about # static page
  end # close browser scope
end
"#;
        let mut api_by_route = BTreeMap::new();
        let mut page_routes = BTreeMap::new();
        let mut hints = RouteHints::default();
        let cfg = PhoenixScanConfig {
            scan_live: true,
            scan_api: true,
            detect_auth: true,
        };
        let mut collector = PhoenixRouteCollector {
            api_by_route: &mut api_by_route,
            page_routes: &mut page_routes,
            route_hints: &mut hints,
        };
        parse_phoenix_router("router.ex", router_src, &cfg, &mut collector);

        let monitors = api_by_route
            .get("/api/monitors")
            .expect("/api/monitors extracted");
        assert_eq!(monitors.methods, vec!["GET"]);

        let monitor_item = api_by_route
            .get("/api/monitors/[id]")
            .expect("/api/monitors/[id] extracted");
        assert_eq!(monitor_item.methods, vec!["GET"]);

        let alerts = api_by_route
            .get("/api/alerts")
            .expect("/api/alerts extracted");
        assert_eq!(alerts.methods, vec!["GET", "POST"]);

        let alert_item = api_by_route
            .get("/api/alerts/[id]")
            .expect("/api/alerts/[id] extracted");
        assert_eq!(alert_item.methods, vec!["GET"]);
        assert!(!alert_item.methods.contains(&"DELETE".to_string()));
        assert!(!alert_item.methods.contains(&"PUT".to_string()));

        assert!(page_routes.contains_key("/about"));
    }
}
