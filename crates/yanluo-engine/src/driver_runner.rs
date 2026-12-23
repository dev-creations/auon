use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use yanluo_driver_proto::{BranchManifest, DriverVerificationReport};

use crate::EngineError;

pub type ProgressCallback<'a> = &'a (dyn Fn(serde_json::Value) + Send + Sync);

static MANIFEST_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Writes a per-invocation unique manifest file (`manifest-<pid>-<seq>.json`) and automatically
/// removes it on `Drop` after the child driver exits, eliminating concurrent write races.
struct TempManifestGuard {
    path: PathBuf,
}

impl TempManifestGuard {
    fn write_unique(dir: &Path, manifest: &BranchManifest) -> Result<Self, EngineError> {
        let pid = std::process::id();
        let seq = MANIFEST_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("manifest-{pid}-{seq}.json"));
        let json = serde_json::to_string_pretty(manifest)?;
        std::fs::write(&path, json)?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempManifestGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn resolve_runtime_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("YANLUO_RUNTIME_DIR") {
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

pub fn browser_traces_dir(project_root: &Path) -> PathBuf {
    isolated_cache_dir(project_root).join("browser_traces")
}

fn ensure_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("Refusing to use symlinked cache directory: {}", path.display()),
                ));
            }
        }
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(path)?;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(path)
    }
}

fn private_cache_root() -> PathBuf {
    if let Ok(custom) = std::env::var("YANLUO_CACHE_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            let _ = ensure_private_dir(&p);
            return p;
        }
    }
    let user_raw = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "local".to_string());
    let safe_user: String = user_raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(32)
        .collect();
    let tag = if safe_user.is_empty() { "local" } else { safe_user.as_str() };
    let root = std::env::temp_dir().join(format!("yanluo-cache-{tag}"));
    let _ = ensure_private_dir(&root);
    root
}

