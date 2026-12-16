use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use auon_driver_proto::{BranchManifest, DriverVerificationReport};

use crate::EngineError;

pub type ProgressCallback<'a> = &'a (dyn Fn(serde_json::Value) + Send + Sync);

pub fn resolve_runtime_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("VE_RUNTIME_DIR") {
        let p = PathBuf::from(custom);
        if p.exists() {
            return p;
        }
    }

    let candidates = [
        PathBuf::from("runtimes/code-ui-driver"),
        PathBuf::from("../runtimes/code-ui-driver"),
        PathBuf::from("../../runtimes/code-ui-driver"),
    ];
    for c in candidates {
        if c.exists() {
            return c.canonicalize().unwrap_or(c);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            let candidate = ancestor.join("runtimes").join("code-ui-driver");
            if candidate.exists() {
                return candidate;
            }
        }
    }

    PathBuf::from("runtimes/code-ui-driver")
}

pub fn resolve_browser_driver_script(runtime_dir: &Path) -> PathBuf {
    runtime_dir
        .parent()
        .map(|p| p.join("browser-driver").join("browser-driver.mjs"))
        .unwrap_or_else(|| PathBuf::from("runtimes/browser-driver/browser-driver.mjs"))
}

pub fn resolve_browser_verifier_script(runtime_dir: &Path) -> PathBuf {
    runtime_dir
        .parent()
        .map(|p| p.join("browser-driver").join("verify-browser.mjs"))
        .unwrap_or_else(|| PathBuf::from("runtimes/browser-driver/verify-browser.mjs"))
}

pub fn browser_screenshots_dir(project_root: &Path) -> PathBuf {
    isolated_cache_dir(project_root).join("browser_screenshots")
}

/// Erzeugt ein isoliertes Cache-Verzeichnis außerhalb des Ziel-Repos (im OS-Temp-Verzeichnis),
/// damit `ve verify` / `ve workbench` niemals untracked Dateien in fremden Git-Repos (wie Huatong) hinterlassen.
pub fn isolated_cache_dir(project_root: &Path) -> PathBuf {
    let canon = project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf());
    let mut hasher = Sha256::new();
    hasher.update(canon.to_string_lossy().as_bytes());
    let hash = hex::encode(hasher.finalize());
    let slug = canon
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project")
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect::<String>();
    std::env::temp_dir()
        .join("auon-cache")
        .join(format!("{slug}_{}", &hash[..10]))
}

pub fn build_deterministic_bundle(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
) -> Result<PathBuf, EngineError> {
    let cache_dir = isolated_cache_dir(project_root);
    build_deterministic_bundle_in_dir(runtime_dir, manifest, &cache_dir)
}

pub fn build_deterministic_bundle_in_dir(
    runtime_dir: &Path,
    manifest: &BranchManifest,
    out_dir: &Path,
) -> Result<PathBuf, EngineError> {
    std::fs::create_dir_all(out_dir)?;

    let manifest_path = out_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = runtime_dir.join("build-bundle.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Code-UI-Driver Build-Script nicht gefunden: {}",
            script.display()
        )));
    }

    let output = Command::new("node")
        .arg(&script)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--out")
        .arg(out_dir)
        .arg("--browser-only")
        .output()
        .map_err(|e| EngineError::Driver(format!("Konnte `node` nicht starten: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "Deterministischer Bundle-Build fehlgeschlagen:\n{stderr}\n{stdout}"
        )));
    }

    Ok(out_dir.to_path_buf())
}

fn run_node_verifier(
    script: &Path,
    label: &str,
    manifest_path: &Path,
    cache_dir: &Path,
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    run_node_verifier_with_args(script, label, manifest_path, cache_dir, &[], on_progress)
}

