use std::path::{Path, PathBuf};

use yanluo_ir::ContractSnapshot;

use crate::EngineError;

pub const SNAPSHOT_FILE: &str = "yanluo.snapshot.json";

pub fn snapshot_path(project_root: &Path) -> PathBuf {
    project_root.join(SNAPSHOT_FILE)
}

pub fn load_snapshot(project_root: &Path) -> Result<Option<ContractSnapshot>, EngineError> {
    let path = snapshot_path(project_root);
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)?;
    let snap: ContractSnapshot = serde_json::from_str(&text)?;
    Ok(Some(snap))
}

pub fn save_snapshot(
    project_root: &Path,
    snapshot: &ContractSnapshot,
) -> Result<PathBuf, EngineError> {
    let path = snapshot_path(project_root);
    let text = serde_json::to_string_pretty(snapshot)?;
    std::fs::write(&path, format!("{text}\n"))?;
    Ok(path)
}
