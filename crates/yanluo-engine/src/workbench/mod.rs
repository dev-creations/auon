mod auth;
mod http_util;
mod verify;
mod watch;

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;
use tiny_http::{Header, Method, Response, Server};
use yanluo_driver_proto::DriverVerificationReport;

use crate::{
    analyze_and_check_with_options, config_store, driver_runner, manifest, snapshot_store,
    verify_project_with_options, EngineError, FullCheckResult, RunOptions,
};

use auth::{
    is_account_env_ready, live_auth_status_json, perform_live_login,
    serialize_live_sessions_headers, LiveAuthSession,
};
use http_util::{
    add_security_headers, bundle_cache_key, generate_csrf_token, get_or_build_bundle,
    lock_or_recover, manifest_has_bundleable_sandbox_target, now_epoch_ms, read_body_limited,
    read_or_recover, respond_json, respond_text, sanitize_filename_stem, serve_file,
    serve_file_with_frame_policy, try_serve_public_asset, validate_relative_route,
    validate_target_base_url, validate_workbench_request, write_or_recover, MAX_JSON_BODY_BYTES,
};
use verify::{
    apply_refreshed_manifest, build_failed_only_verify_request,
    merge_single_browser_result_into_state, single_browser_result_to_branch,
    start_background_verification_targeted, SingleBrowserBranchTarget, TargetedVerifyRequest,
    VerifyJobState,
};
use watch::{build_watch_state_from_runtime, scan_watched_files, spawn_runtime_watcher_thread, WatchState};
#[derive(Debug, Clone, Serialize)]
struct BrowserLiveJob {
    job_id: String,
    running: bool,
    finished: bool,
    phase: String,
    url: String,
    browser: String,
    started_at_ms: u64,
    elapsed_ms: u64,
    live_frame_url: Option<String>,
    frame_seq: u64,
    pending_count: usize,
    total_requests: usize,
    network_requests: Vec<serde_json::Value>,
    console_logs: Vec<serde_json::Value>,
    result: Option<serde_json::Value>,
    error: Option<String>,
}

struct WorkbenchShared {
    port: u16,
    csrf_token: String,
    project_root: PathBuf,
    runtime_dir: PathBuf,
    wb_dir: PathBuf,
    base_cache_dir: PathBuf,
    state: RwLock<FullCheckResult>,
    active_opts: Mutex<RunOptions>,
    cache_dir: RwLock<PathBuf>,
    bundle_cache: Mutex<HashMap<String, PathBuf>>,
    verify_job: Mutex<VerifyJobState>,
    verify_started: Mutex<Option<Instant>>,
    live_sessions: Mutex<HashMap<String, LiveAuthSession>>,
    account_env_status: RwLock<serde_json::Value>,
    browser_jobs: Mutex<HashMap<String, BrowserLiveJob>>,
    browser_job_seq: AtomicU64,
    config_version: AtomicU64,
    watch: Mutex<WatchState>,
    history: Option<crate::history::HistoryStore>,
}

fn is_multi_browser_configured(cfg: &yanluo_ir::YanluoProjectConfig) -> bool {
    cfg.plugins
        .engines
        .iter()
        .find(|e| e.kind == "browser")
        .map(|e| e.browsers.len() > 1)
        .unwrap_or(false)
}

fn resolve_browser_target_file_path(
    spec: &yanluo_ir::ProjectSpec,
    story_id: Option<&str>,
    route_pattern: &str,
    concrete_route: &str,
    explicit_file_path: Option<&str>,
) -> String {
    if let Some(fp) = explicit_file_path.filter(|s| !s.is_empty()) {
        return fp.to_string();
    }
    if let Some(sid) = story_id {
        if let Some(story) = spec.stories.iter().find(|s| s.id == sid) {
            if let Some(ref tf) = story.target_file {
                if !tf.is_empty() {
                    return tf.clone();
                }
            }
            if let Some(pg) = spec.pages.iter().find(|p| {
                p.route.eq_ignore_ascii_case(&story.target)
                    || p.file_path.eq_ignore_ascii_case(&story.target)
            }) {
                return pg.file_path.clone();
            }
            if !story.target.is_empty() {
                return story.target.clone();
            }
        }
    }
    if let Some(pg) = spec.pages.iter().find(|p| {
        p.file_path.eq_ignore_ascii_case(route_pattern)
            || p.route.eq_ignore_ascii_case(route_pattern)
            || p.route.eq_ignore_ascii_case(concrete_route)
    }) {
        return pg.file_path.clone();
    }
    if !route_pattern.is_empty() {
        route_pattern.to_string()
    } else {
        concrete_route.to_string()
    }
}


pub fn serve_workbench(
    project_root: &Path,
    runtime_dir: &Path,
    port: u16,
) -> Result<(), EngineError> {
    serve_workbench_with_options(project_root, runtime_dir, port, &RunOptions::default())
}

pub fn serve_workbench_with_options(
    project_root: &Path,
    runtime_dir: &Path,
    port: u16,
    opts: &RunOptions,
) -> Result<(), EngineError> {
    let active_opts = opts.clone();
    let base_cache_dir = driver_runner::isolated_cache_dir(project_root);
    let mut initial_state = analyze_and_check_with_options(project_root, &active_opts)?;

    // Hydrate latest persisted verification run from configured project-local SQLite (default: .yanluo/history.sqlite)
    let history = match crate::history::HistoryStore::open_with_storage(project_root, &initial_state.config.storage) {
        Ok(store) => {
            let mut latest_run_ms: i64 = 0;
            if let Ok(Some(latest)) = store.load_latest_reports() {
                latest_run_ms = latest.created_at_ms;
                initial_state.logic_report = latest.logic_report;
                initial_state.api_report = latest.api_report;
                initial_state.story_report = latest.story_report;
                initial_state.driver_report = latest.driver_report;
                initial_state.browser_report = latest.browser_report;
                initial_state.http_report = latest.http_report;
                initial_state.external_report = latest.external_report;
            }
            // Also hydrate manual single-flow / single-page runs performed after the last full run
            if let Ok(singles) = store.load_single_runs_with_meta() {
                let multi_browser = is_multi_browser_configured(&initial_state.config);
                for (target_key, kind, updated_at_ms, val) in singles {
                    if updated_at_ms < latest_run_ms {
                        continue;
                    }
                    if kind != "browser_story" && kind != "browser_page" {
                        continue;
                    }
                    let story_id_owned = if kind == "browser_story" {
                        val.get("story_id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .or_else(|| target_key.strip_prefix("story::").map(|s| s.to_string()))
                    } else {
                        None
                    };
                    let story_title = story_id_owned.as_deref().and_then(|sid| {
                        initial_state
                            .spec
                            .stories
                            .iter()
                            .find(|s| s.id == sid)
                            .map(|s| s.title.clone())
                    });
                    let route_pattern = val
                        .get("route_pattern")
                        .and_then(|v| v.as_str())
                        .or_else(|| val.get("route").and_then(|v| v.as_str()))
                        .unwrap_or_else(|| {
                            if kind == "browser_page" {
                                target_key.as_str()
                            } else {
                                "/"
                            }
                        })
                        .to_string();
                    let concrete_route = val
                        .get("route")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&route_pattern);
                    let explicit_fp = val.get("file_path").and_then(|v| v.as_str());
                    let file_path = resolve_browser_target_file_path(
                        &initial_state.spec,
                        story_id_owned.as_deref(),
                        &route_pattern,
                        concrete_route,
                        explicit_fp,
                    );
                    let branch = single_browser_result_to_branch(
                        &val,
                        &SingleBrowserBranchTarget {
                            story_id: story_id_owned.as_deref(),
                            story_title: story_title.as_deref(),
                            route_pattern: &route_pattern,
                            fallback_route: concrete_route,
                            file_path: Some(&file_path),
                            fallback_account: "guest",
                            fallback_browser: "Chromium",
                            multi_browser,
                        },
                    );
                    merge_single_browser_result_into_state(&mut initial_state, branch);
                }
            }
            initial_state.coverage = Some(crate::coverage::compute_coverage(
                &initial_state.spec,
                initial_state.logic_report.as_ref(),
                initial_state.api_report.as_ref(),
                initial_state.story_report.as_ref(),
                initial_state.driver_report.as_ref(),
                initial_state.browser_report.as_ref(),
            ));
            Some(store)
        }
        Err(_) => None,
    };

    let init_key = bundle_cache_key(&initial_state.manifest);
    let init_out = base_cache_dir.join("wb_bundles").join(&init_key);
    let init_runtime_id = initial_state.spec.runtime.as_ref().map(|r| r.id.as_str());
    let initial_cache_dir =
        if !manifest_has_bundleable_sandbox_target(init_runtime_id, &initial_state.manifest) {
            let _ = std::fs::create_dir_all(&init_out);
            init_out.clone()
        } else {
        match driver_runner::build_deterministic_bundle_in_dir(
            runtime_dir,
            &initial_state.manifest,
            &init_out,
        ) {
            Ok(dir) => dir,
            Err(_) => {
                let _ = std::fs::create_dir_all(&init_out);
                init_out.clone()
            }
        }
    };

    let mut initial_bundle_cache = HashMap::new();
    initial_bundle_cache.insert(init_key, initial_cache_dir.clone());
    let initial_account_status = driver_runner::inspect_account_env_status(
        project_root,
        runtime_dir,
        &initial_state.manifest,
    );

    let initial_watch = build_watch_state_from_runtime(initial_state.spec.runtime.as_ref(), false);
    let csrf_token = generate_csrf_token()?;
    let shared = Arc::new(WorkbenchShared {
        port,
        csrf_token,
        project_root: project_root.to_path_buf(),
        runtime_dir: runtime_dir.to_path_buf(),
        wb_dir: runtime_dir.join("workbench"),
        base_cache_dir,
        state: RwLock::new(initial_state),
        active_opts: Mutex::new(active_opts),
        cache_dir: RwLock::new(initial_cache_dir),
        bundle_cache: Mutex::new(initial_bundle_cache),
        verify_job: Mutex::new(VerifyJobState::default()),
        verify_started: Mutex::new(None),
        live_sessions: Mutex::new(HashMap::new()),
        account_env_status: RwLock::new(initial_account_status),
        browser_jobs: Mutex::new(HashMap::new()),
        browser_job_seq: AtomicU64::new(1),
        config_version: AtomicU64::new(1),
        watch: Mutex::new(initial_watch),
        history,
    });

    spawn_runtime_watcher_thread(Arc::clone(&shared));

    let addr = format!("127.0.0.1:{port}");
    let server = Arc::new(
        Server::http(&addr)
            .map_err(|e| EngineError::Server(format!("Failed to start server on {addr}: {e}")))?,
    );

    println!("Yanluo Workbench running at http://{addr} (non-blocking, 8 workers)");
    println!("Project: {}", project_root.display());
    println!("Press Ctrl+C to stop.");

    let worker_count = 8usize;
    let mut handles = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let srv = Arc::clone(&server);
        let sh = Arc::clone(&shared);
        handles.push(std::thread::spawn(move || {
            for request in srv.incoming_requests() {
                handle_request(request, &sh);
            }
        }));
    }

    for h in handles {
        let _ = h.join();
    }

    Ok(())
}

