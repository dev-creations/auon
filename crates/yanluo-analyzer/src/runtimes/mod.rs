pub mod go;
pub mod laravel;
pub mod nextjs;
pub mod nodejs;
pub mod phoenix;
pub mod python;
pub mod rust;

use std::collections::BTreeMap;
use std::path::Path;

use oxc_ast::ast::Program;
use yanluo_ir::{
    ApiMethodSchema, ProjectSpec, RuntimeInfo, RuntimeModuleInfo, RuntimePluginConfig,
    RuntimeWatchConfig,
};

/// Classifies a changed file into the affected verification engine based on the detected runtime.
#[derive(Debug, Clone)]
pub struct WatchImpact {
    pub rule: String,
    pub engine_filter: String,
    pub reason: String,
}

/// Configurable options for the active runtime plugin (from `yanluo.config.json`).
#[derive(Debug, Clone, Default)]
pub struct RuntimeOptions {
    pub adapter: String,
    pub modules: BTreeMap<String, bool>,
}

impl RuntimeOptions {
    pub fn from_config(cfg: &RuntimePluginConfig) -> Self {
        Self {
            adapter: cfg.adapter.clone(),
            modules: cfg.modules.clone(),
        }
    }

    pub fn is_module_enabled(&self, module_id: &str) -> bool {
        self.modules.get(module_id).copied().unwrap_or(true)
    }
}

/// Modular interface for framework/runtime plugins (Next.js, Python FastAPI/Django, PHP Laravel, Generic TS).
pub trait RuntimePlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn detect(&self, root: &Path, pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo>;
    fn default_info(&self, pkg_json: Option<&serde_json::Value>) -> RuntimeInfo;
    fn extract_api_method_schemas(
        &self,
        route: &str,
        source: &str,
        program: &Program<'_>,
        opts: &RuntimeOptions,
    ) -> Vec<ApiMethodSchema>;
    /// Optional project-specific discovery hook (e.g. for non-TS runtimes like Python or Laravel).
    fn discover_project(&self, _root: &Path, _spec: &mut ProjectSpec, _opts: &RuntimeOptions) {}
    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, opts: &RuntimeOptions);
    /// Optional runtime-specific classification of a changed file in watch mode.
    fn classify_watch_change(&self, _rel_path: &str) -> Option<WatchImpact> {
        None
    }
}

/// Central registry of all built-in runtime plugins in auto-detection priority order.
pub fn all_runtime_plugins() -> Vec<Box<dyn RuntimePlugin>> {
    vec![
        Box::new(nextjs::NextJsRuntimePlugin),
        Box::new(phoenix::PhoenixRuntimePlugin),
        Box::new(go::GoRuntimePlugin),
        Box::new(python::PythonRuntimePlugin),
        Box::new(laravel::LaravelRuntimePlugin),
        Box::new(rust::RustRuntimePlugin),
        Box::new(nodejs::NodeJsRuntimePlugin),
        Box::new(GenericTsRuntimePlugin),
    ]
}

pub fn classify_watch_change(runtime_id: &str, rel_path: &str) -> WatchImpact {
    let norm = rel_path.replace('\\', "/");
    let low = norm.to_lowercase();

    if low.ends_with("yanluo.config.json")
        || low.starts_with("next.config.")
        || low == "pyproject.toml"
        || low == "composer.json"
        || low == "go.mod"
        || low == "cargo.toml"
        || low.ends_with("mix.exs")
    {
        return WatchImpact {
            rule: "Configuration changed".to_string(),
            engine_filter: "all".to_string(),
            reason: "Project/runtime configuration updated → re-analyze & verify active engines".to_string(),
        };
    }

    // 1. Delegate to the active RuntimePlugin if it provides custom watch rules
    for plugin in all_runtime_plugins() {
        if plugin.id() == runtime_id {
            if let Some(impact) = plugin.classify_watch_change(&norm) {
                return impact;
            }
            break;
        }
    }

    // 2. Built-in Next.js App Router rules
    if runtime_id == "nextjs-app-router" {
        if low.contains("/api/") && (low.ends_with("/route.ts") || low.ends_with("/route.js")) {
            return WatchImpact {
                rule: "Next.js API Route Handler".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "API route changed → run HTTP / API engine & contract drift checks".to_string(),
            };
        }
        if low.ends_with("/page.tsx")
            || low.ends_with("/page.ts")
            || low.ends_with("/layout.tsx")
            || low.ends_with("/loading.tsx")
            || low.ends_with("/not-found.tsx")
        {
            return WatchImpact {
                rule: "Next.js App Router Page / Layout".to_string(),
                engine_filter: "yanluo-core".to_string(),
                reason: "App Router page/layout changed → verify Yanluo Core & affected route".to_string(),
            };
        }
        if low.starts_with("services/") || low.starts_with("prisma/") || low.contains("/services/") {
            return WatchImpact {
                rule: "Next.js Server Service / Schema".to_string(),
                engine_filter: "http-api".to_string(),
                reason: "Backend service changed → verify HTTP / API engine & contracts".to_string(),
            };
        }
        if low.starts_with("lib/") || low.contains("/lib/") {
            return WatchImpact {
                rule: "Domain Logic (lib/)".to_string(),
                engine_filter: "yanluo-core".to_string(),
                reason: "Domain function changed → verify @case business logic & Yanluo Core".to_string(),
            };
        }
        if low.starts_with("components/") || low.contains("/_components/") {
            return WatchImpact {
                rule: "UI Component".to_string(),
                engine_filter: "yanluo-core".to_string(),
                reason: "UI component changed → verify Static UI & @ui.action".to_string(),
            };
        }
    }

    // 3. Generic fallback
    if low.contains("api/") || low.contains("routes/") || low.contains("server/") {
        return WatchImpact {
            rule: "API / Backend Module".to_string(),
            engine_filter: "http-api".to_string(),
            reason: "Server/API file changed → verify HTTP / API engine".to_string(),
        };
    }
    WatchImpact {
        rule: "Source code changed".to_string(),
        engine_filter: "yanluo-core".to_string(),
        reason: "Source code changed → run Yanluo Core verification".to_string(),
    }
}