fn run_node_verifier_with_args(
    script: &Path,
    label: &str,
    manifest_path: &Path,
    cache_dir: &Path,
    extra_args: &[String],
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    let mut cmd = Command::new("node");
    cmd.arg(script)
        .arg("--manifest")
        .arg(manifest_path)
        .arg("--cache")
        .arg(cache_dir);
    for a in extra_args {
        cmd.arg(a);
    }
    if on_progress.is_some() {
        cmd.arg("--stream-progress");
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| EngineError::Driver(format!("Konnte {label} nicht starten: {e}")))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| EngineError::Driver(format!("Kein stdout-Pipe für {label}")))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| EngineError::Driver(format!("Kein stderr-Pipe für {label}")))?;

    let (stdout_res, stderr_text) = std::thread::scope(|s| {
        let out_handle = s.spawn(move || {
            let mut buf = String::new();
            let _ = stdout_pipe.read_to_string(&mut buf);
            buf
        });

        let mut err_lines = Vec::new();
        let reader = BufReader::new(stderr_pipe);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(json_str) = line.strip_prefix("VE_PROGRESS:") {
                if let Some(cb) = on_progress {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
                        cb(val);
                    }
                }
            } else {
                err_lines.push(line);
            }
        }

        let stdout_buf = out_handle.join().unwrap_or_default();
        (stdout_buf, err_lines.join("\n"))
    });

    let status = child
        .wait()
        .map_err(|e| EngineError::Driver(format!("Warten auf {label} fehlgeschlagen: {e}")))?;

    if !status.success() {
        return Err(EngineError::Driver(format!(
            "{label} Fehler:\n{stderr_text}\n{stdout_res}"
        )));
    }

    let report: DriverVerificationReport = serde_json::from_str(stdout_res.trim()).map_err(|e| {
        EngineError::Driver(format!(
            "Ungültiges JSON vom {label} ({e}):\n{stdout_res}"
        ))
    })?;
    Ok(report)
}

pub fn run_headless_verification(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
) -> Result<DriverVerificationReport, EngineError> {
    run_headless_verification_with_progress(project_root, runtime_dir, manifest, None)
}

pub fn run_headless_verification_with_progress(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("headless_run");
    std::fs::create_dir_all(&cache_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let builder = runtime_dir.join("build-bundle.mjs");
    if !builder.exists() {
        return Err(EngineError::Driver(format!(
            "Code-UI-Driver Build-Script nicht gefunden: {}",
            builder.display()
        )));
    }
    let build_out = Command::new("node")
        .arg(&builder)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--out")
        .arg(&cache_dir)
        .arg("--headless-only")
        .output()
        .map_err(|e| EngineError::Driver(format!("Konnte `node` nicht starten: {e}")))?;
    if !build_out.status.success() {
        let stderr = String::from_utf8_lossy(&build_out.stderr);
        let stdout = String::from_utf8_lossy(&build_out.stdout);
        return Err(EngineError::Driver(format!(
            "Deterministischer Headless-Bundle-Build fehlgeschlagen:\n{stderr}\n{stdout}"
        )));
    }

    let script = runtime_dir.join("verify-headless.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Headless-Verifier nicht gefunden: {}",
            script.display()
        )));
    }

    let report = run_node_verifier(
        &script,
        "Headless Code-UI-Driver",
        &manifest_path,
        &cache_dir,
        on_progress,
    )?;
    if let Some(cb) = on_progress {
        cb(serde_json::json!({
            "phase": "ui",
            "done": report.total_branches,
            "total": report.total_branches,
            "report": report,
        }));
    }
    Ok(report)
}

pub fn run_logic_verification(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
) -> Result<DriverVerificationReport, EngineError> {
    run_logic_verification_with_progress(project_root, runtime_dir, manifest, None)
}

pub fn run_logic_verification_with_progress(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("logic_run");
    std::fs::create_dir_all(&cache_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = runtime_dir.join("verify-logic.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Business-Logic-Verifier nicht gefunden: {}",
            script.display()
        )));
    }

    let report = run_node_verifier(
        &script,
        "Business-Logic-Driver",
        &manifest_path,
        &cache_dir,
        on_progress,
    )?;
    if let Some(cb) = on_progress {
        cb(serde_json::json!({
            "phase": "logic",
            "done": report.total_branches,
            "total": report.total_branches,
            "report": report,
        }));
    }
    Ok(report)
}

pub fn run_story_verification(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
) -> Result<DriverVerificationReport, EngineError> {
    run_story_verification_with_progress(project_root, runtime_dir, manifest, None)
}

pub fn run_story_verification_with_progress(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("stories_run");
    std::fs::create_dir_all(&cache_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = runtime_dir.join("verify-stories.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "User-Story-Verifier nicht gefunden: {}",
            script.display()
        )));
    }

    let report = run_node_verifier(
        &script,
        "User-Story-Driver",
        &manifest_path,
        &cache_dir,
        on_progress,
    )?;
    if let Some(cb) = on_progress {
        cb(serde_json::json!({
            "phase": "stories",
            "done": report.total_branches,
            "total": report.total_branches,
            "report": report,
        }));
    }
    Ok(report)
}

pub fn run_api_verification(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
) -> Result<DriverVerificationReport, EngineError> {
    run_api_verification_with_progress(project_root, runtime_dir, manifest, None)
}

pub fn run_api_verification_with_progress(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    run_api_verification_with_options(project_root, runtime_dir, manifest, None, on_progress)
}

