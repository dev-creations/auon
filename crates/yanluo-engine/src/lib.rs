pub mod agent_logs;
pub mod ci_report;
pub mod config_store;
pub mod coverage;
pub mod docgen;
pub mod driver_runner;
pub mod engines;
pub mod history;
pub mod manifest;
pub mod snapshot_store;
pub mod workbench;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use thiserror::Error;

use yanluo_analyzer::AnalyzeError;
use yanluo_driver_proto::{BranchManifest, DriverVerificationReport};
use yanluo_driver_runtime::RuntimeVerificationReport;
use yanluo_ir::{BlameLayer, ContractSnapshot, Diagnostic, ProjectSpec, Severity, SnapshotDiff};
use yanluo_model_checker::ModelCheckReport;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error(transparent)]
    Analyze(#[from] AnalyzeError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Driver error: {0}")]
    Driver(String),
    #[error("Server error: {0}")]
    Server(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DriverSelection {
    #[default]
    CodeUi,
    Http,
    Browser,
    External,
    All,
}

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub overlays: Vec<PathBuf>,
    pub components: Vec<String>,
    pub component_file: Option<String>,
    pub selected_page: Option<String>,
    pub env_overrides: BTreeMap<String, String>,
    pub enforce_snapshot: bool,
    pub driver: DriverSelection,
    pub base_url: Option<String>,
    pub external_driver_cmd: Option<String>,
    /// Optional engine plugin filter: `None` / `"all"` | `"yanluo-core"` | `"http-api"` | `"browser"`
    pub engine_filter: Option<String>,
    /// Optional pre-authenticated live sessions (JSON map `account_id -> { headers }`) for `http-api` live HTTP
    pub live_sessions_json: Option<String>,
    /// Optional targeted browser route filter (route pattern or `file_path`), e.g. for watch mode / "Failures only"
    pub only_browser_routes: Vec<String>,
    /// Optional targeted browser story ID filter, e.g. for watch mode / "Failures only"
    pub only_browser_story_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullCheckResult {
    pub spec: ProjectSpec,
    pub model_report: ModelCheckReport,
    pub snapshot: ContractSnapshot,
    pub snapshot_diff: Option<SnapshotDiff>,
    pub manifest: BranchManifest,
    #[serde(default)]
    pub config: yanluo_ir::YanluoProjectConfig,
    #[serde(default)]
    pub active_env: BTreeMap<String, String>,
    pub driver_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub logic_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub story_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub api_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub http_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub browser_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub external_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub coverage: Option<yanluo_ir::CoverageReport>,
    pub overall_passed: bool,
    pub primary_blame: Option<BlameLayer>,
}

pub fn analyze_and_check(
    project_root: &Path,
    enforce_snapshot: bool,
) -> Result<FullCheckResult, EngineError> {
    analyze_and_check_with_options(
        project_root,
        &RunOptions {
            enforce_snapshot,
            ..Default::default()
        },
    )
}

pub fn analyze_and_check_with_overlays(
    project_root: &Path,
    overlays: &[PathBuf],
    enforce_snapshot: bool,
) -> Result<FullCheckResult, EngineError> {
    analyze_and_check_with_options(
        project_root,
        &RunOptions {
            overlays: overlays.to_vec(),
            enforce_snapshot,
            ..Default::default()
        },
    )
}

pub fn analyze_and_check_with_options(
    project_root: &Path,
    opts: &RunOptions,
) -> Result<FullCheckResult, EngineError> {
    let mut config = config_store::load_config(project_root)?;
    if let Some(ref base_url) = opts.base_url {
        let trimmed = base_url.trim();
        if !trimmed.is_empty() {
            for eng in &mut config.plugins.engines {
                if eng.kind == "browser" || eng.kind == "http-api" {
                    eng.base_url = Some(trimmed.to_string());
                }
            }
            config.plugins.auth.base_url = trimmed.to_string();
        }
    }
    let runtime_opts = yanluo_analyzer::runtimes::RuntimeOptions::from_config(&config.plugins.runtime);
    let spec = yanluo_analyzer::analyze_project_with_runtime(project_root, &opts.overlays, &runtime_opts)?;
    let enforce_snapshot = opts.enforce_snapshot;
    let mut model_report = yanluo_model_checker::check_project(&spec);
    let snapshot = ContractSnapshot::from_spec(&spec);

    let snapshot_diff = if let Some(saved) = snapshot_store::load_snapshot(project_root)? {
        let diff = saved.diff(&snapshot);
        if enforce_snapshot && !diff.identical {
            for ch in &diff.changes {
                model_report.diagnostics.push(
                    Diagnostic::error("YANLUO_SNAP", BlameLayer::SnapshotDrift, ch.detail.clone())
                        .with_hint(
                            "Review the contract change and run `yanluo snapshot --update`",
                        ),
                );
            }
        }
        Some(diff)
    } else {
        if enforce_snapshot {
            model_report.diagnostics.push(
                Diagnostic::warning(
                    "YANLUO_SNAP_MISSING",
                    BlameLayer::SnapshotDrift,
                    "No contract snapshot (`yanluo.snapshot.json`) exists yet",
                )
                .with_hint("Generate an initial snapshot with `yanluo snapshot <dir> --update`"),
            );
        }
        None
    };

    let mut manifest = manifest::build_manifest_with_options(
        &spec,
        &opts.components,
        opts.component_file.as_deref(),
        opts.selected_page.as_deref(),
        &opts.env_overrides,
    );
    manifest.config = Some(config.clone());
    let active_env = manifest.env_vars.clone();
    let primary_blame = compute_primary_blame(&model_report, &VerificationReports::default());
    let overall_passed = primary_blame.is_none();

    let coverage = Some(coverage::compute_coverage(&spec, None, None, None, None, None));
    Ok(FullCheckResult {
        spec,
        model_report,
        snapshot,
        snapshot_diff,
        manifest,
        config,
        active_env,
        driver_report: None,
        logic_report: None,
        story_report: None,
        api_report: None,
        http_report: None,
        browser_report: None,
        external_report: None,
        coverage,
        overall_passed,
        primary_blame,
    })
}

pub fn verify_project(
    project_root: &Path,
    runtime_dir: &Path,
    enforce_snapshot: bool,
) -> Result<FullCheckResult, EngineError> {
    verify_project_with_options(
        project_root,
        runtime_dir,
        &RunOptions {
            enforce_snapshot,
            ..Default::default()
        },
    )
}

pub fn verify_project_with_options(
    project_root: &Path,
    runtime_dir: &Path,
    opts: &RunOptions,
) -> Result<FullCheckResult, EngineError> {
    verify_project_with_progress(project_root, runtime_dir, opts, None)
}

pub fn verify_project_with_progress(
    project_root: &Path,
    runtime_dir: &Path,
    opts: &RunOptions,
    on_progress: Option<driver_runner::ProgressCallback<'_>>,
) -> Result<FullCheckResult, EngineError> {
    let started = Instant::now();
    if let Some(cb) = on_progress {
        cb(serde_json::json!({ "phase": "analyze", "status": "running" }));
    }
    let mut result = analyze_and_check_with_options(project_root, opts)?;
    let engine_filter = opts.engine_filter.as_deref().unwrap_or("all");
    let registry = engines::EngineRegistry::default_registry();

    if let Some(cb) = on_progress {
        let core_selected = registry
            .plugins()
            .iter()
            .find(|p| p.kind() == "yanluo-core")
            .map(|p| p.is_selected(opts, &result.config))
            .unwrap_or(false);
        let api_est = registry
            .plugins()
            .iter()
            .find(|p| p.kind() == "http-api")
            .filter(|p| p.is_selected(opts, &result.config))
            .map(|p| p.estimate_units(&result.spec, &result.manifest, opts, &result.config))
            .unwrap_or(0);
        let browser_est = registry
            .plugins()
            .iter()
            .find(|p| p.kind() == "browser")
            .filter(|p| p.is_selected(opts, &result.config))
            .map(|p| p.estimate_units(&result.spec, &result.manifest, opts, &result.config))
            .unwrap_or(0);
        cb(serde_json::json!({
            "phase": "analyze",
            "status": "done",
            "engine_filter": engine_filter,
            "totals": {
                "logic": if core_selected { result.manifest.logic_cases.len() } else { 0 },
                "ui": if core_selected { result.manifest.scenarios.len() } else { 0 },
                "stories": 0,
                "api": api_est,
                "browser": browser_est,
            }
        }));
    }

    // Blame pipeline: if Spec itself is broken, do NOT run runtime drivers against broken spec!
    if !result.model_report.spec_valid {
        result.overall_passed = false;
        result.primary_blame = Some(BlameLayer::SpecDefect);
        let _ = agent_logs::write_run_logs(
            project_root,
            &result,
            engine_filter,
            started.elapsed().as_millis() as u64,
        );
        return Ok(result);
    }

    registry.run_selected_parallel(project_root, runtime_dir, opts, on_progress, &mut result)?;

    result.primary_blame = compute_primary_blame(
        &result.model_report,
        &VerificationReports::from_result(&result),
    );
    result.overall_passed = result.primary_blame.is_none();
    result.coverage = Some(coverage::compute_coverage(
        &result.spec,
        result.logic_report.as_ref(),
        result.api_report.as_ref(),
        result.story_report.as_ref(),
        result.driver_report.as_ref(),
        result.browser_report.as_ref(),
    ));

    let _ = agent_logs::write_run_logs(
        project_root,
        &result,
        engine_filter,
        started.elapsed().as_millis() as u64,
    );

    Ok(result)
}

pub fn verify_runtime_trace_file(
    project_root: &Path,
    overlays: &[PathBuf],
    trace_file: &Path,
) -> Result<RuntimeVerificationReport, EngineError> {
    let spec = yanluo_analyzer::analyze_project_with_overlays(project_root, overlays)?;
    yanluo_driver_runtime::verify_trace_file(&spec, trace_file)
        .map_err(|e| EngineError::Driver(e.to_string()))
}

pub(crate) fn split_command_line(cmd: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut quote_ch = '"';
    for ch in cmd.chars() {
        if in_quotes {
            if ch == quote_ch {
                in_quotes = false;
            } else {
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quotes = true;
                quote_ch = ch;
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

#[derive(Default)]
pub(crate) struct VerificationReports<'a> {
    pub(crate) driver_report: Option<&'a DriverVerificationReport>,
    pub(crate) logic_report: Option<&'a DriverVerificationReport>,
    pub(crate) story_report: Option<&'a DriverVerificationReport>,
    pub(crate) api_report: Option<&'a DriverVerificationReport>,
    pub(crate) http_report: Option<&'a DriverVerificationReport>,
    pub(crate) browser_report: Option<&'a DriverVerificationReport>,
    pub(crate) external_report: Option<&'a DriverVerificationReport>,
}

impl<'a> VerificationReports<'a> {
    pub(crate) fn from_result(res: &'a FullCheckResult) -> Self {
        Self {
            driver_report: res.driver_report.as_ref(),
            logic_report: res.logic_report.as_ref(),
            story_report: res.story_report.as_ref(),
            api_report: res.api_report.as_ref(),
            http_report: res.http_report.as_ref(),
            browser_report: res.browser_report.as_ref(),
            external_report: res.external_report.as_ref(),
        }
    }
}

/// Strict blame priority (M1–M4):
/// `SPEC_DEFECT` -> `SNAPSHOT_DRIFT` -> `UI_STATIC_DEFECT` -> `UI_RUNTIME_DEFECT` -> `BACKEND_DEFECT` -> `BROWSER_DEFECT` -> `RUNTIME_BUG`.
pub(crate) fn compute_primary_blame(
    model_report: &ModelCheckReport,
    reports: &VerificationReports<'_>,
) -> Option<BlameLayer> {
    let priority = [
        BlameLayer::SpecDefect,
        BlameLayer::SnapshotDrift,
        BlameLayer::UiStaticDefect,
        BlameLayer::UiRuntimeDefect,
        BlameLayer::BackendDefect,
        BlameLayer::BrowserDefect,
    ];

    for layer in priority {
        if model_report
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.blame == layer)
        {
            return Some(layer);
        }
    }

    if let Some(lr) = reports.logic_report {
        if !lr.passed {
            return Some(BlameLayer::RuntimeBug);
        }
    }
    if let Some(dr) = reports.driver_report {
        if !dr.passed {
            return Some(BlameLayer::UiRuntimeDefect);
        }
    }
    if let Some(sr) = reports.story_report {
        if !sr.passed {
            return Some(BlameLayer::UiRuntimeDefect);
        }
    }
    if let Some(ar) = reports.api_report {
        if !ar.passed {
            return Some(BlameLayer::BackendDefect);
        }
    }
    if let Some(hr) = reports.http_report {
        if !hr.passed {
            return Some(BlameLayer::BackendDefect);
        }
    }
    if let Some(br) = reports.browser_report {
        if !br.passed {
            return Some(BlameLayer::BrowserDefect);
        }
    }
    if let Some(er) = reports.external_report {
        if !er.passed {
            return Some(BlameLayer::RuntimeBug);
        }
    }

    None
}
