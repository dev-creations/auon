use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Project-wide modular Yanluo configuration (`yanluo.config.json`):
/// cleanly separates storage/AI logs, runtime adapters, engine plugins (Yanluo Core, HTTP/API, Multi-Browser),
/// auth plugins (e.g. `cookie-login`, `bearer-token`, `custom-cookie`), and test accounts including their `.env` mappings from engine code.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct YanluoProjectConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub plugins: PluginsConfig,
    #[serde(default = "default_accounts")]
    pub accounts: Vec<AccountConfig>,
    #[serde(default, skip_serializing_if = "HooksConfig::is_empty")]
    pub hooks: HooksConfig,
}

fn default_schema_version() -> u32 {
    2
}

impl Default for YanluoProjectConfig {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            storage: StorageConfig::default(),
            plugins: PluginsConfig::default(),
            accounts: default_accounts(),
            hooks: HooksConfig::default(),
        }
    }
}

fn default_hook_timeout_ms() -> u64 {
    30_000
}

/// Optional deterministic shell lifecycle hooks (e.g. database seeding/reset around suites or stories).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HooksConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_suite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_suite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_story: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_story: Option<String>,
    #[serde(default = "default_hook_timeout_ms")]
    pub timeout_ms: u64,
}

impl Default for HooksConfig {
    fn default() -> Self {
        Self {
            before_suite: None,
            after_suite: None,
            before_story: None,
            after_story: None,
            timeout_ms: default_hook_timeout_ms(),
        }
    }
}

impl HooksConfig {
    pub fn is_empty(&self) -> bool {
        let blank = |opt: &Option<String>| {
            opt.as_deref().map(str::trim).unwrap_or("").is_empty()
        };
        blank(&self.before_suite)
            && blank(&self.after_suite)
            && blank(&self.before_story)
            && blank(&self.after_story)
    }
}

/// Configurable local storage & AI log path (default: `.yanluo/`, automatically gitignored).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StorageConfig {
    /// Base directory for local Yanluo data (SQLite history + logs), default: `".yanluo"`
    #[serde(default = "default_storage_dir")]
    pub dir: String,
    /// Automatically creates `<dir>/.gitignore` with `*` so local data stays out of version control
    #[serde(default = "default_true")]
    pub auto_gitignore: bool,
    /// Automatically writes AI-readable logs (`last-run.json`, `failures.md`, `events.jsonl`)
    #[serde(default = "default_true")]
    pub logs_enabled: bool,
    /// Optional custom log path (relative to project or absolute); default: `<storage.dir>/logs`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logs_dir: Option<String>,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            dir: default_storage_dir(),
            auto_gitignore: true,
            logs_enabled: true,
            logs_dir: None,
        }
    }
}

impl StorageConfig {
    /// Ensures `dir` and `logs_dir` stay strictly inside the project root (no absolute paths or `..`).
    pub fn validate(&self) -> Result<(), String> {
        let dir = self.dir.trim();
        if !dir.is_empty() && !is_safe_relative_storage_path(dir) {
            return Err(format!(
                "Invalid storage.dir '{dir}': must be a relative path inside the project without '..'"
            ));
        }
        if let Some(custom) = self.logs_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if !is_safe_relative_storage_path(custom) {
                return Err(format!(
                    "Invalid storage.logs_dir '{custom}': must be a relative path inside the project without '..'"
                ));
            }
        }
        Ok(())
    }

    pub fn resolve_base_dir(&self, project_root: &Path) -> PathBuf {
        let trimmed = self.dir.trim();
        let rel = if !trimmed.is_empty() && is_safe_relative_storage_path(trimmed) {
            trimmed
        } else {
            ".yanluo"
        };
        project_root.join(rel)
    }

    pub fn resolve_logs_dir(&self, project_root: &Path) -> PathBuf {
        if let Some(custom) = self
            .logs_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && is_safe_relative_storage_path(s))
        {
            project_root.join(custom)
        } else {
            self.resolve_base_dir(project_root).join("logs")
        }
    }
}

pub fn is_safe_relative_storage_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return false;
    }
    // Reject Windows-style backslashes or drive prefixes even on Unix hosts
    if trimmed.contains('\\') || trimmed.starts_with('/') {
        return false;
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return false;
    }
    let mut has_normal = false;
    for comp in path.components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    has_normal
}