pub fn run_api_verification_with_options(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    live_sessions_json: Option<&str>,
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("api_run");
    std::fs::create_dir_all(&cache_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = runtime_dir.join("verify-api.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "API-Route-Verifier nicht gefunden: {}",
            script.display()
        )));
    }

    let mut extra_args: Vec<String> = Vec::new();
    if let Some(sess) = live_sessions_json {
        extra_args.push("--live-sessions".to_string());
        extra_args.push(sess.to_string());
    }

    let report = run_node_verifier_with_args(
        &script,
        "API-Route-Driver",
        &manifest_path,
        &cache_dir,
        &extra_args,
        on_progress,
    )?;
    if let Some(cb) = on_progress {
        cb(serde_json::json!({
            "phase": "api",
            "done": report.total_branches,
            "total": report.total_branches,
            "report": report,
        }));
    }
    Ok(report)
}

pub fn verify_single_api_route(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    only_route: &str,
    live_sessions_json: Option<&str>,
) -> Result<DriverVerificationReport, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("api_run");
    std::fs::create_dir_all(&cache_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = runtime_dir.join("verify-api.mjs");
    let mut cmd = Command::new("node");
    cmd.arg(&script)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--only-route")
        .arg(only_route);
    if let Some(sess) = live_sessions_json {
        cmd.arg("--live-sessions").arg(sess);
    }
    let output = cmd
        .output()
        .map_err(|e| EngineError::Driver(format!("Konnte API-Route-Verifier nicht starten: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "API-Route-Driver Fehler:\n{stderr}\n{stdout}"
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let report: DriverVerificationReport = serde_json::from_str(stdout.trim()).map_err(|e| {
        EngineError::Driver(format!("Ungültiges JSON vom API-Route-Driver ({e}):\n{stdout}"))
    })?;
    Ok(report)
}

pub fn invoke_api_route(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    invoke_json: &str,
) -> Result<serde_json::Value, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("api_run");
    std::fs::create_dir_all(&cache_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = runtime_dir.join("verify-api.mjs");
    let output = Command::new("node")
        .arg(&script)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--invoke")
        .arg(invoke_json)
        .output()
        .map_err(|e| EngineError::Driver(format!("Konnte API-Handler nicht ausführen: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "API-Handler Fehler:\n{stderr}\n{stdout}"
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let val: serde_json::Value = serde_json::from_str(stdout.trim()).map_err(|e| {
        EngineError::Driver(format!("Ungültiges JSON vom API-Handler ({e}):\n{stdout}"))
    })?;
    Ok(val)
}

pub fn live_login_api(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    login_json: &str,
) -> Result<serde_json::Value, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("api_run");
    std::fs::create_dir_all(&cache_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = runtime_dir.join("verify-api.mjs");
    let output = Command::new("node")
        .arg(&script)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--live-login")
        .arg(login_json)
        .output()
        .map_err(|e| EngineError::Driver(format!("Konnte Live-Login nicht starten: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "Live-Login Fehler:\n{stderr}\n{stdout}"
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(stdout.trim())
        .map_err(|e| EngineError::Driver(format!("Ungültiges JSON vom Live-Login ({e}):\n{stdout}")))
}

pub fn inspect_account_env_status(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
) -> serde_json::Value {
    let cache_dir = isolated_cache_dir(project_root).join("api_run");
    if std::fs::create_dir_all(&cache_dir).is_err() {
        return serde_json::json!({ "accounts": [], "auth_plugins": [] });
    }
    let manifest_path = cache_dir.join("manifest.json");
    if let Ok(text) = serde_json::to_string_pretty(manifest) {
        let _ = std::fs::write(&manifest_path, text);
    }
    let script = runtime_dir.join("verify-api.mjs");
    let Ok(output) = Command::new("node")
        .arg(&script)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--check-env-auth")
        .output()
    else {
        return serde_json::json!({ "accounts": [], "auth_plugins": [] });
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str::<serde_json::Value>(stdout.trim())
        .unwrap_or_else(|_| serde_json::json!({ "accounts": [], "auth_plugins": [] }))
}

pub fn run_browser_suite_with_progress(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    live_sessions_json: Option<&str>,
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    run_browser_suite_filtered_with_progress(
        project_root,
        runtime_dir,
        manifest,
        live_sessions_json,
        &[],
        &[],
        on_progress,
    )
}

pub fn run_browser_suite_filtered_with_progress(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    live_sessions_json: Option<&str>,
    only_routes: &[String],
    only_stories: &[String],
    on_progress: Option<ProgressCallback<'_>>,
) -> Result<DriverVerificationReport, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("browser_run");
    let screenshots_dir = browser_screenshots_dir(project_root);
    std::fs::create_dir_all(&cache_dir)?;
    std::fs::create_dir_all(&screenshots_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = resolve_browser_verifier_script(runtime_dir);
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Browser-Verifier nicht gefunden: {}",
            script.display()
        )));
    }

    let mut extra = vec![
        "--screenshots-dir".to_string(),
        screenshots_dir.to_string_lossy().to_string(),
    ];
    if let Some(ls) = live_sessions_json {
        extra.push("--live-sessions".to_string());
        extra.push(ls.to_string());
    }
    if !only_routes.is_empty() {
        extra.push("--only-routes".to_string());
        extra.push(serde_json::to_string(only_routes)?);
    }
    if !only_stories.is_empty() {
        extra.push("--only-stories".to_string());
        extra.push(serde_json::to_string(only_stories)?);
    }

    let report = run_node_verifier_with_args(
        &script,
        "Browser Engine (Chromium)",
        &manifest_path,
        &cache_dir,
        &extra,
        on_progress,
    )?;
    if let Some(cb) = on_progress {
        cb(serde_json::json!({
            "phase": "browser",
            "done": report.total_branches,
            "total": report.total_branches,
            "report": report,
        }));
    }
    Ok(report)
}

pub fn run_single_browser_check(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    single_json: &str,
) -> Result<serde_json::Value, EngineError> {
    run_single_browser_check_streaming(project_root, runtime_dir, manifest, single_json, None, None)
}

pub fn run_single_browser_check_streaming(
    project_root: &Path,
    runtime_dir: &Path,
    manifest: &BranchManifest,
    single_json: &str,
    run_id: Option<&str>,
    on_live: Option<ProgressCallback<'_>>,
) -> Result<serde_json::Value, EngineError> {
    let cache_dir = isolated_cache_dir(project_root).join("browser_run");
    let screenshots_dir = browser_screenshots_dir(project_root);
    std::fs::create_dir_all(&cache_dir)?;
    std::fs::create_dir_all(&screenshots_dir)?;
    let manifest_path = cache_dir.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(manifest)?)?;

    let script = resolve_browser_verifier_script(runtime_dir);
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Browser-Verifier nicht gefunden: {}",
            script.display()
        )));
    }

    let mut cmd = Command::new("node");
    cmd.arg(&script)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--screenshots-dir")
        .arg(&screenshots_dir)
        .arg("--single")
        .arg(single_json);
    if on_live.is_some() {
        cmd.arg("--live-stream");
    }
    if let Some(id) = run_id {
        cmd.arg("--run-id").arg(id);
    }

    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| EngineError::Driver(format!("Konnte Chromium-Test nicht starten: {e}")))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| EngineError::Driver("Kein stdout-Pipe für Chromium-Runner".into()))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| EngineError::Driver("Kein stderr-Pipe für Chromium-Runner".into()))?;

    let (stdout_res, stderr_text) = std::thread::scope(|s| {
        let out_handle = s.spawn(move || {
            let mut buf = String::new();
            let _ = stdout_pipe.read_to_string(&mut buf);
            buf
        });

        let mut err_lines = Vec::new();
        let reader = BufReader::new(stderr_pipe);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(json_str) = line.strip_prefix("VE_BROWSER_LIVE:") {
                if let Some(cb) = on_live {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
                        cb(val);
                    }
                }
            } else {
                err_lines.push(line);
            }
        }

        let stdout_buf = out_handle.join().unwrap_or_default();
        (stdout_buf, err_lines.join("\n"))
    });

    let status = child
        .wait()
        .map_err(|e| EngineError::Driver(format!("Warten auf Chromium-Test fehlgeschlagen: {e}")))?;

    if !status.success() {
        return Err(EngineError::Driver(format!(
            "Chromium-Test Fehler:\n{stderr_text}\n{stdout_res}"
        )));
    }
    serde_json::from_str(stdout_res.trim())
        .map_err(|e| EngineError::Driver(format!("Ungültiges JSON vom Browser-Runner ({e}):\n{stdout_res}")))
}

/// Fragt alle registrierten modularen Browser-Adapter (Chromium, Firefox, WebKit/Safari) inkl. lokalem Installationsstatus ab.
pub fn list_available_browser_engines(runtime_dir: &Path) -> serde_json::Value {
    let script = resolve_browser_verifier_script(runtime_dir);
    if !script.exists() {
        return serde_json::json!({ "browsers": [] });
    }
    let Ok(output) = Command::new("node")
        .arg(&script)
        .arg("--list-browsers")
        .output()
    else {
        return serde_json::json!({ "browsers": [] });
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str::<serde_json::Value>(stdout.trim())
        .unwrap_or_else(|_| serde_json::json!({ "browsers": [] }))
}
