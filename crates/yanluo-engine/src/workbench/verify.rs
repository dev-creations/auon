use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use yanluo_driver_proto::{BranchExecutionResult, DriverVerificationReport};

use crate::verify_project_with_progress;
use super::auth::serialize_live_sessions_headers;
use super::http_util::{lock_or_recover, now_epoch_ms, read_or_recover, write_or_recover};
use super::WorkbenchShared;
#[derive(Debug, Clone, Serialize, Default)]
pub(super) struct PhaseProgress {
    pub(super) done: usize,
    pub(super) total: usize,
    pub(super) passed: usize,
    pub(super) failed: usize,
    pub(super) status: String,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct LiveCheckEvent {
    pub(super) phase: String,
    pub(super) id: String,
    pub(super) label: String,
    pub(super) passed: bool,
    pub(super) duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub(super) struct VerifyJobState {
    pub(super) running: bool,
    pub(super) finished: bool,
    pub(super) job_id: u64,
    pub(super) started_at_ms: u64,
    pub(super) elapsed_ms: u64,
    pub(super) phase: String,
    pub(super) done_checks: usize,
    pub(super) total_checks: usize,
    pub(super) passed_checks: usize,
    pub(super) failed_checks: usize,
    pub(super) phases: BTreeMap<String, PhaseProgress>,
    pub(super) recent_events: Vec<LiveCheckEvent>,
    pub(super) partial_story_results: Vec<BranchExecutionResult>,
    pub(super) partial_api_results: Vec<BranchExecutionResult>,
    pub(super) partial_browser_results: Vec<BranchExecutionResult>,
    pub(super) partial_logic_report: Option<DriverVerificationReport>,
    pub(super) partial_ui_report: Option<DriverVerificationReport>,
    pub(super) error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct TargetedVerifyRequest {
    pub(super) engine_filter: Option<String>,
    pub(super) only_browser_routes: Vec<String>,
    pub(super) only_browser_story_ids: Vec<String>,
    pub(super) merge_browser_results: bool,
    pub(super) history_label: Option<String>,
}

pub(super) fn build_failed_only_verify_request(shared: &Arc<WorkbenchShared>) -> Option<TargetedVerifyRequest> {
    let st = read_or_recover(&shared.state);
    let core_failed = st.logic_report.as_ref().map(|r| !r.passed).unwrap_or(false)
        || st.driver_report.as_ref().map(|r| !r.passed).unwrap_or(false);
    let api_failed = st.api_report.as_ref().map(|r| !r.passed).unwrap_or(false);

    let mut failed_routes: Vec<String> = Vec::new();
    let mut failed_stories: Vec<String> = Vec::new();
    if let Some(br) = &st.browser_report {
        for r in &br.results {
            if r.passed {
                continue;
            }
            if let Some(sid) = r.scenario_id.strip_prefix("browser_story::") {
                if !failed_stories.iter().any(|s| s == sid) {
                    failed_stories.push(sid.to_string());
                }
            } else if !r.observed.route.is_empty()
                && !failed_routes.iter().any(|p| p == &r.observed.route)
            {
                failed_routes.push(r.observed.route.clone());
            }
        }
    }
    let browser_failed = !failed_routes.is_empty() || !failed_stories.is_empty();

    if !core_failed && !api_failed && !browser_failed {
        return None;
    }

    let engine_filter = match (core_failed, api_failed, browser_failed) {
        (true, false, false) => Some("yanluo-core".to_string()),
        (false, true, false) => Some("http-api".to_string()),
        (false, false, true) => Some("browser".to_string()),
        _ => Some("all".to_string()),
    };

    Some(TargetedVerifyRequest {
        engine_filter,
        only_browser_routes: failed_routes,
        only_browser_story_ids: failed_stories,
        merge_browser_results: browser_failed,
        history_label: Some("failed-only".to_string()),
    })
}

pub(super) fn merge_browser_reports(
    prev: Option<DriverVerificationReport>,
    delta: Option<DriverVerificationReport>,
) -> Option<DriverVerificationReport> {
    match (prev, delta) {
        (None, d) => d,
        (p, None) => p,
        (Some(mut base), Some(inc)) => {
            for r in inc.results {
                base.results.retain(|old| old.scenario_id != r.scenario_id);
                base.results.push(r);
            }
            base.total_branches = base.results.len();
            base.passed_branches = base.results.iter().filter(|r| r.passed).count();
            base.failed_branches = base.total_branches.saturating_sub(base.passed_branches);
            base.passed = base.failed_branches == 0 && base.total_branches > 0;
            Some(base)
        }
    }
}

/// Converts a single interactive browser check JSON result (`verify-browser.mjs --single`)
/// into a canonical `BranchExecutionResult` matching full-suite runs so Overview, Sidebar,
/// Living Docs, Coverage, and SQLite hydration stay 100% consistent.
pub(super) fn single_browser_result_to_branch(
    val: &serde_json::Value,
    story_id: Option<&str>,
    story_title: Option<&str>,
    route_pattern: &str,
    fallback_route: &str,
    fallback_account: &str,
    fallback_browser: &str,
) -> yanluo_driver_proto::BranchExecutionResult {
    let passed = val.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let warning = val.get("warning").and_then(|v| v.as_bool()).unwrap_or(false);
    let duration_ms = val.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);
    let status = val.get("status").and_then(|v| v.as_u64()).unwrap_or(0);
    let account_id = val
        .get("account_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_account)
        .to_string();
    let browser_label = val
        .get("browser")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_browser)
        .to_string();
    let browser_id = val
        .get("browser_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("chromium")
        .to_string();
    let url = val
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or(fallback_route)
        .to_string();
    let final_url = val
        .get("final_url")
        .and_then(|v| v.as_str())
        .unwrap_or(&url)
        .to_string();
    let resolved_route = if !fallback_route.is_empty() {
        fallback_route.to_string()
    } else if !route_pattern.is_empty() {
        route_pattern.to_string()
    } else {
        "/".to_string()
    };
    let effective_route_pattern = if !route_pattern.is_empty() {
        route_pattern.to_string()
    } else {
        resolved_route.clone()
    };

    let checks: Vec<yanluo_driver_proto::OracleCheck> = val
        .get("checks")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|c| yanluo_driver_proto::OracleCheck {
                    label: c
                        .get("label")
                        .or_else(|| c.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Check")
                        .to_string(),
                    passed: c.get("passed").and_then(|v| v.as_bool()).unwrap_or(false),
                    detail: c
                        .get("detail")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    let error_text = val
        .get("error")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            val.get("page_errors")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });
    let uncaught_error = val
        .get("page_errors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        })
        .filter(|s| !s.is_empty());

    let is_story = story_id.is_some();
    let scenario_id = match story_id {
        Some(sid) => format!("browser_story::{sid}"),
        None => format!("browser::{effective_route_pattern}::{account_id}"),
    };
    let component = match story_id {
        Some(sid) => format!("▶ {}", story_title.unwrap_or(sid)),
        None => resolved_route.clone(),
    };
    let outcome = if is_story {
        if warning {
            format!("E2E Story · {browser_label} ({account_id} · ⚠ Warning)")
        } else {
            format!("E2E Story · {browser_label} ({account_id})")
        }
    } else if warning {
        format!("{browser_label} ({account_id} · ⚠ Warning)")
    } else {
        format!("{browser_label} ({account_id})")
    };

    let trace_data = serde_json::json!({
        "kind": if is_story { "story" } else { "page" },
        "story_id": story_id,
        "route_pattern": effective_route_pattern,
        "resolved_url": resolved_route,
        "warning": warning,
        "browser": browser_label,
        "browser_id": browser_id,
        "url": url,
        "final_url": final_url,
        "status": status,
        "account_id": account_id,
        "layout": val.get("layout").cloned().unwrap_or(serde_json::Value::Null),
        "screenshot_file": val.get("screenshot_file").cloned().unwrap_or(serde_json::Value::Null),
        "screenshot_url": val.get("screenshot_url").cloned().unwrap_or(serde_json::Value::Null),
        "console_logs": val.get("console_logs").cloned().unwrap_or_else(|| serde_json::json!([])),
        "network_requests": val.get("network_requests").cloned().unwrap_or_else(|| serde_json::json!([])),
    });

    yanluo_driver_proto::BranchExecutionResult {
        scenario_id,
        flow_id: story_id.unwrap_or("").to_string(),
        component,
        outcome,
        passed,
        blame: if passed {
            None
        } else {
            Some(yanluo_ir::BlameLayer::BrowserDefect)
        },
        duration_ms,
        observed: yanluo_driver_proto::ObservedUiState {
            route: effective_route_pattern,
            sync_submitting: false,
            final_submitting: false,
            error_text,
            body_text: val
                .get("layout")
                .and_then(|l| l.get("bodyPreview"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            slots: std::collections::BTreeMap::new(),
            called_effects: Vec::new(),
            navigation_events: vec![final_url.clone()],
            uncaught_error,
        },
        checks,
        trace: vec![yanluo_driver_proto::TraceEvent {
            at_ms: duration_ms,
            flow_id: story_id.map(str::to_string),
            phase: "async".to_string(),
            kind: "browser_run".to_string(),
            message: format!("{browser_label} · {final_url} -> HTTP {status} ({duration_ms}ms)"),
            data: Some(trace_data),
        }],
    }
}

pub(super) fn merge_single_browser_result_into_state(
    st: &mut crate::FullCheckResult,
    res: yanluo_driver_proto::BranchExecutionResult,
) {
    let passed = res.passed;
    let delta = DriverVerificationReport {
        driver: "browser-e2e".to_string(),
        passed,
        total_branches: 1,
        passed_branches: usize::from(passed),
        failed_branches: usize::from(!passed),
        results: vec![res],
    };
    st.browser_report = merge_browser_reports(st.browser_report.take(), Some(delta));
    st.coverage = Some(crate::coverage::compute_coverage(
        &st.spec,
        st.logic_report.as_ref(),
        st.api_report.as_ref(),
        st.story_report.as_ref(),
        st.driver_report.as_ref(),
        st.browser_report.as_ref(),
    ));
}

pub(super) fn start_background_verification_targeted(
    shared: &Arc<WorkbenchShared>,
    req: TargetedVerifyRequest,
) -> VerifyJobState {
    let engine_filter = req.engine_filter.clone();
    let only_browser_routes = req.only_browser_routes.clone();
    let only_browser_story_ids = req.only_browser_story_ids.clone();
    let merge_browser_results = req.merge_browser_results;
    let history_label = req.history_label.clone();
    let has_targeted_browser =
        !only_browser_routes.is_empty() || !only_browser_story_ids.is_empty();

    let mut job_guard = lock_or_recover(&shared.verify_job);
    if job_guard.running {
        let mut snap = job_guard.clone();
        if let Some(started) = *lock_or_recover(&shared.verify_started) {
            snap.elapsed_ms = started.elapsed().as_millis() as u64;
        }
        return snap;
    }

    let eff_filter = engine_filter.clone().unwrap_or_else(|| "all".to_string());
    let next_id = job_guard.job_id + 1;
    let initial_totals = {
        let st = read_or_recover(&shared.state);
        let browser_cfg = st
            .config
            .plugins
            .engines
            .iter()
            .find(|e| e.kind == "browser" || e.id == "browser-chromium");
        let browser_enabled = browser_cfg.map(|e| e.enabled).unwrap_or(true);
        let browser_scope = browser_cfg
            .and_then(|e| e.scope.as_deref())
            .unwrap_or("all_pages");
        let browser_include_stories = browser_cfg
            .and_then(|e| e.include_stories)
            .unwrap_or(true);
        let run_core = eff_filter == "yanluo-core" || eff_filter == "all";
        let run_api = eff_filter == "http-api" || eff_filter == "all";
        let run_browser = matches!(
            eff_filter.as_str(),
            "browser" | "browser-e2e" | "browser-chromium"
        ) || (eff_filter == "all" && browser_enabled);
        let logic = if run_core { st.spec.logic_cases.len() } else { 0 };
        let stories = 0;
        let ui = if run_core { st.manifest.scenarios.len() } else { 0 };
        let api = if run_api {
            st.spec.http_contracts.iter().map(|h| h.cases.len()).sum::<usize>()
                + st.spec.api_routes.iter().map(|r| r.methods.len()).sum::<usize>()
        } else {
            0
        };
        let browser = if run_browser {
            if has_targeted_browser {
                only_browser_routes.len() + only_browser_story_ids.len()
            } else {
                let page_cnt = st
                    .spec
                    .pages
                    .iter()
                    .filter(|p| !p.route.contains("[..."))
                    .count();
                let pages_est = if browser_scope == "smoke" {
                    page_cnt.min(10)
                } else {
                    page_cnt
                };
                let stories_est = if browser_include_stories {
                    st.spec
                        .stories
                        .iter()
                        .filter(|s| s.target_kind == "page")
                        .count()
                } else {
                    0
                };
                pages_est + stories_est
            }
        } else {
            0
        };
        (logic, ui, stories, api, browser)
    };

    let mut phases = BTreeMap::new();
    for (name, total) in [
        ("logic", initial_totals.0),
        ("ui", initial_totals.1),
        ("stories", initial_totals.2),
        ("api", initial_totals.3),
        ("browser", initial_totals.4),
    ] {
        phases.insert(
            name.to_string(),
            PhaseProgress {
                done: 0,
                total,
                passed: 0,
                failed: 0,
                status: if total > 0 { "running".into() } else { "done".into() },
            },
        );
    }

    *job_guard = VerifyJobState {
        running: true,
        finished: false,
        job_id: next_id,
        started_at_ms: now_epoch_ms(),
        elapsed_ms: 0,
        phase: "analyze".to_string(),
        done_checks: 0,
        total_checks: initial_totals.0 + initial_totals.1 + initial_totals.2 + initial_totals.3 + initial_totals.4,
        passed_checks: 0,
        failed_checks: 0,
        phases,
        recent_events: Vec::new(),
        partial_story_results: Vec::new(),
        partial_api_results: Vec::new(),
        partial_browser_results: Vec::new(),
        partial_logic_report: None,
        partial_ui_report: None,
        error: None,
    };
    *lock_or_recover(&shared.verify_started) = Some(Instant::now());
    let snap = job_guard.clone();
    drop(job_guard);

    let sh = Arc::clone(shared);
    std::thread::spawn(move || {
        let mut verify_opts = lock_or_recover(&sh.active_opts).clone();
        verify_opts.driver = crate::DriverSelection::All;
        verify_opts.selected_page = None;
        verify_opts.components.clear();
        verify_opts.component_file = None;
        verify_opts.engine_filter = engine_filter.clone();
        verify_opts.live_sessions_json = serialize_live_sessions_headers(&sh);
        verify_opts.only_browser_routes = only_browser_routes.clone();
        verify_opts.only_browser_story_ids = only_browser_story_ids.clone();

        let sh_cb = Arc::clone(&sh);
        let on_progress = move |ev: serde_json::Value| {
            let mut job = lock_or_recover(&sh_cb.verify_job);
            if let Some(started) = *lock_or_recover(&sh_cb.verify_started) {
                job.elapsed_ms = started.elapsed().as_millis() as u64;
            }
            let phase = ev
                .get("phase")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if phase == "analyze" {
                job.phase = if ev.get("status").and_then(|v| v.as_str()) == Some("done") {
                    "running".into()
                } else {
                    "analyze".into()
                };
                if let Some(totals) = ev.get("totals").and_then(|v| v.as_object()) {
                    let mut sum = 0usize;
                    for (k, v) in totals {
                        let t = v.as_u64().unwrap_or(0) as usize;
                        sum += t;
                        if let Some(p) = job.phases.get_mut(k) {
                            p.total = t;
                        }
                    }
                    job.total_checks = sum;
                }
                return;
            }

            if let Some(report_val) = ev.get("report") {
                if let Ok(rep) = serde_json::from_value::<DriverVerificationReport>(report_val.clone()) {
                    if let Some(p) = job.phases.get_mut(&phase) {
                        p.done = rep.total_branches;
                        p.total = rep.total_branches;
                        p.passed = rep.passed_branches;
                        p.failed = rep.failed_branches;
                        p.status = "done".into();
                    }
                    match phase.as_str() {
                        "logic" => job.partial_logic_report = Some(rep),
                        "ui" => job.partial_ui_report = Some(rep),
                        "stories" => job.partial_story_results = rep.results,
                        "api" => job.partial_api_results = rep.results,
                        "browser" => job.partial_browser_results = rep.results,
                        _ => {}
                    }
                }
            } else if let Some(res_val) = ev.get("result") {
                if let Ok(item) = serde_json::from_value::<BranchExecutionResult>(res_val.clone()) {
                    let done = ev.get("done").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let total = ev.get("total").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    if let Some(p) = job.phases.get_mut(&phase) {
                        p.done = done.max(p.done);
                        if total > 0 {
                            p.total = total;
                        }
                        if item.passed {
                            p.passed += 1;
                        } else {
                            p.failed += 1;
                        }
                        p.status = if p.done >= p.total { "done".into() } else { "running".into() };
                    }
                    job.recent_events.push(LiveCheckEvent {
                        phase: phase.clone(),
                        id: item.scenario_id.clone(),
                        label: item.component.clone(),
                        passed: item.passed,
                        duration_ms: item.duration_ms,
                    });
                    if job.recent_events.len() > 24 {
                        let excess = job.recent_events.len() - 24;
                        job.recent_events.drain(0..excess);
                    }
                    match phase.as_str() {
                        "stories" => job.partial_story_results.push(item),
                        "api" => job.partial_api_results.push(item),
                        "browser" => job.partial_browser_results.push(item),
                        _ => {}
                    }
                }
            }

            // Recompute global counters from phases
            job.done_checks = job.phases.values().map(|p| p.done).sum();
            job.total_checks = job.phases.values().map(|p| p.total).sum();
            job.passed_checks = job.phases.values().map(|p| p.passed).sum();
            job.failed_checks = job.phases.values().map(|p| p.failed).sum();
        };

        let res = verify_project_with_progress(
            &sh.project_root,
            &sh.runtime_dir,
            &verify_opts,
            Some(&on_progress),
        );

        let elapsed = lock_or_recover(&sh.verify_started)
            .map(|i| i.elapsed().as_millis() as u64)
            .unwrap_or(0);

        match res {
            Ok(verified) => {
                {
                    let mut st = write_or_recover(&sh.state);
                    let kept_manifest = st.manifest.clone();
                    let kept_env = st.active_env.clone();
                    let prev_driver = st.driver_report.clone();
                    let prev_logic = st.logic_report.clone();
                    let prev_story = st.story_report.clone();
                    let prev_api = st.api_report.clone();
                    let prev_browser = st.browser_report.clone();
                    let is_api_only = engine_filter.as_deref() == Some("http-api");
                    let is_core_only = engine_filter.as_deref() == Some("yanluo-core");
                    let is_browser_only = matches!(
                        engine_filter.as_deref(),
                        Some("browser") | Some("browser-e2e")
                    );
                    *st = verified;
                    st.manifest = kept_manifest;
                    st.manifest.config = Some(st.config.clone());
                    st.active_env = kept_env;
                    if is_api_only {
                        st.driver_report = prev_driver;
                        st.logic_report = prev_logic;
                        st.story_report = prev_story;
                        st.browser_report = prev_browser;
                    } else if is_core_only {
                        st.api_report = prev_api;
                        st.browser_report = prev_browser;
                    } else if is_browser_only {
                        st.driver_report = prev_driver;
                        st.logic_report = prev_logic;
                        st.story_report = prev_story;
                        st.api_report = prev_api;
                        if merge_browser_results {
                            st.browser_report = merge_browser_reports(prev_browser, st.browser_report.take());
                        }
                    } else if merge_browser_results {
                        st.browser_report = merge_browser_reports(prev_browser, st.browser_report.take());
                    }
                    st.coverage = Some(crate::coverage::compute_coverage(
                        &st.spec,
                        st.logic_report.as_ref(),
                        st.api_report.as_ref(),
                        st.story_report.as_ref(),
                        st.driver_report.as_ref(),
                        st.browser_report.as_ref(),
                    ));
                    let eng_lbl = history_label
                        .as_deref()
                        .or(engine_filter.as_deref())
                        .unwrap_or("all");
                    if let Some(hist) = &sh.history {
                        let _ = hist.record_full_run(eng_lbl, elapsed, &st);
                    }
                    let _ = crate::agent_logs::write_run_logs(&sh.project_root, &st, eng_lbl, elapsed);
                }
                let mut job = lock_or_recover(&sh.verify_job);
                job.elapsed_ms = elapsed;
                job.running = false;
                job.finished = true;
                job.phase = "done".into();
                job.done_checks = job.total_checks;
                for p in job.phases.values_mut() {
                    p.status = "done".into();
                    p.done = p.total;
                }
            }
            Err(err) => {
                let mut job = lock_or_recover(&sh.verify_job);
                job.elapsed_ms = elapsed;
                job.running = false;
                job.finished = true;
                job.phase = "error".into();
                job.error = Some(err.to_string());
            }
        }
    });

    snap
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn merges_manual_single_story_run_into_browser_report_and_coverage() {
        let spec = yanluo_ir::ProjectSpec {
            project_name: "demo".into(),
            root_dir: ".".into(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![yanluo_ir::PageRoute {
                route: "/".into(),
                file_path: "main.go".into(),
                component_name: None,
                imported_components: vec![],
                dynamic_imports: vec![],
                dynamic_params: vec![],
                is_async_rsc: false,
                is_client: false,
            }],
            stylesheets: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            env_vars: vec![],
            stories: vec![yanluo_ir::UserStorySpec {
                id: "story_guest_auth".into(),
                title: "Guest sees auth screen".into(),
                feature: "Authentication".into(),
                description: None,
                target_kind: "page".into(),
                target: "/".into(),
                target_file: Some("main.go".into()),
                props_json: None,
                role: Some("guest".into()),
                env_overrides: BTreeMap::new(),
                steps: vec![],
                cleanup: vec![],
                location: yanluo_ir::SourceLocation {
                    file: "main.go".into(),
                    line: 10,
                    col: 1,
                },
            }],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
        };
        let snapshot = yanluo_ir::ContractSnapshot::from_spec(&spec);
        let mut st = crate::FullCheckResult {
            spec,
            model_report: yanluo_model_checker::ModelCheckReport {
                spec_valid: true,
                ui_static_valid: true,
                checked_functions: 0,
                checked_ui_components: 0,
                checked_invariants: 0,
                checked_http_contracts: 0,
                checked_api_routes: 0,
                diagnostics: vec![],
            },
            snapshot,
            snapshot_diff: None,
            manifest: yanluo_driver_proto::BranchManifest {
                project_name: "demo".into(),
                root_dir: ".".into(),
                default_route: "/".into(),
                selected_page: None,
                routes: vec![],
                components: vec![],
                stylesheets: vec![],
                effects: vec![],
                scenarios: vec![],
                stories: vec![],
                logic_cases: vec![],
                api_routes: vec![],
                http_contracts: vec![],
                env_vars: BTreeMap::new(),
                config: None,
                runtime: None,
            },
            config: yanluo_ir::YanluoProjectConfig::default(),
            active_env: BTreeMap::new(),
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

        let single_json = serde_json::json!({
            "passed": true,
            "warning": false,
            "status": 200,
            "duration_ms": 420,
            "account_id": "guest",
            "browser": "Chromium",
            "browser_id": "chromium",
            "url": "http://localhost:8080/",
            "final_url": "http://localhost:8080/",
            "screenshot_url": "/api/browser-screenshot/story_guest_auth.png",
            "checks": [
                { "label": "1. assert", "passed": true, "detail": "visible" }
            ],
            "console_logs": [],
            "network_requests": []
        });

        let branch = single_browser_result_to_branch(
            &single_json,
            Some("story_guest_auth"),
            Some("Guest sees auth screen"),
            "/",
            "/",
            "guest",
            "Chromium",
        );
        merge_single_browser_result_into_state(&mut st, branch);

        let br = st.browser_report.as_ref().expect("browser_report populated");
        assert!(br.passed);
        assert_eq!(br.total_branches, 1);
        assert_eq!(br.passed_branches, 1);
        assert_eq!(br.results[0].scenario_id, "browser_story::story_guest_auth");
        let data = br.results[0].trace[0].data.as_ref().expect("trace data");
        assert_eq!(data["kind"], "story");
        assert_eq!(data["story_id"], "story_guest_auth");
        assert_eq!(br.results[0].checks[0].label, "1. assert");

        // Re-running the same story replaces instead of duplicating
        let branch2 = single_browser_result_to_branch(
            &single_json,
            Some("story_guest_auth"),
            Some("Guest sees auth screen"),
            "/",
            "/",
            "guest",
            "Chromium",
        );
        merge_single_browser_result_into_state(&mut st, branch2);
        assert_eq!(st.browser_report.as_ref().unwrap().results.len(), 1);
    }
}

