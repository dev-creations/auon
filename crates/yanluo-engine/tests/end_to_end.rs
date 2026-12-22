use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
use std::thread;
use std::time::Duration;
use yanluo_engine::{
    analyze_and_check, docgen, snapshot_store, verify_project, verify_project_with_options,
    verify_runtime_trace_file, DriverSelection, RunOptions,
};
use yanluo_ir::BlameLayer;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn runtime_dir() -> PathBuf {
    workspace_root().join("runtimes").join("code-ui-driver")
}

fn playground_dir() -> PathBuf {
    workspace_root().join("playground").join("nextjs-register")
}

fn make_temp_project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("yanluo_test_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src/app/register")).unwrap();
    std::fs::create_dir_all(dir.join("src/app/dashboard")).unwrap();
    std::fs::create_dir_all(dir.join("src/lib")).unwrap();
    std::fs::write(
        dir.join("tsconfig.json"),
        r#"{"compilerOptions":{"paths":{"@/*":["./src/*"]}}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/app/dashboard/page.tsx"),
        r#"import React from "react"; export default function DashboardPage() { return <h1>Dashboard</h1>; }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/app/register/page.tsx"),
        r#"import React from "react"; import { RegisterForm } from "./RegisterForm"; export default function RegisterPage() { return <RegisterForm />; }"#,
    )
    .unwrap();
    dir
}

#[test]
fn verifies_playground_nextjs_register_end_to_end() {
    let res = verify_project(&playground_dir(), &runtime_dir(), false)
        .expect("end-to-end verification should succeed");
    assert!(res.overall_passed, "expected overall_passed, got blame {:?}", res.primary_blame);
    assert!(res.model_report.spec_valid);
    assert!(res.model_report.ui_static_valid);

    let dr = res.driver_report.expect("driver report present");
    assert!(dr.passed);
    assert_eq!(dr.total_branches, 6);
    assert_eq!(dr.passed_branches, 6);

    let weak = dr
        .results
        .iter()
        .find(|r| r.outcome == "weak_password")
        .expect("weak_password branch");
    assert!(weak
        .observed
        .error_text
        .as_deref()
        .unwrap_or("")
        .contains("«weak_password.reason»"));

    let ok = dr.results.iter().find(|r| r.outcome == "ok").expect("ok branch");
    assert_eq!(ok.observed.route, "/dashboard");
}

