use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use yanluo_driver_proto::{BranchExecutionResult, DriverVerificationReport};
use yanluo_ir::StorageConfig;

use crate::{history, EngineError, FullCheckResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentLogPaths {
    pub logs_dir: PathBuf,
    pub last_run_json: PathBuf,
    pub failures_md: PathBuf,
    pub events_jsonl: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentFailureItem {
    pub engine: String,
    pub scenario_id: String,
    pub title: String,
    pub route: String,
    pub blame: String,
    pub failed_checks: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repro_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentLastRunLog {
    pub project_name: String,
    pub timestamp_ms: i64,
    pub trigger: String,
    pub duration_ms: u64,
    pub passed: bool,
    pub primary_blame: Option<String>,
    pub runtime: Option<String>,
    pub browsers: Vec<String>,
    pub coverage_percent: Option<u8>,
    pub total_checks: usize,
    pub passed_checks: usize,
    pub failed_checks: usize,
    pub failures: Vec<AgentFailureItem>,
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn resolve_log_paths(project_root: &Path, storage: &StorageConfig) -> AgentLogPaths {
    let logs_dir = storage.resolve_logs_dir(project_root);
    AgentLogPaths {
        last_run_json: logs_dir.join("last-run.json"),
        failures_md: logs_dir.join("failures.md"),
        events_jsonl: logs_dir.join("events.jsonl"),
        logs_dir,
    }
}

fn screenshot_from_result(r: &BranchExecutionResult) -> Option<String> {
    r.trace.iter().find_map(|t| {
        t.data
            .as_ref()
            .and_then(|d| d.get("screenshot_file"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    })
}

fn trace_file_from_result(r: &BranchExecutionResult) -> Option<String> {
    r.trace.iter().find_map(|t| {
        t.data
            .as_ref()
            .and_then(|d| d.get("trace_file"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
    })
}

fn repro_cmd_for_result(engine: &str, r: &BranchExecutionResult) -> Option<String> {
    if engine == "browser" {
        if let Some(sid) = r.scenario_id.strip_prefix("browser_story::") {
            let clean_sid = sid.split("::").next().unwrap_or(sid);
            return Some(format!(
                "yanluo verify . --driver browser --only-story {clean_sid}"
            ));
        }
        if !r.observed.route.is_empty() {
            return Some(format!(
                "yanluo verify . --driver browser --only-route {}",
                r.observed.route
            ));
        }
    } else if engine == "http-api" {
        return Some("yanluo verify . --driver http --ci".to_string());
    } else if engine == "yanluo-core" || engine == "story" {
        return Some("yanluo verify . --driver code-ui --ci".to_string());
    }
    None
}

/// Writes compact, AI-friendly logs (`last-run.json`, `failures.md`, `events.jsonl`)
/// to the path configured via `yanluo.config.json -> storage` (default: `.yanluo/logs/`, gitignored).
pub fn write_run_logs(
    project_root: &Path,
    state: &FullCheckResult,
    trigger: &str,
    duration_ms: u64,
) -> Result<Option<AgentLogPaths>, EngineError> {
    let storage = &state.config.storage;
    if !storage.logs_enabled {
        return Ok(None);
    }

    let _ = history::ensure_storage_dir_gitignored(project_root, storage)?;
    let paths = resolve_log_paths(project_root, storage);
    std::fs::create_dir_all(&paths.logs_dir)?;

    let reports: [(&str, Option<&DriverVerificationReport>); 7] = [
        ("yanluo-core", state.logic_report.as_ref()),
        ("http-api", state.api_report.as_ref()),
        ("story", state.story_report.as_ref()),
        ("yanluo-core", state.driver_report.as_ref()),
        ("browser", state.browser_report.as_ref()),
        ("http-api", state.http_report.as_ref()),
        ("external", state.external_report.as_ref()),
    ];

    let mut total_checks = 0usize;
    let mut passed_checks = 0usize;
    let mut failed_checks = 0usize;
    let mut failures = Vec::new();

    for d in &state.model_report.diagnostics {
        if d.severity == yanluo_ir::Severity::Error {
            failed_checks += 1;
            total_checks += 1;
            failures.push(AgentFailureItem {
                engine: "model-checker".to_string(),
                scenario_id: d.code.clone(),
                title: d.code.clone(),
                route: d
                    .location
                    .as_ref()
                    .map(|l| format!("{}:{}", l.file, l.line))
                    .unwrap_or_default(),
                blame: format!("{:?}", d.blame),
                failed_checks: vec![d.message.clone()],
                screenshot_file: None,
                trace_file: None,
                repro_command: Some("yanluo check . --json".to_string()),
            });
        }
    }

    for (eng, rep_opt) in reports {
        if let Some(rep) = rep_opt {
            total_checks += rep.total_branches;
            passed_checks += rep.passed_branches;
            failed_checks += rep.failed_branches;
            for r in &rep.results {
                if !r.passed {
                    let failed_list: Vec<String> = r
                        .checks
                        .iter()
                        .filter(|c| !c.passed)
                        .map(|c| format!("{}: {}", c.label, c.detail))
                        .collect();
                    failures.push(AgentFailureItem {
                        engine: eng.to_string(),
                        scenario_id: r.scenario_id.clone(),
                        title: format!("{} ({})", r.component, r.outcome),
                        route: r.observed.route.clone(),
                        blame: r
                            .blame
                            .map(|b| format!("{b:?}"))
                            .unwrap_or_else(|| "FAIL".to_string()),
                        failed_checks: failed_list,
                        screenshot_file: screenshot_from_result(r),
                        trace_file: trace_file_from_result(r),
                        repro_command: repro_cmd_for_result(eng, r),
                    });
                }
            }
        }
    }

    let browsers: Vec<String> = state
        .config
        .plugins
        .engines
        .iter()
        .find(|e| e.kind == "browser")
        .map(|e| {
            if e.browsers.is_empty() {
                vec!["chromium".to_string()]
            } else {
                e.browsers.clone()
            }
        })
        .unwrap_or_else(|| vec!["chromium".to_string()]);

    let log_obj = AgentLastRunLog {
        project_name: state.spec.project_name.clone(),
        timestamp_ms: now_epoch_ms(),
        trigger: trigger.to_string(),
        duration_ms,
        passed: state.overall_passed && failed_checks == 0,
        primary_blame: state.primary_blame.map(|b| format!("{b:?}")),
        runtime: state.spec.runtime.as_ref().map(|r| {
            let v = r.version.as_deref().map(|x| format!(" v{x}")).unwrap_or_default();
            format!("{}{v}", r.name)
        }),
        browsers,
        coverage_percent: state.coverage.as_ref().map(|c| c.overall_percent),
        total_checks,
        passed_checks,
        failed_checks,
        failures: failures.clone(),
    };

    // 1. last-run.json
    let json_text = serde_json::to_string_pretty(&log_obj)?;
    std::fs::write(&paths.last_run_json, format!("{json_text}\n"))?;

    // 2. failures.md (compact, token-efficient AI triage log)
    let mut md = String::new();
    let status_lbl = if log_obj.passed { "VERIFIED" } else { "FAILED" };
    let _ = writeln!(
        md,
        "# Yanluo Triage Log — `{}` ({status_lbl})\n",
        log_obj.project_name
    );
    let _ = writeln!(
        md,
        "- **Checks:** {}/{} passed ({} failed) · **Duration:** {:.1}s · **Trigger:** `{}`",
        log_obj.passed_checks,
        log_obj.total_checks,
        log_obj.failed_checks,
        duration_ms as f64 / 1000.0,
        trigger
    );
    if let Some(rt) = &log_obj.runtime {
        let _ = writeln!(
            md,
            "- **Runtime:** {rt} · **Browsers:** `{}`",
            log_obj.browsers.join(", ")
        );
    }
    if let Some(cov) = log_obj.coverage_percent {
        let _ = writeln!(md, "- **Coverage:** {cov}%");
    }
    md.push('\n');

    if failures.is_empty() {
        md.push_str("No failures in the last run.\n");
    } else {
        let _ = writeln!(md, "## Failures ({})\n", failures.len());
        for (idx, f) in failures.iter().enumerate() {
            let _ = writeln!(
                md,
                "### {}. [{}] `{}` (`{}`)",
                idx + 1,
                f.blame,
                f.title,
                f.engine
            );
            if !f.route.is_empty() {
                let _ = writeln!(md, "- **Target/File:** `{}`", f.route);
            }
            for fc in &f.failed_checks {
                let _ = writeln!(md, "- **Check:** {fc}");
            }
            if let Some(shot) = &f.screenshot_file {
                let _ = writeln!(md, "- **Screenshot:** `{shot}`");
            }
            if let Some(tf) = &f.trace_file {
                let trace_path =
                    if Path::new(tf).is_absolute() || tf.contains('/') || tf.contains('\\') {
                        tf.clone()
                    } else {
                        crate::driver_runner::browser_traces_dir(project_root)
                            .join(tf)
                            .display()
                            .to_string()
                    };
                let _ = writeln!(
                    md,
                    "- **Trace:** `{trace_path}` (`npx playwright show-trace {trace_path}`)"
                );
            }
            if let Some(cmd) = &f.repro_command {
                let _ = writeln!(md, "- **Repro:** `{cmd}`");
            }
            md.push('\n');
        }
    }
    std::fs::write(&paths.failures_md, md)?;

    // 3. events.jsonl (bounded append-only stream, max 200 lines)
    let event_line = serde_json::json!({
        "timestamp_ms": log_obj.timestamp_ms,
        "trigger": log_obj.trigger,
        "passed": log_obj.passed,
        "passed_checks": log_obj.passed_checks,
        "total_checks": log_obj.total_checks,
        "failed_checks": log_obj.failed_checks,
        "duration_ms": log_obj.duration_ms,
        "coverage_percent": log_obj.coverage_percent,
    })
    .to_string();

    let mut existing_lines: Vec<String> = std::fs::read_to_string(&paths.events_jsonl)
        .map(|s| s.lines().map(|l| l.to_string()).collect())
        .unwrap_or_default();
    existing_lines.push(event_line);
    if existing_lines.len() > 200 {
        let drop_n = existing_lines.len() - 200;
        existing_lines.drain(0..drop_n);
    }
    std::fs::write(&paths.events_jsonl, format!("{}\n", existing_lines.join("\n")))?;

    Ok(Some(paths))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn writes_agent_logs_to_configured_dir_and_respects_disable_flag() {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("yanluo_logs_test_{ts}"));
        std::fs::create_dir_all(&dir).unwrap();

        let spec = yanluo_ir::ProjectSpec {
            project_name: "log-demo".into(),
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
        let mut state = FullCheckResult {
            manifest: crate::manifest::build_manifest(&spec),
            model_report: yanluo_model_checker::check_project(&spec),
            snapshot: yanluo_ir::ContractSnapshot::from_spec(&spec),
            snapshot_diff: None,
            config: yanluo_ir::YanluoProjectConfig::default(),
            active_env: BTreeMap::new(),
            spec,
            driver_report: None,
            logic_report: None,
            story_report: None,
            api_report: None,
            http_report: None,
            browser_report: None,
            external_report: None,
            coverage: None,
            overall_passed: true,
            primary_blame: None,
        };

        // 1. Default path (.yanluo/logs/ + .yanluo/.gitignore)
        let paths = write_run_logs(&dir, &state, "ci", 420)
            .unwrap()
            .expect("logs written");
        assert!(dir.join(".yanluo").join(".gitignore").exists());
        assert!(paths.last_run_json.exists());
        assert!(paths.failures_md.exists());
        assert!(paths.events_jsonl.exists());

        // 2. Custom logs_dir override
        state.config.storage.logs_dir = Some("custom-logs".into());
        let custom = write_run_logs(&dir, &state, "watch", 120)
            .unwrap()
            .expect("custom logs written");
        assert!(dir.join("custom-logs").join("failures.md").exists());
        assert!(custom.last_run_json.ends_with("last-run.json"));

        // 3. Disabled via config
        state.config.storage.logs_enabled = false;
        let disabled = write_run_logs(&dir, &state, "disabled", 10).unwrap();
        assert!(disabled.is_none());

        // 4. Story and external report failures are included in failures.md and last-run.json
        state.config.storage.logs_enabled = true;
        state.config.storage.logs_dir = None;
        state.overall_passed = false;
        state.story_report = Some(DriverVerificationReport {
            driver: "story-driver".into(),
            passed: false,
            total_branches: 1,
            passed_branches: 0,
            failed_branches: 1,
            results: vec![BranchExecutionResult {
                scenario_id: "story_checkout".into(),
                flow_id: "flow_1".into(),
                component: "CheckoutFlow".into(),
                outcome: "failed".into(),
                passed: false,
                blame: Some(yanluo_ir::BlameLayer::UiRuntimeDefect),
                duration_ms: 50,
                observed: yanluo_driver_proto::ObservedUiState::default(),
                checks: vec![yanluo_driver_proto::OracleCheck {
                    label: "confirm_visible".into(),
                    passed: false,
                    detail: "Missing confirmation banner".into(),
                }],
                trace: vec![],
            }],
        });
        state.external_report = Some(DriverVerificationReport {
            driver: "external-rpc".into(),
            passed: false,
            total_branches: 1,
            passed_branches: 0,
            failed_branches: 1,
            results: vec![BranchExecutionResult {
                scenario_id: "ext_physics".into(),
                flow_id: "flow_2".into(),
                component: "PhysicsEngine".into(),
                outcome: "failed".into(),
                passed: false,
                blame: Some(yanluo_ir::BlameLayer::RuntimeBug),
                duration_ms: 75,
                observed: yanluo_driver_proto::ObservedUiState::default(),
                checks: vec![yanluo_driver_proto::OracleCheck {
                    label: "collision_invariant".into(),
                    passed: false,
                    detail: "Tunneling detected".into(),
                }],
                trace: vec![],
            }],
        });
        let fail_paths = write_run_logs(&dir, &state, "ci", 125)
            .unwrap()
            .expect("failure logs written");
        let md = std::fs::read_to_string(&fail_paths.failures_md).unwrap();
        assert!(md.contains("CheckoutFlow"));
        assert!(md.contains("PhysicsEngine"));
        let last_run: AgentLastRunLog =
            serde_json::from_str(&std::fs::read_to_string(&fail_paths.last_run_json).unwrap())
                .unwrap();
        assert_eq!(last_run.failed_checks, 2);
        assert!(last_run.failures.iter().any(|f| f.scenario_id == "story_checkout" && f.engine == "story"));
        assert!(last_run.failures.iter().any(|f| f.scenario_id == "ext_physics" && f.engine == "external"));

        // 5. Browser failure with Playwright trace_file is emitted in last-run.json & failures.md
        state.browser_report = Some(DriverVerificationReport {
            driver: "browser-e2e".into(),
            passed: false,
            total_branches: 1,
            passed_branches: 0,
            failed_branches: 1,
            results: vec![BranchExecutionResult {
                scenario_id: "browser_story::story_checkout".into(),
                flow_id: "story_checkout".into(),
                component: "Checkout Story".into(),
                outcome: "E2E Story · Chromium (user)".into(),
                passed: false,
                blame: Some(yanluo_ir::BlameLayer::BrowserDefect),
                duration_ms: 310,
                observed: yanluo_driver_proto::ObservedUiState {
                    route: "app/checkout/page.tsx".into(),
                    ..Default::default()
                },
                checks: vec![yanluo_driver_proto::OracleCheck {
                    label: "expect text".into(),
                    passed: false,
                    detail: "Missing confirmation".into(),
                }],
                trace: vec![yanluo_driver_proto::TraceEvent {
                    at_ms: 310,
                    flow_id: Some("story_checkout".into()),
                    phase: "async".into(),
                    kind: "browser_run".into(),
                    message: "Chromium run failed".into(),
                    data: Some(serde_json::json!({
                        "screenshot_file": "story_checkout.png",
                        "trace_file": "story_checkout_trace.zip",
                        "trace_url": "/api/browser-trace/story_checkout_trace.zip"
                    })),
                }],
            }],
        });
        let trace_paths = write_run_logs(&dir, &state, "ci", 350)
            .unwrap()
            .expect("trace logs written");
        let trace_md = std::fs::read_to_string(&trace_paths.failures_md).unwrap();
        assert!(
            trace_md.contains("story_checkout_trace.zip"),
            "failures.md should contain trace filename:\n{trace_md}"
        );
        assert!(
            trace_md.contains("npx playwright show-trace"),
            "failures.md should include show-trace hint:\n{trace_md}"
        );
        let trace_last_run: AgentLastRunLog =
            serde_json::from_str(&std::fs::read_to_string(&trace_paths.last_run_json).unwrap())
                .unwrap();
        let browser_fail = trace_last_run
            .failures
            .iter()
            .find(|f| f.scenario_id == "browser_story::story_checkout")
            .expect("browser failure present");
        assert_eq!(
            browser_fail.trace_file.as_deref(),
            Some("story_checkout_trace.zip")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