/// Creates an isolated, per-user private (`0700` on Unix) cache directory outside the target repository
/// so `yanluo verify` / `yanluo workbench` never leave untracked files in external Git repositories or leak
/// screenshots/manifests to other local users.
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
    let dir = private_cache_root().join(format!("{slug}_{}", &hash[..10]));
    let _ = ensure_private_dir(&dir);
    dir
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

    let manifest_guard = TempManifestGuard::write_unique(out_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = runtime_dir.join("build-bundle.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Code-UI driver build script not found: {}",
            script.display()
        )));
    }

    let output = Command::new("node")
        .arg(&script)
        .arg("--manifest")
        .arg(manifest_path)
        .arg("--out")
        .arg(out_dir)
        .arg("--browser-only")
        .output()
        .map_err(|e| EngineError::Driver(format!("Failed to start `node`: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "Deterministic bundle build failed:\n{stderr}\n{stdout}"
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
    run_node_verifier_with_args(script, label, manifest_path, cache_dir, &[], None, on_progress)
}

fn run_node_verifier_with_args(
    script: &Path,
    label: &str,
    manifest_path: &Path,
    cache_dir: &Path,
    extra_args: &[String],
    stdin_payload: Option<&str>,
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
    if stdin_payload.is_some() {
        cmd.stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| EngineError::Driver(format!("Failed to start {label}: {e}")))?;

    let stdin_pipe = child.stdin.take();
    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| EngineError::Driver(format!("No stdout pipe for {label}")))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| EngineError::Driver(format!("No stderr pipe for {label}")))?;

    let (stdout_res, stderr_text) = std::thread::scope(|s| {
        if let (Some(mut sin), Some(payload)) = (stdin_pipe, stdin_payload) {
            s.spawn(move || {
                let _ = sin.write_all(payload.as_bytes());
                let _ = sin.flush();
                drop(sin);
            });
        }
        let out_handle = s.spawn(move || {
            let mut buf = String::new();
            let _ = stdout_pipe.read_to_string(&mut buf);
            buf
        });

        let mut err_lines = Vec::new();
        let reader = BufReader::new(stderr_pipe);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(json_str) = line.strip_prefix("YANLUO_PROGRESS:") {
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
        .map_err(|e| EngineError::Driver(format!("Waiting for {label} failed: {e}")))?;

    if !status.success() {
        return Err(EngineError::Driver(format!(
            "{label} error:\n{stderr_text}\n{stdout_res}"
        )));
    }

    let report: DriverVerificationReport = serde_json::from_str(stdout_res.trim()).map_err(|e| {
        EngineError::Driver(format!(
            "Invalid JSON from {label} ({e}):\n{stdout_res}"
        ))
    })?;
    Ok(report)
}

fn run_command_with_stdin(
    cmd: &mut Command,
    label: &str,
    stdin_payload: Option<&str>,
) -> Result<std::process::Output, EngineError> {
    if stdin_payload.is_some() {
        cmd.stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| EngineError::Driver(format!("Failed to start {label}: {e}")))?;
    if let (Some(mut sin), Some(payload)) = (child.stdin.take(), stdin_payload) {
        let bytes = payload.as_bytes().to_vec();
        std::thread::spawn(move || {
            let _ = sin.write_all(&bytes);
            let _ = sin.flush();
        });
    }
    child
        .wait_with_output()
        .map_err(|e| EngineError::Driver(format!("Waiting for {label} failed: {e}")))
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
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let builder = runtime_dir.join("build-bundle.mjs");
    if !builder.exists() {
        return Err(EngineError::Driver(format!(
            "Code-UI driver build script not found: {}",
            builder.display()
        )));
    }
    let build_out = Command::new("node")
        .arg(&builder)
        .arg("--manifest")
        .arg(manifest_path)
        .arg("--out")
        .arg(&cache_dir)
        .arg("--headless-only")
        .output()
        .map_err(|e| EngineError::Driver(format!("Failed to start `node`: {e}")))?;
    if !build_out.status.success() {
        let stderr = String::from_utf8_lossy(&build_out.stderr);
        let stdout = String::from_utf8_lossy(&build_out.stdout);
        return Err(EngineError::Driver(format!(
            "Deterministic headless bundle build failed:\n{stderr}\n{stdout}"
        )));
    }

    let script = runtime_dir.join("verify-headless.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Headless verifier not found: {}",
            script.display()
        )));
    }

    let report = run_node_verifier(
        &script,
        "Headless Code-UI-Driver",
        manifest_path,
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
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = runtime_dir.join("verify-logic.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Business logic verifier not found: {}",
            script.display()
        )));
    }

    let report = run_node_verifier(
        &script,
        "Business-Logic-Driver",
        manifest_path,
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
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = runtime_dir.join("verify-stories.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "User story verifier not found: {}",
            script.display()
        )));
    }

    let report = run_node_verifier(
        &script,
        "User-Story-Driver",
        manifest_path,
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
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = runtime_dir.join("verify-api.mjs");
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "API route verifier not found: {}",
            script.display()
        )));
    }

    let mut extra_args: Vec<String> = Vec::new();
    if live_sessions_json.is_some() {
        extra_args.push("--live-sessions-stdin".to_string());
    }

    let report = run_node_verifier_with_args(
        &script,
        "API-Route-Driver",
        manifest_path,
        &cache_dir,
        &extra_args,
        live_sessions_json,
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
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = runtime_dir.join("verify-api.mjs");
    let mut cmd = Command::new("node");
    cmd.arg(&script)
        .arg("--manifest")
        .arg(manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--only-route")
        .arg(only_route);
    if live_sessions_json.is_some() {
        cmd.arg("--live-sessions-stdin");
    }
    let output = run_command_with_stdin(&mut cmd, "API route verifier", live_sessions_json)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "API route driver error:\n{stderr}\n{stdout}"
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let report: DriverVerificationReport = serde_json::from_str(stdout.trim()).map_err(|e| {
        EngineError::Driver(format!("Invalid JSON from API route driver ({e}):\n{stdout}"))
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
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = runtime_dir.join("verify-api.mjs");
    let mut cmd = Command::new("node");
    cmd.arg(&script)
        .arg("--manifest")
        .arg(manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--invoke-stdin");
    let output = run_command_with_stdin(&mut cmd, "API handler", Some(invoke_json))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "API handler error:\n{stderr}\n{stdout}"
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let val: serde_json::Value = serde_json::from_str(stdout.trim()).map_err(|e| {
        EngineError::Driver(format!("Invalid JSON from API handler ({e}):\n{stdout}"))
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
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = runtime_dir.join("verify-api.mjs");
    let mut cmd = Command::new("node");
    cmd.arg(&script)
        .arg("--manifest")
        .arg(manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--live-login-stdin");
    let output = run_command_with_stdin(&mut cmd, "live login", Some(login_json))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(EngineError::Driver(format!(
            "Live login error:\n{stderr}\n{stdout}"
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(stdout.trim())
        .map_err(|e| EngineError::Driver(format!("Invalid JSON from live login ({e}):\n{stdout}")))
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
    let Ok(manifest_guard) = TempManifestGuard::write_unique(&cache_dir, manifest) else {
        return serde_json::json!({ "accounts": [], "auth_plugins": [] });
    };
    let manifest_path = manifest_guard.path();
    let script = runtime_dir.join("verify-api.mjs");
    let Ok(output) = Command::new("node")
        .arg(&script)
        .arg("--manifest")
        .arg(manifest_path)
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
    let traces_dir = browser_traces_dir(project_root);
    std::fs::create_dir_all(&cache_dir)?;
    std::fs::create_dir_all(&screenshots_dir)?;
    std::fs::create_dir_all(&traces_dir)?;
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = resolve_browser_verifier_script(runtime_dir);
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Browser verifier not found: {}",
            script.display()
        )));
    }

    let mut extra = vec![
        "--screenshots-dir".to_string(),
        screenshots_dir.to_string_lossy().to_string(),
        "--traces-dir".to_string(),
        traces_dir.to_string_lossy().to_string(),
    ];
    if live_sessions_json.is_some() {
        extra.push("--live-sessions-stdin".to_string());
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
        manifest_path,
        &cache_dir,
        &extra,
        live_sessions_json,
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
    let traces_dir = browser_traces_dir(project_root);
    std::fs::create_dir_all(&cache_dir)?;
    std::fs::create_dir_all(&screenshots_dir)?;
    std::fs::create_dir_all(&traces_dir)?;
    let manifest_guard = TempManifestGuard::write_unique(&cache_dir, manifest)?;
    let manifest_path = manifest_guard.path();

    let script = resolve_browser_verifier_script(runtime_dir);
    if !script.exists() {
        return Err(EngineError::Driver(format!(
            "Browser verifier not found: {}",
            script.display()
        )));
    }

    let mut cmd = Command::new("node");
    cmd.arg(&script)
        .arg("--manifest")
        .arg(manifest_path)
        .arg("--cache")
        .arg(&cache_dir)
        .arg("--screenshots-dir")
        .arg(&screenshots_dir)
        .arg("--traces-dir")
        .arg(&traces_dir)
        .arg("--single-stdin");
    if on_live.is_some() {
        cmd.arg("--live-stream");
    }
    if let Some(id) = run_id {
        cmd.arg("--run-id").arg(id);
    }

    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| EngineError::Driver(format!("Failed to start Chromium test: {e}")))?;

    let stdin_pipe = child.stdin.take();
    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| EngineError::Driver("No stdout pipe for Chromium runner".into()))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| EngineError::Driver("No stderr pipe for Chromium runner".into()))?;

    let (stdout_res, stderr_text) = std::thread::scope(|s| {
        if let Some(mut sin) = stdin_pipe {
            s.spawn(move || {
                let _ = sin.write_all(single_json.as_bytes());
                let _ = sin.flush();
                drop(sin);
            });
        }
        let out_handle = s.spawn(move || {
            let mut buf = String::new();
            let _ = stdout_pipe.read_to_string(&mut buf);
            buf
        });

        let mut err_lines = Vec::new();
        let reader = BufReader::new(stderr_pipe);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(json_str) = line.strip_prefix("YANLUO_BROWSER_LIVE:") {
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
        .map_err(|e| EngineError::Driver(format!("Waiting for Chromium test failed: {e}")))?;

    if !status.success() {
        return Err(EngineError::Driver(format!(
            "Chromium test error:\n{stderr_text}\n{stdout_res}"
        )));
    }
    serde_json::from_str(stdout_res.trim())
        .map_err(|e| EngineError::Driver(format!("Invalid JSON from browser runner ({e}):\n{stdout_res}")))
}

/// Queries all registered modular browser adapters (Chromium, Firefox, WebKit/Safari) including local installation status.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn temp_manifest_guard_writes_unique_files_and_cleans_up_on_drop() {
        let dir = std::env::temp_dir().join(format!("yanluo_manifest_guard_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let manifest = BranchManifest {
            project_name: "guard-test".into(),
            root_dir: ".".into(),
            default_route: "/".into(),
            stylesheets: vec![],
            routes: vec![],
            selected_page: None,
            components: vec![],
            env_vars: BTreeMap::new(),
            effects: vec![],
            scenarios: vec![],
            stories: vec![],
            logic_cases: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            config: None,
            runtime: None,
        };

        let p1;
        let p2;
        {
            let g1 = TempManifestGuard::write_unique(&dir, &manifest).unwrap();
            let g2 = TempManifestGuard::write_unique(&dir, &manifest).unwrap();
            p1 = g1.path().to_path_buf();
            p2 = g2.path().to_path_buf();
            assert_ne!(p1, p2, "concurrent invocations must get unique manifest paths");
            assert!(p1.exists());
            assert!(p2.exists());
        }
        assert!(!p1.exists(), "manifest file must be cleaned up on Drop");
        assert!(!p2.exists(), "manifest file must be cleaned up on Drop");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