fn handle_request(request: tiny_http::Request, shared: &Arc<WorkbenchShared>) {
    if let Err((status, msg)) = validate_workbench_request(&request, shared.port, &shared.csrf_token) {
        respond_json(
            request,
            status,
            serde_json::json!({ "error": msg }).to_string(),
        );
        return;
    }

    let url_path = request.url().split('?').next().unwrap_or("/").to_string();
    let method = request.method().clone();

    match (method, url_path.as_str()) {
        (Method::Get, "/") | (Method::Get, "/index.html") => {
            let idx_path = shared.wb_dir.join("index.html");
            match std::fs::read_to_string(&idx_path) {
                Ok(html) => {
                    let v = now_epoch_ms();
                    let csrf_meta = format!(
                        "  <meta name=\"yanluo-csrf\" content=\"{}\" />\n</head>",
                        shared.csrf_token
                    );
                    let stamped = html
                        .replace("/workbench.css\"", &format!("/workbench.css?v={v}\""))
                        .replace("/workbench.js\"", &format!("/workbench.js?v={v}\""))
                        .replacen("</head>", &csrf_meta, 1);
                    let mut resp = Response::from_string(stamped);
                    if let Ok(h) = Header::from_bytes("Content-Type", "text/html; charset=utf-8") {
                        resp.add_header(h);
                    }
                    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
                        resp.add_header(h);
                    }
                    add_security_headers(&mut resp, false);
                    let _ = request.respond(resp);
                }
                Err(_) => serve_file(request, &idx_path, "text/html; charset=utf-8"),
            }
        }
        (Method::Get, "/workbench.css") => {
            serve_file(request, &shared.wb_dir.join("workbench.css"), "text/css; charset=utf-8");
        }
        (Method::Get, "/workbench.js") => {
            serve_file(
                request,
                &shared.wb_dir.join("workbench.js"),
                "application/javascript; charset=utf-8",
            );
        }
        (Method::Get, "/manifest.json") => {
            serve_file(
                request,
                &shared.wb_dir.join("manifest.json"),
                "application/manifest+json; charset=utf-8",
            );
        }
        (Method::Get, "/favicon.svg") => {
            serve_file(request, &shared.wb_dir.join("favicon.svg"), "image/svg+xml");
        }
        (Method::Get, "/favicon.ico") => {
            serve_file(request, &shared.wb_dir.join("favicon.ico"), "image/x-icon");
        }
        (Method::Get, "/apple-touch-icon.png") => {
            serve_file(
                request,
                &shared.wb_dir.join("apple-touch-icon.png"),
                "image/png",
            );
        }
        (Method::Get, "/icon-192.png") => {
            serve_file(request, &shared.wb_dir.join("icon-192.png"), "image/png");
        }
        (Method::Get, "/icon-512.png") => {
            serve_file(request, &shared.wb_dir.join("icon-512.png"), "image/png");
        }
        (Method::Get, "/icon-maskable-512.png") => {
            serve_file(
                request,
                &shared.wb_dir.join("icon-maskable-512.png"),
                "image/png",
            );
        }
        (Method::Get, p) if p.starts_with("/modules/") && p.ends_with(".js") => {
            let rel = p.trim_start_matches("/modules/");
            if rel.is_empty() || rel.contains("..") || rel.contains('\\') || rel.contains('/') {
                respond_text(request, 400, "Invalid module path");
                return;
            }
            serve_file(
                request,
                &shared.wb_dir.join("modules").join(rel),
                "application/javascript; charset=utf-8",
            );
        }
        (Method::Get, "/api/browser/engines") => {
            let info = driver_runner::list_available_browser_engines(&shared.runtime_dir);
            respond_json(request, 200, info.to_string());
        }
        (Method::Get, "/api/logs/latest") => {
            let storage = read_or_recover(&shared.state).config.storage.clone();
            let paths = crate::agent_logs::resolve_log_paths(&shared.project_root, &storage);
            let failures_md = std::fs::read_to_string(&paths.failures_md).ok();
            let last_run_json = std::fs::read_to_string(&paths.last_run_json)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
            let payload = serde_json::json!({
                "storage": storage,
                "logs_dir": paths.logs_dir.display().to_string(),
                "failures_md_path": paths.failures_md.display().to_string(),
                "last_run_json_path": paths.last_run_json.display().to_string(),
                "failures_md": failures_md,
                "last_run": last_run_json,
            });
            respond_json(request, 200, payload.to_string());
        }
        (Method::Get, "/sandbox/frame.html") => {
            serve_file_with_frame_policy(
                request,
                &shared.wb_dir.join("sandbox-frame.html"),
                "text/html; charset=utf-8",
                true,
            );
        }
        (Method::Get, "/sandbox/app.js") => {
            let dir = read_or_recover(&shared.cache_dir).clone();
            serve_file(
                request,
                &dir.join("sandbox-app.js"),
                "application/javascript; charset=utf-8",
            );
        }
        (Method::Get, "/sandbox/app.css") => {
            let dir = read_or_recover(&shared.cache_dir).clone();
            serve_file(request, &dir.join("sandbox-app.css"), "text/css; charset=utf-8");
        }
        (Method::Get, "/api/state") => {
            let body = {
                let st = read_or_recover(&shared.state);
                serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
            };
            respond_json(request, 200, body);
        }
        (Method::Get, "/api/docs/markdown") => {
            let download = request.url().contains("download=1");
            let (project_name, md) = {
                let st = read_or_recover(&shared.state);
                (
                    st.spec.project_name.clone(),
                    crate::docgen::generate_living_markdown(&st),
                )
            };
            let mut resp = Response::from_string(md);
            if let Ok(h) = Header::from_bytes("Content-Type", "text/markdown; charset=utf-8") {
                resp.add_header(h);
            }
            if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
                resp.add_header(h);
            }
            add_security_headers(&mut resp, false);
            if download {
                let safe_name = sanitize_filename_stem(&project_name);
                let filename = format!("{safe_name}-verified-docs.md");
                if let Ok(h) = Header::from_bytes(
                    "Content-Disposition",
                    format!("attachment; filename=\"{filename}\""),
                ) {
                    resp.add_header(h);
                }
            }
            let _ = request.respond(resp);
        }
        (Method::Get, "/api/docs/html") => {
            let download = request.url().contains("download=1");
            let (project_name, html) = {
                let st = read_or_recover(&shared.state);
                (
                    st.spec.project_name.clone(),
                    crate::docgen::generate_living_html(&st),
                )
            };
            let mut resp = Response::from_string(html);
            if let Ok(h) = Header::from_bytes("Content-Type", "text/html; charset=utf-8") {
                resp.add_header(h);
            }
            if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
                resp.add_header(h);
            }
            add_security_headers(&mut resp, false);
            if download {
                let safe_name = sanitize_filename_stem(&project_name);
                let filename = format!("{safe_name}-verified-docs.html");
                if let Ok(h) = Header::from_bytes(
                    "Content-Disposition",
                    format!("attachment; filename=\"{filename}\""),
                ) {
                    resp.add_header(h);
                }
            }
            let _ = request.respond(resp);
        }
        (Method::Get, "/api/verify/status") => {
            let mut job = lock_or_recover(&shared.verify_job).clone();
            if job.running {
                if let Some(started) = *lock_or_recover(&shared.verify_started) {
                    job.elapsed_ms = started.elapsed().as_millis() as u64;
                }
            }
            let final_state = if job.finished && !job.running {
                Some(read_or_recover(&shared.state).clone())
            } else {
                None
            };
            let payload = serde_json::json!({
                "job": job,
                "state": final_state,
            });
            respond_json(request, 200, payload.to_string());
        }
        (Method::Post, "/api/verify/start") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };
            let parsed = serde_json::from_str::<serde_json::Value>(&req_body).ok();
            let mode = parsed
                .as_ref()
                .and_then(|v| v.get("mode").and_then(|s| s.as_str()))
                .unwrap_or("normal");

            if mode == "failed" {
                let target_req = build_failed_only_verify_request(shared);
                match target_req {
                    None => {
                        respond_json(
                            req,
                            200,
                            serde_json::json!({
                                "noop": true,
                                "message": "All checks are already green — no failed checks to re-run."
                            })
                            .to_string(),
                        );
                    }
                    Some(treq) => {
                        let job_snapshot = start_background_verification_targeted(shared, treq);
                        respond_json(
                            req,
                            200,
                            serde_json::json!({ "job": job_snapshot }).to_string(),
                        );
                    }
                }
            } else {
                let engine_filter = parsed
                    .as_ref()
                    .and_then(|v| v.get("engine").and_then(|s| s.as_str()).map(|s| s.to_string()));
                let only_routes: Vec<String> = parsed
                    .as_ref()
                    .and_then(|v| v.get("only_routes").and_then(|a| a.as_array()))
                    .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                let only_stories: Vec<String> = parsed
                    .as_ref()
                    .and_then(|v| v.get("only_stories").and_then(|a| a.as_array()))
                    .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                let merge_browser = !only_routes.is_empty() || !only_stories.is_empty();
                let job_snapshot = start_background_verification_targeted(
                    shared,
                    TargetedVerifyRequest {
                        engine_filter,
                        only_browser_routes: only_routes,
                        only_browser_story_ids: only_stories,
                        merge_browser_results: merge_browser,
                        history_label: None,
                    },
                );
                respond_json(
                    req,
                    200,
                    serde_json::json!({ "job": job_snapshot }).to_string(),
                );
            }
        }
        (Method::Get, "/api/config") => {
            let cfg = read_or_recover(&shared.state).config.clone();
            let available_runtimes: Vec<serde_json::Value> = yanluo_analyzer::runtimes::all_runtime_plugins()
                .into_iter()
                .map(|p| serde_json::json!({ "id": p.id(), "name": p.name() }))
                .collect();
            let payload = serde_json::json!({
                "config": cfg,
                "live_auth": live_auth_status_json(shared),
                "available_runtimes": available_runtimes,
            });
            respond_json(request, 200, payload.to_string());
        }
        (Method::Post, "/api/config") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };
            match serde_json::from_str::<yanluo_ir::YanluoProjectConfig>(&req_body) {
                Ok(new_cfg) => {
                    if let Err(msg) = new_cfg.validate() {
                        respond_json(req, 400, serde_json::json!({ "error": msg }).to_string());
                        return;
                    }
                    if let Err(err) = config_store::save_config(&shared.project_root, &new_cfg) {
                        respond_json(
                            req,
                            500,
                            serde_json::json!({ "error": err.to_string() }).to_string(),
                        );
                        return;
                    }
                    let runtime_changed = {
                        let st = read_or_recover(&shared.state);
                        st.config.plugins.runtime != new_cfg.plugins.runtime
                    };
                    shared.config_version.fetch_add(1, Ordering::Release);
                    lock_or_recover(&shared.bundle_cache).clear();
                    if runtime_changed {
                        let opts = lock_or_recover(&shared.active_opts).clone();
                        if let Ok(refreshed) = analyze_and_check_with_options(&shared.project_root, &opts) {
                            let mut st = write_or_recover(&shared.state);
                            let prev_manifest = st.manifest.clone();
                            let kept_driver = st.driver_report.clone();
                            let kept_logic = st.logic_report.clone();
                            let kept_story = st.story_report.clone();
                            let kept_api = st.api_report.clone();
                            let kept_http = st.http_report.clone();
                            let kept_browser = st.browser_report.clone();
                            let kept_external = st.external_report.clone();
                            *st = refreshed;
                            st.config = new_cfg.clone();
                            apply_refreshed_manifest(&mut st.manifest, &prev_manifest, &opts, &new_cfg);
                            st.manifest.runtime = st.spec.runtime.clone();
                            st.active_env = st.manifest.env_vars.clone();
                            st.driver_report = kept_driver;
                            st.logic_report = kept_logic;
                            st.story_report = kept_story;
                            st.api_report = kept_api;
                            st.http_report = kept_http;
                            st.browser_report = kept_browser;
                            st.external_report = kept_external;
                            st.coverage = Some(crate::coverage::compute_coverage(
                                &st.spec,
                                st.logic_report.as_ref(),
                                st.api_report.as_ref(),
                                st.story_report.as_ref(),
                                st.driver_report.as_ref(),
                                st.browser_report.as_ref(),
                            ));
                        }
                    }
                    let (cur_manifest, cur_spec) = {
                        let mut st = write_or_recover(&shared.state);
                        st.config = new_cfg.clone();
                        st.manifest.config = Some(new_cfg.clone());
                        st.manifest.runtime = st.spec.runtime.clone();
                        (st.manifest.clone(), st.spec.clone())
                    };
                    // Refresh watch configuration & state to match the updated runtime/config
                    {
                        let mut w = lock_or_recover(&shared.watch);
                        let was_enabled = w.enabled;
                        let prev_events = w.events.clone();
                        let prev_count = w.trigger_count;
                        let prev_last = w.last_change_at_ms;
                        *w = build_watch_state_from_runtime(cur_spec.runtime.as_ref(), was_enabled);
                        w.events = prev_events;
                        w.trigger_count = prev_count;
                        w.last_change_at_ms = prev_last;
                        if was_enabled {
                            w.watched_files = scan_watched_files(
                                &shared.project_root,
                                &w.watch_paths,
                                &w.ignore_patterns,
                                &w.extensions,
                            )
                            .len();
                        }
                    }
                    let refreshed_status = driver_runner::inspect_account_env_status(
                        &shared.project_root,
                        &shared.runtime_dir,
                        &cur_manifest,
                    );
                    *write_or_recover(&shared.account_env_status) = refreshed_status;
                    let payload = serde_json::json!({
                        "ok": true,
                        "config": new_cfg,
                        "spec": cur_spec,
                        "live_auth": live_auth_status_json(shared),
                    });
                    respond_json(req, 200, payload.to_string());
                }
                Err(err) => {
                    respond_json(
                        req,
                        400,
                        serde_json::json!({ "error": format!("Invalid yanluo.config.json: {err}") }).to_string(),
                    );
                }
            }
        }
        (Method::Post, "/api/verify-api-route") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };
            let target = serde_json::from_str::<serde_json::Value>(&req_body)
                .ok()
                .and_then(|v| {
                    v.get("file_path")
                        .and_then(|s| s.as_str())
                        .or_else(|| v.get("route").and_then(|s| s.as_str()))
                        .map(|s| s.to_string())
                })
                .unwrap_or_default();
            if target.is_empty() {
                respond_json(req, 400, serde_json::json!({ "error": "Missing file_path or route" }).to_string());
                return;
            }
            let cur_manifest = read_or_recover(&shared.state).manifest.clone();
            let live_sess_str = serialize_live_sessions_headers(shared);
            match driver_runner::verify_single_api_route(
                &shared.project_root,
                &shared.runtime_dir,
                &cur_manifest,
                &target,
                live_sess_str.as_deref(),
            ) {
                Ok(route_report) => {
                    // Merge route results into state.api_report so the status view stays in sync
                    {
                        let mut st = write_or_recover(&shared.state);
                        let mut existing = st.api_report.take().unwrap_or(DriverVerificationReport {
                            driver: route_report.driver.clone(),
                            passed: true,
                            total_branches: 0,
                            passed_branches: 0,
                            failed_branches: 0,
                            results: Vec::new(),
                        });
                        existing.driver = route_report.driver.clone();
                        existing.results.retain(|r| !r.observed.route.eq_ignore_ascii_case(&target));
                        existing.results.extend(route_report.results.clone());
                        existing.total_branches = existing.results.len();
                        existing.passed_branches = existing.results.iter().filter(|r| r.passed).count();
                        existing.failed_branches = existing.total_branches - existing.passed_branches;
                        existing.passed = existing.failed_branches == 0;
                        st.api_report = Some(existing);
                        st.coverage = Some(crate::coverage::compute_coverage(
                            &st.spec,
                            st.logic_report.as_ref(),
                            st.api_report.as_ref(),
                            st.story_report.as_ref(),
                            st.driver_report.as_ref(),
                            st.browser_report.as_ref(),
                        ));
                    }
                    if let Some(hist) = &shared.history {
                        let status = if route_report.passed { "pass" } else { "fail" };
                        if let Ok(v) = serde_json::to_value(&route_report) {
                            let _ = hist.record_single_run(&format!("api::{target}"), "api", status, &v);
                        }
                    }
                    let body = serde_json::json!({
                        "report": route_report,
                        "api_report": read_or_recover(&shared.state).api_report,
                    })
                    .to_string();
                    respond_json(req, 200, body);
                }
                Err(err) => {
                    respond_json(req, 500, serde_json::json!({ "error": err.to_string() }).to_string());
                }
            }
        }
        (Method::Get, "/api/live-auth/status") => {
            respond_json(request, 200, live_auth_status_json(shared).to_string());
        }
        (Method::Post, "/api/live-auth/login") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "ok": false, "error": msg }).to_string());
                    return;
                }
            };
            let (cur_manifest, cur_cfg) = {
                let st = read_or_recover(&shared.state);
                (st.manifest.clone(), st.config.clone())
            };
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req_body) {
                let raw_base_url = parsed
                    .get("base_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("http://localhost:3000");
                if let Err(msg) = validate_target_base_url(raw_base_url, &cur_cfg) {
                    respond_json(req, 400, serde_json::json!({ "ok": false, "error": msg }).to_string());
                    return;
                }
            }
            match perform_live_login(shared, &cur_manifest, &req_body) {
                Ok(resp_val) => respond_json(req, 200, resp_val.to_string()),
                Err(err) => respond_json(req, 500, serde_json::json!({ "ok": false, "error": err.to_string() }).to_string()),
            }
        }
        (Method::Post, "/api/live-auth/logout") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };
            let account_id = serde_json::from_str::<serde_json::Value>(&req_body)
                .ok()
                .and_then(|v| {
                    v.get("account_id")
                        .or_else(|| v.get("role"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                });
            {
                let mut map = lock_or_recover(&shared.live_sessions);
                if let Some(id) = account_id {
                    map.remove(&id);
                } else {
                    map.clear();
                }
            }
            respond_json(req, 200, live_auth_status_json(shared).to_string());
        }
        (Method::Post, "/api/invoke-api") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };
            let (cur_manifest, cur_cfg, runtime_id) = {
                let st = read_or_recover(&shared.state);
                (
                    st.manifest.clone(),
                    st.config.clone(),
                    st.spec.runtime.as_ref().map(|r| r.id.clone()).unwrap_or_default(),
                )
            };

            // Inject stored real Auth-Plugin headers for any configured non-guest account (with automatic .env login!)
            let mut parsed = serde_json::from_str::<serde_json::Value>(&req_body)
                .unwrap_or_else(|_| serde_json::json!({}));
            // Default mode from project config (and force live_http for non-JS runtimes like Go/Phoenix/Python/Laravel)
            let is_non_js_runtime = matches!(
                runtime_id.as_str(),
                "go-http" | "elixir-phoenix" | "python-fastapi-django" | "php-laravel" | "rust-web" | "nodejs"
            );
            let cfg_api_mode = cur_manifest
                .config
                .as_ref()
                .and_then(|c| c.plugins.engines.iter().find(|e| e.kind == "http-api"))
                .and_then(|e| e.mode.clone());
            if parsed.get("mode").and_then(|v| v.as_str()).is_none() || is_non_js_runtime {
                let effective_mode = if is_non_js_runtime {
                    "live_http".to_string()
                } else {
                    cfg_api_mode.unwrap_or_else(|| "in_process".to_string())
                };
                if let Some(obj) = parsed.as_object_mut() {
                    obj.insert("mode".to_string(), serde_json::Value::String(effective_mode));
                }
            }
            if matches!(parsed.get("mode").and_then(|v| v.as_str()), Some("live" | "live_http")) {
                let account_id = parsed
                    .get("account_id")
                    .or_else(|| parsed.get("session"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("guest")
                    .to_string();
                let explicit_cookie = parsed
                    .get("cookie")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let raw_base_url = parsed
                    .get("base_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("http://localhost:3000");
                let base_url = match validate_target_base_url(raw_base_url, &cur_cfg) {
                    Ok(u) => u,
                    Err(msg) => {
                        respond_json(req, 400, serde_json::json!({ "ok": false, "error": msg }).to_string());
                        return;
                    }
                };
                if let Some(route_str) = parsed.get("route").and_then(|v| v.as_str()) {
                    if let Err(msg) = validate_relative_route(route_str) {
                        respond_json(req, 400, serde_json::json!({ "ok": false, "error": msg }).to_string());
                        return;
                    }
                }

                let is_guest = account_id == "guest"
                    || cur_manifest
                        .config
                        .as_ref()
                        .and_then(|c| c.accounts.iter().find(|a| a.id == account_id))
                        .map(|a| a.auth == "none" || a.role == "guest")
                        .unwrap_or(false);

                if !is_guest && explicit_cookie.is_empty() {
                    let mut stored = lock_or_recover(&shared.live_sessions).get(&account_id).cloned();
                    let env_ready = is_account_env_ready(shared, &account_id);
                    if stored.is_none() && env_ready {
                        let login_payload = serde_json::json!({
                            "account_id": account_id,
                            "base_url": base_url,
                            "use_env": true,
                        })
                        .to_string();
                        if let Ok(login_res) = perform_live_login(shared, &cur_manifest, &login_payload) {
                            if login_res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                                stored = lock_or_recover(&shared.live_sessions).get(&account_id).cloned();
                            }
                        }
                    }

                    if let Some(sess) = stored {
                        if let Some(obj) = parsed.as_object_mut() {
                            if !sess.cookie.is_empty() {
                                obj.insert("cookie".to_string(), serde_json::Value::String(sess.cookie));
                            }
                            if !sess.headers.is_empty() {
                                obj.insert("auth_headers".to_string(), serde_json::Value::Object(sess.headers));
                            }
                        }
                    } else {
                        respond_json(
                            req,
                            200,
                            serde_json::json!({
                                "ok": false,
                                "mode": "live",
                                "needs_login": true,
                                "account_id": account_id,
                                "role": account_id,
                                "error": format!("No active live session for account \"{account_id}\" — open Settings → Auth & Accounts to check its .env credentials.")
                            })
                            .to_string(),
                        );
                        return;
                    }
                }
            }

            let final_json = parsed.to_string();
            match driver_runner::invoke_api_route(
                &shared.project_root,
                &shared.runtime_dir,
                &cur_manifest,
                &final_json,
            ) {
                Ok(mut val) => {
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("live_auth".to_string(), live_auth_status_json(shared));
                    }
                    respond_json(req, 200, val.to_string());
                }
                Err(err) => respond_json(req, 500, serde_json::json!({ "error": err.to_string() }).to_string()),
            }
        }
        (Method::Get, p) if p.starts_with("/api/browser-screenshot/") => {
            let file_name = p.trim_start_matches("/api/browser-screenshot/");
            let is_png = file_name.ends_with(".png");
            let is_jpg = file_name.ends_with(".jpg") || file_name.ends_with(".jpeg");
            if file_name.is_empty()
                || file_name.contains("..")
                || file_name.contains('/')
                || file_name.contains('\\')
                || (!is_png && !is_jpg)
            {
                respond_text(request, 400, "Invalid screenshot name");
                return;
            }
            let full = driver_runner::browser_screenshots_dir(&shared.project_root).join(file_name);
            let ct = if is_jpg { "image/jpeg" } else { "image/png" };
            serve_file(request, &full, ct);
        }
        (Method::Get, p) if p.starts_with("/api/browser-trace/") => {
            let file_name = p.trim_start_matches("/api/browser-trace/");
            if file_name.is_empty()
                || file_name.contains("..")
                || file_name.contains('/')
                || file_name.contains('\\')
                || file_name.contains('\0')
                || !file_name.ends_with(".zip")
            {
                respond_text(request, 400, "Invalid trace file name");
                return;
            }
            let full = driver_runner::browser_traces_dir(&shared.project_root).join(file_name);
            serve_file(request, &full, "application/zip");
        }
        (Method::Get, "/api/coverage") => {
            let st = read_or_recover(&shared.state);
            let cov = st.coverage.clone().unwrap_or_else(|| {
                crate::coverage::compute_coverage(
                    &st.spec,
                    st.logic_report.as_ref(),
                    st.api_report.as_ref(),
                    st.story_report.as_ref(),
                    st.driver_report.as_ref(),
                    st.browser_report.as_ref(),
                )
            });
            let body = serde_json::to_string(&cov).unwrap_or_else(|_| "{}".to_string());
            respond_json(request, 200, body);
        }
        (Method::Get, "/api/watch/status") => {
            let snap = lock_or_recover(&shared.watch).clone();
            let body = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
            respond_json(request, 200, body);
        }
        (Method::Post, "/api/watch/toggle") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };
            let parsed = serde_json::from_str::<serde_json::Value>(&req_body)
                .unwrap_or_else(|_| serde_json::json!({}));
            let rt_opt = read_or_recover(&shared.state).spec.runtime.clone();
            let snap = {
                let mut w = lock_or_recover(&shared.watch);
                let next_enabled = parsed
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(!w.enabled);
                let prev_events = w.events.clone();
                let prev_count = w.trigger_count;
                let prev_last = w.last_change_at_ms;
                *w = build_watch_state_from_runtime(rt_opt.as_ref(), next_enabled);
                w.events = prev_events;
                w.trigger_count = prev_count;
                w.last_change_at_ms = prev_last;
                if next_enabled {
                    w.watched_files = scan_watched_files(
                        &shared.project_root,
                        &w.watch_paths,
                        &w.ignore_patterns,
                        &w.extensions,
                    )
                    .len();
                }
                w.clone()
            };
            let body = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
            respond_json(req, 200, body);
        }
        (Method::Get, "/api/history") => {
            if let Some(hist) = &shared.history {
                match hist.list_runs(30) {
                    Ok(ov) => {
                        let body = serde_json::to_string(&ov).unwrap_or_else(|_| "{}".to_string());
                        respond_json(request, 200, body);
                    }
                    Err(err) => respond_json(
                        request,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    ),
                }
            } else {
                respond_json(
                    request,
                    200,
                    serde_json::json!({
                        "db_path": "",
                        "gitignored": false,
                        "total_runs": 0,
                        "runs": [],
                        "regressions": [],
                        "fixed": [],
                        "flaky": [],
                        "single_runs": {}
                    })
                    .to_string(),
                );
            }
        }
        (Method::Get, p) if p.starts_with("/api/history/") => {
            let id_str = p.trim_start_matches("/api/history/");
            if let (Some(hist), Ok(run_id)) = (&shared.history, id_str.parse::<i64>()) {
                match hist.load_run_by_id(run_id) {
                    Ok(Some(detail)) => {
                        let body = serde_json::to_string(&detail).unwrap_or_else(|_| "{}".to_string());
                        respond_json(request, 200, body);
                    }
                    Ok(None) => respond_json(request, 404, serde_json::json!({ "error": "Run not found" }).to_string()),
                    Err(err) => respond_json(request, 500, serde_json::json!({ "error": err.to_string() }).to_string()),
                }
            } else {
                respond_json(request, 400, serde_json::json!({ "error": "Invalid run ID" }).to_string());
            }
        }
        (Method::Post, "/api/history/clear") => {
            if let Some(hist) = &shared.history {
                let _ = hist.clear_all();
            }
            respond_json(request, 200, serde_json::json!({ "ok": true }).to_string());
        }
        (Method::Get, "/api/browser/discovered-routes") => {
            let fp = driver_runner::isolated_cache_dir(&shared.project_root)
                .join("browser_run")
                .join("discovered-routes.json");
            let map_val = std::fs::read_to_string(&fp)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            respond_json(request, 200, serde_json::json!({ "routes": map_val }).to_string());
        }
        (Method::Get, "/api/browser/run/status") => {
            let full_url = request.url().to_string();
            let job_id = full_url
                .split_once('?')
                .and_then(|(_, qs)| {
                    qs.split('&')
                        .find_map(|kv| kv.strip_prefix("id="))
                        .map(|s| s.to_string())
                })
                .unwrap_or_default();
            let job_opt = {
                let mut jobs = lock_or_recover(&shared.browser_jobs);
                if let Some(j) = jobs.get_mut(&job_id) {
                    if j.running {
                        j.elapsed_ms = now_epoch_ms().saturating_sub(j.started_at_ms);
                    }
                    Some(j.clone())
                } else {
                    None
                }
            };
            match job_opt {
                Some(j) => respond_json(
                    request,
                    200,
                    serde_json::json!({
                        "ok": true,
                        "job": j,
                        "live_auth": live_auth_status_json(shared),
                    })
                    .to_string(),
                ),
                None => respond_json(
                    request,
                    404,
                    serde_json::json!({ "ok": false, "error": "Browser job not found" }).to_string(),
                ),
            }
        }
        (Method::Post, "/api/browser/run/start") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "ok": false, "error": msg }).to_string());
                    return;
                }
            };
            let (cur_manifest, cur_cfg) = {
                let st = read_or_recover(&shared.state);
                (st.manifest.clone(), st.config.clone())
            };

            let mut parsed = serde_json::from_str::<serde_json::Value>(&req_body)
                .unwrap_or_else(|_| serde_json::json!({}));

            let account_id = parsed
                .get("account_id")
                .and_then(|v| v.as_str())
                .unwrap_or("guest")
                .to_string();
            let raw_base_url = parsed
                .get("base_url")
                .and_then(|v| v.as_str())
                .unwrap_or("http://localhost:3000");
            let base_url = match validate_target_base_url(raw_base_url, &cur_cfg) {
                Ok(u) => u,
                Err(msg) => {
                    respond_json(req, 400, serde_json::json!({ "ok": false, "error": msg }).to_string());
                    return;
                }
            };
            let req_route = parsed
                .get("route")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    parsed
                        .get("route_pattern")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| s.starts_with('/'))
                })
                .unwrap_or("/")
                .to_string();
            if let Err(msg) = validate_relative_route(&req_route) {
                respond_json(req, 400, serde_json::json!({ "ok": false, "error": msg }).to_string());
                return;
            }

            let is_guest = account_id == "guest"
                || cur_manifest
                    .config
                    .as_ref()
                    .and_then(|c| c.accounts.iter().find(|a| a.id == account_id))
                    .map(|a| a.auth == "none" || a.role == "guest")
                    .unwrap_or(false);

            if !is_guest {
                let mut stored = lock_or_recover(&shared.live_sessions).get(&account_id).cloned();
                let env_ready = is_account_env_ready(shared, &account_id);
                if stored.is_none() && env_ready {
                    let login_payload = serde_json::json!({
                        "account_id": account_id,
                        "base_url": base_url,
                        "use_env": true,
                    })
                    .to_string();
                    if let Ok(login_res) = perform_live_login(shared, &cur_manifest, &login_payload) {
                        if login_res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                            stored = lock_or_recover(&shared.live_sessions).get(&account_id).cloned();
                        }
                    }
                }
                if let Some(sess) = stored {
                    if let Some(obj) = parsed.as_object_mut() {
                        if !sess.cookie.is_empty() {
                            obj.insert("cookie".to_string(), serde_json::Value::String(sess.cookie));
                        }
                        if !sess.headers.is_empty() {
                            obj.insert("auth_headers".to_string(), serde_json::Value::Object(sess.headers));
                        }
                    }
                } else {
                    respond_json(
                        req,
                        200,
                        serde_json::json!({
                            "ok": false,
                            "needs_login": true,
                            "account_id": account_id,
                            "error": format!("No active live session for account \"{account_id}\" — open \"Settings → Auth & Accounts\" to sign in or check its .env variables.")
                        })
                        .to_string(),
                    );
                    return;
                }
            }

            let req_browser_lbl = match parsed
                .get("browser")
                .and_then(|v| v.as_str())
                .unwrap_or("chromium")
                .to_lowercase()
                .as_str()
            {
                "firefox" => "Firefox",
                "webkit" | "safari" => "WebKit (Safari)",
                _ => "Chromium",
            };
            let started_ms = now_epoch_ms();
            let job_seq = shared.browser_job_seq.fetch_add(1, Ordering::Relaxed);
            let job_id = format!("br_{started_ms}_{job_seq}");
            let initial_job = BrowserLiveJob {
                job_id: job_id.clone(),
                running: true,
                finished: false,
                phase: format!("Starting {req_browser_lbl} for {req_route}…"),
                url: format!("{}{}", base_url.trim_end_matches('/'), req_route),
                browser: req_browser_lbl.to_string(),
                started_at_ms: started_ms,
                elapsed_ms: 0,
                live_frame_url: None,
                frame_seq: 0,
                pending_count: 0,
                total_requests: 0,
                network_requests: Vec::new(),
                console_logs: Vec::new(),
                result: None,
                error: None,
            };
            {
                let mut jobs = lock_or_recover(&shared.browser_jobs);
                // Keep map bounded
                if jobs.len() > 24 {
                    jobs.retain(|_, v| v.running);
                }
                jobs.insert(job_id.clone(), initial_job.clone());
            }

            // Also support legacy `{ story: { id, ... } }` payload by hoisting `story_id`
            if parsed.get("story_id").and_then(|v| v.as_str()).is_none() {
                if let Some(sid) = parsed
                    .get("story")
                    .and_then(|s| s.get("id"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                {
                    if let Some(obj) = parsed.as_object_mut() {
                        obj.insert("story_id".to_string(), serde_json::Value::String(sid));
                    }
                }
            }
            let story_id_bg = parsed
                .get("story_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let story_title_bg = story_id_bg.as_deref().and_then(|sid| {
                let st = read_or_recover(&shared.state);
                st.spec
                    .stories
                    .iter()
                    .find(|s| s.id == sid)
                    .map(|s| s.title.clone())
            });
            let route_pattern_bg = parsed
                .get("route_pattern")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| req_route.clone());
            let explicit_fp_bg = parsed
                .get("file_path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let (file_path_bg, multi_browser_bg) = {
                let st = read_or_recover(&shared.state);
                (
                    resolve_browser_target_file_path(
                        &st.spec,
                        story_id_bg.as_deref(),
                        &route_pattern_bg,
                        &req_route,
                        explicit_fp_bg.as_deref(),
                    ),
                    is_multi_browser_configured(&st.config),
                )
            };
            if let Some(obj) = parsed.as_object_mut() {
                obj.insert(
                    "base_url".to_string(),
                    serde_json::Value::String(base_url.clone()),
                );
            }
            let target_key_bg = parsed
                .get("target_key")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| story_id_bg.as_ref().map(|s| format!("story::{s}")))
                .unwrap_or_else(|| route_pattern_bg.clone());
            let single_kind_bg = if story_id_bg.is_some() {
                "browser_story".to_string()
            } else {
                "browser_page".to_string()
            };
            let account_id_bg = account_id.clone();
            let req_route_bg = req_route.clone();
            let req_browser_bg = req_browser_lbl.to_string();
            let final_json = parsed.to_string();
            let shared_bg = Arc::clone(shared);
            let job_id_bg = job_id.clone();
            std::thread::spawn(move || {
                let on_live = |ev: serde_json::Value| {
                    let mut jobs = lock_or_recover(&shared_bg.browser_jobs);
                    if let Some(j) = jobs.get_mut(&job_id_bg) {
                        if let Some(p) = ev.get("phase").and_then(|v| v.as_str()) {
                            j.phase = p.to_string();
                        }
                        if let Some(u) = ev.get("url").and_then(|v| v.as_str()) {
                            j.url = u.to_string();
                        }
                        if let Some(b) = ev.get("browser").and_then(|v| v.as_str()) {
                            j.browser = b.to_string();
                        }
                        if let Some(ms) = ev.get("elapsed_ms").and_then(|v| v.as_u64()) {
                            j.elapsed_ms = ms;
                        }
                        if let Some(f) = ev.get("live_frame_url").and_then(|v| v.as_str()) {
                            j.live_frame_url = Some(f.to_string());
                        }
                        if let Some(seq) = ev.get("frame_seq").and_then(|v| v.as_u64()) {
                            j.frame_seq = seq;
                        }
                        if let Some(pc) = ev.get("pending_count").and_then(|v| v.as_u64()) {
                            j.pending_count = pc as usize;
                        }
                        if let Some(tr) = ev.get("total_requests").and_then(|v| v.as_u64()) {
                            j.total_requests = tr as usize;
                        }
                        if let Some(arr) = ev.get("network_requests").and_then(|v| v.as_array()) {
                            j.network_requests = arr.clone();
                        }
                        if let Some(arr) = ev.get("console_logs").and_then(|v| v.as_array()) {
                            j.console_logs = arr.clone();
                        }
                    }
                };

                let res = driver_runner::run_single_browser_check_streaming(
                    &shared_bg.project_root,
                    &shared_bg.runtime_dir,
                    &cur_manifest,
                    &final_json,
                    Some(&job_id_bg),
                    Some(&on_live),
                );
                // Merge into shared.state & SQLite BEFORE marking job.running = false
                // so the UI's immediate refreshAllData() always reads the updated browser_report!
                let prepared_ok = match res {
                    Ok(mut val) => {
                        if let Some(obj) = val.as_object_mut() {
                            if let Some(ref sid) = story_id_bg {
                                obj.entry("story_id".to_string())
                                    .or_insert_with(|| serde_json::Value::String(sid.clone()));
                            }
                            obj.entry("route_pattern".to_string())
                                .or_insert_with(|| serde_json::Value::String(route_pattern_bg.clone()));
                            obj.entry("file_path".to_string())
                                .or_insert_with(|| serde_json::Value::String(file_path_bg.clone()));
                        }
                        let branch = single_browser_result_to_branch(
                            &val,
                            &SingleBrowserBranchTarget {
                                story_id: story_id_bg.as_deref(),
                                story_title: story_title_bg.as_deref(),
                                route_pattern: &route_pattern_bg,
                                fallback_route: &req_route_bg,
                                file_path: Some(&file_path_bg),
                                fallback_account: &account_id_bg,
                                fallback_browser: &req_browser_bg,
                                multi_browser: multi_browser_bg,
                            },
                        );
                        if let Some(hist) = &shared_bg.history {
                            let passed = val.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
                            let warn = val.get("warning").and_then(|v| v.as_bool()).unwrap_or(false);
                            let status = if !passed { "fail" } else if warn { "warn" } else { "pass" };
                            let _ = hist.record_single_run(&target_key_bg, &single_kind_bg, status, &val);
                        }
                        {
                            let mut st = write_or_recover(&shared_bg.state);
                            merge_single_browser_result_into_state(&mut st, branch);
                        }
                        Ok(val)
                    }
                    Err(err) => Err(err),
                };

                let mut jobs = lock_or_recover(&shared_bg.browser_jobs);
                if let Some(j) = jobs.get_mut(&job_id_bg) {
                    j.running = false;
                    j.finished = true;
                    j.elapsed_ms = now_epoch_ms().saturating_sub(j.started_at_ms);
                    match prepared_ok {
                        Ok(val) => {
                            j.phase = "Completed".to_string();
                            j.result = Some(val);
                        }
                        Err(err) => {
                            j.phase = "Error".to_string();
                            j.error = Some(err.to_string());
                        }
                    }
                }
            });

            respond_json(
                req,
                200,
                serde_json::json!({
                    "ok": true,
                    "job_id": job_id,
                    "job": initial_job,
                    "live_auth": live_auth_status_json(shared),
                })
                .to_string(),
            );
        }
        (Method::Post, "/api/browser/run") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "ok": false, "error": msg }).to_string());
                    return;
                }
            };
            let (cur_manifest, cur_cfg) = {
                let st = read_or_recover(&shared.state);
                (st.manifest.clone(), st.config.clone())
            };

            let mut parsed = serde_json::from_str::<serde_json::Value>(&req_body)
                .unwrap_or_else(|_| serde_json::json!({}));

            let account_id = parsed
                .get("account_id")
                .and_then(|v| v.as_str())
                .unwrap_or("guest")
                .to_string();
            let raw_base_url = parsed
                .get("base_url")
                .and_then(|v| v.as_str())
                .unwrap_or("http://localhost:3000");
            let base_url = match validate_target_base_url(raw_base_url, &cur_cfg) {
                Ok(u) => u,
                Err(msg) => {
                    respond_json(req, 400, serde_json::json!({ "ok": false, "error": msg }).to_string());
                    return;
                }
            };
            if let Some(route_str) = parsed.get("route").and_then(|v| v.as_str()) {
                if let Err(msg) = validate_relative_route(route_str) {
                    respond_json(req, 400, serde_json::json!({ "ok": false, "error": msg }).to_string());
                    return;
                }
            }

            let is_guest = account_id == "guest"
                || cur_manifest
                    .config
                    .as_ref()
                    .and_then(|c| c.accounts.iter().find(|a| a.id == account_id))
                    .map(|a| a.auth == "none" || a.role == "guest")
                    .unwrap_or(false);

            if !is_guest {
                let mut stored = lock_or_recover(&shared.live_sessions).get(&account_id).cloned();
                let env_ready = is_account_env_ready(shared, &account_id);
                if stored.is_none() && env_ready {
                    let login_payload = serde_json::json!({
                        "account_id": account_id,
                        "base_url": base_url,
                        "use_env": true,
                    })
                    .to_string();
                    if let Ok(login_res) = perform_live_login(shared, &cur_manifest, &login_payload) {
                        if login_res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                            stored = lock_or_recover(&shared.live_sessions).get(&account_id).cloned();
                        }
                    }
                }
                if let Some(sess) = stored {
                    if let Some(obj) = parsed.as_object_mut() {
                        if !sess.cookie.is_empty() {
                            obj.insert("cookie".to_string(), serde_json::Value::String(sess.cookie));
                        }
                        if !sess.headers.is_empty() {
                            obj.insert("auth_headers".to_string(), serde_json::Value::Object(sess.headers));
                        }
                    }
                } else {
                    respond_json(
                        req,
                        200,
                        serde_json::json!({
                            "ok": false,
                            "needs_login": true,
                            "account_id": account_id,
                            "error": format!("No active live session for account \"{account_id}\" — open \"Settings → Auth & Accounts\" to sign in or check its .env variables.")
                        })
                        .to_string(),
                    );
                    return;
                }
            }

            if parsed.get("story_id").and_then(|v| v.as_str()).is_none() {
                if let Some(sid) = parsed
                    .get("story")
                    .and_then(|s| s.get("id"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                {
                    if let Some(obj) = parsed.as_object_mut() {
                        obj.insert("story_id".to_string(), serde_json::Value::String(sid));
                    }
                }
            }
            let sync_story_id = parsed
                .get("story_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let sync_route = parsed
                .get("route")
                .and_then(|v| v.as_str())
                .unwrap_or("/")
                .to_string();
            let sync_route_pattern = parsed
                .get("route_pattern")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&sync_route)
                .to_string();
            let sync_explicit_fp = parsed
                .get("file_path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            if let Some(obj) = parsed.as_object_mut() {
                obj.insert(
                    "base_url".to_string(),
                    serde_json::Value::String(base_url.clone()),
                );
            }
            let final_json = parsed.to_string();
            match driver_runner::run_single_browser_check(
                &shared.project_root,
                &shared.runtime_dir,
                &cur_manifest,
                &final_json,
            ) {
                Ok(mut val) => {
                    let (story_title, sync_file_path, sync_multi_browser) = {
                        let st = read_or_recover(&shared.state);
                        let title = sync_story_id.as_deref().and_then(|sid| {
                            st.spec.stories.iter().find(|s| s.id == sid).map(|s| s.title.clone())
                        });
                        let fp = resolve_browser_target_file_path(
                            &st.spec,
                            sync_story_id.as_deref(),
                            &sync_route_pattern,
                            &sync_route,
                            sync_explicit_fp.as_deref(),
                        );
                        (title, fp, is_multi_browser_configured(&st.config))
                    };
                    if let Some(obj) = val.as_object_mut() {
                        if let Some(ref sid) = sync_story_id {
                            obj.entry("story_id".to_string())
                                .or_insert_with(|| serde_json::Value::String(sid.clone()));
                        }
                        obj.entry("route_pattern".to_string())
                            .or_insert_with(|| serde_json::Value::String(sync_route_pattern.clone()));
                        obj.entry("file_path".to_string())
                            .or_insert_with(|| serde_json::Value::String(sync_file_path.clone()));
                    }
                    let branch = single_browser_result_to_branch(
                        &val,
                        &SingleBrowserBranchTarget {
                            story_id: sync_story_id.as_deref(),
                            story_title: story_title.as_deref(),
                            route_pattern: &sync_route_pattern,
                            fallback_route: &sync_route,
                            file_path: Some(&sync_file_path),
                            fallback_account: &account_id,
                            fallback_browser: "Chromium",
                            multi_browser: sync_multi_browser,
                        },
                    );
                    if let Some(hist) = &shared.history {
                        let passed = val.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
                        let warn = val.get("warning").and_then(|v| v.as_bool()).unwrap_or(false);
                        let status = if !passed { "fail" } else if warn { "warn" } else { "pass" };
                        let tkey = sync_story_id
                            .as_ref()
                            .map(|s| format!("story::{s}"))
                            .unwrap_or_else(|| sync_route_pattern.clone());
                        let skind = if sync_story_id.is_some() {
                            "browser_story"
                        } else {
                            "browser_page"
                        };
                        let _ = hist.record_single_run(&tkey, skind, status, &val);
                    }
                    {
                        let mut st = write_or_recover(&shared.state);
                        merge_single_browser_result_into_state(&mut st, branch);
                    }
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("live_auth".to_string(), live_auth_status_json(shared));
                    }
                    respond_json(req, 200, val.to_string());
                }
                Err(err) => respond_json(
                    req,
                    500,
                    serde_json::json!({ "ok": false, "error": err.to_string() }).to_string(),
                ),
            }
        }
        (Method::Post, "/api/reanalyze") => {
            lock_or_recover(&shared.bundle_cache).clear();
            let opts = lock_or_recover(&shared.active_opts).clone();
            match analyze_and_check_with_options(&shared.project_root, &opts) {
                Ok(new_state) => {
                    let rt_id = new_state.spec.runtime.as_ref().map(|r| r.id.as_str());
                    let new_cache = match get_or_build_bundle(shared, &new_state.manifest, rt_id) {
                        Ok(dir) => dir,
                        Err(_) if !http_util::is_js_ts_sandbox_runtime(rt_id) => {
                            let key = bundle_cache_key(&new_state.manifest);
                            let fallback = shared.base_cache_dir.join("wb_bundles").join(&key);
                            let _ = std::fs::create_dir_all(&fallback);
                            fallback
                        }
                        Err(err) => {
                            respond_json(
                                request,
                                500,
                                serde_json::json!({ "error": err.to_string() }).to_string(),
                            );
                            return;
                        }
                    };
                    let body = {
                        let mut st = write_or_recover(&shared.state);
                        let kept_driver = st.driver_report.clone();
                        let kept_logic = st.logic_report.clone();
                        let kept_story = st.story_report.clone();
                        let kept_api = st.api_report.clone();
                        let kept_http = st.http_report.clone();
                        let kept_browser = st.browser_report.clone();
                        let kept_external = st.external_report.clone();
                        *st = new_state;
                        st.driver_report = kept_driver;
                        st.logic_report = kept_logic;
                        st.story_report = kept_story;
                        st.api_report = kept_api;
                        st.http_report = kept_http;
                        st.browser_report = kept_browser;
                        st.external_report = kept_external;
                        st.coverage = Some(crate::coverage::compute_coverage(
                            &st.spec,
                            st.logic_report.as_ref(),
                            st.api_report.as_ref(),
                            st.story_report.as_ref(),
                            st.driver_report.as_ref(),
                            st.browser_report.as_ref(),
                        ));
                        serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
                    };
                    *write_or_recover(&shared.cache_dir) = new_cache;
                    respond_json(request, 200, body);
                }
                Err(err) => {
                    respond_json(
                        request,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    );
                }
            }
        }
        (Method::Post, "/api/select-component") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };

            let (next_opts, next_manifest, runtime_id) = {
                let mut opts = lock_or_recover(&shared.active_opts).clone();
                opts.selected_page = None;
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req_body) {
                    if let Some(comp) = parsed.get("component").and_then(|v| v.as_str()) {
                        opts.components = if comp.is_empty() {
                            Vec::new()
                        } else {
                            vec![comp.to_string()]
                        };
                    }
                    opts.component_file = parsed
                        .get("file_path")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string());
                    if opts.components.is_empty() && opts.component_file.is_none() {
                        opts.component_file = None;
                    }
                }
                let st = read_or_recover(&shared.state);
                let rt = st.spec.runtime.as_ref().map(|r| r.id.clone());
                let mut m = manifest::build_manifest_with_options(
                    &st.spec,
                    &opts.components,
                    opts.component_file.as_deref(),
                    opts.selected_page.as_deref(),
                    &opts.env_overrides,
                );
                m.config = Some(st.config.clone());
                (opts, m, rt)
            };

            match get_or_build_bundle(shared, &next_manifest, runtime_id.as_deref()) {
                Ok(new_cache) => {
                    *lock_or_recover(&shared.active_opts) = next_opts;
                    *write_or_recover(&shared.cache_dir) = new_cache;
                    let body = {
                        let mut st = write_or_recover(&shared.state);
                        let mut next_manifest = next_manifest;
                        next_manifest.config = Some(st.config.clone());
                        st.active_env = next_manifest.env_vars.clone();
                        st.manifest = next_manifest;
                        serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
                    };
                    respond_json(req, 200, body);
                }
                Err(err) => {
                    respond_json(
                        req,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    );
                }
            }
        }
        (Method::Post, "/api/select-page") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };

            let (next_opts, next_manifest, runtime_id) = {
                let mut opts = lock_or_recover(&shared.active_opts).clone();
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req_body) {
                    let target = parsed
                        .get("file_path")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            parsed
                                .get("route")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty())
                        });
                    opts.selected_page = target.map(|s| s.to_string());
                    opts.components.clear();
                    opts.component_file = None;
                }
                let st = read_or_recover(&shared.state);
                let rt = st.spec.runtime.as_ref().map(|r| r.id.clone());
                let mut m = manifest::build_manifest_with_options(
                    &st.spec,
                    &opts.components,
                    opts.component_file.as_deref(),
                    opts.selected_page.as_deref(),
                    &opts.env_overrides,
                );
                m.config = Some(st.config.clone());
                (opts, m, rt)
            };

            match get_or_build_bundle(shared, &next_manifest, runtime_id.as_deref()) {
                Ok(new_cache) => {
                    *lock_or_recover(&shared.active_opts) = next_opts;
                    *write_or_recover(&shared.cache_dir) = new_cache;
                    let body = {
                        let mut st = write_or_recover(&shared.state);
                        let mut next_manifest = next_manifest;
                        next_manifest.config = Some(st.config.clone());
                        st.active_env = next_manifest.env_vars.clone();
                        st.manifest = next_manifest;
                        serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
                    };
                    respond_json(req, 200, body);
                }
                Err(err) => {
                    respond_json(
                        req,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    );
                }
            }
        }
        (Method::Post, "/api/select-story") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };
            let story_id = serde_json::from_str::<serde_json::Value>(&req_body)
                .ok()
                .and_then(|v| {
                    v.get("story_id")
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                });

            let found_story = {
                let st = read_or_recover(&shared.state);
                story_id
                    .as_deref()
                    .and_then(|id| st.spec.stories.iter().find(|s| s.id == id).cloned())
            };
            let Some(story) = found_story else {
                respond_json(
                    req,
                    404,
                    serde_json::json!({ "error": "User story not found" }).to_string(),
                );
                return;
            };

            let (next_opts, next_manifest, runtime_id) = {
                let mut opts = lock_or_recover(&shared.active_opts).clone();
                opts.env_overrides = story.env_overrides.clone();
                if story.target_kind == "page" {
                    opts.selected_page = Some(
                        story
                            .target_file
                            .clone()
                            .unwrap_or_else(|| story.target.clone()),
                    );
                    opts.components.clear();
                    opts.component_file = None;
                } else {
                    opts.selected_page = None;
                    opts.components = vec![story.target.clone()];
                    opts.component_file = story.target_file.clone();
                }

                let st = read_or_recover(&shared.state);
                let rt = st.spec.runtime.as_ref().map(|r| r.id.clone());
                let mut m = manifest::build_manifest_with_options(
                    &st.spec,
                    &opts.components,
                    opts.component_file.as_deref(),
                    opts.selected_page.as_deref(),
                    &opts.env_overrides,
                );
                if let Some(raw_props) = &story.props_json {
                    if let Ok(serde_json::Value::Object(map)) =
                        serde_json::from_str::<serde_json::Value>(raw_props)
                    {
                        if let Some(first_comp) = m.components.first_mut() {
                            for (k, v) in map {
                                first_comp.props.insert(k, v);
                            }
                        }
                    }
                }
                m.config = Some(st.config.clone());
                (opts, m, rt)
            };

            match get_or_build_bundle(shared, &next_manifest, runtime_id.as_deref()) {
                Ok(new_cache) => {
                    *lock_or_recover(&shared.active_opts) = next_opts;
                    *write_or_recover(&shared.cache_dir) = new_cache;
                    let body = {
                        let mut st = write_or_recover(&shared.state);
                        let mut next_manifest = next_manifest;
                        next_manifest.config = Some(st.config.clone());
                        st.active_env = next_manifest.env_vars.clone();
                        st.manifest = next_manifest;
                        serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
                    };
                    respond_json(req, 200, body);
                }
                Err(err) => {
                    respond_json(
                        req,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    );
                }
            }
        }
        (Method::Post, "/api/env") => {
            let mut req = request;
            let req_body = match read_body_limited(&mut req, MAX_JSON_BODY_BYTES) {
                Ok(b) => b,
                Err((status, msg)) => {
                    respond_json(req, status, serde_json::json!({ "error": msg }).to_string());
                    return;
                }
            };

            let (next_opts, next_manifest, runtime_id) = {
                let mut opts = lock_or_recover(&shared.active_opts).clone();
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req_body) {
                    if parsed.get("reset").and_then(|v| v.as_bool()) == Some(true) {
                        opts.env_overrides.clear();
                    }
                    if let Some(obj) = parsed.get("env").and_then(|v| v.as_object()) {
                        opts.env_overrides.clear();
                        for (k, v) in obj {
                            if !k.trim().is_empty() {
                                let val = match v {
                                    serde_json::Value::String(s) => s.clone(),
                                    serde_json::Value::Bool(b) => b.to_string(),
                                    serde_json::Value::Number(n) => n.to_string(),
                                    _ => continue,
                                };
                                opts.env_overrides.insert(k.trim().to_string(), val);
                            }
                        }
                    }
                    if let Some(obj) = parsed.get("set").and_then(|v| v.as_object()) {
                        for (k, v) in obj {
                            if !k.trim().is_empty() {
                                let val = match v {
                                    serde_json::Value::String(s) => s.clone(),
                                    serde_json::Value::Bool(b) => b.to_string(),
                                    serde_json::Value::Number(n) => n.to_string(),
                                    _ => continue,
                                };
                                opts.env_overrides.insert(k.trim().to_string(), val);
                            }
                        }
                    }
                    if let Some(arr) = parsed.get("unset").and_then(|v| v.as_array()) {
                        for item in arr {
                            if let Some(k) = item.as_str() {
                                opts.env_overrides.remove(k);
                            }
                        }
                    }
                }
                let st = read_or_recover(&shared.state);
                let rt = st.spec.runtime.as_ref().map(|r| r.id.clone());
                let mut m = manifest::build_manifest_with_options(
                    &st.spec,
                    &opts.components,
                    opts.component_file.as_deref(),
                    opts.selected_page.as_deref(),
                    &opts.env_overrides,
                );
                m.config = Some(st.config.clone());
                (opts, m, rt)
            };

            match get_or_build_bundle(shared, &next_manifest, runtime_id.as_deref()) {
                Ok(new_cache) => {
                    *lock_or_recover(&shared.active_opts) = next_opts;
                    *write_or_recover(&shared.cache_dir) = new_cache;
                    let body = {
                        let mut st = write_or_recover(&shared.state);
                        let mut next_manifest = next_manifest;
                        next_manifest.config = Some(st.config.clone());
                        st.active_env = next_manifest.env_vars.clone();
                        st.manifest = next_manifest;
                        serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
                    };
                    respond_json(req, 200, body);
                }
                Err(err) => {
                    respond_json(
                        req,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    );
                }
            }
        }
        (Method::Post, "/api/verify") => {
            // Backwards-compatible synchronous full-project verify
            let started_config_version = shared.config_version.load(Ordering::Acquire);
            let mut verify_opts = lock_or_recover(&shared.active_opts).clone();
            verify_opts.driver = crate::DriverSelection::All;
            verify_opts.selected_page = None;
            verify_opts.components.clear();
            verify_opts.component_file = None;
            match verify_project_with_options(
                &shared.project_root,
                &shared.runtime_dir,
                &verify_opts,
            ) {
                Ok(verified) => {
                    let body = {
                        let current_opts = lock_or_recover(&shared.active_opts).clone();
                        let mut st = write_or_recover(&shared.state);
                        let prev_manifest = st.manifest.clone();
                        let prev_config = st.config.clone();
                        let prev_http = st.http_report.clone();
                        let prev_external = st.external_report.clone();
                        let config_updated =
                            shared.config_version.load(Ordering::Acquire) != started_config_version;
                        *st = verified;
                        if config_updated {
                            st.config = prev_config;
                        }
                        let cur_cfg = st.config.clone();
                        apply_refreshed_manifest(
                            &mut st.manifest,
                            &prev_manifest,
                            &current_opts,
                            &cur_cfg,
                        );
                        st.active_env = st.manifest.env_vars.clone();
                        if st.http_report.is_none() {
                            st.http_report = prev_http;
                        }
                        if st.external_report.is_none() {
                            st.external_report = prev_external;
                        }
                        serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
                    };
                    respond_json(request, 200, body);
                }
                Err(err) => {
                    respond_json(
                        request,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    );
                }
            }
        }
        (Method::Post, "/api/snapshot") => {
            let snap = read_or_recover(&shared.state).snapshot.clone();
            match snapshot_store::save_snapshot(&shared.project_root, &snap) {
                Ok(_) => {
                    let opts = lock_or_recover(&shared.active_opts).clone();
                    if let Ok(refreshed) =
                        analyze_and_check_with_options(&shared.project_root, &opts)
                    {
                        let mut st = write_or_recover(&shared.state);
                        let prev_manifest = st.manifest.clone();
                        let prev_config = st.config.clone();
                        let kept_driver = st.driver_report.clone();
                        let kept_logic = st.logic_report.clone();
                        let kept_story = st.story_report.clone();
                        let kept_api = st.api_report.clone();
                        let kept_http = st.http_report.clone();
                        let kept_browser = st.browser_report.clone();
                        let kept_external = st.external_report.clone();
                        let kept_coverage = st.coverage.clone();
                        *st = refreshed;
                        st.config = prev_config;
                        let cur_cfg = st.config.clone();
                        apply_refreshed_manifest(
                            &mut st.manifest,
                            &prev_manifest,
                            &opts,
                            &cur_cfg,
                        );
                        st.active_env = st.manifest.env_vars.clone();
                        st.driver_report = kept_driver;
                        st.logic_report = kept_logic;
                        st.story_report = kept_story;
                        st.api_report = kept_api;
                        st.http_report = kept_http;
                        st.browser_report = kept_browser;
                        st.external_report = kept_external;
                        st.coverage = Some(crate::coverage::compute_coverage(
                            &st.spec,
                            st.logic_report.as_ref(),
                            st.api_report.as_ref(),
                            st.story_report.as_ref(),
                            st.driver_report.as_ref(),
                            st.browser_report.as_ref(),
                        ))
                        .or(kept_coverage);
                    }
                    let body = {
                        let st = read_or_recover(&shared.state);
                        serde_json::to_string(&*st).unwrap_or_else(|_| "{}".to_string())
                    };
                    respond_json(request, 200, body);
                }
                Err(err) => {
                    respond_json(
                        request,
                        500,
                        serde_json::json!({ "error": err.to_string() }).to_string(),
                    );
                }
            }
        }
        (Method::Get, other_path) => {
            let _ = try_serve_public_asset(request, &shared.project_root, other_path);
        }
        _ => {
            respond_text(request, 404, "Not Found");
        }
    }
}

