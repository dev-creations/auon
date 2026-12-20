use std::path::{Path, PathBuf};
use auon_ir::AuonProjectConfig;

use crate::EngineError;

pub const CONFIG_FILE_NAME: &str = "auon.config.json";

pub fn config_path(project_root: &Path) -> PathBuf {
    project_root.join(CONFIG_FILE_NAME)
}

pub fn load_config(project_root: &Path) -> Result<AuonProjectConfig, EngineError> {
    let path = config_path(project_root);
    if !path.exists() {
        return Ok(AuonProjectConfig::default());
    }
    let raw = std::fs::read_to_string(&path)?;
    let mut cfg: AuonProjectConfig = serde_json::from_str(&raw)?;
    // Ensure all built-in engine plugins appear in existing configs
    for def_eng in auon_ir::config::default_engines() {
        if !cfg
            .plugins
            .engines
            .iter()
            .any(|e| e.id == def_eng.id || e.kind == def_eng.kind)
        {
            cfg.plugins.engines.push(def_eng);
        }
    }
    // Ensure browser engine always has at least one browser selected
    for eng in &mut cfg.plugins.engines {
        if eng.kind == "browser" && eng.browsers.is_empty() {
            eng.browsers.push("chromium".to_string());
        }
    }
    // Sanitize untrusted storage paths on load so repo configs cannot escape project_root
    if cfg.storage.validate().is_err() {
        if !auon_ir::config::is_safe_relative_storage_path(&cfg.storage.dir) {
            cfg.storage.dir = ".auon".to_string();
        }
        if let Some(custom) = &cfg.storage.logs_dir {
            if !custom.trim().is_empty()
                && !auon_ir::config::is_safe_relative_storage_path(custom)
            {
                cfg.storage.logs_dir = None;
            }
        }
    }
    Ok(cfg)
}

pub fn save_config(project_root: &Path, cfg: &AuonProjectConfig) -> Result<PathBuf, EngineError> {
    cfg.validate().map_err(EngineError::Server)?;
    let path = config_path(project_root);
    let json = serde_json::to_string_pretty(cfg)?;
    std::fs::write(&path, format!("{json}\n"))?;
    Ok(path)
}
