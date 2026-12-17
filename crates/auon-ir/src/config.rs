use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Project-wide modular Auon configuration (`auon.config.json`):
/// cleanly separates storage/AI logs, runtime adapters, engine plugins (Auon Core, HTTP/API, Multi-Browser),
/// auth plugins (e.g. Better Auth), and test accounts including their `.env` mappings from engine code.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuonProjectConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub plugins: PluginsConfig,
    #[serde(default = "default_accounts")]
    pub accounts: Vec<AccountConfig>,
}

fn default_schema_version() -> u32 {
    2
}

impl Default for AuonProjectConfig {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            storage: StorageConfig::default(),
            plugins: PluginsConfig::default(),
            accounts: default_accounts(),
        }
    }
}

/// Configurable local storage & AI log path (default: `.auon/`, automatically gitignored).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StorageConfig {
    /// Base directory for local Auon data (SQLite history + logs), default: `".auon"`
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
    pub fn resolve_base_dir(&self, project_root: &Path) -> PathBuf {
        let trimmed = self.dir.trim();
        let rel = if trimmed.is_empty() { ".auon" } else { trimmed };
        let p = PathBuf::from(rel);
        if p.is_absolute() {
            p
        } else {
            project_root.join(p)
        }
    }

    pub fn resolve_logs_dir(&self, project_root: &Path) -> PathBuf {
        if let Some(custom) = self.logs_dir.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let p = PathBuf::from(custom);
            if p.is_absolute() {
                p
            } else {
                project_root.join(p)
            }
        } else {
            self.resolve_base_dir(project_root).join("logs")
        }
    }
}

fn default_storage_dir() -> String {
    ".auon".to_string()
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
    /// `"auto"` | `"nextjs-app-router"` | `"python-fastapi-django"` | `"php-laravel"` | `"generic-ts"`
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
    /// `"auon-core"` | `"http-api"` | `"browser"` | `"external"`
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
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthPluginConfig {
    /// `"better-auth"` | `"bearer-token"` | `"custom-cookie"` | `"none"`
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
}

fn default_true() -> bool {
    true
}

fn default_auth_plugin() -> String {
    "better-auth".to_string()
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
            id: "auon-core".to_string(),
            name: "Auon Core".to_string(),
            kind: "auon-core".to_string(),
            enabled: true,
            mode: Some("deterministic".to_string()),
            browsers: Vec::new(),
            base_url: None,
            scope: None,
            include_stories: None,
            concurrency: None,
            route_params: BTreeMap::new(),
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
        },
        AccountConfig {
            id: "user".to_string(),
            label: "Standard User".to_string(),
            role: "user".to_string(),
            auth: "env".to_string(),
            email_env: Some("AUON_USER_EMAIL".to_string()),
            password_env: Some("AUON_USER_PASSWORD".to_string()),
            token_env: None,
            enabled: true,
        },
        AccountConfig {
            id: "admin".to_string(),
            label: "Admin".to_string(),
            role: "admin".to_string(),
            auth: "env".to_string(),
            email_env: Some("AUON_ADMIN_EMAIL".to_string()),
            password_env: Some("AUON_ADMIN_PASSWORD".to_string()),
            token_env: None,
            enabled: true,
        },
    ]
}