#[test]
fn attributes_broken_spec_to_spec_defect_and_blocks_driver() {
    let dir = make_temp_project("spec_defect");
    // Contract intentionally omits `email_taken` from JSDoc even though TS union has it!
    std::fs::write(
        dir.join("src/lib/auth.ts"),
        r#"
export type RegisterResult =
  | { kind: "ok"; userId: string }
  | { kind: "email_taken" };

/**
 * @returns.async within 2s
 *   ok: { userId }
 */
export async function registerUser(email: string): Promise<RegisterResult> {
  throw new Error("TODO");
}
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/app/register/RegisterForm.tsx"),
        r#"
import React from "react";
/**
 * @ui.action submit -> registerUser
 *   ok: route "/dashboard"
 */
export function RegisterForm() { throw new Error("TODO"); }
"#,
    )
    .unwrap();

    let res = verify_project(&dir, &runtime_dir(), false).expect("runs cleanly");
    assert!(!res.overall_passed);
    assert_eq!(res.primary_blame, Some(BlameLayer::SpecDefect));
    assert!(
        res.driver_report.is_none(),
        "Driver must not execute when Spec itself has a SPEC_DEFECT"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn attributes_missing_ui_branch_to_ui_static_defect() {
    let dir = make_temp_project("ui_static_defect");
    std::fs::write(
        dir.join("src/lib/auth.ts"),
        r#"
export type RegisterResult =
  | { kind: "ok"; userId: string }
  | { kind: "email_taken" };

/**
 * @returns.async within 2s
 *   ok: { userId }
 *   email_taken
 */
export async function registerUser(email: string): Promise<RegisterResult> {
  return { kind: "ok", userId: "1" };
}
"#,
    )
    .unwrap();
    // UI forgot to handle `email_taken`!
    std::fs::write(
        dir.join("src/app/register/RegisterForm.tsx"),
        r#"
"use client";
import React, { useState } from "react";
import { useRouter } from "next/navigation";
import { registerUser } from "@/lib/auth";

/**
 * @ui.action submit -> registerUser
 *   ok:          route "/dashboard"
 *   email_taken: show error
 */
export function RegisterForm() {
  const router = useRouter();
  const [error, setError] = useState<string | null>(null);
  async function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    const res = await registerUser("a@b.de");
    if (res.kind === "ok") router.push("/dashboard");
  }
  return (
    <form onSubmit={onSubmit}>
      <input name="email" type="email" />
      {error && <div role="alert">{error}</div>}
      <button type="submit">Go</button>
    </form>
  );
}
"#,
    )
    .unwrap();

    let res = analyze_and_check(&dir, false).expect("runs cleanly");
    assert!(res.model_report.spec_valid);
    assert!(!res.model_report.ui_static_valid);
    assert_eq!(res.primary_blame, Some(BlameLayer::UiStaticDefect));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn attributes_wrong_ui_runtime_behavior_to_ui_runtime_defect() {
    let dir = make_temp_project("ui_runtime_defect");
    std::fs::write(
        dir.join("src/lib/auth.ts"),
        r#"
export type RegisterResult =
  | { kind: "ok"; userId: string }
  | { kind: "weak_password"; reason: string };

/**
 * @returns.async within 2s
 *   ok:            { userId }
 *   weak_password: { reason }
 */
export async function registerUser(email: string, password: string): Promise<RegisterResult> {
  return { kind: "ok", userId: "1" };
}
"#,
    )
    .unwrap();
    // Handles both switch cases statically, BUT forgets to include `res.reason` in error text!
    std::fs::write(
        dir.join("src/app/register/RegisterForm.tsx"),
        r#"
"use client";
import React, { useState } from "react";
import { useRouter } from "next/navigation";
import { registerUser } from "@/lib/auth";

/**
 * @ui.action submit -> registerUser
 *   ok:            route "/dashboard"
 *   weak_password: show error(reason)
 */
export function RegisterForm() {
  const router = useRouter();
  const [error, setError] = useState<string | null>(null);
  async function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    try {
      const res = await registerUser("ada@example.com", "ValidPass!99");
      if (res.kind === "ok") router.push("/dashboard");
      else if (res.kind === "weak_password") setError("Generic error without reason");
    } finally {}
  }
  return (
    <form onSubmit={onSubmit}>
      <input name="email" type="email" />
      <input name="password" type="password" />
      {error && <div role="alert">{error}</div>}
      <button type="submit">Go</button>
    </form>
  );
}
"#,
    )
    .unwrap();

    let res = verify_project(&dir, &runtime_dir(), false).expect("runs cleanly");
    assert!(res.model_report.spec_valid);
    assert!(res.model_report.ui_static_valid);
    assert!(!res.overall_passed);
    assert_eq!(res.primary_blame, Some(BlameLayer::UiRuntimeDefect));

    let dr = res.driver_report.expect("driver report");
    assert!(!dr.passed);
    let weak = dr.results.iter().find(|r| r.outcome == "weak_password").unwrap();
    assert!(!weak.passed);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn detects_silent_contract_change_as_snapshot_drift() {
    let dir = make_temp_project("snapshot_drift");
    std::fs::write(
        dir.join("src/lib/auth.ts"),
        r#"
export type RegisterResult = { kind: "ok"; userId: string };
/**
 * @returns.async within 2s
 *   ok: { userId }
 */
export async function registerUser(email: string): Promise<RegisterResult> {
  throw new Error("TODO");
}
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/app/register/RegisterForm.tsx"),
        r#"
import React from "react";
/**
 * @ui.action submit -> registerUser
 *   ok: route "/dashboard"
 */
export function RegisterForm() { throw new Error("TODO"); }
"#,
    )
    .unwrap();

    let initial = analyze_and_check(&dir, false).unwrap();
    assert!(initial.overall_passed, "Spec-First stubs must verify cleanly");
    snapshot_store::save_snapshot(&dir, &initial.snapshot).unwrap();

    // Now silently alter the contract (e.g. an agent softening the expectation!)
    std::fs::write(
        dir.join("src/app/register/RegisterForm.tsx"),
        r#"
import React from "react";
/**
 * @ui.action submit -> registerUser
 *   ok: route "/register"
 */
export function RegisterForm() { throw new Error("TODO"); }
"#,
    )
    .unwrap();

    let after = analyze_and_check(&dir, true).unwrap();
    assert!(!after.overall_passed);
    assert_eq!(after.primary_blame, Some(BlameLayer::SnapshotDrift));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generates_markdown_docs_with_mermaid() {
    let res = analyze_and_check(&playground_dir(), false).unwrap();
    let md = docgen::generate_markdown(&res.spec, &res.model_report);
    assert!(md.contains("```mermaid"));
    assert!(md.contains("registerUser"));
    assert!(md.contains("VERIFIED"));
}

#[test]
fn dogfoods_workbench_own_contracts() {
    let wb_dir = runtime_dir().join("workbench");
    let res = analyze_and_check(&wb_dir, false).expect("workbench contracts must analyze");
    assert!(
        res.overall_passed,
        "Workbench dogfooding failed: {:?}",
        res.model_report.diagnostics
    );
    assert!(res.model_report.checked_functions >= 2);
    assert!(res.model_report.checked_invariants >= 3);
    assert!(res.model_report.checked_http_contracts >= 3);
}

#[test]
fn executes_external_stdio_json_rpc_driver_end_to_end() {
    let mock_driver = workspace_root()
        .join("runtimes")
        .join("examples")
        .join("mock-external-driver.mjs");
    let cmd = format!("node \"{}\"", mock_driver.display());

    let opts = RunOptions {
        driver: DriverSelection::External,
        external_driver_cmd: Some(cmd),
        ..Default::default()
    };
    let res = verify_project_with_options(&playground_dir(), &runtime_dir(), &opts)
        .expect("external stdio driver should succeed");
    assert!(
        res.overall_passed,
        "expected external driver pass, got blame {:?}",
        res.primary_blame
    );
    let er = res.external_report.expect("external report present");
    assert_eq!(er.driver, "mock-external-stdio-driver");
    assert_eq!(er.total_branches, 6);
    assert_eq!(er.passed_branches, 6);
}

#[test]
fn verifies_http_driver_end_to_end_and_attributes_backend_defect() {
    // Spawn local HTTP server serving /api/healthz (200 ok) and /api/broken (500 instead of 200)
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for _ in 0..4 {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let (status, ctype, body) = if req.starts_with("GET /api/healthz") {
                    (200, "text/plain", "ok")
                } else {
                    (500, "application/json", r#"{"error":"internal"}"#)
                };
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        }
    });

    let dir = make_temp_project("http_driver_e2e");
    std::fs::write(
        dir.join("src/lib/api.ts"),
        r#"
/**
 * @http GET /api/healthz within 1s
 *   ok: status 200, body "ok"
 */
export const healthContract = true;
"#,
    )
    .unwrap();

    let opts = RunOptions {
        driver: DriverSelection::Http,
        base_url: Some(format!("http://127.0.0.1:{port}")),
        ..Default::default()
    };
    let ok_res = verify_project_with_options(&dir, &runtime_dir(), &opts).unwrap();
    assert!(ok_res.overall_passed);
    assert_eq!(ok_res.http_report.as_ref().unwrap().passed_branches, 1);

    // Now add a contract expecting 200 from /api/broken -> must attribute BACKEND_DEFECT!
    std::fs::write(
        dir.join("src/lib/api.ts"),
        r#"
/**
 * @http GET /api/broken within 1s
 *   ok: status 200, fields { data }
 */
export const brokenContract = true;
"#,
    )
    .unwrap();
    let fail_res = verify_project_with_options(&dir, &runtime_dir(), &opts).unwrap();
    assert!(!fail_res.overall_passed);
    assert_eq!(fail_res.primary_blame, Some(BlameLayer::BackendDefect));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verifies_playwright_browser_driver_end_to_end_and_detects_browser_defect() {
    // Serve a live interactive HTML app on a local port so Playwright Chromium tests real DOM + navigation!
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    struct StopServer {
        stop: Arc<AtomicBool>,
        port: u16,
    }
    impl Drop for StopServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = TcpStream::connect(("127.0.0.1", self.port));
        }
    }
    let _server_guard = StopServer {
        stop: Arc::clone(&stop),
        port,
    };

    let stop_bg = Arc::clone(&stop);
    thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            if stop_bg.load(Ordering::SeqCst) {
                break;
            }
            thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("GET /favicon.ico") {
                    let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                    return;
                }
                let (status, ctype, body) = if req.starts_with("GET /dashboard") {
                    (200, "text/html; charset=utf-8", "<!doctype html><html><body><h1>Dashboard</h1></body></html>")
                } else if req.starts_with("GET /broken") {
                    // Broken page: submit does NOT navigate!
                    (
                        200,
                        "text/html; charset=utf-8",
                        r#"<!doctype html><html><body><form id="f"><input name="email" type="email"><button type="submit">Go</button></form><script>document.getElementById('f').addEventListener('submit', e => e.preventDefault());</script></body></html>"#,
                    )
                } else {
                    (
                        200,
                        "text/html; charset=utf-8",
                        r#"<!doctype html><html><body><form id="f" novalidate><input name="email" type="email"><div id="err"></div><button type="submit">Go</button></form><script>
                        document.getElementById('f').addEventListener('submit', async (e) => {
                          e.preventDefault();
                          const email = document.querySelector('input[name="email"]').value;
                          if (!email.includes('.')) {
                            document.getElementById('err').innerHTML = '<p role="alert">Invalid email</p>';
                            return;
                          }
                          const res = await fetch('/api/signup', { method: 'POST' }).then(r => r.json());
                          if (res.status === 'ok') { window.location.href = '/dashboard'; }
                          else { document.getElementById('err').innerHTML = '<p role="alert">Server error</p>'; }
                        });
                        </script></body></html>"#,
                    )
                };
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });

    let dir = make_temp_project("browser_driver_e2e");
    std::fs::write(
        dir.join("src/lib/signup.ts"),
        r#"
/**
 * @effect POST /api/signup
 * @param email valid email
 * @returns.async within 2s
 *   ok
 *   failed
 */
export async function signup(email: string) { throw new Error("TODO"); }
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/app/register/RegisterForm.tsx"),
        r#"
"use client";
import React from "react";
/**
 * @ui.action submit -> POST /api/signup
 *   ok:      route "/dashboard"
 *   failed:  show text("Server error")
 *   invalid: show text("Invalid email"), !POST /api/signup
 */
export function RegisterForm() { throw new Error("TODO"); }
"#,
    )
    .unwrap();

    let base_url = format!("http://127.0.0.1:{port}");
    let opts = RunOptions {
        driver: DriverSelection::Browser,
        base_url: Some(base_url.clone()),
        ..Default::default()
    };
    let pass_res = verify_project_with_options(&dir, &runtime_dir(), &opts)
        .expect("playwright browser driver should run");
    assert!(
        pass_res.overall_passed,
        "Browser driver failed unexpectedly: {:?}",
        pass_res.browser_report
    );
    let br = pass_res.browser_report.unwrap();
    assert_eq!(br.driver, "playwright-browser-driver");
    assert_eq!(br.total_branches, 3);
    assert_eq!(br.passed_branches, 3);

    // Negative check: point route to `/broken` where real browser fails to navigate -> BROWSER_DEFECT!
    std::fs::create_dir_all(dir.join("src/app/broken")).unwrap();
    std::fs::write(
        dir.join("src/app/broken/page.tsx"),
        r#"import React from "react"; import { BrokenForm } from "./BrokenForm"; export default function BrokenPage() { return <BrokenForm />; }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/app/broken/BrokenForm.tsx"),
        r#"
"use client";
import React from "react";
/**
 * @ui.action submit -> POST /api/signup
 *   ok:     route "/dashboard"
 *   failed: show error
 */
export function BrokenForm() { throw new Error("TODO"); }
"#,
    )
    .unwrap();
    let fail_opts = RunOptions {
        driver: DriverSelection::Browser,
        base_url: Some(base_url),
        components: vec![],
        ..Default::default()
    };
    let fail_res = verify_project_with_options(&dir, &runtime_dir(), &fail_opts).unwrap();
    assert!(!fail_res.overall_passed);
    assert_eq!(fail_res.primary_blame, Some(BlameLayer::BrowserDefect));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verifies_runtime_trace_sdk_jsonl_and_exports_repro() {
    let sdk_path = workspace_root()
        .join("runtimes")
        .join("trace-sdk")
        .join("index.mjs");
    let trace_file = std::env::temp_dir().join(format!("yanluo_trace_e2e_{}.jsonl", std::process::id()));

    // Emit real JSONL traces using our Node `runtimes/trace-sdk/index.mjs`!
    let script = format!(
        r#"
import fs from "node:fs";
import {{ pathToFileURL }} from "node:url";
const {{ createYanluoTracer }} = await import(pathToFileURL({:?}).href);
const lines = [];
const sink = (l) => lines.push(l);

// 1. Clean passing flow
let now = 0;
const t1 = createYanluoTracer({{ sink, flowId: "sdk_flow_ok", clock: () => now }});
t1.actionStart("submit");
now = 10; t1.stateSnapshot({{ route: "/register", user: null, submitting: true }});
await t1.traceEffect("registerUser", async () => {{ now = 120; return {{ kind: "ok" }}; }});
now = 130; t1.stateSnapshot({{ route: "/dashboard", user: "u_1", submitting: false }});

// 2. Environment drift flow (latency > 2000ms budget)
now = 0;
const t2 = createYanluoTracer({{ sink, flowId: "sdk_flow_drift", clock: () => now }});
t2.actionStart("submit");
await t2.traceEffect("registerUser", async () => {{ now = 2600; return {{ kind: "ok" }}; }});
now = 2610; t2.stateSnapshot({{ route: "/dashboard", user: "u_2", submitting: false }});

// 3. Real runtime bug flow (assumptions held, but navigated to /dashboard with user=null!)
now = 0;
const t3 = createYanluoTracer({{ sink, flowId: "sdk_flow_bug", clock: () => now }});
t3.actionStart("submit");
await t3.traceEffect("registerUser", async () => {{ now = 80; return {{ kind: "email_taken" }}; }});
now = 90; t3.stateSnapshot({{ route: "/dashboard", user: null, submitting: false }});

fs.writeFileSync({:?}, lines.join("\n") + "\n", "utf8");
"#,
        sdk_path.to_string_lossy(),
        trace_file.to_string_lossy()
    );

    let out = Command::new("node")
        .arg("--input-type=module")
        .arg("-e")
        .arg(&script)
        .output()
        .expect("node should run trace-sdk");
    assert!(
        out.status.success(),
        "trace-sdk script failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let report = verify_runtime_trace_file(&playground_dir(), &[], &trace_file)
        .expect("runtime trace verification should succeed");
    assert_eq!(report.total_flows, 3);
    assert_eq!(report.passed_flows, 1);
    assert_eq!(report.environment_drifts, 1);
    assert_eq!(report.runtime_bugs, 1);
    assert_eq!(report.primary_blame, Some(BlameLayer::RuntimeBug));
    assert_eq!(report.repro_scenarios.len(), 1);
    assert_eq!(report.repro_scenarios[0].flow_id, "sdk_flow_bug");

    let _ = std::fs::remove_file(&trace_file);
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == ".yanluo" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(name);
        if entry.file_type().unwrap().is_dir() {
            copy_dir_recursive(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

#[test]
fn verifies_all_six_platform_examples_discover_check_and_docs() {
    let platforms = [
        ("nodejs", "nodejs"),
        ("php", "php-laravel"),
        ("elixir", "elixir-phoenix"),
        ("python", "python-fastapi-django"),
        ("rust", "rust-web"),
        ("go", "go-http"),
    ];

    for (dir_name, expected_runtime) in platforms {
        let ex_dir = workspace_root().join("examples").join(dir_name);
        let res = analyze_and_check(&ex_dir, false)
            .unwrap_or_else(|e| panic!("analyze_and_check failed for {dir_name}: {e}"));

        let rt = res.spec.runtime.as_ref().expect("runtime info present");
        assert_eq!(
            rt.id, expected_runtime,
            "unexpected runtime for examples/{dir_name}"
        );
        assert!(
            res.overall_passed && res.model_report.spec_valid && res.model_report.ui_static_valid,
            "examples/{dir_name} did not pass check: {:?}",
            res.model_report.diagnostics
        );
        assert!(
            res.model_report.diagnostics.is_empty(),
            "examples/{dir_name} should have 0 warnings/errors, got: {:?}",
            res.model_report.diagnostics
        );
        assert!(
            res.spec.pages.iter().any(|p| p.route == "/tasks"),
            "examples/{dir_name} missing /tasks page: {:?}",
            res.spec.pages
        );
        assert!(
            res.spec.api_routes.len() >= 3,
            "examples/{dir_name} expected >= 3 API routes, got {:?}",
            res.spec.api_routes
        );
        assert_eq!(
            res.spec.http_contracts.len(),
            2,
            "examples/{dir_name} expected 2 native @http contracts"
        );
        assert_eq!(
            res.spec.states.len(),
            1,
            "examples/{dir_name} expected 1 native @state contract"
        );
        assert_eq!(
            res.spec.states[0].invariants.len(),
            2,
            "examples/{dir_name} expected 2 @always invariants"
        );
        assert_eq!(
            res.spec.stories.len(),
            1,
            "examples/{dir_name} expected 1 end-of-function @story"
        );
        let story = &res.spec.stories[0];
        assert_eq!(
            story.target, "/tasks",
            "examples/{dir_name} end-of-function @story should auto-resolve target to /tasks"
        );
        assert_eq!(story.target_kind, "page");
        assert_eq!(story.steps.len(), 5);
        assert_eq!(story.cleanup.len(), 1);

        let md = docgen::generate_living_markdown(&res);
        assert!(
            md.contains(&story.title),
            "Living docs for {dir_name} missing story title"
        );
        assert!(
            md.contains("/api/health"),
            "Living docs for {dir_name} missing /api/health"
        );
    }
}

fn read_http_request(stream: &mut TcpStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let mut expected_total: Option<usize> = None;

    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&buf[..n]);
                if expected_total.is_none() {
                    if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let header_end = pos + 4;
                        let headers_str = String::from_utf8_lossy(&data[..header_end]);
                        let content_len = headers_str
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    v.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        expected_total = Some(header_end + content_len);
                    }
                }
                if let Some(total) = expected_total {
                    if data.len() >= total {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&data).to_string()
}

#[test]
fn verifies_all_six_language_examples_live_http_and_real_playwright_story_e2e() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let cleanup_hits = Arc::new(AtomicUsize::new(0));

    struct StopMock {
        stop: Arc<AtomicBool>,
        port: u16,
    }
    impl Drop for StopMock {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = TcpStream::connect(("127.0.0.1", self.port));
        }
    }
    let _guard = StopMock {
        stop: Arc::clone(&stop),
        port,
    };

    let stop_bg = Arc::clone(&stop);
    let cleanup_bg = Arc::clone(&cleanup_hits);
    thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            if stop_bg.load(Ordering::SeqCst) {
                break;
            }
            let cleanup_ref = Arc::clone(&cleanup_bg);
            thread::spawn(move || {
                let req = read_http_request(&mut stream);
                if req.is_empty() {
                    return;
                }
                let first_line = req.lines().next().unwrap_or("");
                let body_part = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");

                if first_line.starts_with("GET /favicon.ico") {
                    let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                    return;
                }

                let (status_line, ctype, body) = if first_line.starts_with("GET /tasks") {
                    (
                        "200 OK",
                        "text/html; charset=utf-8",
                        r#"<!doctype html>
<html><body>
<main>
  <h1 data-testid="tasks-heading">Tasks</h1>
  <form id="task-form">
    <input data-testid="task-title" name="title" />
    <button type="submit">Add Task</button>
  </form>
  <ul id="task-list"></ul>
</main>
<script>
document.getElementById('task-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const input = document.querySelector('[data-testid="task-title"]');
  const res = await fetch('/api/tasks', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ title: input.value })
  });
  if (res.status === 201) {
    const data = await res.json();
    const li = document.createElement('li');
    li.textContent = data.title;
    document.getElementById('task-list').appendChild(li);
  }
});
</script>
</body></html>"#
                            .to_string(),
                    )
                } else if first_line.starts_with("GET /api/health") {
                    ("200 OK", "application/json", r#"{"status":"ok"}"#.to_string())
                } else if first_line.starts_with("GET /api/tasks") {
                    ("200 OK", "application/json", r#"{"tasks":[]}"#.to_string())
                } else if first_line.starts_with("POST /api/tasks") {
                    let parsed: serde_json::Value =
                        serde_json::from_str(body_part).unwrap_or_default();
                    let title = parsed
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    if title.is_empty() {
                        (
                            "400 Bad Request",
                            "application/json",
                            r#"{"error":"title is required"}"#.to_string(),
                        )
                    } else {
                        (
                            "201 Created",
                            "application/json",
                            serde_json::json!({ "id": "task_42", "title": title, "status": "open" })
                                .to_string(),
                        )
                    }
                } else if first_line.starts_with("DELETE /api/tasks/task_42") {
                    cleanup_ref.fetch_add(1, Ordering::SeqCst);
                    ("204 No Content", "text/plain", String::new())
                } else {
                    ("404 Not Found", "text/plain", "not found".to_string())
                };

                let resp = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });

    let base_url = format!("http://127.0.0.1:{port}");
    let all_langs = ["nodejs", "php", "elixir", "python", "rust", "go"];

    // 1. Live HTTP contract verification against ALL 6 language examples
    for lang in all_langs {
        let tmp_dir = std::env::temp_dir().join(format!(
            "yanluo_multilang_http_{}_{}",
            lang,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        copy_dir_recursive(&workspace_root().join("examples").join(lang), &tmp_dir);

        let http_res = verify_project_with_options(
            &tmp_dir,
            &runtime_dir(),
            &RunOptions {
                driver: DriverSelection::Http,
                base_url: Some(base_url.clone()),
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("HTTP verify failed for {lang}: {e}"));

        assert!(
            http_res.overall_passed,
            "HTTP verify failed for {lang}: {:?}",
            http_res.http_report
        );
        let hr = http_res
            .http_report
            .expect("http_report present for native @http contracts");
        assert!(hr.passed);
        assert_eq!(hr.total_branches, 3, "expected 3 @http cases for {lang}");
        assert_eq!(hr.passed_branches, 3, "all 3 @http cases must pass for {lang}");

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    // 2. Real Playwright Chromium E2E executing end-of-function native `@story` + JSON capture + `@cleanup`
    let browser_langs = ["rust", "python", "elixir"];
    for lang in browser_langs {
        let tmp_dir = std::env::temp_dir().join(format!(
            "yanluo_multilang_browser_{}_{}",
            lang,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        copy_dir_recursive(&workspace_root().join("examples").join(lang), &tmp_dir);

        let browser_res = verify_project_with_options(
            &tmp_dir,
            &runtime_dir(),
            &RunOptions {
                driver: DriverSelection::Browser,
                base_url: Some(base_url.clone()),
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("Browser verify failed for {lang}: {e}"));

        assert!(
            browser_res.overall_passed,
            "Playwright E2E failed for {lang}: {:?}",
            browser_res.browser_report
        );
        let br = browser_res
            .browser_report
            .expect("browser_report present");
        assert!(br.passed, "browser_report failed for {lang}: {:?}", br.results);
        assert!(
            br.passed_branches >= 2,
            "expected page health + end-of-function @story for {lang}, got {}",
            br.passed_branches
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    assert_eq!(
        cleanup_hits.load(Ordering::SeqCst),
        browser_langs.len(),
        "Guaranteed @cleanup DELETE /api/tasks/task_42 must execute once per Playwright story"
    );
}