fn is_valid_http_base_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\r')
        || trimmed.contains('\n')
        || trimmed.contains('\0')
        || trimmed.chars().any(|c| c.is_whitespace())
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    !authority.is_empty() && !authority.contains('@')
}

impl YanluoProjectConfig {
    /// Validates security-sensitive configuration fields before persisting or executing.
    pub fn validate(&self) -> Result<(), String> {
        self.storage.validate()?;
        if !self.plugins.auth.base_url.trim().is_empty()
            && !is_valid_http_base_url(&self.plugins.auth.base_url)
        {
            return Err(format!(
                "Invalid plugins.auth.base_url '{}': must be an http:// or https:// URL without credentials",
                self.plugins.auth.base_url
            ));
        }
        for eng in &self.plugins.engines {
            if let Some(url) = eng.base_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if !is_valid_http_base_url(url) {
                    return Err(format!(
                        "Invalid base_url '{}' for engine '{}': must be an http:// or https:// URL without credentials",
                        url, eng.id
                    ));
                }
            }
        }
        Ok(())
    }
}

fn default_storage_dir() -> String {
    ".yanluo".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginsConfig {
    #[serde(default)]
    pub runtime: RuntimePluginConfig,
    #[serde(default = "default_engines")]
    pub engines: Vec<EnginePluginConfig>,
    #[serde(default)]
    pub auth: AuthPluginConfig,
}

impl Default for PluginsConfig {
    fn default() -> Self {
        Self {
            runtime: RuntimePluginConfig::default(),
            engines: default_engines(),
            auth: AuthPluginConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimePluginConfig {
    /// `"auto"` | `"nextjs-app-router"` | `"nodejs"` | `"rust-web"` | `"go-http"` | `"python-fastapi-django"` | `"php-laravel"` | `"elixir-phoenix"` | `"generic-ts"`
    #[serde(default = "default_runtime_adapter")]
    pub adapter: String,
    /// Module overrides per runtime (`module_id -> enabled`)
    #[serde(default)]
    pub modules: BTreeMap<String, bool>,
}

impl Default for RuntimePluginConfig {
    fn default() -> Self {
        Self {
            adapter: default_runtime_adapter(),
            modules: BTreeMap::new(),
        }
    }
}

fn default_runtime_adapter() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnginePluginConfig {
    pub id: String,
    pub name: String,
    /// `"yanluo-core"` | `"http-api"` | `"browser"` | `"external"`
    pub kind: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// For `http-api`: `"in_process"` or `"live_http"` · For `browser`: `"headless"` or `"headed"`
    #[serde(default)]
    pub mode: Option<String>,
    /// For `browser`: active browser adapters (`["chromium"]`, `["chromium", "firefox", "webkit"]`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub browsers: Vec<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    /// For `browser`: `"all_pages"` (all pages) or `"smoke"` (10 core routes)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// For `browser`: run E2E user stories in a real browser as well
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_stories: Option<bool>,
    /// For `browser`: number of parallel browser tabs (1–6)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concurrency: Option<usize>,
    /// Optional concrete URL overrides per dynamic route
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub route_params: BTreeMap<String, String>,
    /// Optional route patterns excluded from automatic sweeps (`browser` pages or `http-api` routes).
    /// Supports exact paths, `:param` / `[param]` / `{param}`, and wildcards (`*`, `**`).
    #[serde(default, alias = "ignore_routes", skip_serializing_if = "Vec::is_empty")]
    pub exclude_routes: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthPluginConfig {
    /// `"cookie-login"` | `"bearer-token"` | `"custom-cookie"` | `"none"`
    #[serde(default = "default_auth_plugin")]
    pub plugin: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_sign_in_path")]
    pub sign_in_path: String,
    #[serde(default = "default_session_path")]
    pub session_path: String,
    #[serde(default = "default_sign_out_path")]
    pub sign_out_path: String,
    #[serde(default)]
    pub header_name: Option<String>,
}

impl Default for AuthPluginConfig {
    fn default() -> Self {
        Self {
            plugin: default_auth_plugin(),
            enabled: true,
            base_url: default_base_url(),
            sign_in_path: default_sign_in_path(),
            session_path: default_session_path(),
            sign_out_path: default_sign_out_path(),
            header_name: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountConfig {
    pub id: String,
    pub label: String,
    /// `"guest"` | `"user"` | `"admin"` | custom role
    pub role: String,
    /// `"none"` | `"env"` (email + password from `.env`) | `"token_env"` (token/cookie from `.env`)
    #[serde(default = "default_account_auth")]
    pub auth: String,
    #[serde(default)]
    pub email_env: Option<String>,
    #[serde(default)]
    pub password_env: Option<String>,
    #[serde(default)]
    pub token_env: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Optional route patterns this account is scoped to (if non-empty, only matching routes are tested).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include_routes: Vec<String>,
    /// Optional route patterns excluded for this account (e.g. separate auth domains like `/api/internal/*`).
    #[serde(default, alias = "ignore_routes", skip_serializing_if = "Vec::is_empty")]
    pub exclude_routes: Vec<String>,
}

impl AccountConfig {
    /// Returns true if this account should be tested against `route` according to its
    /// `include_routes` and `exclude_routes` scoping rules.
    pub fn applies_to_route(&self, route: &str) -> bool {
        if self.exclude_routes.iter().any(|p| matches_route_pattern(route, p)) {
            return false;
        }
        if !self.include_routes.is_empty()
            && !self.include_routes.iter().any(|p| matches_route_pattern(route, p))
        {
            return false;
        }
        true
    }
}

/// Matches a concrete or parameterized route (e.g. `/api/v1/monitors/[id]`, `/status/[slug]/logo/[hash]`)
/// against a pattern supporting `:param`, `[param]`, `{param}`, single-segment `*`, and prefix/glob `/*` / `/**`.
pub fn matches_route_pattern(route: &str, pattern: &str) -> bool {
    let norm_path = |s: &str| -> String {
        let no_q = s.split('?').next().unwrap_or(s).trim();
        let trimmed = no_q.trim_end_matches('/');
        if trimmed.is_empty() {
            "/".to_string()
        } else if trimmed.starts_with('/') {
            trimmed.to_ascii_lowercase()
        } else {
            format!("/{}", trimmed.to_ascii_lowercase())
        }
    };

    let pat_raw = pattern.trim();
    if pat_raw.is_empty() {
        return false;
    }
    if pat_raw == "*" || pat_raw == "**" || pat_raw == "/*" || pat_raw == "/**" {
        return true;
    }

    let r = norm_path(route);
    let p = norm_path(pat_raw);
    if r == p {
        return true;
    }

    let r_segs: Vec<&str> = r.split('/').filter(|s| !s.is_empty()).collect();
    let p_segs: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();

    let is_param_seg = |seg: &str| -> bool {
        seg.starts_with(':')
            || (seg.starts_with('[') && seg.ends_with(']'))
            || (seg.starts_with('{') && seg.ends_with('}'))
    };

    fn match_segs(r: &[&str], p: &[&str], is_param: &dyn Fn(&str) -> bool) -> bool {
        if p.is_empty() {
            return r.is_empty();
        }
        let head = p[0];
        if head == "**" {
            if p.len() == 1 {
                return true;
            }
            for skip in 0..=r.len() {
                if match_segs(&r[skip..], &p[1..], is_param) {
                    return true;
                }
            }
            return false;
        }
        // Trailing `/*` acts as a subtree prefix glob (e.g. `/api/v1/*` matches `/api/v1/monitors/[id]`)
        if head == "*" && p.len() == 1 {
            return !r.is_empty();
        }
        if r.is_empty() {
            return false;
        }
        if head == "*" || is_param(head) || head == r[0] {
            return match_segs(&r[1..], &p[1..], is_param);
        }
        false
    }

    match_segs(&r_segs, &p_segs, &is_param_seg)
}

fn default_true() -> bool {
    true
}

fn default_auth_plugin() -> String {
    "cookie-login".to_string()
}

fn default_base_url() -> String {
    "http://localhost:3000".to_string()
}

fn default_sign_in_path() -> String {
    "/api/auth/sign-in/email".to_string()
}

fn default_session_path() -> String {
    "/api/auth/get-session".to_string()
}

fn default_sign_out_path() -> String {
    "/api/auth/sign-out".to_string()
}

fn default_account_auth() -> String {
    "env".to_string()
}

pub fn default_engines() -> Vec<EnginePluginConfig> {
    vec![
        EnginePluginConfig {
            id: "yanluo-core".to_string(),
            name: "Yanluo Core".to_string(),
            kind: "yanluo-core".to_string(),
            enabled: true,
            mode: Some("deterministic".to_string()),
            browsers: Vec::new(),
            base_url: None,
            scope: None,
            include_stories: None,
            concurrency: None,
            route_params: BTreeMap::new(),
            exclude_routes: Vec::new(),
            description: Some(
                "OXC Static UI, Model Checker, @case business logic & @ui.action contracts"
                    .to_string(),
            ),
        },
        EnginePluginConfig {
            id: "http-api".to_string(),
            name: "HTTP / API Engine".to_string(),
            kind: "http-api".to_string(),
            enabled: true,
            mode: Some("in_process".to_string()),
            browsers: Vec::new(),
            base_url: Some("http://localhost:3000".to_string()),
            scope: None,
            include_stories: None,
            concurrency: None,
            route_params: BTreeMap::new(),
            exclude_routes: Vec::new(),
            description: Some(
                "Verifies real API routes & @http contracts via live HTTP or in-process across all configured accounts"
                    .to_string(),
            ),
        },
        EnginePluginConfig {
            id: "browser-e2e".to_string(),
            name: "Browser Engine (Playwright)".to_string(),
            kind: "browser".to_string(),
            enabled: true,
            mode: Some("headless".to_string()),
            browsers: vec!["chromium".to_string()],
            base_url: Some("http://localhost:3000".to_string()),
            scope: Some("all_pages".to_string()),
            include_stories: Some(true),
            concurrency: Some(4),
            route_params: BTreeMap::new(),
            exclude_routes: Vec::new(),
            description: Some(
                "Modular E2E browser tests (Chromium, Firefox, WebKit/Safari) against your running app (pages, @story + @cleanup, console, network, screenshots)"
                    .to_string(),
            ),
        },
    ]
}

pub fn default_accounts() -> Vec<AccountConfig> {
    vec![
        AccountConfig {
            id: "guest".to_string(),
            label: "Guest (Anonymous)".to_string(),
            role: "guest".to_string(),
            auth: "none".to_string(),
            email_env: None,
            password_env: None,
            token_env: None,
            enabled: true,
            include_routes: Vec::new(),
            exclude_routes: Vec::new(),
        },
        AccountConfig {
            id: "user".to_string(),
            label: "Standard User".to_string(),
            role: "user".to_string(),
            auth: "env".to_string(),
            email_env: Some("YANLUO_USER_EMAIL".to_string()),
            password_env: Some("YANLUO_USER_PASSWORD".to_string()),
            token_env: None,
            enabled: true,
            include_routes: Vec::new(),
            exclude_routes: Vec::new(),
        },
        AccountConfig {
            id: "admin".to_string(),
            label: "Admin".to_string(),
            role: "admin".to_string(),
            auth: "env".to_string(),
            email_env: Some("YANLUO_ADMIN_EMAIL".to_string()),
            password_env: Some("YANLUO_ADMIN_PASSWORD".to_string()),
            token_env: None,
            enabled: true,
            include_routes: Vec::new(),
            exclude_routes: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_config_rejects_absolute_and_parent_traversal_paths() {
        let root = Path::new("/tmp/yanluo-project");

        let ok_cfg = StorageConfig {
            dir: ".yanluo".into(),
            logs_dir: Some("custom/logs".into()),
            ..Default::default()
        };
        assert!(ok_cfg.validate().is_ok());
        assert_eq!(ok_cfg.resolve_base_dir(root), root.join(".yanluo"));
        assert_eq!(ok_cfg.resolve_logs_dir(root), root.join("custom/logs"));

        for bad in ["/etc/evil", "../outside", "a/../../etc", "foo\\bar", "..", "/tmp/x"] {
            let bad_dir = StorageConfig {
                dir: bad.into(),
                ..Default::default()
            };
            assert!(bad_dir.validate().is_err(), "expected error for dir={bad}");
            assert_eq!(bad_dir.resolve_base_dir(root), root.join(".yanluo"));

            let bad_logs = StorageConfig {
                logs_dir: Some(bad.into()),
                ..Default::default()
            };
            assert!(bad_logs.validate().is_err(), "expected error for logs_dir={bad}");
            assert_eq!(bad_logs.resolve_logs_dir(root), root.join(".yanluo").join("logs"));
        }
    }

    #[test]
    fn project_config_validates_base_urls() {
        let mut cfg = YanluoProjectConfig::default();
        assert!(cfg.validate().is_ok());

        cfg.plugins.auth.base_url = "file:///etc/passwd".into();
        assert!(cfg.validate().is_err());

        cfg.plugins.auth.base_url = "http://user:pass@localhost:3000".into();
        assert!(cfg.validate().is_err());

        cfg.plugins.auth.base_url = "https://staging.example.com".into();
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn route_pattern_matching_and_account_scoping_work() {
        assert!(matches_route_pattern("/api/v1/monitors/[id]", "/api/v1/*"));
        assert!(matches_route_pattern("/api/v1/rankings", "/api/v1/*"));
        assert!(!matches_route_pattern("/api/internal/crawler/jobs", "/api/v1/*"));
        assert!(matches_route_pattern("/api/internal/crawler/jobs", "/api/internal/*"));
        assert!(matches_route_pattern("/status/[slug]/unsubscribe/[token]", "/status/:slug/unsubscribe/:token"));
        assert!(matches_route_pattern("/status/[slug]/logo/[hash]", "/status/*/logo/*"));
        assert!(matches_route_pattern("/r/[token]/pdf", "/r/:token/pdf"));
        assert!(matches_route_pattern("/auth/google", "/auth/google"));

        let acc = AccountConfig {
            id: "api_user".into(),
            label: "API Key User".into(),
            role: "user".into(),
            auth: "token_env".into(),
            email_env: None,
            password_env: None,
            token_env: Some("FASTRY_API_KEY".into()),
            enabled: true,
            include_routes: vec!["/api/v1/*".into()],
            exclude_routes: vec!["/api/v1/openapi.json".into()],
        };
        assert!(acc.applies_to_route("/api/v1/monitors"));
        assert!(acc.applies_to_route("/api/v1/monitors/[id]"));
        assert!(!acc.applies_to_route("/api/v1/openapi.json"));
        assert!(!acc.applies_to_route("/api/internal/crawler/jobs"));
    }

    #[test]
    fn hooks_config_default_empty_skip_and_roundtrip() {
        let default_cfg = YanluoProjectConfig::default();
        assert!(default_cfg.hooks.is_empty());
        assert_eq!(default_cfg.hooks.timeout_ms, 30_000);

        let serialized_default = serde_json::to_string(&default_cfg).unwrap();
        assert!(
            !serialized_default.contains("\"hooks\""),
            "empty hooks should be omitted when serializing default config"
        );

        let blank_hooks = HooksConfig {
            before_suite: Some("   ".into()),
            after_suite: Some(String::new()),
            before_story: None,
            after_story: None,
            timeout_ms: 5_000,
        };
        assert!(blank_hooks.is_empty());

        let raw_json = r#"{
            "schema_version": 2,
            "hooks": {
                "before_suite": "npm run db:seed",
                "after_suite": "npm run db:reset",
                "before_story": "echo start"
            }
        }"#;
        let parsed: YanluoProjectConfig = serde_json::from_str(raw_json).unwrap();
        assert!(!parsed.hooks.is_empty());
        assert_eq!(parsed.hooks.before_suite.as_deref(), Some("npm run db:seed"));
        assert_eq!(parsed.hooks.after_suite.as_deref(), Some("npm run db:reset"));
        assert_eq!(parsed.hooks.before_story.as_deref(), Some("echo start"));
        assert_eq!(parsed.hooks.after_story, None);
        assert_eq!(parsed.hooks.timeout_ms, 30_000);

        let roundtrip_json = serde_json::to_string(&parsed).unwrap();
        assert!(roundtrip_json.contains("\"hooks\""));
        let roundtripped: YanluoProjectConfig = serde_json::from_str(&roundtrip_json).unwrap();
        assert_eq!(roundtripped.hooks, parsed.hooks);
    }
}