pub fn load_package_json(root: &Path) -> Option<serde_json::Value> {
    let raw = std::fs::read_to_string(root.join("package.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Automatically detects the project runtime (or uses the adapter override chosen in `yanluo.config.json`).
pub fn resolve_runtime(root: &Path, opts: &RuntimeOptions) -> (Box<dyn RuntimePlugin>, RuntimeInfo) {
    let pkg_json = load_package_json(root);
    let requested = opts.adapter.trim();

    // 1. Explicit user override in yanluo.config.json
    if !requested.is_empty() && requested != "auto" {
        for plugin in all_runtime_plugins() {
            if plugin.id() == requested {
                let mut info = plugin
                    .detect(root, pkg_json.as_ref())
                    .unwrap_or_else(|| plugin.default_info(pkg_json.as_ref()));
                apply_module_overrides(&mut info, opts);
                return (plugin, info);
            }
        }
    }

    // 2. Auto-detect in priority order (Next.js -> Python FastAPI/Django -> PHP Laravel -> Generic TS)
    for plugin in all_runtime_plugins() {
        if let Some(mut info) = plugin.detect(root, pkg_json.as_ref()) {
            apply_module_overrides(&mut info, opts);
            return (plugin, info);
        }
    }

    let generic = GenericTsRuntimePlugin;
    let info = generic.build_info(pkg_json.as_ref(), opts);
    (Box::new(generic), info)
}

fn apply_module_overrides(info: &mut RuntimeInfo, opts: &RuntimeOptions) {
    for m in &mut info.modules {
        if let Some(&override_val) = opts.modules.get(&m.id) {
            m.enabled = override_val;
        }
    }
    for r in &mut info.warning_rules {
        if let Some(mod_id) = &r.module_id {
            if let Some(&override_val) = opts.modules.get(mod_id) {
                r.enabled = override_val;
            }
        }
        if let Some(&rule_override) = opts.modules.get(&r.id) {
            r.enabled = rule_override;
        }
    }
}

/// Fallback runtime for generic TypeScript/React projects.
pub struct GenericTsRuntimePlugin;

impl GenericTsRuntimePlugin {
    fn build_info(&self, pkg_json: Option<&serde_json::Value>, opts: &RuntimeOptions) -> RuntimeInfo {
        let mut signals = Vec::new();
        if let Some(pkg) = pkg_json {
            if let Some(ver) = pkg
                .get("dependencies")
                .and_then(|d| d.get("react"))
                .and_then(|v| v.as_str())
            {
                signals.push(format!("package.json: react@{ver}"));
            }
        }
        if signals.is_empty() {
            signals.push("Standard TypeScript / OXC analysis".to_string());
        }
        let mut info = RuntimeInfo {
            id: self.id().to_string(),
            name: self.name().to_string(),
            version: None,
            signals,
            modules: vec![RuntimeModuleInfo {
                id: "generic.ts_ast".to_string(),
                name: "TypeScript AST & Contracts".to_string(),
                description: "OXC extraction of components, @case logic, @ui.action & @story".to_string(),
                enabled: true,
                stats: None,
            }],
            watch: Some(RuntimeWatchConfig {
                watch_paths: vec![
                    "src".to_string(),
                    "components".to_string(),
                    "lib".to_string(),
                    "pages".to_string(),
                ],
                ignore_patterns: vec![
                    "node_modules".to_string(),
                    ".git".to_string(),
                    ".yanluo".to_string(),
                    "dist".to_string(),
                    "build".to_string(),
                    "coverage".to_string(),
                ],
                extensions: vec![
                    ".ts".to_string(),
                    ".tsx".to_string(),
                    ".js".to_string(),
                    ".jsx".to_string(),
                    ".mjs".to_string(),
                ],
                strategy_description: "Watches src/, components/, lib/ and targets Yanluo Core or HTTP/API accordingly."
                    .to_string(),
            }),
            warning_rules: Vec::new(),
        };
        apply_module_overrides(&mut info, opts);
        info
    }
}

impl RuntimePlugin for GenericTsRuntimePlugin {
    fn id(&self) -> &'static str {
        "generic-ts"
    }

    fn name(&self) -> &'static str {
        "TypeScript / React (Generic)"
    }

    fn detect(&self, _root: &Path, pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        Some(self.build_info(pkg_json, &RuntimeOptions::default()))
    }

    fn default_info(&self, pkg_json: Option<&serde_json::Value>) -> RuntimeInfo {
        self.build_info(pkg_json, &RuntimeOptions::default())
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

    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, _opts: &RuntimeOptions) {
        if let Some(m) = info.modules.first_mut() {
            m.stats = Some(format!(
                "{} comp., {} @case, {} @story",
                spec.ui_components.len(),
                spec.logic_cases.len(),
                spec.stories.len()
            ));
        }
    }
}
